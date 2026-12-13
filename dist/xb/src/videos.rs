//! ▶ xb videos (11.12.2026). RS-7 : « déjà commencer par avoir un portail dans ma chambre dans le passé, grâce à toutes les vidéos que
//! j'ai faites » ; « des téraoctets de vidéos, il va falloir pouvoir analyser l'entièreté ». Le premier pas : savoir où sont toutes les
//! vidéos et quand elles ont été filmées, sans les décoder ni rien installer : la date et la durée écrites dans le fichier (la boîte
//! « mvhd » du MP4 / MOV), sa taille, sa résolution (« tkhd »), et la date du disque (certaines caméras ont une horloge fausse : on garde
//! les deux). L'index reste sur la machine : <xerboxion>/videos/index-<machine>.jsonl.
//!   xb videos indexer <dossier>… [--json]   parcourt (récursif), écrit l'index, résume (combien, quelle taille, de quand à quand, par mois)
use crate::{conf, term};
use std::io::{Read, Seek, SeekFrom};

const EXT: [&str; 6] = ["mp4", "mov", "m4v", "lrv", "3gp", "mkv"];

fn u32_be(b: &[u8]) -> u32 { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }
fn u64_be(b: &[u8]) -> u64 { u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) }

/// les boîtes d'un intervalle du fichier : (type, début du contenu, fin)
fn boites(f: &mut std::fs::File, debut: u64, fin: u64) -> Vec<([u8; 4], u64, u64)> {
    let mut v = vec![];
    let mut p = debut;
    while p + 8 <= fin && v.len() < 4096 {
        if f.seek(SeekFrom::Start(p)).is_err() { break; }
        let mut h = [0u8; 16];
        if f.read_exact(&mut h[..8]).is_err() { break; }
        let mut taille = u32_be(&h[..4]) as u64;
        let t = [h[4], h[5], h[6], h[7]];
        let mut entete = 8;
        if taille == 1 { if f.read_exact(&mut h[8..16]).is_err() { break; } taille = u64_be(&h[8..16]); entete = 16; }
        if taille == 0 { taille = fin - p; }
        if taille < entete { break; }
        v.push((t, p + entete, (p + taille).min(fin)));
        p += taille;
    }
    v
}

fn lire(f: &mut std::fs::File, a: u64, n: usize) -> Option<Vec<u8>> { let mut b = vec![0u8; n]; f.seek(SeekFrom::Start(a)).ok()?; f.read_exact(&mut b).ok()?; Some(b) }

/// (date en secondes depuis 1970, durée en s, largeur, hauteur) d'un MP4 / MOV
pub fn entete(chemin: &std::path::Path) -> Option<(Option<i64>, Option<f64>, u32, u32)> {
    let mut f = std::fs::File::open(chemin).ok()?;
    let fin = f.metadata().ok()?.len();
    let moov = boites(&mut f, 0, fin).into_iter().find(|b| &b.0 == b"moov")?;
    let (mut date, mut duree, mut l, mut h) = (None, None, 0u32, 0u32);
    for (t, a, z) in boites(&mut f, moov.1, moov.2) {
        if &t == b"mvhd" {
            let b = lire(&mut f, a, 32.min((z - a) as usize))?;
            let (cree, echelle, d) = if b[0] == 1 { (u64_be(&b[4..12]), u32_be(&b[20..24]) as u64, u64_be(&b[24..32])) } else { (u32_be(&b[4..8]) as u64, u32_be(&b[12..16]) as u64, u32_be(&b[16..20]) as u64) };
            if cree > 2_082_844_800 { date = Some(cree as i64 - 2_082_844_800); }
            if echelle > 0 { duree = Some(d as f64 / echelle as f64); }
        }
        if &t == b"trak" && l == 0 {
            if let Some(k) = boites(&mut f, a, z).into_iter().find(|b| &b.0 == b"tkhd") {
                let n = (k.2 - k.1) as usize;
                if n >= 8 { if let Some(b) = lire(&mut f, k.2 - 8, 8) { let (w, hh) = (u32_be(&b[..4]) >> 16, u32_be(&b[4..8]) >> 16); if w > 0 && hh > 0 { l = w; h = hh; } } }
            }
        }
    }
    Some((date, duree, l, h))
}

