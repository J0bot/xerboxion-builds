//! xb xion (07.12.2026) : le xion de cette machine, son core local, sans Internet. RS-7 : « quand je rentre, je veux pouvoir accéder au
//! xerboxion sur mon ordi alors que j'ai pas de connexion, avec ma réplication locale » ; « xb xion c'est censé faire ça de base ».
//!
//!   xb xion [demarrer]   lance le core (xion) en fond sur 127.0.0.1:8730, sur le dossier xerboxion ; dit les adresses
//!   xb xion etat         répond-il ?
//!   xb xion arreter      l'arrête
//! Le core est PRIVÉ : il ne vient jamais d'un téléchargement public. On le prend, dans l'ordre : <xerboxion>/natif/bin/xion(.exe)
//! (installé), puis le build d'un coureur de cette machine (<xerboxion>/coureur/travail/*/hostexecutor/target/release/xerboxion-rt) :
//! sa copie du dépôt (tirée de la forge avec ton accès) donne aussi les pages (web-*). Les ploxions : <xerboxion>/ploxions.
//! Le réseau local entre tes appareils (un point d'accès) : xb reseau, pour l'instant.

use crate::{conf, term};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const PORT: u16 = 8730;

fn exe_nom() -> &'static str {
    if cfg!(windows) { "xerboxion-rt.exe" } else { "xerboxion-rt" }
}

/// (le binaire du core, le dossier de ses pages web-*)
fn trouver() -> Option<(PathBuf, PathBuf)> {
    let home = conf::home();
    let installe = home.join("natif").join("bin").join(if cfg!(windows) { "xion.exe" } else { "xion" });
    if installe.is_file() {
        let web = if home.join("web").is_dir() { home.join("web") } else { home.clone() };
        return Some((installe, web));
    }
    // le build le plus récent d'un coureur de cette machine
    let mut meilleurs: Vec<(std::time::SystemTime, PathBuf, PathBuf)> = vec![];
    for d in std::fs::read_dir(home.join("coureur").join("travail")).into_iter().flatten().flatten() {
        let depot = d.path().join("hostexecutor");
        let b = depot.join("target").join("release").join(exe_nom());
        if let Ok(m) = b.metadata().and_then(|m| m.modified()) {
            meilleurs.push((m, b, depot));
        }
    }
    meilleurs.sort_by(|a, b| b.0.cmp(&a.0));
    meilleurs.into_iter().next().map(|(_, b, d)| (b, d))
}

fn repond() -> Option<String> {
    ureq::get(&format!("http://127.0.0.1:{PORT}/healthz")).timeout(Duration::from_secs(2)).call().ok().and_then(|r| r.into_string().ok())
}

fn pid_f() -> PathBuf {
    conf::home().join("etat").join("xion.pid")
}

pub fn lancer(quoi: &str) -> i32 {
    match quoi {
        "etat" | "état" => {
            match repond() {
                Some(t) => println!("  {} le xion répond : {t}", term::vert("●")),
                None => println!("  {} le xion ne tourne pas ici (xb xion)", term::pale("◌")),
            }
            0
        }
        "arreter" | "arrêter" | "stop" => {
            let pid = std::fs::read_to_string(pid_f()).unwrap_or_default().trim().to_string();
            if pid.is_empty() {
                println!("  ◌ aucun xion lancé par xb ici");
                return 0;
            }
            let ok = if cfg!(windows) {
                Command::new("taskkill").args(["/PID", &pid, "/F"]).status().map(|s| s.success()).unwrap_or(false)
            } else {
                Command::new("kill").arg(&pid).status().map(|s| s.success()).unwrap_or(false)
            };
            let _ = std::fs::remove_file(pid_f());
            crate::historique::ajouter("xion arrêté", &pid);
            println!("  {} xion arrêté (pid {pid})", if ok { term::vert("✓") } else { term::jaune("◇") });
            0
        }
        _ => demarrer(),
    }
}

fn demarrer() -> i32 {
    if let Some(t) = repond() {
        println!("  {} le xion tourne déjà : {t}", term::vert("●"));
        adresses();
        return 0;
    }
    let Some((bin, web)) = trouver() else {
        println!("  ✗ pas de core (xion) sur cette machine.");
        println!("    {}", term::pale("il vient d'un coureur de cette machine (xb devenir coureur, puis un build), ou d'une installation à jeton ; jamais d'un téléchargement public : le core est privé"));
        return 1;
    };
    let home = conf::home();
    // les ploxions : ceux du dossier xerboxion s'il y en a, sinon ceux que le build du coureur a compilés (target/ploxions)
    let a_des_wasm = |d: &std::path::Path| std::fs::read_dir(d).map(|r| r.flatten().any(|e| e.path().extension().map(|x| x == "wasm").unwrap_or(false))).unwrap_or(false);
    let ploxions = if a_des_wasm(&home.join("ploxions")) { home.join("ploxions") } else if a_des_wasm(&web.join("target").join("ploxions")) { web.join("target").join("ploxions") } else { home.join("ploxions") };
    if !a_des_wasm(&ploxions) {
        println!("  ✗ pas de ploxions (wasm) pour le xion : le prochain build du coureur les compile (target/ploxions), ou pose-les dans {}", home.join("ploxions").display());
        return 1;
    }
    let etat = home.join("etat").join("xion");
    let _ = std::fs::create_dir_all(&ploxions);
    let _ = std::fs::create_dir_all(&etat);
    let journal = std::fs::OpenOptions::new().create(true).append(true).open(home.join("etat").join("xion.log")).ok();
    let mut c = Command::new(&bin);
    c.arg("serve").arg(&ploxions).args(["--addr", "127.0.0.1", "--port", &PORT.to_string(), "--state-dir"]).arg(&etat).env("XION_ASSETS_DIR", &web).current_dir(&web);
    if let Some(j) = journal {
        if let Ok(j2) = j.try_clone() {
            c.stdout(j).stderr(j2);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_0008); // CREATE_NO_WINDOW | DETACHED_PROCESS : sans fenêtre, il survit à ce terminal
    }
    let enfant = match c.spawn() {
        Ok(e) => e,
        Err(e) => crate::sortie::stop(&format!("{} : {e}", bin.display())),
    };
    let _ = std::fs::write(pid_f(), enfant.id().to_string());
    println!("  ◌ le xion démarre ({}, pages : {})…", bin.display(), web.display());
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(500));
        if let Some(t) = repond() {
            println!("  {} le xion répond : {t}", term::vert("●"));
            crate::historique::ajouter("xion démarré", &bin.display().to_string());
            adresses();
            return 0;
        }
    }
    println!("  ✗ le xion ne répond pas après 15 s : voir {}", home.join("etat").join("xion.log").display());
    1
}

fn adresses() {
    println!("    le xerminal (Rust) : http://xerboxion.localhost:{PORT}/px/xerminal-rs/index.html");
    println!("    le xer du core     : http://xerboxion.localhost:{PORT}/");
    println!("    {}", term::pale("ça marche sans Internet : « xerboxion.localhost » désigne toujours cette machine ; ta réplication est dans xerboxion/boxions"));
}
