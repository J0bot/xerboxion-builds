//! xb insta logo (11.12.2026). RS-7 : « le bot envoie une frame chaque jour du logo, qui s'ouvre et qui se ferme ; il faut timer le truc pour
//! que la frame où le cube apparaît dans les mains du xeroction (les tentacules du logo) soit le 1er janvier 2027 ». Une image par jour
//! (1080 × 1350, le 4:5 d'Instagram, en JPEG comme l'exige son API) : les quatre bras du logo (le même SVG que xb labo) respirent, ouverts tous
//! les --periode jours ; le dernier jour ils sont ouverts et tiennent le cube (un hexagone en contours emboîtés, trait fin pâle, sans
//! remplissage). En bas, en segments : les jours qui restent ; le dernier jour, 2027.
//!   xb insta logo [--depuis 2026-12-11] [--jusqu 2027-01-01] [--periode 6] [--dans <dossier>]
//! Le dossier (par défaut <xerboxion>/chaoxion/insta/logo) reçoit logo-AAAA-MM-JJ.jpg, la planche (planche.jpg) et calendrier.json.
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

const BRAS: [(&str, [f32; 2]); 4] = [
    ("M0 0H16C16 0 21.69 27.73 33.03 39.18C45.71 52 63 60 63 60C63 60 35.25 47.23 20.8 35.51C6.34 23.79 0 0 0 0Z", [0.0, 0.0]),
    ("M126 0H110C110 0 104.31 27.73 92.97 39.18C80.29 52 63 60 63 60C63 60 90.75 47.23 105.2 35.51C119.66 23.79 126 0 126 0Z", [126.0, 0.0]),
    ("M16 120H0C0 120 6.34 96.21 20.8 84.49C35.25 72.77 63 60 63 60C63 60 45.71 68 33.03 80.82C21.69 92.27 16 120 16 120Z", [0.0, 120.0]),
    ("M110 120H126C126 120 119.66 96.21 105.2 84.49C90.75 72.77 63 60 63 60C63 60 80.29 68 92.97 80.82C104.31 92.27 110 120 110 120Z", [126.0, 120.0]),
];
const L: f32 = 1080.0;
const H: f32 = 1350.0;

/// un chemin SVG (M, H, C, Z absolus), décalé de (dx, dy), en unités du logo
fn chemin(d: &str, dx: f32, dy: f32) -> Option<tiny_skia::Path> {
    let mut toks: Vec<String> = vec![];
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() { if !cur.is_empty() { toks.push(std::mem::take(&mut cur)); } toks.push(ch.to_string()); }
        else if ch == ' ' || ch == ',' { if !cur.is_empty() { toks.push(std::mem::take(&mut cur)); } }
        else { cur.push(ch); }
    }
    if !cur.is_empty() { toks.push(cur); }
    let mut pb = PathBuilder::new();
    let (mut i, mut y) = (0usize, 0f32);
    let n = |i: usize| toks.get(i).and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
    while i < toks.len() {
        match toks[i].as_str() {
            "M" => { y = n(i + 2); pb.move_to(n(i + 1) + dx, y + dy); i += 3; }
            "H" => { pb.line_to(n(i + 1) + dx, y + dy); i += 2; }
            "C" => { y = n(i + 6); pb.cubic_to(n(i + 1) + dx, n(i + 2) + dy, n(i + 3) + dx, n(i + 4) + dy, n(i + 5) + dx, y + dy); i += 7; }
            "Z" => { pb.close(); i += 1; }
            _ => i += 1,
        }
    }
    pb.finish()
}

/// les jours depuis le 1er janvier 1970 (l'algorithme de H. Hinnant), et l'inverse
fn jours(a: i64, m: i64, j: i64) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let ere = a.div_euclid(400);
    let ae = a - ere * 400;
    let ja = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + j - 1;
    ere * 146097 + ae * 365 + ae / 4 - ae / 100 + ja - 719468
}
fn date(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let ere = z.div_euclid(146097);
    let je = z - ere * 146097;
    let ae = (je - je / 1460 + je / 36524 - je / 146096) / 365;
    let ja = je - (365 * ae + ae / 4 - ae / 100);
    let mp = (5 * ja + 2) / 153;
    let j = ja - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { ae + ere * 400 + 1 } else { ae + ere * 400 }, m, j)
}
fn lire_date(s: &str) -> Option<i64> {
    let p: Vec<i64> = s.split('-').filter_map(|x| x.parse().ok()).collect();
    (p.len() == 3).then(|| jours(p[0], p[1], p[2]))
}

