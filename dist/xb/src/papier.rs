//! xb papier (07.12.2026). RS-7 : « le papier Xerboxion, c'est le xerboxion ; c'est le code source que tu mets dans tes machines : dans tes
//! machines il y a toujours le papier, et tu peux l'améliorer, le modifier constamment, partout où tu vas : c'est un truc de xeroction ».
//! Le papier voyage DANS xb (sa dernière version publiée) et se pose dans <xerboxion>/papier/xerboxion.md. Une copie modifiée ici n'est
//! jamais écrasée : la version de xb arrive à côté (xerboxion.nouveau.md) et on fusionne.
//!   xb papier                le plan (les chapitres)        xb papier lire <n° ou mot>   un chapitre
//!   xb papier ouvrir         l'écrire (l'éditeur d'ici)     xb papier chemin             où il est

use crate::{conf, term};
use sha2::{Digest, Sha256};

const PAPIER: &str = include_str!("../../../papier/xerboxion.md");

fn empreinte(t: &str) -> String {
    Sha256::digest(t.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Le papier sur cette machine : posé s'il manque, mis à jour s'il n'a pas été touché, laissé tel quel sinon.
pub fn assurer() -> std::path::PathBuf {
    let d = conf::home().join("papier");
    let _ = std::fs::create_dir_all(&d);
    let f = d.join("xerboxion.md");
    let base = d.join(".xb-base");
    let ici = std::fs::read_to_string(&f).ok();
    let base_e = std::fs::read_to_string(&base).unwrap_or_default();
    match ici {
        None => {
            let _ = std::fs::write(&f, PAPIER);
            let _ = std::fs::write(&base, empreinte(PAPIER));
        }
        Some(t) if empreinte(&t) == base_e && base_e != empreinte(PAPIER) => {
            let _ = std::fs::write(&f, PAPIER);
            let _ = std::fs::write(&base, empreinte(PAPIER));
        }
        Some(t) if empreinte(&t) != base_e && base_e != empreinte(PAPIER) && t != PAPIER => {
            let _ = std::fs::write(d.join("xerboxion.nouveau.md"), PAPIER);
        }
        _ => {}
    }
    f
}

fn chapitres(t: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![];
    for l in t.lines() {
        if let Some(h) = l.strip_prefix("## ") {
            v.push((h.to_string(), String::new()));
        } else if let Some(c) = v.last_mut() {
            c.1.push_str(l);
            c.1.push('\n');
        }
    }
    v
}

pub fn lancer(args: &[String]) -> i32 {
    let f = assurer();
    let t = std::fs::read_to_string(&f).unwrap_or_default();
    match args.first().map(|s| s.as_str()) {
        Some("chemin") => {
            println!("{}", f.display());
            0
        }
        Some("ouvrir" | "ecrire" | "écrire") => {
            let st = if cfg!(windows) {
                std::process::Command::new("notepad").arg(&f).status()
            } else {
                let ed = std::env::var("EDITOR").unwrap_or_else(|_| "nano".into());
                std::process::Command::new(ed).arg(&f).status()
            };
            if st.map(|s| s.success()).unwrap_or(false) { 0 } else { println!("  ✗ pas d'éditeur ; le fichier : {}", f.display()); 1 }
        }
        Some("lire") => {
            let q = args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
            for (h, c) in chapitres(&t) {
                if h.to_lowercase().starts_with(&q) || h.to_lowercase().contains(&q) {
                    println!();
                    println!("  {} {h}", term::cyan("◇"));
                    for l in c.lines() {
                        println!("  {l}");
                    }
                    return 0;
                }
            }
            println!("  ✗ pas de chapitre « {q} » (xb papier pour le plan)");
            1
        }
        _ => {
            println!();
            println!("  {} le papier Xerboxion · {}", term::cyan("◈"), f.display());
            for (h, _) in chapitres(&t) {
                println!("    {h}");
            }
            if f.with_file_name("xerboxion.nouveau.md").is_file() {
                println!("  {} une version plus récente est arrivée à côté (xerboxion.nouveau.md) : ta copie est modifiée, fusionne-les", term::jaune("◇"));
            }
            println!("    {}", term::pale("xb papier lire <n° ou mot> · xb papier ouvrir · la playlist en lisant : xb musique"));
            0
        }
    }
}
