//! L'aperçu des univers, sans Bevy : une carte vue de dessus (256 × 256 blocs autour de l'origine) par code, en traits pâles sur fond
//! noir (les courbes de niveau, les côtes, les bords des îles, les rubans de lumière), et une planche qui les assemble avec la règle du
//! Higgs (n de 0 à 999, les deux seuils).
//!
//!   cargo run --release --no-default-features --bin apercu -- [dossier] [CODE ...]
//!
//! Par défaut : A000 A304 K430 M500 B620 H702 Z999 (K430 : h ≈ 0,53, des îles flottantes), dans le dossier courant.

use std::path::{Path, PathBuf};
use xbxr::univers::{Bloc, Regime, Univers, SEUIL_HYDROGENE, SEUIL_NEUTRONS};

const COTE: usize = 256;

/* ------------------------------------------------------------------ une toile : des traits qui s'ajoutent (le plus clair gagne) */

struct Toile { l: usize, h: usize, px: Vec<[f32; 3]> }

impl Toile {
    fn new(l: usize, h: usize) -> Toile { Toile { l, h, px: vec![[0.0; 3]; l * h] } }
    fn point(&mut self, x: i64, y: i64, c: [f32; 3], a: f32) {
        if x < 0 || y < 0 || x as usize >= self.l || y as usize >= self.h { return; }
        let p = &mut self.px[y as usize * self.l + x as usize];
        for k in 0..3 { p[k] = p[k].max(c[k] * a); }
    }
    fn ligne(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: [f32; 3], a: f32) {
        let n = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as usize).max(1);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            self.point((x0 + (x1 - x0) * t).round() as i64, (y0 + (y1 - y0) * t).round() as i64, c, a);
        }
    }
    fn cadre(&mut self, x: i64, y: i64, l: i64, h: i64, c: [f32; 3], a: f32) {
        let (x0, y0, x1, y1) = (x as f64, y as f64, (x + l - 1) as f64, (y + h - 1) as f64);
        self.ligne(x0, y0, x1, y0, c, a); self.ligne(x1, y0, x1, y1, c, a);
        self.ligne(x1, y1, x0, y1, c, a); self.ligne(x0, y1, x0, y0, c, a);
    }
    fn cercle(&mut self, cx: f64, cy: f64, r: f64, c: [f32; 3], a: f32) {
        let n = (r * 8.0).max(16.0) as usize;
        for i in 0..n {
            let (t0, t1) = (i as f64 / n as f64 * std::f64::consts::TAU, (i + 1) as f64 / n as f64 * std::f64::consts::TAU);
            self.ligne(cx + r * t0.cos(), cy + r * t0.sin(), cx + r * t1.cos(), cy + r * t1.sin(), c, a);
        }
    }
    fn coller(&mut self, t: &Toile, ox: usize, oy: usize) {
        for y in 0..t.h { for x in 0..t.l { self.point((ox + x) as i64, (oy + y) as i64, t.px[y * t.l + x], 1.0); } }
    }
    fn ecrire(&self, chemin: &Path) -> std::io::Result<()> {
        let f = std::fs::File::create(chemin)?;
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), self.l as u32, self.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().map_err(std::io::Error::other)?;
        let data: Vec<u8> = self.px.iter().flat_map(|p| p.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect::<Vec<_>>()).collect();
        w.write_image_data(&data).map_err(std::io::Error::other)?;
        Ok(())
    }
}

/* ------------------------------------------------------------------ une petite police 5 × 7 (des lettres, des chiffres : peu de texte) */

fn glyphe(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E], '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F], '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02], '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E], '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E], '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x11, 0x1F, 0x11, 0x11], 'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E], 'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F], 'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F], 'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E], 'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11], 'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11], 'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E], 'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D], 'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E], 'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E], 'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A], 'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04], 'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C], ',' => [0, 0, 0, 0, 0x0C, 0x04, 0x08], '=' => [0, 0, 0x1F, 0, 0x1F, 0, 0],
        _ => [0; 7],
    }
}

/// écrit `s` à (x, y), en pixels de `k` × `k` ; « h » reste en minuscule (le facteur de Higgs)
fn texte(t: &mut Toile, x: i64, y: i64, s: &str, k: i64, c: [f32; 3], a: f32) {
    for (i, ch) in s.chars().enumerate() {
        let g = if ch == 'h' { [0x10, 0x10, 0x16, 0x19, 0x11, 0x11, 0x11] } else { glyphe(ch) };
        for (r, ligne) in g.iter().enumerate() {
            for col in 0..5 {
                if ligne & (0x10 >> col) != 0 {
                    for dy in 0..k { for dx in 0..k { t.point(x + i as i64 * 6 * k + col * k + dx, y + r as i64 * k + dy, c, a); } }
                }
            }
        }
    }
}