/// un chiffre en sept segments (le coin haut gauche en (x, y), h de haut)
fn chiffre(pb: &mut PathBuilder, c: char, x: f32, y: f32, h: f32) {
    let w = h * 0.5;
    let seg: [[f32; 4]; 7] = [[0.0, 0.0, w, 0.0], [w, 0.0, w, h / 2.0], [w, h / 2.0, w, h], [0.0, h, w, h], [0.0, h / 2.0, 0.0, h], [0.0, 0.0, 0.0, h / 2.0], [0.0, h / 2.0, w, h / 2.0]];
    let on: &[usize] = match c { '0' => &[0, 1, 2, 3, 4, 5], '1' => &[1, 2], '2' => &[0, 1, 6, 4, 3], '3' => &[0, 1, 6, 2, 3], '4' => &[5, 6, 1, 2], '5' => &[0, 5, 6, 2, 3], '6' => &[0, 5, 6, 4, 2, 3], '7' => &[0, 1, 2], '8' => &[0, 1, 2, 3, 4, 5, 6], '9' => &[0, 1, 2, 3, 5, 6], _ => &[] };
    for k in on { let s = seg[*k]; pb.move_to(x + s[0], y + s[1]); pb.line_to(x + s[2], y + s[3]); }
}

/// une image : o = l'ouverture (0 fermé, 1 ouvert), le cube ou non, le nombre en bas ; base = où la poser
fn dessiner(pm: &mut Pixmap, o: f32, cube: bool, nombre: &str, base: Transform) {
    let s = 6.0;
    let logo = base.pre_translate(L / 2.0 - 63.0 * s, H * 0.46 - 60.0 * s).pre_scale(s, s);
    let mut violet = Paint::default();
    violet.set_color_rgba8(155, 107, 255, 255);
    violet.anti_alias = true;
    for (d, coin) in BRAS {
        let (ux, uy) = (coin[0] - 63.0, coin[1] - 60.0);
        let n = (ux * ux + uy * uy).sqrt();
        if let Some(p) = chemin(d, ux / n * 20.0 * o, uy / n * 20.0 * o) { pm.fill_path(&p, &violet, FillRule::Winding, logo, None); }
    }
    let mut pale = Paint::default();
    pale.anti_alias = true;
    let trait_ = |w: f32| Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    if cube {
        // le cube : un hexagone et son Y, quatre contours emboîtés, du plus clair au plus pâle
        for (k, f) in [1.0f32, 0.78, 0.56, 0.34].iter().enumerate() {
            let r = 22.0 * f;   /* les pointes (à 20 du centre, sur les diagonales) touchent ses faces : 0,903 × 22 ≈ 20 */
            let mut pb = PathBuilder::new();
            for i in 0..6 { let a = (30.0 + 60.0 * i as f32).to_radians(); let (x, y) = (63.0 + r * a.cos(), 60.0 + r * a.sin()); if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) } }
            pb.close();
            for a in [90.0f32, 210.0, 330.0] { let a = a.to_radians(); pb.move_to(63.0, 60.0); pb.line_to(63.0 + r * a.cos(), 60.0 - r * a.sin()); }
            if let Some(p) = pb.finish() { pale.set_color_rgba8(236, 230, 255, (235 - 45 * k) as u8); pm.stroke_path(&p, &pale, &trait_(0.55 - 0.08 * k as f32), logo, None); }
        }
    }
    // le nombre, en segments
    let h = 70.0;
    let larg = nombre.chars().count() as f32 * (h * 0.5 + h * 0.3) - h * 0.3;
    let mut pb = PathBuilder::new();
    for (i, c) in nombre.chars().enumerate() { chiffre(&mut pb, c, L / 2.0 - larg / 2.0 + i as f32 * h * 0.8, H - 190.0, h); }
    if let Some(p) = pb.finish() { pale.set_color_rgba8(236, 230, 255, 170); pm.stroke_path(&p, &pale, &trait_(3.0), base, None); }
}

