//! Le standard des plugions de xb (07.12.2026). RS-7 : « définir le standard de plugions pour xb, faire les bions de base, et ensuite
//! tout se plug and play automatiquement ; on checke ce qui casse et on répare ; au bout d'assez de scripts on trouve le pattern et on en
//! fait un bion : c'est le jeu du xion ».
//!
//! Un plugion = un dossier <xerboxion>/plugions/<nom>/ avec un plugion.json :
//!   { "nom": "kion", "mots": ["kion", "drone"], "aide": "les véhicules : xb kion drone", "lancer": ["sh", "kion.sh"] }
//! (lancer : le programme et ses arguments, lancé DANS ce dossier, avec les arguments de l'utilisateur à la suite ; sous Windows,
//! "lancer_windows" s'il existe). xb <mot> … → le plugion dont « mots » contient ce mot, avant le xb JS et avant le souhait.
//!   xb plugion                 les plugions branchés ici
//!   xb plugion new <nom>       un plugion vide (plugion.json + un script qui affiche ses arguments) : le point de départ
//!   xb plugion de-souhait      un plugion vide par souhait (etat/souhaits.tsv) : chaque mot tapé devient une prise à remplir
//! Pas de réseau, rien d'installé ailleurs : un dossier, un fichier. Le partager : xb chaoxion (plugions/<nom>), puis xb chaoxion prendre.

use crate::{conf, term};
use serde_json::Value;
use std::path::PathBuf;

fn racine() -> PathBuf {
    conf::home().join("plugions")
}

pub fn tous() -> Vec<(PathBuf, Value)> {
    let mut v = vec![];
    for e in std::fs::read_dir(racine()).into_iter().flatten().flatten() {
        let f = e.path().join("plugion.json");
        if let Some(j) = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            v.push((e.path(), j));
        }
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// Le plugion qui répond à ce mot, lancé ; None si aucun.
pub fn essayer(args: &[String]) -> Option<i32> {
    let mot = args.first()?;
    let (dir, j) = tous().into_iter().find(|(_, j)| j["mots"].as_array().map(|a| a.iter().any(|m| m.as_str() == Some(mot.as_str()))).unwrap_or(false))?;
    let l = if cfg!(windows) && j["lancer_windows"].is_array() { &j["lancer_windows"] } else { &j["lancer"] };
    let l: Vec<String> = l.as_array()?.iter().filter_map(|x| x.as_str().map(String::from)).collect();
    let (prog, reste) = l.split_first()?;
    let st = std::process::Command::new(prog).args(reste).args(&args[1..]).current_dir(&dir).env("XB_PLUGION", &dir).status();
    Some(match st {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            println!("  ✗ le plugion {} ne se lance pas ({prog} : {e}) : {}", dir.display(), dir.join("plugion.json").display());
            127
        }
    })
}

fn creer(nom: &str, mots: &[String], aide: &str) -> bool {
    let nom: String = nom.chars().filter(|c| c.is_alphanumeric() || *c == '-').collect::<String>().to_lowercase();
    if nom.is_empty() {
        return false;
    }
    let d = racine().join(&nom);
    if d.join("plugion.json").is_file() {
        return false;
    }
    let _ = std::fs::create_dir_all(&d);
    let j = serde_json::json!({
        "nom": nom, "mots": mots, "aide": aide,
        "lancer": ["sh", "plugion.sh"], "lancer_windows": ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "plugion.ps1"]
    });
    let _ = std::fs::write(d.join("plugion.json"), serde_json::to_string_pretty(&j).unwrap_or_default());
    let _ = std::fs::write(d.join("plugion.sh"), format!("#!/bin/sh\n# le plugion {nom} : à remplir ({aide})\necho \"◇ plugion {nom} : $*\"\n"));
    let _ = std::fs::write(d.join("plugion.ps1"), format!("# le plugion {nom} : à remplir ({aide})\nWrite-Output \"◇ plugion {nom} : $args\"\n"));
    true
}

pub fn lancer(args: &[String]) -> i32 {
    match args.first().map(|s| s.as_str()) {
        Some("new" | "nouveau") => {
            let Some(nom) = args.get(1) else {
                println!("  ✗ xb plugion new <nom> [mots…]");
                return 1;
            };
            let mots: Vec<String> = if args.len() > 2 { args[2..].to_vec() } else { vec![nom.clone()] };
            if creer(nom, &mots, "") {
                println!("  {} {} : plugion.json, plugion.sh, plugion.ps1 · essaie : xb {}", term::vert("✓"), racine().join(nom).display(), mots[0]);
                0
            } else {
                println!("  ✗ {nom} existe déjà (ou nom vide)");
                1
            }
        }
        Some("de-souhait" | "souhaits") => {
            let t = std::fs::read_to_string(conf::home().join("etat").join("souhaits.tsv")).unwrap_or_default();
            let mut n = 0;
            for l in t.lines() {
                let ligne = l.split_once('\t').map(|x| x.1).unwrap_or(l);
                let Some(mot) = ligne.split_whitespace().next() else { continue };
                if creer(mot, &[mot.to_string()], &format!("souhaité : xb {ligne}")) {
                    n += 1;
                    println!("    ▸ {mot}");
                }
            }
            println!("  {} {n} plugion(s) vides, à remplir, dans {}", term::vert("✓"), racine().display());
            0
        }
        _ => {
            let v = tous();
            if v.is_empty() {
                println!("  ◌ aucun plugion ici ({}) : xb plugion new <nom>, ou xb plugion de-souhait", racine().display());
                return 0;
            }
            for (d, j) in v {
                let mots: Vec<&str> = j["mots"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
                println!("  ◈ {:<14} xb {:<20} {}", d.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(), mots.join(" | "), term::pale(j["aide"].as_str().unwrap_or("")));
            }
            0
        }
    }
}
