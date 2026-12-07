//! xb xerbot, en Rust (07.12.2026). RS-7 : « xb xerbot, déjà ça me montre les xerbots ou devices disponibles » ; « je veux flasher l'ESP
//! maintenant avec xb xerbot ».
//!
//!   xb xerbot                    ce qui est là : les cartes en USB (xb cartes) et les xions qui se signalent sur le réseau (UDP 8731)
//!   xb xerbot flasher [--port P] [--nom xion-3] [--wifi NOM --mdp MDP] [--ap-mdp MDP]
//!                                flashe le xion de l'ESP8266 (PlatformIO) : Wi-Fi, mDNS, ESP-NOW, HTTP, UART
//! Le firmware vit dans xb (dist/xion-esp8266) : xb l'écrit dans <xerboxion>/xion-esp8266 et le compile là. Les mots de passe Wi-Fi ne
//! passent que par l'environnement de la compilation : jamais écrits dans un fichier.

use crate::{cartes, conf, term};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

const INI: &str = include_str!("../../xion-esp8266/platformio.ini");
const MAIN: &str = include_str!("../../xion-esp8266/src/main.cpp");
const PI_H: &str = include_str!("../../xion-esp8266/src/pi_chiffres.h");

/// Les xions qui disent bonjour sur le réseau (UDP 8731), pendant `secs` secondes.
pub fn ecouter(secs: u64) -> Vec<(String, String)> {
    let mut vus: Vec<(String, String)> = vec![];
    let Ok(s) = UdpSocket::bind("0.0.0.0:8731") else { return vus };
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    let fin = Instant::now() + Duration::from_secs(secs);
    let mut b = [0u8; 2048];
    while Instant::now() < fin {
        if let Ok((n, de)) = s.recv_from(&mut b) {
            let t = String::from_utf8_lossy(&b[..n]).to_string();
            if t.contains("\"nom\"") && !vus.iter().any(|v| v.0 == de.ip().to_string()) {
                vus.push((de.ip().to_string(), t));
            }
        }
    }
    vus
}

fn est_esp(p: &serde_json::Value) -> bool {
    let f = p["famille"].as_str().unwrap_or("");
    matches!(f, "CH340" | "CH9102" | "CP210x" | "FTDI" | "Espressif")
}

pub fn lister() -> i32 {
    let l = cartes::lister();
    let ports = l["ports"].as_array().cloned().unwrap_or_default();
    println!();
    println!("  {}", term::cyan("en USB"));
    if ports.is_empty() {
        println!("    ◌ aucune carte (xb cartes : les pistes)");
    }
    for p in &ports {
        let quoi = if est_esp(p) { "→ xb xerbot flasher (le xion de l'ESP8266)" } else if p["carte"].as_str().unwrap_or("").contains("MKR") { "→ xb xerbot flasher (le xerbot MKR)" } else { "" };
        println!("    {} {}  {}  {}", term::vert("⇄"), p["port"].as_str().unwrap_or(""), p["carte"].as_str().unwrap_or(""), term::pale(quoi));
    }
    println!("  {}", term::cyan("sur le réseau (6 s d'écoute)"));
    let vus = ecouter(6);
    if vus.is_empty() {
        println!("    ◌ aucun xion ne se signale ici (même réseau ? un xion en point d'accès : rejoins son Wi-Fi)");
    }
    for (ip, t) in &vus {
        let j: serde_json::Value = serde_json::from_str(t).unwrap_or_default();
        let nv = j["voisins"].as_array().map(|v| v.len()).unwrap_or(0);
        println!("    {} {:<12} {:<16} {} · {} s · {nv} voisin(s) ESP-NOW · http://{ip}/", term::vert("●"), j["nom"].as_str().unwrap_or("?"), ip, j["puce"].as_str().unwrap_or(""), j["uptime"]);
        // CubionLink v0 : π ouvre le HELLO ; PI_DEPTH = les chiffres de π vérifiés (un de plus par année)
        if let Some(d) = j["cubionlink"]["pi_depth"].as_u64() {
            let pi = "3141592653589793";
            println!("      CubionLink v{} · π {d} chiffres ({}…) · année {} · uid {}", j["cubionlink"]["version"], &pi[..(d as usize).min(16)], j["cubionlink"]["annee"], j["cubionlink"]["uid"].as_str().unwrap_or(""));
        }
    }
    println!();
    0
}

fn pio() -> Option<PathBuf> {
    let h = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)?;
    let dans_penv = h.join(".platformio").join("penv").join(if cfg!(windows) { "Scripts" } else { "bin" }).join(if cfg!(windows) { "pio.exe" } else { "pio" });
    if dans_penv.is_file() {
        return Some(dans_penv);
    }
    let nom = if cfg!(windows) { "pio.exe" } else { "pio" };
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(nom)).find(|f| f.is_file()))
}

pub fn flasher(port: Option<String>, nom: Option<String>, wifi: Option<String>, mdp: Option<String>, ap_mdp: Option<String>) -> i32 {
    let port = match port {
        Some(p) => p,
        None => {
            let l = cartes::lister();
            let esps: Vec<String> = l["ports"].as_array().cloned().unwrap_or_default().iter().filter(|p| est_esp(p)).filter_map(|p| p["port"].as_str().map(String::from)).collect();
            match esps.len() {
                1 => esps[0].clone(),
                0 => {
                    println!("  ✗ aucune ESP en USB (xb xerbot pour voir ce qui est branché ; xb cartes pour les pistes)");
                    return 1;
                }
                _ => {
                    println!("  ✗ plusieurs ESP branchées : {} ; choisis : --port …", esps.join(", "));
                    return 1;
                }
            }
        }
    };
    let Some(pio) = pio() else {
        println!("  ✗ PlatformIO n'est pas là. Installe-le : pip install platformio (ou l'extension PlatformIO de VS Code), puis relance.");
        return 1;
    };
    let d = conf::home().join("xion-esp8266");
    if std::fs::create_dir_all(d.join("src")).is_err() || std::fs::write(d.join("platformio.ini"), INI).is_err() || std::fs::write(d.join("src").join("main.cpp"), MAIN).is_err() || std::fs::write(d.join("src").join("pi_chiffres.h"), PI_H).is_err() {
        println!("  ✗ impossible d'écrire {}", d.display());
        return 1;
    }
    let nom = nom.unwrap_or_else(|| "xion-3".into());
    println!("  ◌ le xion « {nom} » pour l'ESP8266 sur {port} ({})…", if wifi.is_some() { "il rejoindra ton Wi-Fi" } else { "en point d'accès" });
    let ok = Command::new(&pio)
        .args(["run", "-t", "upload", "--upload-port", &port])
        .current_dir(&d)
        .env("XION_NOM", &nom)
        .env("XION_WIFI", wifi.unwrap_or_default())
        .env("XION_MDP", mdp.unwrap_or_default())
        .env("XION_AP_MDP", ap_mdp.unwrap_or_default())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        println!("  ✗ le flash a échoué. Pistes : une ESP32 (pas une ESP8266) derrière ce port ; le port pris par un moniteur série (ferme-le) ; maintiens FLASH/BOOT au branchement");
        return 1;
    }
    crate::historique::ajouter("xerbot flasher", &format!("{nom} sur {port}"));
    println!("  {} {nom} flashé. Il dit bonjour toutes les 5 s : xb xerbot le voit (même réseau), ou rejoins son Wi-Fi « {nom} » puis http://192.168.4.1/", term::vert("✓"));
    0
}
