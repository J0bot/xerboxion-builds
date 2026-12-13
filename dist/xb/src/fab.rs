//! xb fab (07.12.2026). RS-7, au MakeLab : « il faut que tu me donnes les fichiers pour imprimer les faces des bions (les Gerber, pour
//! demander à l'école), et des fichiers pour la découpeuse laser : les faces de cubion et de xerkion ».
//!
//! La découpe vient de la MÊME géométrie que le PCB : xb lit le `.kicad_pcb` d'une face (le contour, les trous d'aimant, les contacts
//! du glyphe et des koins côté dehors) et en sort le SVG de la découpeuse, en millimètres :
//!   rouge #FF0000, trait 0,01 = COUPER (le contour, les trous d'aimant de 6,2)
//!   bleu  #0000FF, trait 0,01 = GRAVER (les contacts du glyphe, les koins, la sérigraphie du dehors)
//! Vu de DEHORS (le côté B.Cu, donc en miroir par rapport à KiCad), comme on regarde la face posée sur le bion.
//!
//!   xb fab laser <face.kicad_pcb | dossier> [--vers <dossier>]   un SVG par face (et un pour le panneau s'il est là)

use crate::term;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
enum S {
    A(String),
    L(Vec<S>),
}

fn lire_sexpr(t: &str) -> Option<S> {
    let c: Vec<char> = t.chars().collect();
    let mut i = 0;
    fn un(c: &[char], i: &mut usize) -> Option<S> {
        while *i < c.len() && c[*i].is_whitespace() {
            *i += 1;
        }
        if *i >= c.len() {
            return None;
        }
        match c[*i] {
            '(' => {
                *i += 1;
                let mut v = vec![];
                loop {
                    while *i < c.len() && c[*i].is_whitespace() {
                        *i += 1;
                    }
                    if *i >= c.len() {
                        return Some(S::L(v));
                    }
                    if c[*i] == ')' {
                        *i += 1;
                        return Some(S::L(v));
                    }
                    v.push(un(c, i)?);
                }
            }
            '"' => {
                *i += 1;
                let mut s = String::new();
                while *i < c.len() && c[*i] != '"' {
                    if c[*i] == '\\' && *i + 1 < c.len() {
                        *i += 1;
                    }
                    s.push(c[*i]);
                    *i += 1;
                }
                *i += 1;
                Some(S::A(s))
            }
            _ => {
                let mut s = String::new();
                while *i < c.len() && !c[*i].is_whitespace() && c[*i] != '(' && c[*i] != ')' {
                    s.push(c[*i]);
                    *i += 1;
                }
                Some(S::A(s))
            }
        }
    }
    un(&c, &mut i)
}

impl S {
    fn tete(&self) -> &str {
        match self {
            S::L(v) => match v.first() {
                Some(S::A(a)) => a,
                _ => "",
            },
            _ => "",
        }
    }
    fn enfants(&self) -> &[S] {
        match self {
            S::L(v) => v,
            _ => &[],
        }
    }
    fn sous(&self, nom: &str) -> Option<&S> {
        self.enfants().iter().find(|e| e.tete() == nom)
    }
    fn tous<'a>(&'a self, nom: &'a str) -> impl Iterator<Item = &'a S> + 'a {
        self.enfants().iter().filter(move |e| e.tete() == nom)
    }
    fn nombres(&self) -> Vec<f64> {
        self.enfants().iter().skip(1).filter_map(|e| if let S::A(a) = e { a.parse().ok() } else { None }).collect()
    }
    fn atome(&self, i: usize) -> &str {
        match self.enfants().get(i) {
            Some(S::A(a)) => a,
            _ => "",
        }
    }
    fn couche(&self) -> String {
        self.sous("layer").map(|l| l.atome(1).to_string()).unwrap_or_default()
    }
    fn couches(&self) -> Vec<String> {
        self.sous("layers").map(|l| l.enfants().iter().skip(1).filter_map(|e| if let S::A(a) = e { Some(a.clone()) } else { None }).collect()).unwrap_or_default()
    }
}

/// Un placement : translation puis rotation (KiCad : degrés, sens horaire à l'écran car y descend).
#[derive(Clone, Copy)]
struct Pose {
    x: f64,
    y: f64,
    r: f64,
}

impl Pose {
    fn depuis(at: Option<&S>) -> Pose {
        let n = at.map(|a| a.nombres()).unwrap_or_default();
        Pose { x: *n.first().unwrap_or(&0.0), y: *n.get(1).unwrap_or(&0.0), r: *n.get(2).unwrap_or(&0.0) }
    }
    fn appliquer(&self, p: (f64, f64)) -> (f64, f64) {
        let a = -self.r.to_radians();
        let (s, c) = a.sin_cos();
        (self.x + p.0 * c - p.1 * s, self.y + p.0 * s + p.1 * c)
    }
}

#[derive(Default)]
struct Dessin {
    couper: Vec<String>,
    graver: Vec<String>,
    min: (f64, f64),
    max: (f64, f64),
    contour_vu: bool,
}

impl Dessin {
    fn borne(&mut self, p: (f64, f64)) {
        if !self.contour_vu {
            self.min = p;
            self.max = p;
            self.contour_vu = true;
        }
        self.min = (self.min.0.min(p.0), self.min.1.min(p.1));
        self.max = (self.max.0.max(p.0), self.max.1.max(p.1));
    }
}

fn pt(s: Option<&S>) -> (f64, f64) {
    let n = s.map(|x| x.nombres()).unwrap_or_default();
    (*n.first().unwrap_or(&0.0), *n.get(1).unwrap_or(&0.0))
}

fn chemin_poly(pts: &[(f64, f64)]) -> String {
    let mut d = String::new();
    for (i, p) in pts.iter().enumerate() {
        d.push_str(&format!("{}{:.3} {:.3} ", if i == 0 { "M" } else { "L" }, p.0, p.1));
    }
    d.push('Z');
    d
}