/// le glyphe du régime, en contours (✧ lumière, ⊙ neutrons, ◎ chimie, ○ hydrogène)
fn signe(t: &mut Toile, r: Regime, cx: f64, cy: f64, ray: f64, c: [f32; 3]) {
    match r {
        Regime::Lumiere => {
            for k in 0..8 {
                let a = k as f64 * std::f64::consts::FRAC_PI_4;
                let l = if k % 2 == 0 { ray } else { ray * 0.55 };
                t.ligne(cx + a.cos() * ray * 0.2, cy + a.sin() * ray * 0.2, cx + a.cos() * l, cy + a.sin() * l, c, 0.95);
            }
        }
        Regime::Neutrons => { t.cercle(cx, cy, ray, c, 0.9); t.cercle(cx, cy, ray * 0.25, c, 0.9); }
        Regime::Chimie => { t.cercle(cx, cy, ray, c, 0.9); t.cercle(cx, cy, ray * 0.6, c, 0.8); t.cercle(cx, cy, ray * 0.25, c, 0.7); }
        Regime::Hydrogene => { t.cercle(cx, cy, ray, c, 0.9); }
    }
}

fn h_texte(h: f64) -> String {
    if h == 0.0 { "0".into() } else if h < 0.1 { format!("{:.3}", h).replace('.', ",") } else { format!("{:.2}", h).replace('.', ",") }
}

const PALE: [f32; 3] = [0.86, 0.90, 0.92];
const TEAL: [f32; 3] = [0.22, 0.88, 0.79];

/* ------------------------------------------------------------------ la carte d'un univers */

/// la sorte de ce qu'on voit d'en haut : 0 rien, 1 l'eau (et la banquise), 2 le sol, 3 une île au-dessus du sol, 4 un nuage, 5 la lumière
fn sorte(u: &Univers, dessus: Option<(i64, Bloc)>) -> u8 {
    match dessus {
        None => 0,
        Some((_, Bloc::Eau)) => 1,
        Some((y, Bloc::Glace)) if u.regles.mer == Some(y) => 1,
        Some((_, Bloc::Nuage)) => 4,
        Some((_, Bloc::Lumiere)) => 5,
        Some((y, _)) if u.regime == Regime::Chimie && y as f64 > u.regles.relief + 8.0 => 3,
        Some(_) => 2,
    }
}

fn carte(u: &Univers) -> Toile {
    let n = COTE as i64;
    let o = -n / 2;
    /* ce qu'on voit d'en haut, sans les nuages (dessinés à part, en pointillé, par-dessus) ; dans Lumière, une tranche de 48 blocs
       autour du joueur (toute la hauteur ferait une pelote) */
    let tranche = if u.regime == Regime::Lumiere { (-24, 24) } else { (i64::MIN, i64::MAX) };
    let vu: Vec<Option<(i64, Bloc)>> = (0..n * n).map(|i| u.dessus_filtre(o + i % n, o + i / n, tranche, |b| b != Bloc::Vide && b != Bloc::Nuage)).collect();
    let nuage: Vec<bool> = if u.regime == Regime::Hydrogene {
        (0..n * n).map(|i| u.dessus_filtre(o + i % n, o + i / n, (24, 72), |b| b == Bloc::Nuage).is_some()).collect()
    } else { vec![false; (n * n) as usize] };
    let pas = match u.regime { Regime::Neutrons => 1, Regime::Chimie => 4, _ => 6 };
    let mut t = Toile::new(COTE, COTE);
    let teinte = |b: Bloc| { let c = b.teinte(); [c[0], c[1], c[2]] };
    for z in 0..n {
        for x in 0..n {
            let ici = vu[(z * n + x) as usize];
            let s = sorte(u, ici);
            if s == 5 {
                /* les rubans de lumière : plus clairs en haut */
                let (y, _) = ici.unwrap();
                t.point(x, z, teinte(Bloc::Lumiere), 0.3 + 0.7 * ((y + 24) as f32 / 48.0));
                continue;
            }
            for (dx, dz) in [(1i64, 0i64), (0, 1)] {
                if x + dx >= n || z + dz >= n { continue; }
                let la = vu[((z + dz) * n + x + dx) as usize];
                let sl = sorte(u, la);
                if s != sl {
                    /* un bord : la côte, le bord d'une île, d'un nuage */
                    let b = if s >= sl { ici } else { la };
                    if let Some((_, b)) = b { t.point(x, z, teinte(b), if s == 4 || sl == 4 { 0.45 } else { 0.95 }); }
                } else if s == 2 || s == 3 {
                    /* une courbe de niveau */
                    let (y0, y1) = (ici.unwrap().0, la.unwrap().0);
                    if y0.div_euclid(pas) != y1.div_euclid(pas) {
                        t.point(x, z, teinte(ici.unwrap().1), if s == 3 { 0.7 } else { 0.5 });
                    }
                }
            }
            /* l'eau : des hachures fines ; les nuages : un pointillé */
            if s == 1 && (x + z) % 7 == 0 { t.point(x, z, teinte(Bloc::Eau), 0.28); }
            let nu = nuage[(z * n + x) as usize];
            if nu && x % 4 == 0 && z % 4 == 0 { t.point(x, z, teinte(Bloc::Nuage), 0.45); }
            if x + 1 < n && nu != nuage[(z * n + x + 1) as usize] { t.point(x, z, teinte(Bloc::Nuage), 0.35); }
            if z + 1 < n && nu != nuage[((z + 1) * n + x) as usize] { t.point(x, z, teinte(Bloc::Nuage), 0.35); }
        }
    }
    /* le point de départ : une petite croix ; le cadre : deux contours emboîtés */
    let [px, _, pz] = u.point_de_depart();
    let (cx, cz) = (px.floor() as i64 - o, pz.floor() as i64 - o);
    if (0..n).contains(&cx) && (0..n).contains(&cz) {
        for d in -3..=3i64 { if d.abs() > 1 { t.point(cx + d, cz, TEAL, 1.0); t.point(cx, cz + d, TEAL, 1.0); } }
    }
    t.cadre(0, 0, n, n, PALE, 0.5);
    t.cadre(3, 3, n - 6, n - 6, PALE, 0.18);
    t
}

