//! xb lock (07.12.2026). RS-7 : « xb lock avec un mot de passe temporaire ». Sur une machine partagée (le PC du MakeLab), xb se verrouille :
//! plus aucune commande tant qu'on ne donne pas le mot de passe choisi au moment du verrou. Le mot de passe n'est gardé nulle part en clair :
//! seulement un sel et une empreinte (SHA-256 répété 200 000 fois) dans etat/verrou.json ; il ne sert que pour ce verrou.
//!   xb lock [--duree 2h]     choisir le mot de passe (deux fois), et verrouiller ; --duree : passé ce temps, le verrou déconnecte
//!                            la machine (xb deco) au lieu de seulement attendre
//!   xb unlock                le mot de passe, et xb revient ; 5 erreurs : xb deco (les jetons effacés), le verrou levé
//!   xb lock usb              (07.12, RS-7 : « utiliser la clé USB pour unlock ; en mode lock, dès que tu mets la clé, un prompt s'affiche
//!                            et tu marques OK ») : un jeton aléatoire posé sur la clé xerboxion (<clé>/xerboxion/verrou.id), son
//!                            empreinte gardée ici ; xb attend, et quand la clé revient : « OK pour déverrouiller ? »
//!   xb unlock usb            la clé branchée suffit (si c'est elle)
//! Pour ce qui doit vraiment être chiffré : le mot de passe de la clé GPG (xb usb, le coffre).
//! xb labo se ferme au verrou (comme xb deco).

use crate::{conf, term};
use sha2::{Digest, Sha256};

fn fichier() -> std::path::PathBuf {
    conf::home().join("etat").join("verrou.json")
}

fn empreinte(sel: &str, mdp: &str) -> String {
    let mut h: [u8; 32] = Sha256::digest(format!("{sel}:{mdp}").as_bytes()).into();
    for _ in 0..200_000 {
        h = Sha256::digest(h).into();
    }
    h.iter().map(|b| format!("{b:02x}")).collect()
}

fn maintenant() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn duree(s: &str) -> Option<u64> {
    let (n, u) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()));
    let n: u64 = n.parse().ok()?;
    Some(match u {
        "m" | "min" => n * 60,
        "h" | "" => n * 3600,
        "j" | "d" => n * 86400,
        _ => return None,
    })
}