/// Un trait graphique (gr_* ou fp_*), placé par `pose`. Rend un « d » SVG et ses points (pour les bornes).
fn graphique(e: &S, pose: Pose) -> Option<(String, Vec<(f64, f64)>)> {
    let t = e.tete();
    let nom = t.trim_start_matches("gr_").trim_start_matches("fp_");
    match nom {
        "line" => {
            let a = pose.appliquer(pt(e.sous("start")));
            let b = pose.appliquer(pt(e.sous("end")));
            Some((format!("M{:.3} {:.3} L{:.3} {:.3}", a.0, a.1, b.0, b.1), vec![a, b]))
        }
        "rect" => {
            let a = pt(e.sous("start"));
            let b = pt(e.sous("end"));
            let p: Vec<_> = [(a.0, a.1), (b.0, a.1), (b.0, b.1), (a.0, b.1)].iter().map(|q| pose.appliquer(*q)).collect();
            Some((chemin_poly(&p), p))
        }
        "circle" => {
            let c = pose.appliquer(pt(e.sous("center")));
            let b = pose.appliquer(pt(e.sous("end")));
            let r = ((b.0 - c.0).powi(2) + (b.1 - c.1).powi(2)).sqrt();
            Some((cercle(c, r), vec![(c.0 - r, c.1 - r), (c.0 + r, c.1 + r)]))
        }
        "arc" => {
            let a = pose.appliquer(pt(e.sous("start")));
            let m = pose.appliquer(pt(e.sous("mid")));
            let b = pose.appliquer(pt(e.sous("end")));
            // le cercle par trois points
            let d = 2.0 * (a.0 * (m.1 - b.1) + m.0 * (b.1 - a.1) + b.0 * (a.1 - m.1));
            if d.abs() < 1e-9 {
                return Some((format!("M{:.3} {:.3} L{:.3} {:.3}", a.0, a.1, b.0, b.1), vec![a, b]));
            }
            let ux = ((a.0 * a.0 + a.1 * a.1) * (m.1 - b.1) + (m.0 * m.0 + m.1 * m.1) * (b.1 - a.1) + (b.0 * b.0 + b.1 * b.1) * (a.1 - m.1)) / d;
            let uy = ((a.0 * a.0 + a.1 * a.1) * (b.0 - m.0) + (m.0 * m.0 + m.1 * m.1) * (a.0 - b.0) + (b.0 * b.0 + b.1 * b.1) * (m.0 - a.0)) / d;
            let r = ((a.0 - ux).powi(2) + (a.1 - uy).powi(2)).sqrt();
            let sens = ((m.0 - a.0) * (b.1 - a.1) - (m.1 - a.1) * (b.0 - a.0)) < 0.0;
            let grand = {
                // le milieu est-il du côté opposé au centre par rapport à la corde ? alors le petit arc
                let cote = |p: (f64, f64)| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
                cote(m).signum() == cote((ux, uy)).signum()
            };
            Some((format!("M{:.3} {:.3} A{r:.3} {r:.3} 0 {} {} {:.3} {:.3}", a.0, a.1, grand as u8, sens as u8, b.0, b.1), vec![a, m, b]))
        }
        "poly" => {
            let p: Vec<_> = e.sous("pts").map(|ps| ps.tous("xy").map(|x| pose.appliquer(pt(Some(x)))).collect()).unwrap_or_default();
            if p.len() < 2 {
                return None;
            }
            Some((chemin_poly(&p), p))
        }
        _ => None,
    }
}

fn cercle(c: (f64, f64), r: f64) -> String {
    format!("M{:.3} {:.3} a{r:.3} {r:.3} 0 1 0 {:.3} 0 a{r:.3} {r:.3} 0 1 0 {:.3} 0", c.0 - r, c.1, 2.0 * r, -2.0 * r)
}

/// Un pad : son contour (rect, rond, ovale, custom) placé par la pose du footprint.
fn pad(p: &S, fp: Pose) -> Vec<String> {
    let at = Pose::depuis(p.sous("at"));
    let pose = |q: (f64, f64)| {
        let local = Pose { x: at.x, y: at.y, r: at.r - fp.r }.appliquer(q);
        fp.appliquer(local)
    };
    let taille = p.sous("size").map(|s| s.nombres()).unwrap_or_default();
    let (w, h) = (*taille.first().unwrap_or(&0.0), *taille.get(1).unwrap_or(&0.0));
    let forme = p.atome(3);
    let mut v = vec![];
    match forme {
        "circle" => v.push(cercle(pose((0.0, 0.0)), w / 2.0)),
        "rect" | "roundrect" | "oval" | "trapezoid" => {
            let q: Vec<_> = [(-w / 2.0, -h / 2.0), (w / 2.0, -h / 2.0), (w / 2.0, h / 2.0), (-w / 2.0, h / 2.0)].iter().map(|x| pose(*x)).collect();
            v.push(chemin_poly(&q));
        }
        "custom" => {
            if let Some(pr) = p.sous("primitives") {
                for g in pr.enfants().iter().skip(1) {
                    let pts: Vec<_> = g.sous("pts").map(|ps| ps.tous("xy").map(|x| pose(pt(Some(x)))).collect()).unwrap_or_default();
                    if pts.len() > 2 {
                        v.push(chemin_poly(&pts));
                    } else if g.tete() == "gr_circle" {
                        let c = pose(pt(g.sous("center")));
                        let b = pose(pt(g.sous("end")));
                        v.push(cercle(c, ((b.0 - c.0).powi(2) + (b.1 - c.1).powi(2)).sqrt()));
                    }
                }
            }
        }
        _ => {}
    }
    v
}

fn dessiner(pcb: &S) -> Dessin {
    let mut d = Dessin::default();
    let zero = Pose { x: 0.0, y: 0.0, r: 0.0 };
    for e in pcb.enfants() {
        let c = e.couche();
        if e.tete().starts_with("gr_") && e.tete() != "gr_text" {
            if let Some((p, pts)) = graphique(e, zero) {
                if c == "Edge.Cuts" {
                    for q in pts {
                        d.borne(q);
                    }
                    d.couper.push(p);
                } else if c == "B.SilkS" {
                    d.graver.push(p);
                }
            }
        }
        if e.tete() == "footprint" {
            let fp = Pose::depuis(e.sous("at"));
            for g in e.enfants() {
                if g.tete().starts_with("fp_") && g.tete() != "fp_text" {
                    let c = g.couche();
                    if let Some((p, pts)) = graphique(g, fp) {
                        if c == "Edge.Cuts" {
                            for q in pts {
                                d.borne(q);
                            }
                            d.couper.push(p);
                        } else if c == "B.SilkS" {
                            d.graver.push(p);
                        }
                    }
                }
                if g.tete() == "pad" {
                    let ls = g.couches();
                    if g.atome(2) == "np_thru_hole" {
                        let at = Pose::depuis(g.sous("at"));
                        let q = fp.appliquer((at.x, at.y));
                        let dr = g.sous("drill").map(|x| x.nombres()).unwrap_or_default();
                        d.couper.push(cercle(q, dr.first().copied().unwrap_or(0.0) / 2.0));
                    } else if ls.iter().any(|l| l == "B.Cu" || l == "*.Cu") {
                        d.graver.extend(pad(g, fp));
                    }
                }
            }
        }
    }
    d
}

/// Le SVG de la découpeuse : en mm, vu de dehors (miroir horizontal), 2 mm de marge.
fn svg(d: &Dessin, titre: &str, miroir: bool) -> String {
    let m = 2.0;
    let (w, h) = (d.max.0 - d.min.0 + 2.0 * m, d.max.1 - d.min.1 + 2.0 * m);
    // miroir : x' = (max.x + m) - (x - 0) ... on retourne autour du milieu du contour
    let (tx, sx) = if miroir { (d.max.0 + m, -1) } else { (-d.min.0 + m, 1) };
    let ty = -d.min.1 + m;
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.3}mm\" height=\"{h:.3}mm\" viewBox=\"0 0 {w:.3} {h:.3}\">\n<title>{titre} : rouge = couper, bleu = graver</title>\n<g transform=\"translate({tx:.3} {ty:.3}) scale({sx} 1)\" fill=\"none\" stroke-width=\"0.01\">\n<g id=\"GRAVURE\" stroke=\"#0000FF\">\n"
    );
    for p in &d.graver {
        s.push_str(&format!("<path d=\"{p}\"/>\n"));
    }
    s.push_str("</g>\n<g id=\"DECOUPE\" stroke=\"#FF0000\">\n");
    for p in &d.couper {
        s.push_str(&format!("<path d=\"{p}\"/>\n"));
    }
    s.push_str("</g>\n</g>\n</svg>\n");
    s
}


