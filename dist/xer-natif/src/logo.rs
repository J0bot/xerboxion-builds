//! Le logo xeroction (07.12.2026, RS-7 : « commencer par avoir le vrai logo xeroction au milieu de l'écran »). Les quatre bras de son SVG
//! (partials/_xeroction_logo_bion du labo, boîte 126 × 120), courbes de Bézier aplaties puis triangulées (oreilles), remplis en violet.

use eframe::egui::{self, epaint::Mesh, Color32, Pos2, Rect};

const BRAS: [&str; 4] = [
    "M0 0H16C16 0 21.69 27.73 33.03 39.18C45.71 52 63 60 63 60C63 60 35.25 47.23 20.8 35.51C6.34 23.79 0 0 0 0Z",
    "M126 0H110C110 0 104.31 27.73 92.97 39.18C80.29 52 63 60 63 60C63 60 90.75 47.23 105.2 35.51C119.66 23.79 126 0 126 0Z",
    "M16 120H0C0 120 6.34 96.21 20.8 84.49C35.25 72.77 63 60 63 60C63 60 45.71 68 33.03 80.82C21.69 92.27 16 120 16 120Z",
    "M110 120H126C126 120 119.66 96.21 105.2 84.49C90.75 72.77 63 60 63 60C63 60 80.29 68 92.97 80.82C104.31 92.27 110 120 110 120Z",
];

/// Un chemin SVG simple (M, H, C, Z absolus) en points.
fn points(d: &str) -> Vec<[f32; 2]> {
    let mut toks: Vec<String> = vec![];
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() {
            if !cur.is_empty() { toks.push(cur.clone()); cur.clear(); }
            toks.push(ch.to_string());
        } else if ch == ' ' || ch == ',' {
            if !cur.is_empty() { toks.push(cur.clone()); cur.clear(); }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() { toks.push(cur); }
    let mut v: Vec<[f32; 2]> = vec![];
    let mut p = [0f32, 0f32];
    let mut i = 0;
    let mut cmd = 'M';
    while i < toks.len() {
        if let Some(c) = toks[i].chars().next().filter(|c| c.is_ascii_alphabetic()) {
            cmd = c;
            i += 1;
            if cmd == 'Z' { continue; }
        }
        let n = |k: usize| toks.get(i + k).and_then(|t| t.parse::<f32>().ok()).unwrap_or(0.0);
        match cmd {
            'M' => { p = [n(0), n(1)]; v.push(p); i += 2; }
            'H' => { p = [n(0), p[1]]; v.push(p); i += 1; }
            'C' => {
                let (a, b, c) = ([n(0), n(1)], [n(2), n(3)], [n(4), n(5)]);
                for s in 1..=16 {
                    let t = s as f32 / 16.0;
                    let u = 1.0 - t;
                    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                    v.push([w[0] * p[0] + w[1] * a[0] + w[2] * b[0] + w[3] * c[0], w[0] * p[1] + w[1] * a[1] + w[2] * b[1] + w[3] * c[1]]);
                }
                p = c;
                i += 6;
            }
            _ => i += 1,
        }
    }
    v.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3);
    if v.len() > 1 && (v[0][0] - v[v.len() - 1][0]).abs() < 1e-3 && (v[0][1] - v[v.len() - 1][1]).abs() < 1e-3 {
        v.pop();
    }
    v
}

/// Triangulation par oreilles d'un polygone simple.
fn trianguler(p: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let aire: f32 = (0..p.len()).map(|i| { let j = (i + 1) % p.len(); p[i][0] * p[j][1] - p[j][0] * p[i][1] }).sum();
    let mut idx: Vec<usize> = (0..p.len()).collect();
    if aire < 0.0 { idx.reverse(); }
    let croix = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let dedans = |q: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]| croix(a, b, q) >= 0.0 && croix(b, c, q) >= 0.0 && croix(c, a, q) >= 0.0;
    let mut t = vec![];
    let mut garde = 0;
    while idx.len() > 3 && garde < 10000 {
        garde += 1;
        let n = idx.len();
        let mut coupe = false;
        for k in 0..n {
            let (ia, ib, ic) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            let (a, b, c) = (p[ia], p[ib], p[ic]);
            if croix(a, b, c) <= 0.0 { continue; }
            if idx.iter().any(|&j| j != ia && j != ib && j != ic && dedans(p[j], a, b, c)) { continue; }
            t.push([ia, ib, ic]);
            idx.remove(k);
            coupe = true;
            break;
        }
        if !coupe { break; }
    }
    if idx.len() == 3 { t.push([idx[0], idx[1], idx[2]]); }
    t
}

/// Dessine le logo dans `r` (centré, proportions gardées).
pub fn dessiner(p: &egui::Painter, r: Rect, couleur: Color32) {
    let s = (r.width() / 126.0).min(r.height() / 120.0);
    let o = r.center() - egui::vec2(63.0 * s, 60.0 * s);
    let mut m = Mesh::default();
    for d in BRAS {
        let pts = points(d);
        let base = m.vertices.len() as u32;
        for q in &pts {
            m.colored_vertex(Pos2::new(o.x + q[0] * s, o.y + q[1] * s), couleur);
        }
        for [a, b, c] in trianguler(&pts) {
            m.add_triangle(base + a as u32, base + b as u32, base + c as u32);
        }
    }
    p.add(egui::Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    #[test]
    fn les_bras() {
        for d in super::BRAS {
            let p = super::points(d);
            assert!(p.len() > 30);
            assert_eq!(super::trianguler(&p).len(), p.len() - 2);
        }
    }
}