/* ------------------------------------------------------------------ la planche */

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let dossier = if args.first().map(|a| a.contains('/') || a.starts_with('.')).unwrap_or(false) { PathBuf::from(args.remove(0)) } else { PathBuf::from(".") };
    let codes: Vec<String> = if args.is_empty() { ["A000", "A304", "K430", "M500", "B620", "H702", "Z999"].iter().map(|s| s.to_string()).collect() } else { args };
    std::fs::create_dir_all(&dossier).expect("le dossier de sortie");
    let univers: Vec<Univers> = codes.iter().filter_map(|c| match Univers::depuis_code(c) {
        Ok(u) => Some(u),
        Err(e) => { eprintln!("◌ {e}"); None }
    }).collect();

    let (cols, marge, bande) = (4usize, 16usize, 30usize);
    let lignes = univers.len().div_ceil(cols).max(1);
    let regle = 70usize;
    let (l, h) = (cols * COTE + (cols + 1) * marge, lignes * (COTE + bande) + (lignes + 1) * marge + regle);
    let mut planche = Toile::new(l, h);

    for (i, u) in univers.iter().enumerate() {
        let debut = std::time::Instant::now();
        let c = carte(u);
        let chemin = dossier.join(format!("{}.png", u.code));
        c.ecrire(&chemin).expect("écrire la carte");
        println!("{} · h {} · {} {} · g {:.1} · {:.1} s · {}", u.code, h_texte(u.h), u.regime.signe(), u.regime.nom(), u.regles.gravite,
            debut.elapsed().as_secs_f32(), chemin.display());
        let (ox, oy) = (marge + (i % cols) * (COTE + marge), marge + (i / cols) * (COTE + bande + marge));
        planche.coller(&c, ox, oy);
        /* l'étiquette : le code, h, le glyphe du régime */
        texte(&mut planche, ox as i64, (oy + COTE + 9) as i64, &u.code, 2, TEAL, 1.0);
        texte(&mut planche, ox as i64 + 62, (oy + COTE + 12) as i64, &format!("h = {}", h_texte(u.h)), 1, PALE, 0.8);
        signe(&mut planche, u.regime, (ox + COTE - 12) as f64, (oy + COTE + 15) as f64, 9.0, PALE);
    }

    /* la règle du Higgs : n de 0 à 999 (l'échelle de h est logarithmique), les deux seuils, chaque univers à sa place */
    let y0 = (h - regle / 2) as f64;
    let (x0, x1) = (marge as f64 + 10.0, (l - marge) as f64 - 10.0);
    let xn = |n: f64| x0 + (x1 - x0) * n / 999.0;
    planche.ligne(x0, y0, x1, y0, PALE, 0.45);
    for (s, nom) in [(SEUIL_NEUTRONS, "0,4"), (SEUIL_HYDROGENE, "5")] {
        let n = 500.0 + 250.0 * s.log10();
        let x = xn(n);
        planche.ligne(x, y0 - 9.0, x, y0 + 9.0, TEAL, 0.8);
        planche.ligne(x - 3.0, y0 - 5.0, x - 3.0, y0 + 5.0, TEAL, 0.4);
        planche.ligne(x + 3.0, y0 - 5.0, x + 3.0, y0 + 5.0, TEAL, 0.4);
        texte(&mut planche, x as i64 - 6, y0 as i64 + 13, nom, 1, TEAL, 0.8);
    }
    for (n, nom) in [(0.0, "0"), (500.0, "1"), (999.0, "99")] {
        let x = xn(n);
        planche.ligne(x, y0 - 4.0, x, y0 + 4.0, PALE, 0.6);
        texte(&mut planche, x as i64 - 3, y0 as i64 + 13, nom, 1, PALE, 0.6);
    }
    for (i, u) in univers.iter().enumerate() {
        let x = xn(u.n as f64);
        planche.cercle(x, y0, 4.0, PALE, 0.9);
        let dy = if i % 2 == 0 { -22 } else { -14 };
        texte(&mut planche, x as i64 - 11, y0 as i64 + dy, &u.code, 1, PALE, 0.75);
    }
    let chemin = dossier.join("planche.png");
    planche.ecrire(&chemin).expect("écrire la planche");
    println!("▣ {}", chemin.display());
}
