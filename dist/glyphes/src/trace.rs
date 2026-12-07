//! Les contours d'un glyphe (le `encode` du codec) : le même marcheur récursif, les mêmes régions, les mêmes calculs dans le même
//! ordre, dans le viewBox `0 0 100 100`. Le résultat est une liste de [`Trait`] (polygones, carrés, cercles, textes), chacun avec
//! son anneau (l'encre : `ink(anneau)`) et sa profondeur dans l'arbre ; [`svg`] l'écrit comme le codec, au caractère près.
//!
//! Pas d'aléatoire dans le codec : `seed` est gardé par `normalize` mais aucun calcul ne le lit (ni ici). La fonction `wHub` du codec
//! (l'octogone en moyeu) n'est appelée par personne : elle n'est pas portée.

use crate::arbre::{Forme, Noeud};
use crate::fdlibm;
use crate::js;

pub type P = [f64; 2];

/// Les deux encres du codec : le trait clair, puis l'accent (`ink(i)` alterne).
pub const ENCRES: [&str; 2] = ["#cfe0f5", "#7df0ff"];
/// L'épaisseur du trait du codec, dans le viewBox 100.
pub const SW: f64 = 2.2;

/// Ce qu'un trait dessine.
#[derive(Clone, Debug, PartialEq)]
pub enum Dessin {
    /// Un polygone fermé.
    Poly(Vec<P>),
    /// Un carré `(x, y)` de côté `w`.
    Carre { x: f64, y: f64, w: f64 },
    Cercle { cx: f64, cy: f64, r: f64 },
    /// L'étiquette (ou l'icône) d'un koin, centrée.
    Texte { x: f64, y: f64, taille: f64, texte: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trait {
    pub dessin: Dessin,
    /// L'indice du contour emboîté (0 = le contour extérieur) ; l'encre est `ENCRES[anneau % 2]`.
    pub anneau: u32,
    /// La profondeur du nœud qui le dessine (0 = la racine).
    pub profondeur: u32,
}

impl Trait {
    pub fn encre(&self) -> &'static str {
        ENCRES[(self.anneau % 2) as usize]
    }

    /// Le contour en polyligne fermée (les cercles en `segments` côtés) ; vide pour un texte.
    pub fn contour(&self, segments: usize) -> Vec<P> {
        match &self.dessin {
            Dessin::Poly(p) => p.clone(),
            Dessin::Carre { x, y, w } => vec![[*x, *y], [x + w, *y], [x + w, y + w], [*x, y + w]],
            Dessin::Cercle { cx, cy, r } => (0..segments.max(3))
                .map(|k| {
                    let a = k as f64 / segments.max(3) as f64 * std::f64::consts::TAU;
                    [cx + r * a.cos(), cy + r * a.sin()]
                })
                .collect(),
            Dessin::Texte { .. } => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Region {
    Tri(P, P, P),
    Rect { x: f64, y: f64, w: f64 },
    Disk { cx: f64, cy: f64, r: f64 },
}

// ---------- la géométrie du codec ----------

fn centroid(t: &[P; 3]) -> P {
    [(t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0]
}

fn shrink(t: &[P; 3], k: f64) -> [P; 3] {
    let c = centroid(t);
    t.map(|p| [c[0] + (p[0] - c[0]) * k, c[1] + (p[1] - c[1]) * k])
}

struct Boite {
    minx: f64,
    maxx: f64,
    miny: f64,
    maxy: f64,
}

/// `Math.min.apply` / `Math.max.apply` sur les sommets.
fn bbox(t: &[P]) -> Boite {
    let mut b = Boite { minx: f64::INFINITY, maxx: f64::NEG_INFINITY, miny: f64::INFINITY, maxy: f64::NEG_INFINITY };
    for p in t {
        b.minx = b.minx.min(p[0]);
        b.maxx = b.maxx.max(p[0]);
        b.miny = b.miny.min(p[1]);
        b.maxy = b.maxy.max(p[1]);
    }
    b
}

/// Le polygone régulier à `n` côtés, un côté plat en haut.
fn reg_poly(cx: f64, cy: f64, r: f64, n: usize) -> Vec<P> {
    let nf = n as f64;
    (0..n)
        .map(|i| {
            let a = (-90.0 + 180.0 / nf + (i as f64) * 360.0 / nf) * std::f64::consts::PI / 180.0;
            [cx + r * fdlibm::cos(a), cy + r * fdlibm::sin(a)]
        })
        .collect()
}

fn tri_area(t: &[P; 3]) -> f64 {
    ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs() / 2.0
}

fn split_longest(t: &[P; 3]) -> [[P; 3]; 2] {
    const E: [[usize; 2]; 3] = [[0, 1], [1, 2], [2, 0]];
    let (mut best, mut bi) = (-1.0, 0);
    for (i, e) in E.iter().enumerate() {
        let (a, b) = (t[e[0]], t[e[1]]);
        let d = (a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]);
        if d > best {
            best = d;
            bi = i;
        }
    }
    let (aa, bb, opp) = (t[E[bi][0]], t[E[bi][1]], t[3 - E[bi][0] - E[bi][1]]);
    let m = [(aa[0] + bb[0]) / 2.0, (aa[1] + bb[1]) / 2.0];
    [[aa, m, opp], [m, bb, opp]]
}

/// `packTri` (le même que `jOSKion.packTri`) : le triangle redécoupé `n` fois par le milieu de la plus longue arête du plus grand.
pub fn pack_tri(tri: [P; 3], n: usize) -> Vec<[P; 3]> {
    let n = n.max(1);
    let mut tris = vec![tri];
    while tris.len() < n {
        let (mut bi, mut ba) = (0, -1.0);
        for (i, t) in tris.iter().enumerate() {
            let ar = tri_area(t);
            if ar > ba {
                ba = ar;
                bi = i;
            }
        }
        let two = split_longest(&tris[bi]);
        tris.splice(bi..=bi, two);
    }
    tris
}

fn as_tri(r: Region) -> [P; 3] {
    match r {
        Region::Tri(a, b, c) => [a, b, c],
        Region::Rect { x, y, w } => [[x + w / 2.0, y], [x, y + w], [x + w, y + w]],
        Region::Disk { cx, cy, r } => {
            let mut p = [[0.0; 2]; 3];
            for (a, q) in p.iter_mut().enumerate() {
                let g = (-90.0 + (a as f64) * 120.0) * std::f64::consts::PI / 180.0;
                *q = [cx + r * fdlibm::cos(g), cy + r * fdlibm::sin(g)];
            }
            p
        }
    }
}

fn as_rect(r: Region) -> (f64, f64, f64) {
    match r {
        Region::Rect { x, y, w } => (x, y, w),
        Region::Disk { cx, cy, r } => {
            let s = r * std::f64::consts::SQRT_2 * 0.92;
            (cx - s / 2.0, cy - s / 2.0, s)
        }
        Region::Tri(a, b, c) => {
            let bx = bbox(&[a, b, c]);
            let w = (bx.maxx - bx.minx).min(bx.maxy - bx.miny) * 0.94;
            let (cx, cy) = ((bx.minx + bx.maxx) / 2.0, (bx.miny + bx.maxy) / 2.0);
            (cx - w / 2.0, cy - w / 2.0, w)
        }
    }
}

fn as_disk(r: Region) -> (f64, f64, f64) {
    match r {
        Region::Disk { cx, cy, r } => (cx, cy, r),
        Region::Rect { x, y, w } => (x + w / 2.0, y + w / 2.0, w / 2.0),
        Region::Tri(a, b, c) => {
            let bx = bbox(&[a, b, c]);
            let cx = (a[0] + b[0] + c[0]) / 3.0;
            let cy = (a[1] + b[1] + c[1]) / 3.0;
            let rr = (bx.maxx - bx.minx).min(bx.maxy - bx.miny) / 2.0 * 0.92;
            (cx, cy, rr)
        }
    }
}

// ---------- le marcheur ----------

struct Marche {
    out: Vec<Trait>,
}

impl Marche {
    fn poly(&mut self, p: Vec<P>, anneau: u32, prof: u32) {
        self.out.push(Trait { dessin: Dessin::Poly(p), anneau, profondeur: prof });
    }
    fn sq(&mut self, x: f64, y: f64, w: f64, anneau: u32, prof: u32) {
        self.out.push(Trait { dessin: Dessin::Carre { x, y, w }, anneau, profondeur: prof });
    }
    fn circ(&mut self, cx: f64, cy: f64, r: f64, anneau: u32, prof: u32) {
        self.out.push(Trait { dessin: Dessin::Cercle { cx, cy, r }, anneau, profondeur: prof });
    }
    fn label(&mut self, node: &Noeud, x: f64, y: f64, s: f64, prof: u32) {
        let t = match (&node.i, &node.l) {
            (Some(i), _) => i.clone(),
            (None, Some(l)) => l.clone(),
            (None, None) => return,
        };
        self.out.push(Trait { dessin: Dessin::Texte { x, y, taille: s, texte: t }, anneau: 1, profondeur: prof });
    }

    fn walk(&mut self, node: &Noeud, region: Region, depth: u32) {
        if depth > 40 {
            return;
        }
        match node.g {
            Forme::Kion => self.kion(node, region, depth),
            Forme::Koin => self.koin(node, region, depth),
            Forme::Portion => self.portion(node, region, depth),
            Forme::Wormion => self.wormion(node, region, depth),
            Forme::Losange => self.losange(node, region, depth),
            Forme::Xer => self.xer(node, region, depth),
        }
    }

    /// koin = un triangle ; `d` triangles nichés ; des koins dedans pavent le triangle, un autre contenu vit dans un carré au centre.
    fn koin(&mut self, node: &Noeud, region: Region, depth: u32) {
        let tri = as_tri(region);
        self.poly(tri.to_vec(), 0, depth);
        let kids = &node.c;
        let all_koin = !kids.is_empty() && kids.iter().all(|k| k.g == Forme::Koin);
        if all_koin {
            let subs = pack_tri(tri, kids.len());
            for (k, s) in kids.iter().zip(subs) {
                self.walk(k, Region::Tri(s[0], s[1], s[2]), depth + 1);
            }
        } else if !kids.is_empty() {
            let b = bbox(&tri);
            let cx = (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0;
            let cy = (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0;
            let w = (b.maxx - b.minx) * 0.46;
            let reg = Region::Rect { x: cx - w / 2.0, y: cy - w * 0.36, w };
            if kids.len() == 1 {
                self.walk(&kids[0], reg, depth + 1);
            } else {
                // un kion fait à la main, comme le codec : n = le nombre de contenus, sans borne
                let k = Noeud::nu(Forme::Kion, 1, kids.len() as i32, kids.clone());
                self.walk(&k, reg, depth + 1);
            }
        } else {
            let mut t = shrink(&tri, 0.62);
            for i in 1..node.d.max(1) {
                self.poly(t.to_vec(), i as u32, depth);
                t = shrink(&t, 0.62);
            }
            let cc = centroid(&tri);
            let b = bbox(&tri);
            self.label(node, cc[0], cc[1] + 2.0, (b.maxx - b.minx).max(6.0) * 0.16, depth);
        }
    }

    /// kion = un carré rempli de koins (secteurs bord → centre ; plus de 4 koins : un polygone régulier) ; d'autres contenus : une grille.
    fn kion(&mut self, node: &Noeud, region: Region, depth: u32) {
        let (rx, ry, rw) = as_rect(region);
        let kids = &node.c;
        let all_koin = kids.iter().all(|k| k.g == Forme::Koin);
        let n1 = if node.n != 0 { node.n as i64 } else { 1 };
        if all_koin {
            let count = n1.max(kids.len() as i64).max(1) as usize;
            let (cx, cy) = (rx + rw / 2.0, ry + rw / 2.0);
            let (verts, m) = if count <= 4 {
                self.sq(rx, ry, rw, 0, depth);
                (vec![[rx, ry], [rx + rw, ry], [rx + rw, ry + rw], [rx, ry + rw]], 4)
            } else {
                let v = reg_poly(cx, cy, rw / 2.0 * 0.99, count);
                self.poly(v.clone(), 0, depth);
                (v, count)
            };
            for i in 0..count {
                let tri = [verts[i % m], verts[(i + 1) % m], [cx, cy]];
                match kids.get(i) {
                    Some(k) => self.walk(k, Region::Tri(tri[0], tri[1], tri[2]), depth + 1),
                    None => self.poly(tri.to_vec(), 1, depth),
                }
            }
            return;
        }
        self.sq(rx, ry, rw, 0, depth);
        let count2 = n1.max(kids.len() as i64).max(1) as usize;
        let cols = (count2 as f64).sqrt().ceil();
        let rows = (count2 as f64 / cols).ceil();
        let pad = rw * 0.08;
        let gw = rw - pad * 2.0;
        let (cw, chh) = (gw / cols, gw / rows);
        let cell = cw.min(chh) * 0.9;
        let colsu = cols as usize;
        for i in 0..count2 {
            let (r, c) = ((i / colsu) as f64, (i % colsu) as f64);
            let x0 = rx + pad + c * cw + (cw - cell) / 2.0;
            let y0 = ry + pad + r * chh + (chh - cell) / 2.0;
            let reg = Region::Rect { x: x0, y: y0, w: cell };
            match kids.get(i) {
                Some(k) => self.walk(k, reg, depth + 1),
                None => self.poly(as_tri(reg).to_vec(), 1, depth),
            }
        }
    }

    /// losange = `d` losanges emboîtés ; les enfants petits au centre.
    fn losange(&mut self, node: &Noeud, region: Region, depth: u32) {
        let (rx, ry, rw) = as_rect(region);
        let (cx, cy) = (rx + rw / 2.0, ry + rw / 2.0);
        let r = rw / 2.0 * 0.94;
        let dd = if node.d != 0 { node.d } else { 1 };
        for i in 0..dd.max(0) {
            let rr = r * ((dd - i) as f64) / dd as f64;
            self.poly(vec![[cx, cy - rr], [cx + rr, cy], [cx, cy + rr], [cx - rr, cy]], i as u32, depth);
        }
        let kids = &node.c;
        if !kids.is_empty() {
            let ir = r * 0.62;
            let cols = (kids.len() as f64).sqrt().ceil();
            let step = ir * 2.0 / cols;
            let cell = step * 0.82;
            let colsu = cols as usize;
            for (i, k) in kids.iter().enumerate() {
                let (rc2, cc) = ((i / colsu) as f64, (i % colsu) as f64);
                let x0 = cx - ir + cc * step + (step - cell) / 2.0;
                let y0 = cy - ir + rc2 * step + (step - cell) / 2.0;
                self.walk(k, Region::Rect { x: x0, y: y0, w: cell }, depth + 1);
            }
        }
    }

    /// portion = `d` carrés emboîtés ; le contenu vit dans le plus petit, en grille.
    fn portion(&mut self, node: &Noeud, region: Region, depth: u32) {
        let (rx, ry, rw) = as_rect(region);
        let d = (if node.d != 0 { node.d } else { 1 }).max(1);
        let df = d as f64;
        let step = (rw * 0.42) / df;
        for i in 0..d {
            let ins = i as f64 * step;
            let side = rw - 2.0 * ins;
            self.sq(rx + ins, ry + ins, side, i as u32, depth);
        }
        let kids = &node.c;
        if !kids.is_empty() {
            let inset = df * step;
            let in_w = rw - 2.0 * inset;
            let cols = (kids.len() as f64).sqrt().ceil();
            let rows = (kids.len() as f64 / cols).ceil();
            let pad = in_w * 0.06;
            let gw = in_w - pad * 2.0;
            let (cw, chh) = (gw / cols, gw / rows);
            let cell = cw.min(chh) * 0.9;
            let colsu = cols as usize;
            for (i, k) in kids.iter().enumerate() {
                let (r, c) = ((i / colsu) as f64, (i % colsu) as f64);
                let x0 = rx + inset + pad + c * cw + (cw - cell) / 2.0;
                let y0 = ry + inset + pad + r * chh + (chh - cell) / 2.0;
                self.walk(k, Region::Rect { x: x0, y: y0, w: cell }, depth + 1);
            }
        }
    }

    /// wormion = `d` ronds emboîtés ; l'enfant i posé dans l'anneau i (en haut).
    fn wormion(&mut self, node: &Noeud, region: Region, depth: u32) {
        let (cx, cy, r) = as_disk(region);
        let d = node.d;
        let df = d as f64;
        for i in 0..d.max(0) {
            self.circ(cx, cy, r * ((d - i) as f64) / df, i as u32, depth);
        }
        for (i, k) in node.c.iter().enumerate().take(d.max(0) as usize) {
            let i = i as i32;
            let r0 = r * ((d - i) as f64) / df;
            let r1 = r * ((d - i - 1) as f64) / df;
            let rm = (r0 + r1) / 2.0;
            let rr = (r0 - r1) / 2.0 * 0.86;
            self.walk(k, Region::Disk { cx, cy: cy - rm, r: rr.max(1.0) }, depth + 1);
        }
    }

    /// xer = juste un carré ; avec du contenu, rendu comme un kion.
    fn xer(&mut self, node: &Noeud, region: Region, depth: u32) {
        if node.c.is_empty() {
            let (x, y, w) = as_rect(region);
            self.sq(x, y, w, 0, depth);
            return;
        }
        self.kion(node, region, depth);
    }
}

/// Les contours d'un arbre normalisé, dans le viewBox `0 0 100 100` (la marge de 6 du codec).
pub fn contours(root: &Noeud) -> Vec<Trait> {
    let mut m = Marche { out: Vec::new() };
    m.walk(root, Region::Rect { x: 6.0, y: 6.0, w: 88.0 }, 0);
    m.out
}

/// La façon d'écrire les nombres du SVG : `Arrondi` comme le codec (`fmt`, au centième), `Plein` sans arrondi (`String(v)`), pour
/// comparer chaque coordonnée au bit près.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    Arrondi,
    Plein,
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

/// Les traits en SVG, élément par élément comme le codec.
pub fn svg_corps(traits: &[Trait], p: Precision) -> String {
    let f = |v: f64| match p {
        Precision::Arrondi => js::fmt2(v),
        Precision::Plein => js::nombre(v),
    };
    let sw = js::nombre(SW);
    let mut o = String::new();
    for t in traits {
        let col = t.encre();
        match &t.dessin {
            Dessin::Poly(pts) => {
                let s = pts.iter().map(|q| format!("{},{}", f(q[0]), f(q[1]))).collect::<Vec<_>>().join(" ");
                o.push_str(&format!(
                    "<polygon points=\"{s}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"{sw}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>"
                ));
            }
            Dessin::Carre { x, y, w } => o.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"{sw}\" stroke-linejoin=\"round\"/>",
                f(*x),
                f(*y),
                f(*w),
                f(*w)
            )),
            Dessin::Cercle { cx, cy, r } => o.push_str(&format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"{sw}\"/>",
                f(*cx),
                f(*cy),
                f(*r)
            )),
            Dessin::Texte { x, y, taille, texte } => o.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-size=\"{}\" fill=\"{col}\" style=\"pointer-events:none\">{}</text>",
                f(*x),
                f(*y),
                f(*taille),
                esc(texte)
            )),
        }
    }
    o
}

/// `encode(spec, { size })` : le SVG complet, le même que le codec au caractère près (`Precision::Arrondi`).
pub fn svg(root: &Noeud, taille: f64, p: Precision) -> String {
    format!(
        "<svg class=\"glyph-svg\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\" width=\"{t}\" height=\"{t}\" style=\"max-width:100%;height:auto;display:block\">{}</svg>",
        svg_corps(&contours(root), p),
        t = js::nombre(taille)
    )
}
