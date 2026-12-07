//! La transition : ce qui n'est pas encore porté en Rust est passé au xb JS installé (node + xb.mjs), tel quel.
//! Où est xb.mjs : $XB_JS, sinon <xerboxion>/bin/xb.mjs (là où les installeurs du labo le mettent), sinon à côté de ce binaire.
//! Quel node : $XB_NODE, sinon celui que l'installeur a posé dans <xerboxion>/opt, sinon « node » du PATH.

use crate::conf;
use std::path::PathBuf;
use std::process::Command;

pub fn chemin_mjs() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("XB_JS").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(v)).filter(|p| p.is_file());
    }
    let p = conf::home().join("bin").join("xb.mjs");
    if p.is_file() {
        return Some(p);
    }
    let p = std::env::current_exe().ok()?.parent()?.join("xb.mjs");
    p.is_file().then_some(p)
}

fn node() -> PathBuf {
    if let Some(v) = std::env::var_os("XB_NODE").filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    let opt = conf::home().join("opt");
    if cfg!(windows) {
        let p = opt.join("node").join("node.exe");
        if p.is_file() {
            return p;
        }
    } else if let Ok(rd) = std::fs::read_dir(&opt) {
        let mut l: Vec<PathBuf> = rd.flatten().map(|e| e.path().join("bin").join("node")).filter(|p| p.is_file()).collect();
        l.sort();
        if let Some(p) = l.pop() {
            return p;
        }
    }
    PathBuf::from("node")
}

/// Passe la commande au xb JS et rend son code de sortie (None : pas de xb JS ici).
pub fn passer(args: &[String], discret: bool) -> Option<i32> {
    let mjs = chemin_mjs()?;
    if discret && std::env::var_os("XB_SILENCE").is_none() {
        eprintln!("{}", crate::term::pale(&format!("{} xb JS : {}", crate::term::sym("·", "-"), args.first().map(|s| s.as_str()).unwrap_or("le xer terminal"))));
    }
    match Command::new(node()).arg(&mjs).args(args).status() {
        Ok(s) => Some(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("{} node ne se lance pas ({e}) : le xb JS est là ({}) mais pas Node 18+", crate::term::rouge("✗"), mjs.display());
            Some(127)
        }
    }
}

/// La version du xb JS installé (lue dans xb.mjs : « const VERSION = '…' »).
pub fn version() -> Option<String> {
    let t = std::fs::read_to_string(chemin_mjs()?).ok()?;
    let i = t.find("const VERSION = '")? + 17;
    Some(t[i..].split('\'').next()?.to_string())
}

/// La sortie du xb JS capturée (pour la résumer) : (code, texte sans couleurs).
pub fn passer_capture(args: &[String]) -> Option<(i32, String)> {
    let mjs = chemin_mjs()?;
    let o = Command::new(node()).arg(&mjs).args(args).env("NO_COLOR", "1").output().ok()?;
    let t = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let mut propre = String::new();
    let mut dans = false;
    for ch in t.chars() {
        if ch == '\u{1b}' { dans = true; continue; }
        if dans { if ch.is_ascii_alphabetic() { dans = false; } continue; }
        propre.push(ch);
    }
    Some((o.status.code().unwrap_or(1), propre))
}

/// (07.12, RS-7 : « faut avoir le failover sur le xb JS quand même, au cas où ») : le xb JS manque (xion-2 n'a que le binaire Rust) →
/// on le télécharge du labo (xb.mjs, à côté du binaire dans <xerboxion>/bin) ; Node manque → on le propose (apt : nodejs ; Windows :
/// winget OpenJS.NodeJS.LTS). Rend true si le repli est maintenant possible.
pub fn assurer() -> bool {
    if chemin_mjs().is_none() {
        let k = conf::lire();
        let url = format!("{}/downloads/xb/xb.mjs", conf::url(&k));
        let cible = conf::home().join("bin").join("xb.mjs");
        eprintln!("{}", crate::term::pale("  ◌ le xb JS (le repli pour les commandes pas encore en Rust) : je le télécharge…"));
        let ok = ureq::get(&url)
            .timeout(std::time::Duration::from_secs(60))
            .call()
            .ok()
            .and_then(|r| r.into_string().ok())
            .filter(|t| t.len() > 10_000 && t.contains("const VERSION"))
            .map(|t| {
                let _ = std::fs::create_dir_all(cible.parent().unwrap());
                std::fs::write(&cible, t).is_ok()
            })
            .unwrap_or(false);
        if !ok {
            return false;
        }
    }
    let node_ok = Command::new(node()).arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
    if !node_ok {
        eprintln!("{}", crate::term::pale("  ◌ Node (pour le xb JS) manque : je l'installe…"));
        let essai = if cfg!(windows) {
            Command::new("winget").args(["install", "--id", "OpenJS.NodeJS.LTS", "-e", "--accept-package-agreements", "--accept-source-agreements"]).status()
        } else {
            let existe = |b: &str| Command::new("sh").args(["-c", &format!("command -v {b}")]).output().map(|o| o.status.success()).unwrap_or(false);
            if existe("pacman") {
                Command::new("sudo").args(["pacman", "-S", "--needed", "--noconfirm", "nodejs"]).status()
            } else if existe("dnf") {
                Command::new("sudo").args(["dnf", "install", "-y", "nodejs"]).status()
            } else {
                Command::new("sudo").args(["apt-get", "install", "-y", "nodejs"]).status()
            }
        };
        if !essai.map(|s| s.success()).unwrap_or(false) {
            return false;
        }
    }
    true
}
