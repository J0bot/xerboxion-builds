//! xb imprimante supports : où une pièce demande du support, et dans quel sens la poser (10.12.2026). RS-7 : « pour les impressions, il faut
//! toujours penser au support ; je préfère les supports organiques, mais il faut calculer ; soit faire en sorte qu'on n'ait pas besoin de
//! support, soit faire en plusieurs pièces, soit des supports qui fonctionnent vraiment bien et pas chiants à enlever (les arêtes où on
//! emboîte les trucs, c'est une purge) ».
//! Sans slicer : on lit le STL, et pour chacune des 6 poses (chaque face du cube de la pièce sur le plateau) on mesure
//!   - le contact : les facettes à plat sur le plateau (l'adhérence) ;
//!   - le surplomb : les facettes tournées vers le bas à plus de 45° de la verticale, et pas sur le plateau (ce qui demande du support) ;
//!   - les plafonds : la part du surplomb tout à plat ; ceux de moins de 5 mm de large sont des ponts (sans support), comptés à part.
//!   xb imprimante supports <fichier.stl | dossier> [--angle 45]
use std::path::{Path, PathBuf};

struct Tri { v: [[f32; 3]; 3] }

fn lire_stl(p: &Path) -> Option<Vec<Tri>> {
    let b = std::fs::read(p).ok()?;
    if b.len() >= 84 {
        let n = u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as usize;
        if 84 + n * 50 == b.len() {
            let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
            return Some((0..n).map(|k| { let o = 84 + k * 50 + 12; Tri { v: [0, 1, 2].map(|j| [f(o + j * 12), f(o + j * 12 + 4), f(o + j * 12 + 8)]) } }).collect());
        }
    }
    let t = String::from_utf8_lossy(&b);
    let pts: Vec<[f32; 3]> = t.lines().filter_map(|l| { let l = l.trim(); let r = l.strip_prefix("vertex")?; let v: Vec<f32> = r.split_whitespace().filter_map(|x| x.parse().ok()).collect(); (v.len() == 3).then(|| [v[0], v[1], v[2]]) }).collect();
    (!pts.is_empty()).then(|| pts.chunks(3).filter(|c| c.len() == 3).map(|c| Tri { v: [c[0], c[1], c[2]] }).collect())
}

#[derive(Clone)]
struct Pose { nom: &'static str, contact: f32, surplomb: f32, plafond: f32, ponts: f32, haut: f32 }

const POSES: [(&str, [f32; 3]); 6] = [("telle quelle", [0., 0., -1.]), ("retournée", [0., 0., 1.]), ("sur +X", [1., 0., 0.]), ("sur -X", [-1., 0., 0.]), ("sur +Y", [0., 1., 0.]), ("sur -Y", [0., -1., 0.])];

fn poser(t: &[Tri], d: [f32; 3], nom: &'static str, angle: f32) -> Pose {
    let dot = |a: [f32; 3]| a[0] * d[0] + a[1] * d[1] + a[2] * d[2];
    // la hauteur dans cette pose : z = -(v·d) ; le plateau = le plus bas
    let z = |v: [f32; 3]| -dot(v);
    let (mut zmin, mut zmax) = (f32::MAX, f32::MIN);
    for tr in t { for v in tr.v { zmin = zmin.min(z(v)); zmax = zmax.max(z(v)); } }
    let seuil = -(90.0f32 - angle).to_radians().sin();   // nz sous ce seuil : la facette regarde trop vers le bas
    let (mut contact, mut surplomb, mut plafond) = (0.0, 0.0, 0.0);
    let mut plafonds: Vec<usize> = vec![];
    for (i, tr) in t.iter().enumerate() {
        let [a, b, c] = tr.v;
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]]; let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(); if l < 1e-9 { continue; }
        let aire = l / 2.0; let nz = -dot(n) / l;
        let zc = (z(a) + z(b) + z(c)) / 3.0;
        if nz < -0.99 && zc - zmin < 0.15 { contact += aire; }
        else if nz < seuil && zc - zmin > 0.15 { surplomb += aire; if nz < -0.99 { plafond += aire; plafonds.push(i); } }
    }
    let ponts = ponts(t, &plafonds);
    Pose { nom, contact, surplomb: surplomb - ponts, plafond: plafond - ponts, ponts, haut: zmax - zmin }
}