fn iso(s: i64) -> String {
    let (j, r) = (s.div_euclid(86400), s.rem_euclid(86400));
    // jours depuis 1970 → (année, mois, jour) (l'algorithme civil de H. Hinnant)
    let z = j + 719_468; let era = z.div_euclid(146_097); let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; let y = yoe + era * 400; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153; let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y + i64::from(m <= 2), m, d, r / 3600, r / 60 % 60, r % 60)
}

pub fn lancer(args: &[String], json_out: bool) -> i32 {
    let dossiers: Vec<std::path::PathBuf> = args.iter().filter(|a| !a.starts_with("--")).map(std::path::PathBuf::from).collect();
    if dossiers.is_empty() { println!("  xb videos indexer <dossier>… (ex. Y:\\ ou D:\\GoPro) : la date, la durée, la taille de chaque vidéo, sans la décoder"); return 1; }
    let machine = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "machine".into());
    let d = conf::home().join("videos");
    let _ = std::fs::create_dir_all(&d);
    let sortie = d.join(format!("index-{}.jsonl", machine.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>()));
    let att = term::Attente::new("je parcours les dossiers…");
    let (mut n, mut octets, mut secondes) = (0u64, 0u64, 0f64);
    let mut mois: std::collections::BTreeMap<String, (u64, f64)> = Default::default();
    let (mut premiere, mut derniere) = (i64::MAX, i64::MIN);
    let mut lignes = String::new();
    let mut pile = dossiers.clone();
    while let Some(p) = pile.pop() {
        let Ok(rd) = std::fs::read_dir(&p) else { continue };
        for e in rd.flatten() {
            let q = e.path();
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() { if !e.file_name().to_string_lossy().starts_with('$') { pile.push(q); } continue; }
            let ext = q.extension().and_then(|x| x.to_str()).map(|x| x.to_lowercase()).unwrap_or_default();
            if !EXT.contains(&ext.as_str()) { continue; }
            let modifie = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
            let (date, duree, l, h) = entete(&q).unwrap_or((None, None, 0, 0));
            let quand = date.or(modifie).unwrap_or(0);
            n += 1; octets += md.len(); secondes += duree.unwrap_or(0.0);
            if quand > 0 { premiere = premiere.min(quand); derniere = derniere.max(quand); let e = mois.entry(iso(quand)[..7].to_string()).or_default(); e.0 += 1; e.1 += duree.unwrap_or(0.0); }
            lignes += &format!("{}\n", serde_json::json!({ "chemin": q.display().to_string(), "octets": md.len(), "date": date.map(iso), "date_disque": modifie.map(iso), "duree_s": duree.map(|x| (x * 10.0).round() / 10.0), "l": l, "h": h }));
        }
    }
    drop(att);
    if std::fs::write(&sortie, &lignes).is_err() { println!("  ✗ {}", sortie.display()); return 1; }
    if json_out { println!("{}", serde_json::json!({ "videos": n, "octets": octets, "heures": secondes / 3600.0, "index": sortie.display().to_string() })); return 0; }
    println!("  {} {n} vidéos · {:.1} Go · {:.1} h · {}", term::vert("▶"), octets as f64 / 1e9, secondes / 3600.0, if n > 0 && premiere < i64::MAX { format!("du {} au {}", &iso(premiere)[..10], &iso(derniere)[..10]) } else { String::new() });
    for (m, (k, s)) in &mois { println!("    {m}  {:>5} vidéos  {:>6.1} h  {}", k, s / 3600.0, "▮".repeat(((s / 3600.0).sqrt() * 3.0).min(60.0) as usize)); }
    println!("    {}", term::pale(&format!("l'index : {} (il reste sur cette machine)", sortie.display())));
    0
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_date_civile() { assert_eq!(super::iso(0), "1970-01-01T00:00:00Z"); assert_eq!(super::iso(1_797_000_000), "2026-12-11T14:40:00Z"); }
}
