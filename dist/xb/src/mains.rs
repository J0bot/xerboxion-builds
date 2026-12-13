//! ✋ xb mains (10.12.2026). RS-7 : « contrôler le xerbot1, Rosa, avec les mains, les gestes, le vrai ; j'ai trois caméras et une RTX 3060 ».
//! xb passe la main au programme xb-mains (dist/mains : les mains de MediaPipe en ONNX, DirectML sur la carte graphique). Il le télécharge
//! du labo la première fois et le tient à jour (les empreintes sha256 vérifiées), avec onnxruntime (DirectML) et DirectML.dll, dans
//! <xerboxion>/bin/mains/. Les caméras servies ailleurs dans le xion (xb camera servir : le babyfoot) sont ajoutées toutes seules.
//!
//!   xb mains [--code 123456] [--rosa xerbot1.local] [--cameras 0,1] [--url …] [--sans-rosa] [--sans-reseau]
//!   xb mains liste · photo <image> · aide · calibrer · ordion · calcul --vers <hôte> · --distants · lire <tsoin> · banc <image> · demarrage
use crate::term;
use std::io::Read;
use std::path::PathBuf;

fn fichiers() -> Vec<&'static str> {
    if cfg!(windows) { vec!["xb-mains.exe", "onnxruntime.dll", "DirectML.dll"] } else { vec!["xb-mains", "libonnxruntime.so"] }
}
fn dossier() -> PathBuf { crate::conf::home().join("bin").join("mains") }

/// chaque fichier : à jour (son empreinte = celle du labo), sinon téléchargé (vérifié avant d'être posé)
fn assurer() -> bool {
    use sha2::{Digest, Sha256};
    let plat = if cfg!(windows) { "windows-x86_64" } else { match std::env::consts::ARCH { "x86_64" => "linux-x86_64", "aarch64" => "linux-aarch64", _ => { println!("  ✗ xb mains : Windows, Linux x86_64 ou aarch64 (un Pi)"); return false; } } };
    let base = format!("{}/downloads/xb-rust/mains-{plat}", crate::conf::url(&crate::conf::lire()));
    let _ = std::fs::create_dir_all(dossier());
    for f in fichiers() {
        let cible = dossier().join(f);
        let Some(attendu) = ureq::get(&format!("{base}/{f}.sha256")).timeout(std::time::Duration::from_secs(20)).call().ok().and_then(|r| r.into_string().ok()).and_then(|s| s.split_whitespace().next().map(|x| x.to_lowercase())) else {
            if cible.exists() { continue; }   // hors ligne : ce qu'on a
            println!("  ✗ le labo ne répond pas ({base}/{f})"); return false;
        };
        let vu: Option<String> = std::fs::read(&cible).ok().map(|b| Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect());
        if vu.as_deref() == Some(attendu.as_str()) { continue; }
        print!("  ◌ {f}…"); let _ = std::io::Write::flush(&mut std::io::stdout());
        let mut b = vec![];
        if ureq::get(&format!("{base}/{f}")).timeout(std::time::Duration::from_secs(600)).call().ok().map(|r| r.into_reader().read_to_end(&mut b).is_ok()) != Some(true) { println!(" ✗ téléchargement"); return false; }
        let v: String = Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
        if v != attendu { println!(" ✗ l'empreinte ne correspond pas : pas posé"); return false; }
        let neuf = cible.with_extension("neuf");
        if std::fs::write(&neuf, &b).is_err() || std::fs::rename(&neuf, &cible).is_err() { println!(" ✗ je n'ai pas pu l'écrire (xb-mains ouvert ?)"); return false; }
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&cible, std::fs::Permissions::from_mode(0o755)); }
        println!(" ✓ ({} Mo)", b.len() / 1_048_576);
    }
    true
}

pub fn lancer(args: &[String], sans_reseau: bool) -> i32 {
    // (12.12, RS-7 « faudra pouvoir stopper le xb mains aussi quand on veut ») : xb mains arreter, et le bouton ◼ dans xb labo
    if args.first().map(|x| matches!(x.as_str(), "arreter" | "arrêter" | "stop" | "quitter")).unwrap_or(false) { return arreter(); }
    if !assurer() { return 1; }
    let exe = dossier().join(fichiers()[0]);
    // (11.12) les noms .xb (xerbot1.xb, babyfoot.xb…) se résolvent ici : --rosa xerbot1.xb, --url http://babyfoot.xb:8742/
    let mut a: Vec<String> = args.iter().map(|x| if let Some((s, r)) = x.split_once("://") { let (h, c) = r.split_once('/').map(|(h, c)| (h, format!("/{c}"))).unwrap_or((r, String::new())); format!("{s}://{}{c}", crate::presence::resoudre(h)) } else { crate::presence::resoudre(x) }).collect();
    // les caméras servies dans le xion (xb camera servir), sauf la mienne : ajoutées en --url
    // (10.12) pas en mode calcul (un appareil n'analyse que ses propres caméras et envoie ses résultats à l'hôte), ni pour les outils
    if !sans_reseau && !a.iter().any(|x| ["liste", "photo", "aide", "calcul", "lire", "banc", "demarrage"].contains(&x.as_str())) {
        let moi = crate::presence::nom_machine();
        for d in crate::presence::appareils() {
            if let (Some(u), Some(n)) = (d["infos"]["camera"].as_str(), d["nom"].as_str()) {
                let u = crate::presence::url_sure(&d, u);
                if !u.is_empty() && n != moi && !a.contains(&u) { println!("  ◉ {n} : {u}"); a.push("--url".into()); a.push(u); }
            }
        }
    }
    // (12.12) la clé du xion : xb mains servir protège ses caméras avec, et les flux de l'ordion la demandent
    match std::process::Command::new(&exe).args(&a).current_dir(dossier()).env("XB_XION_CLE", crate::joindre::cle().unwrap_or_default()).status() {
        Ok(s) => s.code().unwrap_or(0),
        Err(e) => { println!("  ✗ {} : {e}", exe.display()); println!("    {}", term::pale("xb mains --aide")); 1 }
    }
}


/// arrête tous les xb mains de cette machine (les caméras sont rendues)
fn arreter() -> i32 {
    let ok = if cfg!(windows) {
        std::process::Command::new("taskkill").args(["/IM", "xb-mains.exe", "/F"]).output().map(|o| o.status.success()).unwrap_or(false)
    } else {
        std::process::Command::new("pkill").args(["-x", "xb-mains"]).status().map(|s| s.success()).unwrap_or(false)
    };
    println!("  {} {}", if ok { crate::term::vert("◼") } else { crate::term::pale("◌") }, if ok { "xb mains arrêté : les caméras sont libres" } else { "aucun xb mains ne tournait ici" });
    0
}
