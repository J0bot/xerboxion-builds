//! ◈ Les glyphes dans le terminal (RS-7 05.12 : « pouvoir faire mes glyphes en CLI »). Porté de xb.mjs (glyDessin, 1.75.0), plus le koin.
//! Au trait fin, en points braille (2 × 4 points par caractère) : des contours emboîtés, jamais de remplissage
//! (docs/glyphes/README.md du labo, le trait). Repli quand le terminal n'a pas le braille (la console de Linux, XB_ASCII) :
//! les mêmes points en ASCII, une case = 2 × 2 points.
//! Le koin (docs/glyphes/signification.md : « le koin = un triangle rectangle, instable, qui cherche d'autres koins ;
//! l'emboîtement = la profondeur ») : des triangles rectangles emboîtés, l'angle droit en bas à gauche.

use crate::term;

pub const NOMS: [&str; 7] = ["portion", "wormion", "ion", "tsoin", "ploxion", "trion", "koin"];
/// Les six de l'en-tête de xb (les mêmes que le JS)
pub const ENTETE: [&str; 6] = ["portion", "wormion", "ion", "tsoin", "ploxion", "trion"];

pub fn caractere(nom: &str) -> &'static str {
    match nom {
        "portion" => term::sym("◻", "[]"),
        "wormion" => term::sym("◯", "()"),
        "ion" => term::sym("◬", "/.\\"),
        "tsoin" => term::sym("⧗", "X"),
        "ploxion" => term::sym("◇", "<>"),
        "trion" => term::sym("△", "/\\"),
        "koin" => term::sym("◺", "|_"),
        _ => "?",
    }
}

pub fn couleur(nom: &str) -> (u8, u8, u8) {
    match nom {
        "portion" => (180, 140, 255),
        "wormion" => (63, 224, 208),
        "tsoin" => (255, 207, 90),
        "ploxion" => (127, 184, 255),
        "trion" => (255, 122, 217),
        "koin" => (140, 230, 140),
        _ => (251, 241, 246),
    }
}

const GLY_ION: [(f64, f64); 10] = [(50.0, 16.0), (82.8, 76.9), (20.8, 74.9), (50.0, 28.4), (72.1, 70.8), (31.5, 68.7), (50.0, 40.7), (61.4, 64.6), (42.2, 62.5), (50.0, 53.1)];

struct Toile {
    s: usize,
    px: Vec<bool>,
}