// ---------- les faces imprimées (STL) → la découpe : la tranche de la plaque ----------

fn lire_stl(b: &[u8]) -> Vec<[[f64; 3]; 3]> {
    let mut t = vec![];
    let ascii = b.starts_with(b"solid") && std::str::from_utf8(&b[..b.len().min(400)]).map(|x| x.contains("facet")).unwrap_or(false);
    if ascii {
        let txt = String::from_utf8_lossy(b);
        let mut v: Vec<[f64; 3]> = vec![];
        for l in txt.lines() {
            let l = l.trim();
            if let Some(r) = l.strip_prefix("vertex") {
                let n: Vec<f64> = r.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                if n.len() == 3 {
                    v.push([n[0], n[1], n[2]]);
                }
                if v.len() == 3 {
                    t.push([v[0], v[1], v[2]]);
                    v.clear();
                }
            }
        }
    } else if b.len() >= 84 {
        let n = u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as usize;
        for i in 0..n {
            let o = 84 + i * 50 + 12;
            if o + 36 > b.len() {
                break;
            }
            let f = |k: usize| f32::from_le_bytes([b[o + k], b[o + k + 1], b[o + k + 2], b[o + k + 3]]) as f64;
            t.push([[f(0), f(4), f(8)], [f(12), f(16), f(20)], [f(24), f(28), f(32)]]);
        }
    }
    t
}

/// La tranche d'un maillage à la hauteur h (axe `ax`) : les boucles fermées, dans le plan des deux autres axes.
fn trancher(t: &[[[f64; 3]; 3]], ax: usize, h: f64) -> Vec<Vec<(f64, f64)>> {
    let (u, v) = match ax { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
    let mut segs: Vec<((f64, f64), (f64, f64))> = vec![];
    for tri in t {
        let mut pts = vec![];
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            let (da, db) = (a[ax] - h, b[ax] - h);
            if (da < 0.0) != (db < 0.0) {
                let s = da / (da - db);
                pts.push((a[u] + s * (b[u] - a[u]), a[v] + s * (b[v] - a[v])));
            }
        }
        if pts.len() == 2 {
            segs.push((pts[0], pts[1]));
        }
    }
    // chaîner les segments par leurs bouts (arrondis au micron)
    let cle = |p: (f64, f64)| ((p.0 * 1000.0).round() as i64, (p.1 * 1000.0).round() as i64);
    let mut par_bout: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    for (i, s) in segs.iter().enumerate() {
        par_bout.entry(cle(s.0)).or_default().push(i);
        par_bout.entry(cle(s.1)).or_default().push(i);
    }
    let mut pris = vec![false; segs.len()];
    let mut boucles = vec![];
    for i in 0..segs.len() {
        if pris[i] {
            continue;
        }
        pris[i] = true;
        let debut = segs[i].0;
        let mut b = vec![segs[i].0, segs[i].1];
        let mut bout = segs[i].1;
        loop {
            let suivant = par_bout.get(&cle(bout)).and_then(|l| l.iter().find(|&&j| !pris[j]).copied());
            let Some(j) = suivant else { break };
            pris[j] = true;
            bout = if cle(segs[j].0) == cle(bout) { segs[j].1 } else { segs[j].0 };
            if cle(bout) == cle(debut) {
                break;
            }
            b.push(bout);
        }
        if b.len() > 2 {
            boucles.push(b);
        }
    }
    boucles
}

/// Une face imprimée → sa découpe : l'axe le plus mince est l'épaisseur ; on tranche à 20 % de l'épaisseur (sous les bossettes du clip,
/// qui sont à mi-hauteur) : le contour et les trous qui traversent. Rend (le dessin, l'épaisseur).
fn dessin_stl(f: &Path) -> Option<(Dessin, f64)> {
    let t = lire_stl(&std::fs::read(f).ok()?);
    if t.is_empty() {
        return None;
    }
    let mut mn = [f64::MAX; 3];
    let mut mx = [f64::MIN; 3];
    for tri in &t {
        for p in tri {
            for a in 0..3 {
                mn[a] = mn[a].min(p[a]);
                mx[a] = mx[a].max(p[a]);
            }
        }
    }
    let ax = (0..3).min_by(|&a, &b| (mx[a] - mn[a]).partial_cmp(&(mx[b] - mn[b])).unwrap()).unwrap();
    let ep = mx[ax] - mn[ax];
    // deux tranches, sous et sur les bossettes : un trou présent dans les deux traverse (à couper) ; un trou d'une seule tranche est un
    // logement borgne (l'aimant, une cuvette) : gravé, pour le repérer
    let bas = trancher(&t, ax, mn[ax] + ep * 0.15);
    let haut = trancher(&t, ax, mn[ax] + ep * 0.85);
    fn boite(b: &[(f64, f64)]) -> (f64, f64, f64, f64) {
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in b {
            x0 = x0.min(p.0);
            x1 = x1.max(p.0);
            y0 = y0.min(p.1);
            y1 = y1.max(p.1);
        }
        ((x0 + x1) / 2.0, (y0 + y1) / 2.0, x1 - x0, y1 - y0)
    }
    let pareil = |a: &[(f64, f64)], b: &[(f64, f64)]| {
        let (x, y, w, h) = boite(a);
        let (x2, y2, w2, h2) = boite(b);
        (x - x2).abs() < 0.5 && (y - y2).abs() < 0.5 && (w - w2).abs() < 0.6 && (h - h2).abs() < 0.6
    };
    // a contient b (leurs boîtes, à 0,3 mm près)
    let contient = |a: &[(f64, f64)], b: &[(f64, f64)]| {
        let (x, y, w, h) = boite(a);
        let (x2, y2, w2, h2) = boite(b);
        x2 - w2 / 2.0 >= x - w / 2.0 - 0.3 && x2 + w2 / 2.0 <= x + w / 2.0 + 0.3 && y2 - h2 / 2.0 >= y - h / 2.0 - 0.3 && y2 + h2 / 2.0 <= y + h / 2.0 + 0.3
    };
    let aire = |b: &[(f64, f64)]| {
        let c = boite(b);
        c.2 * c.3
    };
    let grand = bas.iter().enumerate().max_by(|a, b| aire(a.1).partial_cmp(&aire(b.1)).unwrap()).map(|x| x.0)?;
    let aire_max = aire(&bas[grand]);
    let retourne = |b: &[(f64, f64)]| -> Vec<(f64, f64)> { b.iter().map(|p| (p.0, -p.1)).collect() };
    let mut d = Dessin::default();
    for (i, b) in bas.iter().enumerate() {
        let q = retourne(b);
        if i == grand {
            for p in &q {
                d.borne(*p);
            }
            d.couper.push(chemin_poly(&q));
        } else if haut.iter().any(|h| aire(h) < aire_max * 0.9 && contient(h, b)) {
            d.couper.push(chemin_poly(&q));
        } else {
            d.graver.push(chemin_poly(&q));
        }
    }
    for h in &haut {
        if bas.iter().any(|b| pareil(b, h)) || aire(h) >= aire_max * 0.9 {
            continue;
        }
        // un trou du haut dans un logement du bas : il traverse (la vis dans le logement de l'aimant) ; sinon une cuvette du dessus
        let dans_un_creux = bas.iter().enumerate().any(|(i, b)| i != grand && contient(b, h));
        if dans_un_creux {
            d.couper.push(chemin_poly(&retourne(h)));
        } else {
            d.graver.push(chemin_poly(&retourne(h)));
        }
    }
    if d.contour_vu { Some((d, ep)) } else { None }
}

