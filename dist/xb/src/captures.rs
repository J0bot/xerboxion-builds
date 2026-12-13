//! xb captures (07.12.2026). RS-7 : « xb captures desktop : toutes les captures qui ont la taille desktop, et me balader dans le temps ;
//! uniquement les captures, mais toutes celles de l'ordinateur, et du boxion si t'es co en xeroction, et surtout le chaoxion ».
//!
//!   xb captures [desktop|phone|tout] [--jour 2026-12-07] [--ouvrir N]
//! Les lieux : les captures du système (Images/Screenshots, Bureau, Téléchargements, Videos/Captures), celles de xb labo
//! (<xerboxion>/captures), le chaoxion répliqué (<xerboxion>/chaoxion : xb chaoxion repliquer le met à jour) et les boxions répliqués
//! (<xerboxion>/boxions). Une capture = une image PNG/JPEG/WebP ; desktop = en paysage, 1280 px de large au moins ; phone = en portrait.
//! La taille se lit dans l'en-tête du fichier (rien n'est décodé). Le temps : jour par jour, le plus récent en bas ; --jour pour un jour,
//! --ouvrir N pour ouvrir la N-ième (la visionneuse du système).

use crate::{conf, term};
use std::io::Read;
use std::path::{Path, PathBuf};

fn taille(f: &Path) -> Option<(u32, u32)> {
    let mut o = std::fs::File::open(f).ok()?;
    let mut h = vec![0u8; 64 * 1024];
    let n = o.read(&mut h).ok()?;
    let h = &h[..n];
    if h.starts_with(b"\x89PNG") && n >= 24 {
        return Some((u32::from_be_bytes(h[16..20].try_into().ok()?), u32::from_be_bytes(h[20..24].try_into().ok()?)));
    }
    if h.starts_with(b"RIFF") && h.get(8..12) == Some(b"WEBP") && n >= 30 {
        return match &h[12..16] {
            b"VP8X" => Some((1 + u32::from_le_bytes([h[24], h[25], h[26], 0]), 1 + u32::from_le_bytes([h[27], h[28], h[29], 0]))),
            b"VP8 " => Some((u16::from_le_bytes([h[26], h[27]]) as u32 & 0x3fff, u16::from_le_bytes([h[28], h[29]]) as u32 & 0x3fff)),
            b"VP8L" => {
                let b = u32::from_le_bytes([h[21], h[22], h[23], h[24]]);
                Some(((b & 0x3fff) + 1, ((b >> 14) & 0x3fff) + 1))
            }
            _ => None,
        };
    }
    if h.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < n {
            if h[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = h[i + 1];
            let l = u16::from_be_bytes([h[i + 2], h[i + 3]]) as usize;
            if (0xC0..=0xCF).contains(&m) && m != 0xC4 && m != 0xC8 && m != 0xCC {
                return Some((u16::from_be_bytes([h[i + 7], h[i + 8]]) as u32, u16::from_be_bytes([h[i + 5], h[i + 6]]) as u32));
            }
            i += 2 + l;
        }
    }
    None
}

fn lieux() -> Vec<(String, PathBuf)> {
    let h = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    let x = conf::home();
    let mut v = vec![];
    for (n, d) in [
        ("captures", h.join("Pictures").join("Screenshots")),
        ("captures", h.join("Images").join("Captures d’écran")),
        ("captures", h.join("Images").join("Screenshots")),
        ("captures", h.join("Videos").join("Captures")),
        ("bureau", h.join("Desktop")),
        ("bureau", h.join("Bureau")),
        ("téléchargements", h.join("Downloads")),
        ("téléchargements", h.join("Téléchargements")),
        ("xb labo", x.join("captures")),
        ("chaoxion", x.join("chaoxion")),
        ("boxion", x.join("boxions")),
    ] {
        if d.is_dir() && !v.iter().any(|(_, e): &(String, PathBuf)| e == &d) {
            v.push((n.to_string(), d));
        }
    }
    v
}

fn parcourir(d: &Path, prof: u32, out: &mut Vec<PathBuf>) {
    if prof > 8 {
        return;
    }
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            if !p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(true) {
                parcourir(&p, prof + 1, out);
            }
        } else if p.extension().map(|x| matches!(x.to_string_lossy().to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp")).unwrap_or(false) {
            out.push(p);
        }
    }
}

pub fn lancer(sorte: &str, jour: Option<&str>, ouvrir: Option<usize>) -> i32 {
    let mut v: Vec<(i64, String, PathBuf, u32, u32)> = vec![];
    for (lieu, d) in lieux() {
        let mut f = vec![];
        parcourir(&d, 0, &mut f);
        for p in f {
            let Some((w, h)) = taille(&p) else { continue };
            let garde = match sorte {
                "phone" | "telephone" | "téléphone" => h > w && h >= 1000,
                "tout" => w >= 600 || h >= 600,
                _ => w >= 1280 && w > h && (w as f32 / h as f32) < 2.6,
            };
            if !garde {
                continue;
            }
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            v.push((t, lieu.clone(), p, w, h));
        }
    }
    v.sort_by_key(|x| x.0);
    let jour_de = |t: i64| conf::iso((t + 3600) as u64).chars().take(10).collect::<String>();
    if let Some(j) = jour {
        v.retain(|x| jour_de(x.0) == j);
    }
    if let Some(n) = ouvrir {
        let Some(x) = v.get(n.saturating_sub(1)) else {
            println!("  ✗ pas de capture n° {n} (il y en a {})", v.len());
            return 1;
        };
        let f = x.2.to_string_lossy().to_string();
        let _ = if cfg!(windows) { std::process::Command::new("cmd").args(["/C", "start", "", &f]).spawn() } else { std::process::Command::new("xdg-open").arg(&f).spawn() };
        println!("  ◫ {f}");
        return 0;
    }
    if v.is_empty() {
        println!("  ◌ aucune capture {sorte} ici ({} lieux regardés ; le chaoxion : xb chaoxion repliquer)", lieux().len());
        return 0;
    }
    let mut jour_courant = String::new();
    for (i, (t, lieu, p, w, h)) in v.iter().enumerate() {
        let j = jour_de(*t);
        if j != jour_courant {
            println!();
            println!("  {} {j}", term::cyan("◇"));
            jour_courant = j;
        }
        let heure: String = conf::iso((*t + 3600) as u64).chars().skip(11).take(5).collect();
        println!("  {:>4}  {heure}  {:<15} {w}×{h}  {}", i + 1, lieu, term::pale(&p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()));
    }
    let jours: std::collections::BTreeSet<String> = v.iter().map(|x| jour_de(x.0)).collect();
    println!();
    println!("  {} {} captures {sorte} sur {} jours · xb captures {sorte} --jour <date> · --ouvrir <n°>", term::vert("◈"), v.len(), jours.len());
    0
}