fn fermer_labo() {
    let _ = if cfg!(windows) {
        std::process::Command::new("taskkill").args(["/IM", "xer-natif.exe", "/F"]).output()
    } else {
        std::process::Command::new("pkill").args(["-x", "xer-natif"]).output()
    };
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// La clé USB qui porte ce verrou (son jeton correspond à l'empreinte), s'il y en a une branchée.
fn cle_du_verrou(v: &serde_json::Value) -> Option<std::path::PathBuf> {
    let e = v["usb"].as_str()?;
    crate::usb::cles().into_iter().find(|c| {
        std::fs::read_to_string(c.join("xerboxion").join("verrou.id")).map(|t| hex(&Sha256::digest(t.trim().as_bytes())) == e).unwrap_or(false)
    })
}

pub fn verrouiller_usb(d: Option<&str>) -> i32 {
    if fichier().is_file() {
        println!("  ◌ xb est déjà verrouillé (xb unlock usb)");
        return 1;
    }
    let Some(cle) = crate::usb::cles().into_iter().next() else {
        println!("  ✗ pas de clé xerboxion branchée (une clé avec un dossier xerboxion à sa racine : xb usb)");
        return 1;
    };
    let mut j = [0u8; 32];
    let _ = getrandom::getrandom(&mut j);
    let jeton = hex(&j);
    if std::fs::write(cle.join("xerboxion").join("verrou.id"), &jeton).is_err() {
        println!("  ✗ la clé {} n'accepte pas l'écriture", cle.display());
        return 1;
    }
    let jusqu = d.and_then(duree).map(|s| maintenant() + s);
    let v = serde_json::json!({ "usb": hex(&Sha256::digest(jeton.as_bytes())), "depuis": maintenant(), "jusqu": jusqu, "erreurs": 0 });
    let _ = std::fs::create_dir_all(fichier().parent().unwrap());
    let _ = std::fs::write(fichier(), v.to_string());
    fermer_labo();
    println!("  {} xb verrouillé par la clé {} : retire-la ; elle seule le rouvre", term::vert("⚿"), cle.display());
    // la clé encore là : on attend qu'elle parte, puis qu'elle revienne
    let interactif = crate::term::interactif();
    if !interactif {
        return 0;
    }
    while cle_du_verrou(&v).is_some() {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    println!("  ⚿ verrouillé · la clé rouvre (ou xb unlock usb)");
    loop {
        if !fichier().is_file() {
            return 0;
        }
        if let Some(c) = cle_du_verrou(&v) {
            print!("  ⚿ la clé {} est là : OK pour déverrouiller ? [o/N] ", c.display());
            use std::io::Write;
            let _ = std::io::stdout().flush();
            let mut r = String::new();
            let _ = std::io::stdin().read_line(&mut r);
            if matches!(r.trim().to_lowercase().as_str(), "o" | "oui" | "ok" | "y" | "yes") {
                let _ = std::fs::remove_file(fichier());
                println!("  {} xb déverrouillé", term::vert("✓"));
                return 0;
            }
            while cle_du_verrou(&v).is_some() {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

pub fn verrouiller(d: Option<&str>) -> i32 {
    if fichier().is_file() {
        println!("  ◌ xb est déjà verrouillé (xb unlock)");
        return 1;
    }
    let jusqu = match d {
        Some(x) => match duree(x) {
            Some(s) => Some(maintenant() + s),
            None => {
                println!("  ✗ --duree 30m, 2h, 1j");
                return 1;
            }
        },
        None => None,
    };
    let Ok(a) = rpassword::prompt_password("  mot de passe temporaire : ") else { return 1 };
    if a.chars().count() < 4 {
        println!("  ✗ 4 caractères au moins");
        return 1;
    }
    let Ok(b) = rpassword::prompt_password("  encore une fois : ") else { return 1 };
    if a != b {
        println!("  ✗ les deux ne sont pas pareils : rien n'est verrouillé");
        return 1;
    }
    let mut sel = [0u8; 16];
    let _ = getrandom::getrandom(&mut sel);
    let sel: String = sel.iter().map(|b| format!("{b:02x}")).collect();
    let v = serde_json::json!({ "sel": sel, "empreinte": empreinte(&sel, &a), "depuis": maintenant(), "jusqu": jusqu, "erreurs": 0 });
    let _ = std::fs::create_dir_all(fichier().parent().unwrap());
    let _ = std::fs::write(fichier(), v.to_string());
    fermer_labo();
    println!("  {} xb verrouillé{} : xb unlock", term::vert("⚿"), jusqu.map(|_| format!(" ({} ; passé ce temps, la machine se déconnecte)", d.unwrap_or(""))).unwrap_or_default());
    0
}

/// Avant toute commande : verrouillé ? alors rien ne passe (sauf unlock). Rend Some(code) si la commande est arrêtée.
pub fn garde(cmd: &str) -> Option<i32> {
    let t = std::fs::read_to_string(fichier()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).ok()?;
    if let Some(j) = v["jusqu"].as_u64() {
        if maintenant() > j {
            println!("  ⚿ le verrou a expiré : la machine se déconnecte (xb deco)");
            let _ = std::fs::remove_file(fichier());
            return Some(crate::tempo::deco());
        }
    }
    if matches!(cmd, "unlock" | "deverrouiller" | "déverrouiller") {
        return None;
    }
    println!("  ⚿ xb est verrouillé : xb unlock");
    Some(1)
}

pub fn deverrouiller(usb: bool) -> i32 {
    let Some(mut v) = std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else {
        println!("  ◌ xb n'est pas verrouillé");
        return 0;
    };
    if usb || v["usb"].is_string() {
        if let Some(c) = cle_du_verrou(&v) {
            let _ = std::fs::remove_file(fichier());
            println!("  {} xb déverrouillé par la clé {}", term::vert("✓"), c.display());
            return 0;
        }
        println!("  ✗ la clé de ce verrou n'est pas branchée");
        return 1;
    }
    let Ok(m) = rpassword::prompt_password("  mot de passe : ") else { return 1 };
    if empreinte(v["sel"].as_str().unwrap_or(""), &m) == v["empreinte"].as_str().unwrap_or("") {
        let _ = std::fs::remove_file(fichier());
        println!("  {} xb déverrouillé", term::vert("✓"));
        return 0;
    }
    let n = v["erreurs"].as_u64().unwrap_or(0) + 1;
    if n >= 5 {
        let _ = std::fs::remove_file(fichier());
        println!("  ✗ 5 erreurs : la machine se déconnecte (xb deco)");
        return crate::tempo::deco();
    }
    v["erreurs"] = n.into();
    let _ = std::fs::write(fichier(), v.to_string());
    println!("  ✗ pas le bon ({} essai(s) avant la déconnexion)", 5 - n);
    1
}