#[allow(dead_code)]
pub fn laser(source: Option<&str>, vers: Option<&str>) -> i32 {
    laser_avec(source, vers, false, false)
}

/// (07.12, RS-7 : « les fichiers SVG à donner à la découpeuse, les traits selon les couleurs demandées, mon logo dessus ») : `logo` grave le
/// logo du xeroction au milieu de chaque face (bleu, rempli : la Trotec le grave en raster) ; `planche` met toutes les faces sur une seule
/// feuille (planche-laser.svg), pour une seule découpe.
pub fn laser_avec(source: Option<&str>, vers: Option<&str>, logo: bool, planche: bool) -> i32 {
    let Some(src) = source else {
        println!("  xb fab laser <face.kicad_pcb | dossier> [--vers <dossier>]   le SVG de la découpeuse (rouge couper, bleu graver)");
        return 1;
    };
    let src = PathBuf::from(src);
    let fichiers: Vec<PathBuf> = if src.is_dir() {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&src).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "kicad_pcb" || x == "stl").unwrap_or(false)).collect();
        v.sort();
        v
    } else {
        vec![src.clone()]
    };
    let sortie = vers.map(PathBuf::from).unwrap_or_else(|| if src.is_dir() { src.join("laser") } else { src.parent().unwrap_or(Path::new(".")).join("laser") });
    if std::fs::create_dir_all(&sortie).is_err() {
        println!("  ✗ {} ne se crée pas", sortie.display());
        return 1;
    }
    let mut n = 0;
    let mut feuilles: Vec<(String, f64, f64)> = vec![];
    for f in fichiers {
        let stl = f.extension().map(|x| x == "stl").unwrap_or(false);
        let (d, ep) = if stl {
            match dessin_stl(&f) {
                Some(x) => (x.0, Some(x.1)),
                None => {
                    println!("  ✗ {} illisible", f.display());
                    continue;
                }
            }
        } else {
            let Some(t) = std::fs::read_to_string(&f).ok() else { continue };
            let Some(pcb) = lire_sexpr(&t) else {
                println!("  ✗ {} illisible", f.display());
                continue;
            };
            (dessiner(&pcb), None)
        };
        if !d.contour_vu {
            println!("  ◌ {} : pas de contour (Edge.Cuts)", f.display());
            continue;
        }
        let nom = f.file_stem().and_then(|s| s.to_str()).unwrap_or("face").to_string();
        let o = sortie.join(format!("{nom}-laser.svg"));
        let mut texte = svg(&d, &nom, !stl);
        if logo {
            let (w, h) = (d.max.0 - d.min.0 + 4.0, d.max.1 - d.min.1 + 4.0);
            let t = (w.min(h) * 0.26).min(28.0);
            let g = crate::affiche::glyphe("logo", w / 2.0 - t / 2.0, h / 2.0 - t * 0.476, t, "#0000FF");
            texte = texte.replace("</svg>\n", &format!("<g id=\"LOGO\">{g}</g>\n</svg>\n"));
        }
        if planche {
            feuilles.push((texte.clone(), d.max.0 - d.min.0 + 4.0, d.max.1 - d.min.1 + 4.0));
        }
        if std::fs::write(&o, texte).is_ok() {
            n += 1;
            println!("  {} {}  {:.1} × {:.1} mm{} · {} à couper · {} à graver", term::vert("✓"), o.display(), d.max.0 - d.min.0, d.max.1 - d.min.1, ep.map(|e| format!(", plaque de {e:.1}")).unwrap_or_default(), d.couper.len(), d.graver.len());
        }
    }
    if planche && !feuilles.is_empty() {
        // une rangée tant que ça tient dans 600 mm (le plateau de la Speedy 360 : 610 × 305), puis la suivante
        let (mut x, mut y, mut haut_rangee, mut w_max) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut corps = String::new();
        for (t, w, h) in &feuilles {
            if x > 0.0 && x + w > 600.0 {
                x = 0.0;
                y += haut_rangee + 2.0;
                haut_rangee = 0.0;
            }
            // dans la planche, les tailles sont en unités de la planche (le mm) : sans « mm », sinon le navigateur les reconvertit
            let interieur = t.split_once("<svg ").map(|(_, r)| r).unwrap_or(t).replacen("mm\" height=\"", "\" height=\"", 1).replacen("mm\" viewBox=", "\" viewBox=", 1);
            corps.push_str(&format!("<svg x=\"{x:.3}\" y=\"{y:.3}\" {interieur}"));
            x += w + 2.0;
            w_max = w_max.max(x);
            haut_rangee = haut_rangee.max(*h);
        }
        let (w, h) = (w_max, y + haut_rangee);
        let tout = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.3}mm\" height=\"{h:.3}mm\" viewBox=\"0 0 {w:.3} {h:.3}\">\n{corps}</svg>\n");
        let o = sortie.join("planche-laser.svg");
        if std::fs::write(&o, tout).is_ok() {
            println!("  {} {}  {:.0} × {:.0} mm (toutes les faces, une seule découpe)", term::vert("▣"), o.display(), w, h);
        }
    }
    if n > 0 {
        println!("    {}", term::pale("à la découpe : rouge = couper, bleu = graver ; traits à 0,01 mm ; un essai sur une chute"));
    }
    if n > 0 { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_face_simple() {
        let t = r#"(kicad_pcb (gr_line (start 0 0) (end 10 0) (layer "Edge.Cuts")) (gr_line (start 10 0) (end 10 10) (layer "Edge.Cuts"))
            (footprint "x" (layer "B.Cu") (at 5 5) (pad "" np_thru_hole circle (at 0 0) (size 6.2 6.2) (drill 6.2) (layers "*.Cu"))
            (pad "A" smd rect (at 1 1) (size 2 2) (layers "B.Cu" "B.Mask"))))"#;
        let d = dessiner(&lire_sexpr(t).unwrap());
        assert_eq!(d.couper.len(), 3);
        assert_eq!(d.graver.len(), 1);
        assert_eq!(d.max, (10.0, 10.0));
        assert!(svg(&d, "t", true).contains("#FF0000"));
    }
}

