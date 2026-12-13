//! ▣ xb xbxr (10.12.2026). RS-7 : « on a déjà fait le jeu : c'est xbxr » ; « modéliser en 3D avec nos mains ; tout en Rust, fluide, magnifique ».
//! Le jeu (dist/xbxr, Bevy) téléchargé du labo et tenu à jour (l'empreinte sha256 vérifiée) dans <xerboxion>/bin/, puis lancé ; avec --mains,
//! xb mains xbxr part à côté : la main devient une manette du jeu (pincer pose, poing enlève, V la sorte, ouverte tourne, pouce exporte .sc).
//!   xb xbxr [--mains] [--fenetre] [--cube bion-1] [--gyro http://xerbot1.local:8766/etat]
//! Ailleurs que sous Windows (le jeu n'y est pas encore publié en Rust) : l'ancien chemin (le kit natif, par le xb JS).
use crate::term;
use std::io::Read;

pub fn lancer(args: &[String]) -> i32 {
    if !cfg!(windows) { return crate::js::passer(&std::iter::once("xbxr".to_string()).chain(args.iter().filter(|a| *a != "--mains").cloned()).collect::<Vec<_>>(), false).unwrap_or(1); }
    use sha2::{Digest, Sha256};
    let base = format!("{}/downloads/xb-rust/xbxr-windows-x86_64.exe", crate::conf::url(&crate::conf::lire()));
    let cible = crate::conf::home().join("bin").join("xbxr.exe");
    let _ = std::fs::create_dir_all(cible.parent().unwrap_or(std::path::Path::new(".")));
    match ureq::get(&format!("{base}.sha256")).timeout(std::time::Duration::from_secs(20)).call().ok().and_then(|r| r.into_string().ok()).and_then(|s| s.split_whitespace().next().map(|x| x.to_lowercase())) {
        Some(attendu) => {
            let vu: Option<String> = std::fs::read(&cible).ok().map(|b| Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect());
            if vu.as_deref() != Some(attendu.as_str()) {
                print!("  ◌ le jeu xbxr…"); let _ = std::io::Write::flush(&mut std::io::stdout());
                let mut b = vec![];
                if ureq::get(&base).timeout(std::time::Duration::from_secs(900)).call().ok().map(|r| r.into_reader().read_to_end(&mut b).is_ok()) != Some(true) { println!(" ✗ téléchargement"); return 1; }
                let v: String = Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
                if v != attendu { println!(" ✗ l'empreinte ne correspond pas : pas posé"); return 1; }
                let neuf = cible.with_extension("neuf");
                if std::fs::write(&neuf, &b).is_err() || std::fs::rename(&neuf, &cible).is_err() { println!(" ✗ je n'ai pas pu l'écrire (le jeu est ouvert ?)"); return 1; }
                println!(" ✓ ({} Mo)", b.len() / 1_048_576);
            }
        }
        None if cible.exists() => {}
        None => { println!("  ✗ le labo ne répond pas ({base})"); return 1; }
    }
    // les mains, à côté (une autre fenêtre : les caméras, la pose)
    if args.iter().any(|a| a == "--mains") {
        if let Ok(moi) = std::env::current_exe() {
            let _ = std::process::Command::new(moi).args(["mains", "xbxr"]).spawn();
            println!("  {} xb mains xbxr : la main part vers le jeu", term::vert("✋"));
        }
    }
    let mut c = std::process::Command::new(&cible);
    if args.iter().any(|a| a == "--fenetre") { c.env("XBXR_FENETRE", "1"); }
    // (10.12) le xion tenu en main : --gyro <adresse de son état> (Rosa : http://xerbot1.local:8766/etat) ; tourner le cube tourne la scène
    if let Some(g) = args.iter().position(|a| a == "--gyro").and_then(|i| args.get(i + 1)) { c.env("XBXR_GYRO", g); }
    // (11.12) sans --gyro, le jeu écoute les cubes (UDP 8733 : bion-1, les xions) ; --cube <nom> en choisit un
    if let Some(g) = args.iter().position(|a| a == "--cube").and_then(|i| args.get(i + 1)) { c.env("XBXR_CUBE", g); }
    // (12.12, le mode portail) : l'écran comme une fenêtre ; xb mains doit tourner (la webcam au milieu du haut de l'écran) ;
    // --ecran LxH en mètres (0.53x0.30 : un 24 pouces), --champ le champ horizontal de la webcam en degrés (70)
    if args.iter().any(|a| a == "--portail") { c.env("XBXR_PORTAIL", "1"); }
    if let Some(e) = args.iter().position(|a| a == "--ecran").and_then(|i| args.get(i + 1)) { c.env("XBXR_ECRAN", e); }
    if let Some(e) = args.iter().position(|a| a == "--champ").and_then(|i| args.get(i + 1)) { c.env("XBXR_CHAMP", e); }
    match c.status() { Ok(s) => s.code().unwrap_or(0), Err(e) => { println!("  ✗ {} : {e}", cible.display()); 1 } }
}
