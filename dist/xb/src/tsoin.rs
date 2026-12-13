//! xb tsoin record (10.12.2026). RS-7 : « ma balade avec le xion, deux ou trois batteries portables, et je vais voir si les capteurs arrivent
//! à bien capter le tsoin, xb tsoin record, jusqu'à ce que j'arrive de nouveau au MakeLab ; le mappion sur ploxi0n en même temps, et après je
//! checke les données ».
//! Le tsoin des capteurs : rosa (le xer du xerbot) écrit 4 lignes par seconde, horodatées (ms depuis 1970, UTC) : les gyros, les ToF,
//! l'environnement, les potars, les secousses. Le fichier : <xerboxion>/tsoins/<nom>.jsonl. Au retour, on le recoupe avec le tracé du mappion
//! par l'heure.
//!   xb tsoin record [nom]   commence (rosa serveur s'il ne tourne pas : en fond, il survit au terminal fermé)
//!   xb tsoin                ce qui s'enregistre
//!   xb tsoin stop           s'arrête (rosa continue : son écran, son menu)
//!   xb tsoin liste          les tsoins de cet appareil : la durée, les lignes, la taille
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

fn dossier() -> PathBuf { crate::conf::home().join("tsoins") }
fn code() -> Option<String> { std::fs::read_to_string(PathBuf::from(std::env::var("HOME").ok()?).join(".config/rosa/code")).ok().map(|c| c.trim().to_string()) }
fn etat() -> Option<Value> { ureq::get("http://127.0.0.1:8766/etat").timeout(Duration::from_secs(2)).call().ok()?.into_string().ok().and_then(|s| serde_json::from_str(&s).ok()) }
fn post(route: &str) -> Option<Value> { ureq::post(&format!("http://127.0.0.1:8766{route}")).set("X-Rosa-Code", &code()?).timeout(Duration::from_secs(3)).call().ok()?.into_string().ok().and_then(|s| serde_json::from_str(&s).ok()) }

/// la durée et le nombre de lignes d'un tsoin (la première et la dernière heure)
fn resume(f: &PathBuf) -> String {
    let Ok(t) = std::fs::read_to_string(f) else { return "illisible".into() };
    let ts: Vec<u64> = t.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()?.get("t")?.as_u64()).collect();
    let d = match (ts.first(), ts.last()) { (Some(a), Some(b)) => (b - a) / 1000, _ => 0 };
    format!("{} lignes · {}h{:02} · {} Ko", ts.len(), d / 3600, (d / 60) % 60, t.len() / 1024)
}

fn record(nom: Option<&String>) -> i32 {
    let nom = nom.cloned().unwrap_or_else(|| {
        let d = std::process::Command::new("date").env("TZ", "Europe/Zurich").arg("+%Y-%m-%d-%Hh%M").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        format!("balade-{d}") });
    if nom.is_empty() || !nom.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { println!("  ✗ le nom : lettres, chiffres, - et _"); return 2; }
    if etat().is_none() {
        #[cfg(unix)] {
            use std::os::unix::process::CommandExt;
            let Some(bin) = crate::rosa::binaire() else { println!("  ✗ pas de programme rosa (xb rosa le télécharge)"); return 1 };
            let _ = std::fs::create_dir_all(dossier());
            let log = std::fs::File::create(dossier().join("rosa.log")).ok();
            let mut c = std::process::Command::new(bin);
            c.arg("serveur").env("ROSA_TSOINS", dossier()).env("ROSA_ENREGISTRER", &nom).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).process_group(0);
            if let Some(l) = log { c.stderr(l); }
            if let Err(e) = c.spawn() { println!("  ✗ rosa n'a pas démarré : {e}"); return 1; }
            for _ in 0..40 { std::thread::sleep(Duration::from_millis(250)); if etat().is_some() { break; } }
            match etat().and_then(|e| e["enregistre"].as_str().map(String::from)) {
                Some(f) => { println!("  ● le tsoin s'enregistre : {f}\n    rosa tourne en fond (l'écran, le menu) ; tu peux fermer le terminal · xb tsoin stop au retour"); return 0; }
                None => { println!("  ✗ rosa ne répond pas : {}", dossier().join("rosa.log").display()); return 1; }
            }
        }
        #[cfg(not(unix))] { println!("  ✗ xb tsoin record tourne sur le xerbot (Linux), là où rosa lit les capteurs"); return 1; }
    }
    match post(&format!("/enregistrer?nom={nom}")) {
        Some(v) if v["ok"].as_bool() == Some(true) => { println!("  ● le tsoin s'enregistre : {}\n    (rosa tournait déjà) · xb tsoin stop au retour", v["fichier"].as_str().unwrap_or("?")); 0 }
        _ => { println!("  ✗ rosa tourne mais refuse : le code (~/.config/rosa/code) n'est pas celui de cet utilisateur ?"); 1 }
    }
}

pub fn lancer(args: &[String]) -> i32 {
    match args.first().map(|s| s.as_str()) {
        Some("record" | "rec" | "enregistrer") => record(args.get(1)),
        Some("stop" | "arreter") => match post("/arreter") {
            Some(v) => match v["fichier"].as_str() { Some(f) => { println!("  ✓ arrêté : {f}\n    {}", resume(&PathBuf::from(f))); 0 } None => { println!("  ◌ rien ne s'enregistrait"); 0 } },
            None => { println!("  ◌ rosa ne tourne pas ici"); 0 }
        },
        Some("liste") => {
            let mut v: Vec<PathBuf> = std::fs::read_dir(dossier()).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "jsonl").unwrap_or(false)).collect()).unwrap_or_default();
            v.sort();
            if v.is_empty() { println!("  ◌ aucun tsoin dans {}", dossier().display()); }
            for f in v { println!("  ⧗ {:<32} {}", f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), resume(&f)); }
            0
        }
        None | Some("etat") => {
            match etat() {
                Some(e) => match e["enregistre"].as_str() { Some(f) => println!("  ● {f} · {} lignes", e["lignes"]), None => println!("  ◌ rosa tourne, rien ne s'enregistre · xb tsoin record [nom]") },
                None => println!("  ◌ rosa ne tourne pas ici · xb tsoin record [nom] le lance"),
            }
            0
        }
        _ => { println!("  xb tsoin record [nom] · xb tsoin · xb tsoin stop · xb tsoin liste"); 2 }
    }
}