/// xb fab cartes [--url <lien>] [--vers <dossier>] (07.12) : les cartes de visite du xerboxion pour la reprographie. RS-7 : « mes cartes de
/// visite font un compte zion sur mon labo ; maximiser l'onboarding ». Le QR ouvre la page pour rejoindre (un compte zion, puis xb).
/// Deux fichiers : une carte seule de 85 × 55 avec 3 mm de fond perdu (le format « cartes de visite » de la repro), et une planche A4
/// de 10 cartes avec traits de coupe (à imprimer et couper soi-même). Pas d'emoji, pas de nom : le logo du xeroction (blanc) et le QR.
pub fn cartes(url: Option<&str>, vers: Option<&str>) -> i32 {
    let url = url.unwrap_or("https://labo.j0bot.ch/rejoindre");
    let sortie = PathBuf::from(vers.unwrap_or("fab-cartes"));
    if std::fs::create_dir_all(&sortie).is_err() {
        println!("  ✗ {} ne se crée pas", sortie.display());
        return 1;
    }
    let carte = |x: f64, y: f64, fond_perdu: f64| -> String {
        let (w, h) = (85.0, 55.0);
        let mut s = format!("<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"#0b0b14\"/>", x - fond_perdu, y - fond_perdu, w + 2.0 * fond_perdu, h + 2.0 * fond_perdu);
        s.push_str(&crate::affiche::glyphe("logo", x + 7.0, y + 8.0, 22.0, "#ffffff"));
        s.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"DejaVu Sans Mono, monospace\" font-size=\"6.2\" fill=\"#ffffff\" letter-spacing=\"0.4\">xerboxion</text>", x + 7.0, y + 39.0));
        s.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"DejaVu Sans Mono, monospace\" font-size=\"2.6\" fill=\"#b9b4d6\">ton compte, puis xb</text>", x + 7.0, y + 45.0));
        s.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"DejaVu Sans Mono, monospace\" font-size=\"2.3\" fill=\"#8a85a8\">{}</text>", x + 7.0, y + 49.5, url.trim_start_matches("https://")));
        // le QR sur un carré blanc (sa marge de 4 modules comprise)
        let q = 27.0;
        let (qx, qy) = (x + w - q - 6.0, y + (h - q) / 2.0);
        s.push_str(&format!("<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"#ffffff\"/>", qx - 2.5, qy - 2.5, q + 5.0, q + 5.0));
        s.push_str(&crate::affiche::qr_svg(url, qx, qy, q));
        s
    };
    let entete = |w: f64, h: f64| format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n");
    let seule = format!("{}{}</svg>\n", entete(91.0, 61.0), carte(3.0, 3.0, 3.0));
    let mut planche = entete(210.0, 297.0);
    let (mx, my) = ((210.0 - 170.0) / 2.0, (297.0 - 275.0) / 2.0);
    for r in 0..5 {
        for c in 0..2 {
            planche.push_str(&carte(mx + c as f64 * 85.0, my + r as f64 * 55.0, 0.0));
        }
    }
    // les traits de coupe, hors des cartes
    let mut traits = String::new();
    for i in 0..=2 {
        let x = mx + i as f64 * 85.0;
        traits.push_str(&format!("M{x:.2} 0V{:.2}M{x:.2} {:.2}V297", my - 1.0, my + 276.0));
    }
    for j in 0..=5 {
        let y = my + j as f64 * 55.0;
        traits.push_str(&format!("M0 {y:.2}H{:.2}M{:.2} {y:.2}H210", mx - 1.0, mx + 171.0));
    }
    planche.push_str(&format!("<path d=\"{traits}\" stroke=\"#000\" stroke-width=\"0.2\"/>\n</svg>\n"));
    let a = sortie.join("carte-85x55-fond-perdu.svg");
    let b = sortie.join("cartes-a4-10.svg");
    if std::fs::write(&a, seule).is_err() || std::fs::write(&b, planche).is_err() {
        println!("  ✗ les cartes ne s'écrivent pas dans {}", sortie.display());
        return 1;
    }
    println!("  {} {}  (la repro : cartes de visite, 85 × 55, 3 mm de fond perdu)", term::vert("✓"), a.display());
    println!("  {} {}  (A4, 10 cartes, traits de coupe)", term::vert("✓"), b.display());
    println!("    {}", term::pale(&format!("le QR : {url} (scanne-le avant d'imprimer)")));
    0
}


// ---------- xb fab boite (07.12) : une boîte à entures, six faces en bois, rien d'imprimé ----------
// RS-7 : « donne-moi les fichiers pour la découpeuse laser pour les 6 faces du xerkion son : je fais toutes les faces en bois, ultra urgent ».
// Un cube de C mm (dehors), en planche de T mm, N entures par arête. Les coins appartiennent au dessus et au dessous ; avant/arrière
// s'emboîtent dans eux et tiennent gauche/droite. Rouge : couper ; bleu : graver.

