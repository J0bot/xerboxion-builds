//! xb devenir boxion (07.12.2026). RS-7 : « xb repliquer c'est déjà être un xb devenir boxion, c'est de base ». Un boxion :
//!   1. a son jeton (xb init : le droit « miroir », copier ton compte) ;
//!   2. réplique ton compte complet ici (xb repliquer) ;
//!   3. le refait toutes les 30 min, pour toujours (un service : systemd utilisateur sous Linux, le démarrage de session sous Windows) ;
//!   4. peut aussi devenir coureur du nexus (xb devenir coureur), la moitié de la machine.
//! (Le xb JS « devenir boxion » installait Docker et le labo local : c'est ce qu'on quitte ; il reste derrière avec --js.)

use crate::{conf, term};
use std::process::Command;

pub fn devenir(coureur: bool) -> i32 {
    let k = conf::lire();
    if conf::chaine(&k, "jeton").is_none() && k.get("miroir").is_none() {
        println!("  ◌ d'abord le jeton : le QR (ton compte, depuis ton téléphone)");
        if let Err(e) = crate::connexion::init(crate::connexion::Init { url: None, nom: None, jeton: None }) {
            crate::sortie::stop(&e);
        }
    }
    println!("  {} la réplication complète de ton compte, ici", term::cyan("⇣"));
    let code = crate::repliquer::lancer(crate::repliquer::Opts { boucle: None, classe: None, max: None, json: false });
    if code != 0 {
        println!("  ◇ des erreurs (voir dernier-tirage.json) : le service réessaiera toutes les 30 min");
    }
    match service() {
        Ok(m) => println!("  ✓ {m}"),
        Err(e) => println!("  ◌ {e}"),
    }
    if coureur {
        return crate::coureur::devenir(crate::coureur::Opts { jeton: None, compte: None, nom: None, sans_service: false });
    }
    println!("  {}", term::pale("aussi coureur du nexus (la moitié de la machine pour les builds) : xb devenir coureur --jeton …"));
    0
}

fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "xb".into())
}

#[cfg(target_os = "linux")]
fn service() -> Result<String, String> {
    let unit = conf::dossier_perso().join(".config/systemd/user/xb-boxion.service");
    std::fs::create_dir_all(unit.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(
        &unit,
        format!("[Unit]\nDescription=xb boxion : la réplication de ton compte, toutes les 30 min\nAfter=network-online.target\n\n[Service]\nExecStart={} repliquer --boucle 1800\nRestart=always\nRestartSec=60\nNice=10\nIOSchedulingClass=idle\n\n[Install]\nWantedBy=default.target\n", exe()),
    )
    .map_err(|e| e.to_string())?;
    let ok = Command::new("systemctl").args(["--user", "daemon-reload"]).status().map(|s| s.success()).unwrap_or(false)
        && Command::new("systemctl").args(["--user", "enable", "--now", "xb-boxion.service"]).status().map(|s| s.success()).unwrap_or(false);
    let _ = Command::new("loginctl").args(["enable-linger"]).status();
    if ok { Ok("service xb-boxion : la réplication toutes les 30 min, même sans session ouverte".into()) } else { Err("systemd absent : relance « xb repliquer » toi-même, ou xb repliquer --boucle 1800".into()) }
}

#[cfg(windows)]
fn service() -> Result<String, String> {
    let demarrage = std::env::var("APPDATA").map(|a| std::path::PathBuf::from(a).join("Microsoft/Windows/Start Menu/Programs/Startup")).map_err(|_| "APPDATA absent")?;
    let vbs = demarrage.join("xb-boxion.vbs");
    let ligne = format!("\"\"{}\"\" repliquer --boucle 1800", exe());
    std::fs::write(&vbs, format!("' xb boxion : la réplication de ton compte toutes les 30 min, à l'ouverture de ta session. Supprimer ce fichier = l'arrêter.\r\nCreateObject(\"WScript.Shell\").Run \"{ligne}\", 0, False\r\n")).map_err(|e| e.to_string())?;
    let _ = Command::new("wscript.exe").arg(&vbs).spawn();
    Ok(format!("la réplication toutes les 30 min, à chaque session : {}", vbs.display()))
}

#[cfg(not(any(target_os = "linux", windows)))]
fn service() -> Result<String, String> {
    Err("le service n'est pas encore écrit ici : xb repliquer --boucle 1800".into())
}
