//! xb xer / xb labo, en Rust (07.12.2026) : ouvre xb labo, le xer natif. RS-7 : « xb labo, c'est ça que je veux comme truc de base avec
//! xb xer ». Avant, c'était l'ancien xb (JS) qui l'ouvrait, avec un kit natif d'avant le cube : ici, xb labo vient du catalogue
//! (xb installer labo), à jour, puis s'ouvre dans le cadre en glyphes (--classique : la fenêtre d'avant).

use crate::{composants, conf, term};
use serde_json::Value;
use std::process::Command;

fn jetons(k: &serde_json::Map<String, Value>) -> (String, Option<String>, Option<String>) {
    let url = conf::url(k).trim_end_matches('/').to_string();
    let ici = |m: &Value| m["url"].as_str().map(|u| u.trim_end_matches('/') == url).unwrap_or(false);
    let coord = k.get("coord").filter(|c| ici(c)).cloned().unwrap_or(Value::Null);
    let moteur = k.get("moteur").filter(|c| ici(c)).cloned().unwrap_or(Value::Null);
    let lire = coord["jeton"].as_str().or_else(|| moteur["jeton"].as_str()).map(String::from);
    let droits_envoi = coord["droits"].as_array().map(|d| d.iter().any(|x| x == "coord.envoyer")).unwrap_or(false);
    let envoi = coord["envoi"].as_str().map(String::from).or_else(|| if droits_envoi { coord["jeton"].as_str().map(String::from) } else { None });
    (url, lire, envoi)
}

pub fn lancer(classique: bool, cadre: Option<String>, taille: Option<String>, plein: Option<String>) -> i32 {
    let bin = conf::home().join("natif").join("bin").join(format!("xer-natif{}", std::env::consts::EXE_SUFFIX));
    // à jour depuis le catalogue (rien ne se télécharge si l'empreinte est déjà la bonne) ; hors ligne : celui qui est là
    let _ = std::panic::catch_unwind(|| composants::installer("labo"));
    if !bin.is_file() {
        println!("  ✗ xb labo n'est pas installé et le catalogue n'est pas joignable : xb installer labo, avec Internet");
        return 1;
    }
    let k = conf::lire();
    let (url, lire, envoi) = jetons(&k);
    let mut c = Command::new(&bin);
    c.arg("--labo").arg(&url);
    if !classique {
        c.arg("--glyphes");
        if let Some(n) = cadre {
            c.args(["--cadre", &n]);
        }
    }
    if let Some(t) = taille {
        c.args(["--taille", &t]);
    }
    if let Some(p) = plein {
        c.env("XB_PLEIN_ECRAN", p);
    }
    c.env("XERBOXION_HOME", conf::home()).env_remove("XB_LABO_JETON");
    if let Ok(h) = std::env::var("COMPUTERNAME").or_else(|_| std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string())) {
        c.env("XB_LABO_MACHINE", h);
    }
    match lire {
        Some(j) => c.env("XB_LABO_JETON_COORD", j),
        None => c.env_remove("XB_LABO_JETON_COORD"),
    };
    match envoi {
        Some(j) => c.env("XB_LABO_JETON_ENVOI", j),
        None => c.env_remove("XB_LABO_JETON_ENVOI"),
    };
    if classique {
        c.env_remove("XB_GLYPHES").env_remove("XB_CADRE");
    }
    c.current_dir(conf::home());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0008); // DETACHED_PROCESS : la fenêtre survit au terminal
    }
    match c.spawn() {
        Ok(_) => {
            println!("  {} xb labo est ouvert{} ({})", term::vert("◈"), if classique { "" } else { ", dans ton cadre en glyphes" }, url.trim_start_matches("https://"));
            println!("    {}", term::pale("Échap : le menu (sessions, xers, plein écran) · F11 : plein écran · Maj+F11 : tous les écrans"));
            0
        }
        Err(e) => {
            println!("  ✗ {} : {e}", bin.display());
            1
        }
    }
}