fn panneau(c: f64, t: f64, n: usize, bas: bool, droite: bool, haut: bool, gauche: bool) -> Vec<(f64, f64)> {
    // pour chaque arête : l'état du segment i (vrai = la dent sort jusqu'au bord) ; `x` = motif A (pair dehors), sinon son complément
    let st = |motif_a: bool, i: usize| if motif_a { i % 2 == 0 } else { i % 2 == 1 };
    let l = c / n as f64;
    let yb = |i: usize| if st(bas, i) { 0.0 } else { t };
    let xr = |i: usize| if st(droite, i) { c } else { c - t };
    let yh = |i: usize| if st(haut, i) { c } else { c - t };
    let xl = |i: usize| if st(gauche, i) { 0.0 } else { t };
    let mut p = vec![(xl(0), yb(0))];
    // le bas, de gauche à droite
    for k in 1..n {
        let x = k as f64 * l;
        p.push((x, yb(k - 1)));
        p.push((x, yb(k)));
    }
    p.push((xr(0), yb(n - 1)));
    // la droite, de bas en haut
    for k in 1..n {
        let y = k as f64 * l;
        p.push((xr(k - 1), y));
        p.push((xr(k), y));
    }
    p.push((xr(n - 1), yh(n - 1)));
    // le haut, de droite à gauche (segment i compté depuis la gauche)
    for k in (1..n).rev() {
        let x = k as f64 * l;
        p.push((x, yh(k)));
        p.push((x, yh(k - 1)));
    }
    p.push((xl(n - 1), yh(0)));
    // la gauche, de haut en bas
    for k in (1..n).rev() {
        let y = k as f64 * l;
        p.push((xl(k), y));
        p.push((xl(k - 1), y));
    }
    p
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> String {
    format!("M{:.3} {:.3}h{w:.3}v{h:.3}h{:.3}z", x, y, -w)
}

/// xb fab boite [--cote 128] [--ep 3] [--vers dossier] : les six faces du xerkion son (le lecteur Aiandcc M6 : 109 × 50 × 9).
pub fn boite(cote: Option<&str>, ep: Option<&str>, vers: Option<&str>) -> i32 {
    let c: f64 = cote.and_then(|x| x.parse().ok()).unwrap_or(128.0);
    let t: f64 = ep.and_then(|x| x.parse().ok()).unwrap_or(3.0);
    let n = { let k = ((c / 18.0).round() as usize) | 1; k.max(3) };
    let sortie = PathBuf::from(vers.unwrap_or("fab-boite"));
    let _ = std::fs::create_dir_all(&sortie);
    let m = 4.0;
    // les six, deux rangées de trois : (nom, bas, droite, haut, gauche, découpes, gravures) ; les coordonnées d'un panneau : y vers le bas
    // dans le SVG, on le retourne donc (y' = c - y) pour que « bas » soit en bas
    let a = true;
    let co = false;
    // l'intérieur : le lecteur couché sur le dessous, son bas (USB-C, jack) contre la gauche, son haut (haut-parleur) contre la droite
    let z0 = t + 6.0; // le plancher + le cadre (deux plaques de 3)
    let ep_l = 9.0;
    let faces: Vec<(&str, bool, bool, bool, bool, Vec<String>, Vec<String>)> = vec![
        ("dessous", a, a, a, a, (0..4).map(|k| { let (sx, sy) = (if k % 2 == 0 { -1.0 } else { 1.0 }, if k < 2 { -1.0 } else { 1.0 }); cercle((c / 2.0 + sx * 40.0, c / 2.0 + sy * 40.0), 1.7) }).collect(), vec![]),
        ("dessus", a, a, a, a, vec![], vec![]),
        ("avant", co, a, co, a, vec![rect(c / 2.0 - 32.0, c - z0 - ep_l - 1.5, 64.0, ep_l + 3.0)], vec![]),
        ("arriere", co, a, co, a, vec![rect(c / 2.0 - 32.0, c - z0 - ep_l - 1.5, 64.0, ep_l + 3.0)], vec![]),
        ("gauche", co, co, co, co, vec![rect(c / 2.0 - 20.0, c - z0 - ep_l - 2.0, 40.0, ep_l + 4.0)], vec![]),
        ("droite", co, co, co, co, (0..7).map(|k| cercle((c / 2.0 + (k as f64 - 3.0) * 4.0, c - z0 - ep_l / 2.0), 1.2)).chain((0..5).map(|k| cercle((c / 2.0 + (k as f64 - 2.0) * 4.0, c - z0 - ep_l / 2.0 - 4.0), 1.2))).chain((0..5).map(|k| cercle((c / 2.0 + (k as f64 - 2.0) * 4.0, c - z0 - ep_l / 2.0 + 4.0), 1.2))).collect(), vec![]),
    ];
    // (07.12) deux rangées de quatre : tout tient sur le plateau de la Trotec Speedy 360 (610 × 305) en 128 mm
    let w = 4.0 * c + 5.0 * m;
    let h = 2.0 * c + 3.0 * m;
    let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.3}mm\" height=\"{h:.3}mm\" viewBox=\"0 0 {w:.3} {h:.3}\">\n<title>le xerkion son : boîte à entures {c} mm, planche de {t} mm ; rouge = couper, bleu = graver</title>\n<g fill=\"none\" stroke-width=\"0.01\">\n");
    for (k, (nom, b, d, hh, g, coupes, gravures)) in faces.iter().enumerate() {
        let ox = m + (k % 4) as f64 * (c + m);
        let oy = m + (k / 4) as f64 * (c + m);
        let pts: Vec<(f64, f64)> = panneau(c, t, n, *b, *d, *hh, *g).into_iter().map(|(x, y)| (ox + x, oy + c - y)).collect();
        s.push_str(&format!("<g id=\"{nom}\">\n<path stroke=\"#FF0000\" d=\"{}\"/>\n", chemin_poly(&pts)));
        for cp in coupes {
            s.push_str(&format!("<path stroke=\"#FF0000\" transform=\"translate({ox:.3} {oy:.3})\" d=\"{cp}\"/>\n"));
        }
        for gv in gravures {
            s.push_str(&format!("<path stroke=\"#0000FF\" transform=\"translate({ox:.3} {oy:.3})\" d=\"{gv}\"/>\n"));
        }
        s.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"4\" fill=\"#0000FF\" text-anchor=\"middle\" font-family=\"sans-serif\">{nom}</text>\n</g>\n", ox + c / 2.0, oy + c / 2.0 + if *nom == "dessus" { 0.0 } else { -22.0 }));
    }
    // le cadre qui tient le lecteur, deux plaques de T posées sur le dessous (l'intérieur fait c - 2t) : le logement 109,6 × 50,6
    let ci = c - 2.0 * t - 0.4;
    for k in 0..2 {
        let ox = m + (2 + k) as f64 * (c + m);
        let oy = m + (c + m);
        s.push_str(&format!("<g id=\"cadre-{}\"><path stroke=\"#FF0000\" d=\"{}\"/><path stroke=\"#FF0000\" d=\"{}\"/></g>\n", k + 1, rect(ox, oy, ci, ci), rect(ox + (ci - 109.6) / 2.0, oy + (ci - 50.6) / 2.0, 109.6, 50.6)));
    }
    s.push_str("</g>\n</svg>\n");
    let f = sortie.join(format!("xerkion-son-boite-{}mm-ep{}.svg", c, t));
    if std::fs::write(&f, s).is_err() {
        println!("  ✗ {} ne s'écrit pas", f.display());
        return 1;
    }
    println!("  {} {}  {:.0} × {:.0} mm · {n} entures par arête · planche de {t} mm", term::vert("✓"), f.display(), w, h);
    0
}

// ---------- xb fab cubion-xion (07.12) : les 6 faces en bois du cubion xion (96), chacune avec ce qu'elle porte et son glyphe ----------
// RS-7 : « des motifs de glyphes différents pour chaque face, qui se combinent avec ce qu'on a dessus ; une face où je pose le xerkion son
// comme un socket ; les endroits précis où mettre le Pi, l'ESP, le xerkion son et les batteries ».

fn tsoin_svg(cx: f64, cy: f64, h: f64, couleur: &str) -> String {
    // le vrai tsoin (docs/glyphes/references/tsoin-glyphe-rs7-2026-12-04.jpg) : le cadre en sablier aux côtés courbés, les triangles
    // emboîtés pointe vers le centre, le point en cercles
    let k = h / 40.0;
    let mut d = String::new();
    let (l, t, c) = (13.0 * k, 20.0 * k, 4.5 * k);
    d.push_str(&format!("M{:.3} {:.3}L{:.3} {:.3}Q{:.3} {:.3} {:.3} {:.3}L{:.3} {:.3}Q{:.3} {:.3} {:.3} {:.3}Z", cx - l, cy - t, cx + l, cy - t, cx + c, cy, cx + l, cy + t, cx - l, cy + t, cx - c, cy, cx - l, cy - t));
    for (s, e) in [(-1.0, 1.0), (1.0, 1.0)] {
        for f in [1.0, 0.7, 0.42] {
            let (b, a, w) = (s * 17.0 * k, s * 6.0 * k, 8.0 * k);
            let m = (b + a) / 2.0;
            let (yb, ya) = (m + (b - m) * f, m + (a - m) * f);
            d.push_str(&format!("M{:.3} {:.3}L{:.3} {:.3}L{:.3} {:.3}Z", cx - w * f * e, cy + yb, cx + w * f * e, cy + yb, cx, cy + ya));
        }
    }
    let mut s = format!("<path d=\"{d}\" stroke=\"{couleur}\" stroke-width=\"0.3\" fill=\"none\"/>");
    for r in [2.2 * k, 3.4 * k] {
        s.push_str(&format!("<circle cx=\"{cx:.3}\" cy=\"{cy:.3}\" r=\"{r:.3}\" stroke=\"{couleur}\" stroke-width=\"0.3\" fill=\"none\"/>"));
    }
    s
}

