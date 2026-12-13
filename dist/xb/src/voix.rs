//! ◉ xb voix (11.12.2026). RS-7 : « un tsoin live : tu retranscris en live ce que je raconte et tu le transformes en commandes, genre xb
//! ouvrir mappion, ou xb px lapin douady ». xb passe la main au programme xb-voix (dist/voix : le micro par cpal, Whisper en Rust pur par
//! candle), téléchargé du labo et tenu à jour (empreinte sha256 vérifiée) dans <xerboxion>/bin/voix/ ; le modèle (whisper-base, 290 Mo, ou
//! --modele small) vient de Hugging Face la première fois. Ce qu'il entend s'affiche dans xb labo (le ploxion voix, les sous-titres).
//!   xb voix [--executer] [--modele base|small|tiny] [--langue fr] [--micro <nom>] · xb voix liste · xb voix fichier <son.wav>
use std::io::Read;
use std::path::PathBuf;

fn dossier() -> PathBuf { crate::conf::home().join("bin").join("voix") }
fn exe() -> &'static str { if cfg!(windows) { "xb-voix.exe" } else { "xb-voix" } }

fn assurer() -> bool { outil("voix", exe()).is_some() }

/// (11.12) un programme du labo, tenu à jour dans <xerboxion>/bin/<nom>/ (son empreinte sha256 vérifiée) : xb voix, xb bluetooth
pub fn outil(nom: &str, exe: &str) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    let plat = if cfg!(windows) { "windows-x86_64" } else { match std::env::consts::ARCH { "x86_64" => "linux-x86_64", "aarch64" => "linux-aarch64", _ => { println!("  ✗ xb {nom} : Windows ou Linux"); return None; } } };
    let base = format!("{}/downloads/xb-rust/{nom}-{plat}", crate::conf::url(&crate::conf::lire()));
    let dossier = crate::conf::home().join("bin").join(nom);
    let _ = std::fs::create_dir_all(&dossier);
    let cible = dossier.join(exe);
    let pret = Some(cible.clone());
    let Some(attendu) = ureq::get(&format!("{base}/{exe}.sha256")).timeout(std::time::Duration::from_secs(20)).call().ok().and_then(|r| r.into_string().ok()).and_then(|s| s.split_whitespace().next().map(|x| x.to_lowercase())) else {
        if cible.exists() { return pret; }
        println!("  ✗ le labo ne répond pas ({base})"); return None;
    };
    let vu: Option<String> = std::fs::read(&cible).ok().map(|b| Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect());
    if vu.as_deref() == Some(attendu.as_str()) { return pret; }
    print!("  ◌ {exe}…"); let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut b = vec![];
    if ureq::get(&format!("{base}/{exe}")).timeout(std::time::Duration::from_secs(900)).call().ok().map(|r| r.into_reader().read_to_end(&mut b).is_ok()) != Some(true) { println!(" ✗ téléchargement"); return None; }
    let v: String = Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
    if v != attendu { println!(" ✗ l'empreinte ne correspond pas"); return None; }
    let neuf = cible.with_extension("neuf");
    if std::fs::write(&neuf, &b).is_err() || std::fs::rename(&neuf, &cible).is_err() { println!(" ✗ je n'ai pas pu l'écrire (déjà ouvert ?)"); return None; }
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&cible, std::fs::Permissions::from_mode(0o755)); }
    println!(" ✓ ({} Mo)", b.len() / 1_048_576);
    pret
}

pub fn lancer(args: &[String]) -> i32 {
    if !assurer() { return 1; }
    match std::process::Command::new(dossier().join(exe())).args(args).env("XERBOXION_HOME", crate::conf::home()).status() {
        Ok(s) => s.code().unwrap_or(0),
        Err(e) => { println!("  ✗ {e}"); 1 }
    }
}