/// les plafonds courts sont des ponts (l'imprimante tend le fil d'un bord à l'autre, sans support) : on regroupe les facettes
/// des plafonds qui se touchent, et une zone dont la largeur (≈ 2 × aire / périmètre) fait moins de 5 mm est un pont
fn ponts(t: &[Tri], ids: &[usize]) -> f32 {
    use std::collections::HashMap;
    let q = |v: [f32; 3]| ((v[0] * 100.0).round() as i64, (v[1] * 100.0).round() as i64, (v[2] * 100.0).round() as i64);
    let mut parent: Vec<usize> = (0..ids.len()).collect();
    fn racine(p: &mut Vec<usize>, mut x: usize) -> usize { while p[x] != x { p[x] = p[p[x]]; x = p[x]; } x }
    let mut par_arete: HashMap<((i64, i64, i64), (i64, i64, i64)), Vec<usize>> = HashMap::new();
    for (k, &i) in ids.iter().enumerate() { let v = t[i].v.map(q); for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] { par_arete.entry(if a < b { (a, b) } else { (b, a) }).or_default().push(k); } }
    for l in par_arete.values() { for w in l.windows(2) { let (a, b) = (racine(&mut parent, w[0]), racine(&mut parent, w[1])); parent[a] = b; } }
    let mut aire: HashMap<usize, f32> = HashMap::new(); let mut perim: HashMap<usize, f32> = HashMap::new();
    for (k, &i) in ids.iter().enumerate() { let r = racine(&mut parent, k); let [a, b, c] = t[i].v;
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]]; let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        *aire.entry(r).or_default() += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0; }
    for ((a, b), l) in &par_arete { if l.len() == 1 { let r = racine(&mut parent, l[0]);
        let d = (((a.0 - b.0) as f32).powi(2) + ((a.1 - b.1) as f32).powi(2) + ((a.2 - b.2) as f32).powi(2)).sqrt() / 100.0; *perim.entry(r).or_default() += d; } }
    aire.iter().filter(|(r, a)| perim.get(r).map(|p| *p > 0.0 && 2.0 * **a / p < 5.0).unwrap_or(false)).map(|(_, a)| *a).sum()
}

fn verdict(p: &Pose) -> &'static str {
    if p.surplomb < 15.0 { "✓ sans support" } else if p.surplomb < 150.0 { "◐ un peu de support (organique, ou des ponts)" } else { "✗ beaucoup : la tourner, ou la couper en pièces" }
}

fn fichiers(p: &Path, l: &mut Vec<PathBuf>) {
    if p.is_dir() { if let Ok(rd) = std::fs::read_dir(p) { let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect(); v.sort(); for e in v { fichiers(&e, l); } } }
    else if p.extension().map(|e| e.eq_ignore_ascii_case("stl")).unwrap_or(false) { l.push(p.to_path_buf()); }
}

pub fn lancer(args: &[String], angle: Option<f32>) -> i32 {
    let angle = angle.unwrap_or(45.0);
    let Some(cible) = args.first() else { println!("  xb imprimante supports <fichier.stl | dossier> [--angle 45]"); return 2 };
    let mut l = vec![]; fichiers(Path::new(cible), &mut l);
    if l.is_empty() { println!("  ✗ pas de STL dans {cible}"); return 1; }
    println!("  surplomb = mm² tournés vers le bas à plus de {angle}° (ce qui demande du support) · contact = mm² à plat sur le plateau\n");
    for f in &l {
        let Some(t) = lire_stl(f) else { println!("  ✗ {} : illisible", f.display()); continue };
        let poses: Vec<Pose> = POSES.iter().map(|(n, d)| poser(&t, *d, n, angle)).collect();
        let ici = poses[0].clone();
        // la meilleure : le moins de surplomb ; à égalité (± 10 mm²), le plus de contact
        let mut m = poses[0].clone();
        for p in &poses[1..] { if p.surplomb + 10.0 < m.surplomb || ((p.surplomb - m.surplomb).abs() <= 10.0 && p.contact > m.contact * 1.2) { m = p.clone(); } }
        let nom = f.strip_prefix(cible).ok().filter(|r| !r.as_os_str().is_empty()).unwrap_or(f).display().to_string();
        println!("  {nom}");
        println!("    telle quelle : surplomb {:>6.0} (dont plafonds {:>5.0}) · ponts {:>5.0} · contact {:>6.0} · haut {:>5.1} mm   {}", ici.surplomb, ici.plafond, ici.ponts, ici.contact, ici.haut, verdict(&ici));
        if m.nom != ici.nom { println!("    {:<12} : surplomb {:>6.0} (dont plafonds {:>5.0}) · ponts {:>5.0} · contact {:>6.0} · haut {:>5.1} mm   {}  ← mieux", m.nom, m.surplomb, m.plafond, m.ponts, m.contact, m.haut, verdict(&m)); }
        if m.contact < 30.0 { println!("    △ peu de contact avec le plateau : une bordure (brim)"); }
    }
    0
}