/// Un glyphe du codec, au trait fin (0,4 mm : une gravure en ligne, pas un aplat)
fn glyphe_fin(n: &str, x: f64, y: f64, t: f64) -> String {
    let g = crate::affiche::glyphe(n, x, y, t, "#0000FF");
    let mut out = String::new();
    let mut reste = g.as_str();
    while let Some(i) = reste.find("stroke-width=\"") {
        out.push_str(&reste[..i]);
        out.push_str("stroke-width=\"0.4\"");
        let apres = &reste[i + 14..];
        reste = &apres[apres.find('"').map(|j| j + 1).unwrap_or(0)..];
    }
    out.push_str(reste);
    out
}

fn texte_grave(x: f64, y: f64, t: &str) -> String {
    format!("<text x=\"{x:.2}\" y=\"{y:.2}\" font-size=\"3\" fill=\"#0000FF\" text-anchor=\"middle\" font-family=\"sans-serif\">{t}</text>")
}

/// Un élément qu'on pose sur une face : ses découpes et sa gravure (centre 0,0 ; y vers le bas), sa taille (pour dire s'il tient).
fn element(nom: &str) -> Option<(Vec<String>, String, f64)> {
    let fente = |x: f64, y: f64, w: f64, h: f64| rect(x - w / 2.0, y - h / 2.0, w, h);
    let contour = |w: f64, h: f64| format!("<path d=\"{}\" stroke=\"#0000FF\" stroke-width=\"0.3\" fill=\"none\"/>", rect(-w / 2.0, -h / 2.0, w, h));
    let trous = |dx: f64, dy: f64, r: f64| [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].iter().map(|(a, b)| cercle((a * dx, b * dy), r)).collect::<Vec<_>>();
    let colliers = |dx: f64, dy: f64| vec![fente(-dx, -dy, 2.4, 5.0), fente(dx, -dy, 2.4, 5.0), fente(-dx, dy, 2.4, 5.0), fente(dx, dy, 2.4, 5.0)];
    // (07.12, RS-7 : « une face sur laquelle je peux mettre un servomoteur et brancher le premier bras, avec les servos de 25 g ») :
    // la fenêtre du corps (0,3 de jeu), les deux vis des oreilles, l'encoche du câble ; l'axe sort de la face, le bras se visse dessus.
    // servo:L,l,e règle les cotes (le corps L × l, l'entraxe des vis e)
    let servo = |l: f64, w: f64, e: f64, nom_affiche: &str| {
        // l'encoche du câble sur le long côté, près d'un bout (jamais sur les vis des oreilles)
        let mut c = vec![fente(0.0, 0.0, l + 0.6, w + 0.6), fente(-(l / 2.0) + 4.0, -(w / 2.0) - 1.3, 4.0, 2.4)];
        c.push(cercle((-e / 2.0, 0.0), 1.1));
        c.push(cercle((e / 2.0, 0.0), 1.1));
        (c, format!("{}{}", contour(e + 8.0, w + 2.0), texte_grave(0.0, w / 2.0 + 6.0, nom_affiche)), e + 8.0)
    };
    if let Some(r) = nom.strip_prefix("servo:") {
        let v: Vec<f64> = r.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() == 3 {
            return Some(servo(v[0], v[1], v[2], &format!("servo {}×{}", v[0], v[1])));
        }
        return None;
    }
    Some(match nom {
        "vide" | "" => (vec![], String::new(), 0.0),
        "servo" | "servo25" | "servo-25g" => servo(32.5, 17.0, 40.0, "servo 25 g · le bras"),
        "sg90" | "servo9" => servo(22.8, 12.4, 27.8, "SG90"),
        // (07.12, RS-7 : « un module plugin qui se clipse à l'iPhone ; des aimants pour le poser sur n'importe quelle face ») : les 4 aimants
        // du plugion iPhone (5 × 5 × 1,5), à 48 × 64 : gravés profond (ou colle les aimants dessus)
        "plugion" | "plugion-iphone" | "iphone" => (vec![], format!("<path d=\"{}{}{}{}\" stroke=\"#0000FF\" stroke-width=\"0.3\" fill=\"#0000FF\"/>{}", rect(-26.7, -34.7, 5.4, 5.4), rect(21.3, -34.7, 5.4, 5.4), rect(-26.7, 29.3, 5.4, 5.4), rect(21.3, 29.3, 5.4, 5.4), texte_grave(0.0, 2.0, "plugion · iPhone")), 54.0),
        "servo-std" | "mg996" => servo(40.5, 20.0, 49.5, "servo standard"),
        // le xerkion son (l'Aiandcc M6) debout dans une fente
        "xerkion" | "xerkion-son" | "m6" => (vec![fente(0.0, 0.0, 51.0, 9.8)], texte_grave(0.0, 12.0, "xerkion son"), 51.0),
        "pi-zero" | "pizero" => (trous(29.0, 11.5, 1.4), format!("{}{}", contour(65.0, 30.0), texte_grave(0.0, 20.5, "Pi Zero")), 65.0),
        "pi" | "pi3" | "pi4" => (trous(29.0, 24.5, 1.4), format!("{}{}", contour(85.0, 56.0), texte_grave(0.0, 33.0, "Raspberry Pi")), 85.0),
        "esp8266" | "d1-mini" | "d1mini" => (colliers(22.0, 7.0), format!("{}{}", contour(34.2, 25.6), texte_grave(0.0, 18.5, "ESP8266 (D1 mini)")), 46.0),
        "esp32" | "esp32-c3" => (colliers(31.0, 9.0), format!("{}{}", contour(52.0, 28.0), texte_grave(0.0, 20.0, "ESP32")), 64.0),
        "nano" | "arduino" | "arduino-nano" => (colliers(27.0, 6.0), format!("{}{}", contour(43.2, 18.5), texte_grave(0.0, 15.0, "Arduino Nano")), 56.0),
        "mkr" => (colliers(36.0, 8.0), format!("{}{}", contour(61.5, 25.0), texte_grave(0.0, 18.0, "MKR WiFi 1010")), 74.0),
        "18650" | "batteries" => (vec![fente(-24.0, -21.0, 5.0, 2.4), fente(24.0, -21.0, 5.0, 2.4), fente(-24.0, 21.0, 5.0, 2.4), fente(24.0, 21.0, 5.0, 2.4)], format!("<path d=\"{}{}\" stroke=\"#0000FF\" stroke-width=\"0.3\" fill=\"none\"/>{}", rect(-32.5, -19.6, 65.0, 18.6), rect(-32.5, 1.0, 65.0, 18.6), texte_grave(0.0, 27.0, "2 × 18650 · + vers le haut")), 65.0),
        // 4 boutons de 12 et 2 potentiomètres (axe 7)
        "boutons" => (vec![cercle((-24.0, -10.0), 6.1), cercle((-8.0, -10.0), 6.1), cercle((8.0, -10.0), 6.1), cercle((24.0, -10.0), 6.1), cercle((-12.0, 12.0), 3.6), cercle((12.0, 12.0), 3.6)], String::new(), 60.0),
        _ => return None,
    })
}

