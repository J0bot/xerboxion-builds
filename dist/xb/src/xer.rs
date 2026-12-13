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

/// (12.12, pas 1) La mise à jour de xb labo, en fond, une fois la fenêtre ouverte : « xb installer labo » détaché, sans fenêtre ni sortie
/// (le binaire neuf est posé à côté puis mis à sa place : celui qui tourne n'est pas touché ; pris au prochain lancement).
fn maj_en_fond() {
    let Ok(moi) = std::env::current_exe() else { return };
    let mut c = Command::new(moi);
    c.args(["installer", "labo"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    crate::gardien_hote::detacher(&mut c);
    let _ = c.spawn();
}

pub fn lancer(classique: bool, cadre: Option<String>, taille: Option<String>, plein: Option<String>) -> i32 {
    // (09.12, RS-7 : « xb xer, s'il n'y a pas moyen de l'ouvrir, ça se met soit dans le terminal, soit sur l'écran connecté en I2C ») :
    // pas d'écran graphique (un Pi en SSH, le xerbot1) → le xer en mode texte de rosa : le terminal, et l'écran I2C s'il y en a un
    let sans_ecran = cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none();
    if sans_ecran {
        println!("  ◇ pas d'écran graphique ici : le xer en mode texte (le terminal, et l'écran I2C s'il y en a un)");
        return crate::rosa::lancer(&["xer".to_string()]);
    }
    let bin = conf::home().join("natif").join("bin").join(format!("xer-natif{}", std::env::consts::EXE_SUFFIX));
    // (12.12, docs/RESEAU-QUI-SE-REPARE.md, pas 1 ; RS-7 « quand je suis pas connecté à mon partage de connexion, tout tombe ») : avant,
    // la mise à jour passait d'abord, dans un catch_unwind qui ne rattrapait pas l'exit de sortie::stop : hors ligne, xb s'arrêtait avant
    // d'ouvrir la fenêtre. Maintenant : xb labo est là, il s'ouvre d'abord, et sa mise à jour se vérifie ensuite, en fond (le binaire neuf
    // posé à sa place, pris au prochain lancement). Il n'est pas là : on l'installe, avec des délais bornés, sans jamais fermer xb.
    let present = bin.is_file();
    if !present {
        match composants::installer_res("labo") {
            Ok(l) => l.iter().for_each(|x| println!("{x}")),
            Err(e) => println!("  ◌ xb labo ne s'installe pas maintenant : {e}"),
        }
    }
    if !bin.is_file() {
        println!("  ◇ xb labo n'est pas là pour cette machine : le xer en mode texte");
        return crate::rosa::lancer(&["xer".to_string()]);
    }
    // (12.12, pas 2) xb labo ne lance plus lui-même le pousseur de tsoins, le tsoin de l'ordion et le lien de l'ordion (trois spawn() dont
    // personne ne gardait l'enfant : un mort restait mort) : il s'assure que le gardien tourne, et le gardien les tient (xb gardien).
    if !crate::gardien::assurer() {
        println!("  {}", term::pale("◌ le gardien ne se lance pas (xb gardien lancer, pour voir pourquoi)"));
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
            if present {
                maj_en_fond();
            }
            0
        }
        Err(e) => {
            println!("  ✗ {} : {e}", bin.display());
            1
        }
    }
}