fn jpeg(pm: &Pixmap, f: &std::path::Path) -> Result<(), String> {
    let rgb: Vec<u8> = pm.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    jpeg_encoder::Encoder::new_file(f, 92).map_err(|e| e.to_string())?.encode(&rgb, pm.width() as u16, pm.height() as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| e.to_string())
}

/// les images de --depuis à --jusqu (compris) ; rend le nombre d'images écrites
pub fn lancer(depuis: Option<&str>, jusqu: Option<&str>, periode: f32, dans: Option<&str>) -> i32 {
    let fin = jusqu.and_then(lire_date).unwrap_or(jours(2027, 1, 1));
    let debut = depuis.and_then(lire_date).unwrap_or(fin - 21);
    if debut > fin { println!("  ✗ --depuis est après --jusqu"); return 2; }
    let dossier = dans.map(std::path::PathBuf::from).unwrap_or_else(|| crate::conf::home().join("chaoxion").join("insta").join("logo"));
    let _ = std::fs::create_dir_all(&dossier);
    let n = (fin - debut + 1) as usize;
    let fond = Color::from_rgba8(13, 11, 18, 255);
    let cols = n.min(6).max(1);
    let lignes = n.div_ceil(cols);
    let ech = 0.25;
    let Some(mut planche) = Pixmap::new((L * ech) as u32 * cols as u32, (H * ech) as u32 * lignes as u32) else { return 1 };
    planche.fill(fond);
    let mut cal = vec![];
    for k in 0..n {
        let jour = debut + k as i64;
        let reste = fin - jour;
        // ouvert tous les `periode` jours, le dernier jour compris : o = (1 - cos(2π (reste) / periode)) / 2, compté à rebours depuis la fin
        let o = (1.0 - (std::f32::consts::TAU * (reste as f32 / periode) + std::f32::consts::PI).cos()) / 2.0;
        let cube = reste == 0;
        let nombre = if cube { date(fin).0.to_string() } else { reste.to_string() };
        let Some(mut pm) = Pixmap::new(L as u32, H as u32) else { return 1 };
        pm.fill(fond);
        dessiner(&mut pm, o, cube, &nombre, Transform::identity());
        let (a, m, j) = date(jour);
        let nom = format!("logo-{a:04}-{m:02}-{j:02}.jpg");
        if let Err(e) = jpeg(&pm, &dossier.join(&nom)) { println!("  ✗ {nom} : {e}"); return 1; }
        let (cx, cy) = ((k % cols) as f32 * L * ech, (k / cols) as f32 * H * ech);
        dessiner(&mut planche, o, cube, &nombre, Transform::from_translate(cx, cy).pre_scale(ech, ech));
        cal.push(serde_json::json!({ "jour": format!("{a:04}-{m:02}-{j:02}"), "image": nom, "ouverture": (o * 100.0).round() / 100.0, "cube": cube, "reste": reste }));
    }
    let _ = jpeg(&planche, &dossier.join("planche.jpg"));
    let _ = std::fs::write(dossier.join("calendrier.json"), serde_json::to_string_pretty(&serde_json::json!({ "periode": periode, "images": cal })).unwrap_or_default());
    println!("  ✓ {n} images dans {} (et planche.jpg, calendrier.json)", dossier.display());
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn les_dates() {
        assert_eq!(jours(1970, 1, 1), 0);
        assert_eq!(jours(2027, 1, 1) - jours(2026, 12, 11), 21);
        assert_eq!(date(jours(2026, 12, 31)), (2026, 12, 31));
        assert_eq!(date(jours(2024, 2, 29)), (2024, 2, 29));
    }
    #[test]
    fn le_logo_se_lit() { for (d, _) in BRAS { assert!(chemin(d, 0.0, 0.0).is_some()); } }
}