pub fn elements() -> &'static [&'static str] {
    &["vide", "xerkion", "pi-zero", "pi", "esp8266", "esp32", "nano", "mkr", "18650", "boutons", "plugion", "servo25", "sg90", "servo-std", "servo:L,l,entraxe", "grille", "connecteurs"]
}

/// Les six faces en bois d'un cubion : `choix` = (face, élément) ; la base de chaque face vient de `dossier` (face-vissee.stl, et
/// face-veroboard.stl pour « grille », face-connecteurs.stl pour « connecteurs »), à la taille où ils ont été rendus.
pub fn faces_cubion(dossier: &Path, choix: &[(String, String)], logo: bool, vers: &Path, nom_planche: &str) -> i32 {
    let _ = std::fs::create_dir_all(vers);
    let lire = |n: &str| dessin_stl(&dossier.join(n)).map(|x| x.0);
    let Some(pleine) = lire("face-vissee.stl") else {
        println!("  ✗ il faut face-vissee.stl dans {}", dossier.display());
        return 1;
    };
    let cote = pleine.max.0 - pleine.min.0;
    let utile = cote - 18.0;
    let g = (cote * 0.84).min(cote - 12.0);
    let glyphe_de = |face: &str| -> String {
        match face {
            "dessus" => glyphe_fin("p4", -g / 2.0, -g / 2.0, g),
            "dessous" => glyphe_fin("o4", -g / 2.0, -g / 2.0, g),
            "avant" => glyphe_fin("x4", -g / 2.0, -g / 2.0, g),
            "arriere" | "arrière" => tsoin_svg(0.0, 0.0, (cote * 0.19).max(14.0), "#0000FF"),
            "gauche" => glyphe_fin("k3", -g / 2.0, -g / 2.0, g),
            _ => glyphe_fin("k~3", -g / 2.0, -g / 2.0, g),
        }
    };
    let mut feuilles = vec![];
    for (face, el) in choix {
        let (base, coupes, gravure, taille) = match el.as_str() {
            "grille" | "veroboard" => (lire("face-veroboard.stl"), vec![], String::new(), 0.0),
            "connecteurs" => (lire("face-connecteurs.stl"), vec![], String::new(), 0.0),
            e => match element(e) {
                Some((c, g, t)) => (Some(pleine.clone_d()), c, g, t),
                None => {
                    println!("  ✗ « {e} » : je ne connais pas cet élément ({})", elements().join(", "));
                    return 1;
                }
            },
        };
        let Some(mut d) = base else {
            println!("  ✗ la base de « {el} » manque dans {}", dossier.display());
            return 1;
        };
        if taille > utile {
            println!("  {} {face} : {el} fait {taille:.0} mm, la face n'en laisse que {utile:.0} : prends une taille plus grande (--taille {})", term::jaune("◇"), ((taille + 18.0 + 10.6) / 16.0).ceil() * 16.0);
        }
        d.couper.extend(coupes);
        let nom = format!("{face}-{}", el.replace([':', ','], "-"));
        let mut t = svg(&d, &nom, false);
        let (tx, ty) = (-d.min.0 + 2.0, -d.min.1 + 2.0);
        let mut gr = glyphe_de(face) + &gravure;
        if logo {
            let l = (cote * 0.16).min(18.0);
            gr.push_str(&crate::affiche::glyphe("logo", cote / 2.0 - l - 8.0, -cote / 2.0 + 8.0, l, "#0000FF"));
        }
        t = t.replace("</svg>\n", &format!("<g transform=\"translate({tx:.3} {ty:.3})\">{gr}</g>\n</svg>\n"));
        let f = vers.join(format!("{nom}-laser.svg"));
        let _ = std::fs::write(&f, &t);
        println!("  {} {}", term::vert("✓"), f.display());
        feuilles.push((t, d.max.0 - d.min.0 + 4.0, d.max.1 - d.min.1 + 4.0));
    }
    // la planche : des rangées de trois (de quatre au-dessous de 70 mm), dans 600 × 300 (la Speedy 360)
    let par_rangee = if cote < 70.0 { 4 } else { 3 };
    let mut corps = String::new();
    let (mut wmax, mut hmax) = (0.0f64, 0.0f64);
    for (i, (t, w, h)) in feuilles.iter().enumerate() {
        let (x, y) = ((i % par_rangee) as f64 * (w + 2.0), (i / par_rangee) as f64 * (h + 2.0));
        let interieur = t.split_once("<svg ").map(|(_, r)| r).unwrap_or(t).replacen("mm\" height=\"", "\" height=\"", 1).replacen("mm\" viewBox=", "\" viewBox=", 1);
        corps.push_str(&format!("<svg x=\"{x:.3}\" y=\"{y:.3}\" {interieur}"));
        wmax = wmax.max(x + w);
        hmax = hmax.max(y + h);
    }
    let tout = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wmax:.3}mm\" height=\"{hmax:.3}mm\" viewBox=\"0 0 {wmax:.3} {hmax:.3}\">\n{corps}</svg>\n");
    let p = vers.join(format!("{nom_planche}.svg"));
    let _ = std::fs::write(&p, tout);
    println!("  {} {}  {:.0} × {:.0} mm{}", term::vert("▣"), p.display(), wmax, hmax, if wmax > 600.0 || hmax > 300.0 { term::jaune("  (plus grand que la Speedy 360 : 610 × 305)") } else { String::new() });
    0
}

/// Le cubion xion du 07.12 (96) : la même chose, avec ses éléments.
pub fn cubion_xion(source: Option<&str>, vers: Option<&str>) -> i32 {
    let choix: Vec<(String, String)> = [("dessus", "xerkion"), ("dessous", "pi-zero"), ("avant", "esp8266"), ("gauche", "18650"), ("arriere", "connecteurs"), ("droite", "grille")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    faces_cubion(&PathBuf::from(source.unwrap_or(".")), &choix, false, &PathBuf::from(vers.unwrap_or("fab-cubion-xion")), "planche-cubion-xion")
}

impl Dessin {
    fn clone_d(&self) -> Dessin {
        Dessin { couper: self.couper.clone(), graver: self.graver.clone(), min: self.min, max: self.max, contour_vu: self.contour_vu }
    }
}
