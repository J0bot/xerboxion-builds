//! xb installer <composant> (07.12.2026). RS-7 : « soit juste installer xb, soit chaque truc individuellement ; mais le but c'est
//! d'installer xb et d'installer le reste depuis xb directement ».
//!
//! La source unique : le manifeste du labo, /downloads/xb-rust/manifeste.json (le même que lit le catalogue du ploxion installer) :
//!   { "v": 1, "composants": { "<nom>": { "titre", "binaire", "plateformes": { "<os-arch>": { "fichier", "sha256", "taille", "build" } } } } }
//! Chaque binaire est vérifié (sha256) puis posé dans <xerboxion>/natif/bin/ (là où xb labo, xb natif et xb xer les cherchent).

use crate::{conf, term};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;

pub fn plateforme() -> String {
    let os = match std::env::consts::OS { "macos" => "macos", o => o };
    format!("{os}-{}", std::env::consts::ARCH)
}

fn lire(url: &str, max: u64) -> Result<Vec<u8>, String> {
    // Sécu (n1, 07.12) : un binaire ne vient jamais d'une adresse http distante (MITM → code exécuté).
    if !crate::conf::url_sure(url) {
        return Err(format!("{url} : refusé (https obligatoire pour un téléchargement)"));
    }
    let r = ureq::get(url).timeout(std::time::Duration::from_secs(600)).call().map_err(|e| format!("{url} : {e}"))?;
    let mut v = vec![];
    r.into_reader().take(max).read_to_end(&mut v).map_err(|e| e.to_string())?;
    Ok(v)
}

fn fichier_sur(f: &str) -> bool {
    f.starts_with("/downloads/") && !f.contains("..") && !f.contains("//") && !f.contains('@') && !f.contains('\\')
        && f.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
}

fn nom_simple(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn manifeste() -> Result<(String, Value), String> {
    let base = conf::url(&conf::lire());
    let b = lire(&format!("{base}/downloads/xb-rust/manifeste.json"), 1 << 20)?;
    let v: Value = serde_json::from_slice(&b).map_err(|e| format!("manifeste illisible : {e}"))?;
    Ok((base, v))
}

pub fn liste() -> i32 {
    let (_, m) = match manifeste() {
        Ok(x) => x,
        Err(e) => crate::sortie::stop(&e),
    };
    let p = plateforme();
    println!("  {} ce que xb sait installer ici ({p}) :", term::cyan("⇩"));
    if let Some(Value::Object(c)) = m.get("composants") {
        for (nom, x) in c {
            let ici = x["plateformes"].get(&p).is_some();
            let bin = conf::home().join("natif").join("bin").join(format!("{}{}", x["binaire"].as_str().unwrap_or(nom), std::env::consts::EXE_SUFFIX));
            let etat = if bin.is_file() { term::vert("✓ installé") } else if ici { term::pale("◌ xb installer ") + nom } else { term::pale("— pas encore pour cette machine") };
            println!("    {:<8} {:<34} {}", nom, x["titre"].as_str().unwrap_or(""), etat);
        }
    }
    0
}

pub fn installer(quoi: &str) -> i32 {
    let (base, m) = match manifeste() {
        Ok(x) => x,
        Err(e) => crate::sortie::stop(&e),
    };
    let p = plateforme();
    let noms: Vec<String> = if quoi == "tout" {
        m["composants"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
    } else {
        vec![quoi.to_string()]
    };
    let mut code = 0;
    for nom in noms {
        let Some(x) = m["composants"].get(&nom) else {
            println!("  ✗ {nom} : inconnu (xb installer liste)");
            code = 1;
            continue;
        };
        let Some(f) = x["plateformes"].get(&p) else {
            println!("  — {nom} : pas encore construit pour {p}");
            continue;
        };
        let fichier = f["fichier"].as_str().unwrap_or("");
        // Sécu (n1, 07.12) : le manifeste ne choisit ni un autre hôte (« @autre.hote/x ») ni où écrire
        // (« ../../.bashrc ») : fichier sous /downloads/, binaire = un nom simple.
        if !fichier_sur(fichier) {
            println!("  ✗ {nom} : fichier « {fichier} » refusé (il doit être sous /downloads/)");
            code = 1;
            continue;
        }
        let binaire = x["binaire"].as_str().unwrap_or(&nom).to_string();
        if !nom_simple(&binaire) {
            println!("  ✗ {nom} : nom de binaire « {binaire} » refusé");
            code = 1;
            continue;
        }
        let attendu = f["sha256"].as_str().unwrap_or("").to_lowercase();
        let bin = conf::home().join("natif").join("bin");
        let _ = std::fs::create_dir_all(&bin);
        let cible = bin.join(format!("{}{}", binaire, std::env::consts::EXE_SUFFIX));
        if std::fs::read(&cible).map(|b| format!("{:x}", Sha256::digest(&b)) == attendu).unwrap_or(false) {
            println!("  ✓ {nom} : déjà à jour ({})", cible.display());
            continue;
        }
        println!("  ◌ {nom} : {} …", x["titre"].as_str().unwrap_or(""));
        let b = match lire(&format!("{base}{fichier}"), 512 << 20) {
            Ok(b) => b,
            Err(e) => {
                println!("  ✗ {nom} : {e}");
                code = 1;
                continue;
            }
        };
        if format!("{:x}", Sha256::digest(&b)) != attendu {
            println!("  ✗ {nom} : empreinte fausse, rien n'est posé");
            code = 1;
            continue;
        }
        if cfg!(windows) && cible.is_file() {
            let _ = std::fs::remove_file(cible.with_extension("ancien"));
            let _ = std::fs::rename(&cible, cible.with_extension("ancien"));
        }
        if let Err(e) = std::fs::write(&cible, &b) {
            println!("  ✗ {nom} : {} : {e}", cible.display());
            code = 1;
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&cible, std::fs::Permissions::from_mode(0o755));
        }
        println!("  ✓ {nom} : {} ({}, build {})", cible.display(), &attendu[..16.min(attendu.len())], f["build"].as_str().unwrap_or("?"));
    }
    code
}