impl Toile {
    fn pt(&mut self, x: f64, y: f64) {
        // Math.round du JS : la moitié vers le haut
        let (xx, yy) = ((x + 0.5).floor(), (y + 0.5).floor());
        if xx >= 0.0 && yy >= 0.0 && (xx as usize) < self.s && (yy as usize) < self.s {
            self.px[yy as usize * self.s + xx as usize] = true;
        }
    }
    fn trait_(&mut self, p: &[(f64, f64)], ferme: bool) {
        let mut l = p.to_vec();
        if ferme && !p.is_empty() {
            l.push(p[0]);
        }
        for i in 0..l.len().saturating_sub(1) {
            let ((x0, y0), (x1, y1)) = (l[i], l[i + 1]);
            let k = ((x1 - x0).hypot(y1 - y0) * 3.0).ceil().max(1.0) as usize;
            for j in 0..=k {
                let f = j as f64 / k as f64;
                self.pt(x0 + (x1 - x0) * f, y0 + (y1 - y0) * f);
            }
        }
    }
    fn cercle(&mut self, cx: f64, cy: f64, r: f64) {
        if r < 0.75 {
            return self.pt(cx, cy);
        }
        let k = ((r * 10.0).ceil() as usize).max(16);
        let p: Vec<(f64, f64)> = (0..k)
            .map(|i| {
                let a = 2.0 * std::f64::consts::PI * i as f64 / k as f64;
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.trait_(&p, true);
    }
    /// un triangle équilatéral de rayon r autour de (cx, cy), pointe en haut, ou en bas
    fn tri(&mut self, cx: f64, cy: f64, r: f64, bas: bool) {
        let s = if bas { -1.0 } else { 1.0 };
        self.trait_(&[(cx, cy - s * r), (cx + r * 0.866, cy + s * r / 2.0), (cx - r * 0.866, cy + s * r / 2.0)], true);
    }
}

/// Les points du glyphe `nom` sur une grille s × s.
pub fn dessin(nom: &str, s: usize) -> Vec<bool> {
    let mut t = Toile { s, px: vec![false; s * s] };
    let tt = if s % 2 == 1 { s } else { s - 1 } as f64;
    let m = (tt - 1.0) / 2.0;
    let g = if s >= 16 { 3.0 } else { 2.0 };
    match nom {
        "portion" => {
            let mut a = 0.0;
            while tt - 1.0 - 2.0 * a >= 1.0 {
                t.trait_(&[(a, a), (tt - 1.0 - a, a), (tt - 1.0 - a, tt - 1.0 - a), (a, tt - 1.0 - a)], true);
                a += g;
            }
            if tt - 1.0 - 2.0 * (a - g) >= 3.0 {
                t.pt(m, m);
            }
        }
        "wormion" => {
            let mut r = m;
            while r >= 1.0 {
                t.cercle(m, m, r);
                r -= g;
            }
            t.pt(m, m);
        }
        "ploxion" => {
            let mut a = 0.0;
            while m - a >= 1.0 {
                t.trait_(&[(m, a), (tt - 1.0 - a, m), (m, tt - 1.0 - a), (a, m)], true);
                a += g + 1.0;
            }
            t.pt(m, m);
        }
        "trion" => {
            let r0 = (tt - 1.0) / 1.732;
            let cy = m + r0 / 4.0;
            let mut r = r0;
            while r >= 1.2 {
                t.tri(m, cy, r, false);
                r -= 2.0 * g;
            }
            t.pt(m, cy);
        }
        "ion" => {
            let n = if tt < 12.0 { 5 } else if tt < 24.0 { 7 } else { 10 };
            let k = (tt - 1.0) / 62.0;
            let dy = ((tt - 1.0) - 60.9 * k) / 2.0;
            let p: Vec<(f64, f64)> = GLY_ION[..n].iter().map(|&(x, y)| ((x - 20.8) * k, (y - 16.0) * k + dy)).collect();
            t.trait_(&p, false);
        }
        "tsoin" => {
            // le cadre : le haut et le bas droits, les côtés qui se creusent vers le milieu
            let h = tt - 1.0;
            let w = if tt < 12.0 { h } else { (h * 0.74).round() };
            let (x0, x1) = (m - w / 2.0, m + w / 2.0);
            let ins = if tt < 12.0 { 2.0 } else { w * 0.24 };
            let (mut pg, mut pd) = (vec![], vec![]);
            for i in 0..=24 {
                let f = i as f64 / 24.0;
                pg.push((x0 + ins * (std::f64::consts::PI * f).sin(), f * h));
                pd.push((x1 - ins * (std::f64::consts::PI * f).sin(), f * h));
            }
            t.trait_(&[(x0, 0.0), (x1, 0.0)], false);
            t.trait_(&[(x0, h), (x1, h)], false);
            t.trait_(&pg, false);
            t.trait_(&pd, false);
            if tt >= 12.0 {
                // en haut des triangles pointe en bas, en bas pointe en haut, emboîtés ; au centre un point dans ses cercles
                let r0 = h * 0.14;
                let (cyh, cyb) = (h * 0.38 - r0, h * 0.62 + r0);
                let mut r = r0;
                while r >= 1.2 {
                    t.tri(m, cyh, r, true);
                    t.tri(m, cyb, r, false);
                    r -= 2.0 * g;
                }
                if tt >= 24.0 {
                    let rc = (h * 0.08).round().max(2.0);
                    let mut r = rc;
                    while r >= 2.0 {
                        t.cercle(m, m, r);
                        r -= g;
                    }
                }
                t.pt(m, m);
            }
        }
        "koin" => {
            // des triangles rectangles emboîtés : l'angle droit en bas à gauche, l'hypoténuse en face ; chaque contour à la même distance d du précédent
            let h = tt - 1.0;
            let mut d = 0.0;
            loop {
                let e = d * (1.0 + std::f64::consts::SQRT_2);
                let (ax, ay, bx, cy) = (d, h - d, h - e, e);
                if bx - ax < 2.0 || ay - cy < 2.0 {
                    break;
                }
                t.trait_(&[(ax, ay), (bx, ay), (ax, cy)], true);
                d += g;
            }
        }
        _ => {}
    }
    t.px
}

/// Le glyphe en lignes de terminal : en braille si le terminal le peut, sinon en ASCII.
pub fn lignes(nom: &str, s: usize) -> Vec<String> {
    if term::t().braille { lignes_braille(nom, s) } else { lignes_ascii(nom, s) }
}

pub fn lignes_braille(nom: &str, s: usize) -> Vec<String> {
    let px = dessin(nom, s);
    const B: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    let mut l = vec![];
    for y in (0..s).step_by(4) {
        let mut ligne = String::new();
        for x in (0..s).step_by(2) {
            let mut b = 0;
            for (dy, rang) in B.iter().enumerate() {
                for (dx, bit) in rang.iter().enumerate() {
                    if y + dy < s && x + dx < s && px[(y + dy) * s + x + dx] {
                        b |= bit;
                    }
                }
            }
            ligne.push(if b == 0 { ' ' } else { char::from_u32(0x2800 + b).unwrap_or(' ') });
        }
        l.push(ligne);
    }
    l
}

/// Le repli : une case = 2 × 2 points, un caractère ASCII qui en suit la forme. Deux fois plus de lignes que le braille.
pub fn lignes_ascii(nom: &str, s: usize) -> Vec<String> {
    let px = dessin(nom, s);
    // l'index : haut-gauche 1, haut-droite 2, bas-gauche 4, bas-droite 8
    const C: [char; 16] = [' ', '\'', '\'', '"', '.', '|', '/', 'r', '.', '\\', '|', '7', '_', 'L', 'J', '#'];
    let at = |x: usize, y: usize| x < s && y < s && px[y * s + x];
    let mut l = vec![];
    for y in (0..s).step_by(2) {
        let mut ligne = String::new();
        for x in (0..s).step_by(2) {
            let i = at(x, y) as usize | (at(x + 1, y) as usize) << 1 | (at(x, y + 1) as usize) << 2 | (at(x + 1, y + 1) as usize) << 3;
            ligne.push(C[i]);
        }
        l.push(ligne);
    }
    l
}

/// La largeur en caractères d'un glyphe de taille s.
pub fn largeur(s: usize) -> usize {
    s.div_ceil(2)
}

pub fn colorer(nom: &str, ligne: &str, chill: bool) -> String {
    let (r, g, b) = if chill { couleur(nom) } else { (251, 241, 246) };
    if !chill && !term::t().vraies_couleurs {
        return ligne.to_string();
    }
    term::rgb(r, g, b, ligne)
}

fn centrer(t: &str, w: usize) -> String {
    let n = t.chars().count();
    let a = w.saturating_sub(n) / 2;
    let s = format!("{}{}", " ".repeat(a), t);
    let n2 = s.chars().count();
    format!("{}{}", s, " ".repeat(w.saturating_sub(n2)))
}

/// Des glyphes côte à côte, leurs noms dessous.
pub fn rangee(noms: &[&str], s: usize, chill: bool, avec_noms: bool) -> Vec<String> {
    let blocs: Vec<Vec<String>> = noms.iter().map(|n| lignes(n, s)).collect();
    // sans le braille, le nom porte aussi son caractère (◻ portion), le repli le plus simple
    let etiquettes: Vec<String> = noms.iter().map(|n| if term::t().braille { n.to_string() } else { format!("{} {n}", caractere(n)) }).collect();
    let lg = largeur(s);
    let w = if avec_noms { etiquettes.iter().map(|n| n.chars().count()).max().unwrap_or(0).max(lg) } else { lg };
    let a = (w - lg) / 2;
    let h = blocs.first().map(|b| b.len()).unwrap_or(0);
    let mut l = vec![];
    for i in 0..h {
        let parts: Vec<String> = blocs
            .iter()
            .enumerate()
            .map(|(j, b)| format!("{}{}{}", " ".repeat(a), colorer(noms[j], &b[i], chill), " ".repeat(w - lg - a)))
            .collect();
        l.push(parts.join("  "));
    }
    if avec_noms {
        let parts: Vec<String> = etiquettes.iter().map(|n| centrer(n, w)).collect();
        l.push(term::pale(&parts.join("  ")));
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_glyphe_a_des_points_et_pas_de_remplissage() {
        for n in NOMS {
            for s in [8, 20, 32] {
                let px = dessin(n, s);
                let nb = px.iter().filter(|&&b| b).count();
                assert!(nb > 0, "{n} {s} vide");
                // des traits, pas une surface : moins de 60 % des points
                assert!(nb * 10 < s * s * 6, "{n} {s} trop rempli ({nb})");
            }
        }
    }

    #[test]
    fn braille_et_ascii_ont_la_bonne_taille() {
        for n in NOMS {
            let b = lignes_braille(n, 20);
            assert_eq!(b.len(), 5);
            assert!(b.iter().all(|l| l.chars().count() == 10));
            let a = lignes_ascii(n, 20);
            assert_eq!(a.len(), 10);
            assert!(a.iter().all(|l| l.is_ascii() && l.len() == 10));
        }
    }

    #[test]
    fn les_six_sont_ceux_du_js_au_point_pres() {
        // tests/donnees/glyphes-js.json : la sortie de « xb glyphes <nom> [--petit|--grand] » de xb.mjs 1.85.0
        let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/glyphes-js.json");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        for (cle, lignes_js) in v.as_object().unwrap() {
            let (nom, s) = cle.split_once('/').unwrap();
            let attendu: Vec<String> = lignes_js.as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
            assert_eq!(lignes_braille(nom, s.parse().unwrap()), attendu, "{cle}");
        }
    }

    #[test]
    fn le_koin_a_son_angle_droit_en_bas_a_gauche() {
        let s = 20;
        let px = dessin("koin", s);
        assert!(px[(s - 2) * s], "le coin bas gauche");
        assert!(!px[s - 2], "pas le coin haut droit");
    }
}
