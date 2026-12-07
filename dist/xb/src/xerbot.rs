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
    println!("  {}", term::cyan("sur le réseau"));
    let att = term::Attente::new("j'écoute les bonjours des xions (6 s)…");
    let vus = ecouter(6);
    drop(att);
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
            println!("      CubionLink v{} · π {d} chiffres ({}…) · {} · uid {}", j["cubionlink"]["version"], &pi[..(d as usize).min(16)], match j["cubionlink"]["annee"].as_u64() { Some(a) if a > 0 => format!("année {a}"), _ => "pas encore l'heure (pas d'Internet : xb xerbot wifi)".into() }, j["cubionlink"]["uid"].as_str().unwrap_or(""));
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
    let avec_wifi = wifi.is_some();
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
    // (07.12, RS-7 : « on peut juste envoyer automatiquement le login du wifi de l'ordi ; c'est bien plus simple que tout soit automatique »)
    if !avec_wifi {
        std::thread::sleep(Duration::from_secs(3));
        if wifi_d_ici().is_some() {
            let _ = self::wifi(Some(port.clone()), None, None);
        }
    }
    println!("  {} {nom} flashé. Il dit bonjour toutes les 5 s : xb xerbot le voit (même réseau), ou rejoins son Wi-Fi « {nom} » puis http://192.168.4.1/", term::vert("✓"));
    0
}

/// Le Wi-Fi de cet ordinateur (le réseau où il est connecté, et son mot de passe enregistré), pour le donner au xion.
pub fn wifi_d_ici() -> Option<(String, String)> {
    if cfg!(windows) {
        let o = Command::new("netsh").args(["wlan", "show", "interfaces"]).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        let ssid = t.lines().find(|l| {
            let k = l.trim_start();
            k.starts_with("SSID") && !k.starts_with("SSID BSSID")
        })?.split_once(':')?.1.trim().to_string();
        if ssid.is_empty() {
            return None;
        }
        let o = Command::new("netsh").args(["wlan", "show", "profile", &format!("name={ssid}"), "key=clear"]).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        let mdp = t.lines().find(|l| l.contains("Key Content") || l.contains("Contenu de la cl") || l.contains("Schlüsselinhalt")).and_then(|l| l.split_once(':')).map(|x| x.1.trim().to_string()).unwrap_or_default();
        Some((ssid, mdp))
    } else {
        let o = Command::new("nmcli").args(["-t", "-f", "active,ssid", "dev", "wifi"]).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        let ssid = t.lines().find_map(|l| l.strip_prefix("yes:"))?.to_string();
        let o = Command::new("nmcli").args(["-s", "-g", "802-11-wireless-security.psk", "connection", "show", &ssid]).output().ok()?;
        Some((ssid, String::from_utf8_lossy(&o.stdout).trim().to_string()))
    }
}

/// Envoie une ligne au xion par le port série et rend ce qu'il répond (quelques secondes).
fn serie(port: &str, ligne: &str, secs: u64) -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    {
        use std::io::{Read, Write};
        let mut p = serialport::new(port, 115200).timeout(Duration::from_millis(300)).open().map_err(|e| format!("{port} : {e} (un moniteur série l'occupe ?)"))?;
        std::thread::sleep(Duration::from_millis(300));
        p.write_all(format!("{ligne}\n").as_bytes()).map_err(|e| e.to_string())?;
        let fin = Instant::now() + Duration::from_secs(secs);
        let mut tout = String::new();
        let mut b = [0u8; 512];
        while Instant::now() < fin {
            if let Ok(n) = p.read(&mut b) {
                tout.push_str(&String::from_utf8_lossy(&b[..n]));
                if tout.contains("\"ok\"") || tout.contains("\"inconnu\"") {
                    break;
                }
            }
        }
        Ok(tout)
    }
    #[cfg(target_os = "linux")]
    {
        use std::io::{Read, Write};
        let _ = Command::new("stty").args(["-F", port, "115200", "raw", "-echo"]).status();
        let mut f = std::fs::OpenOptions::new().read(true).write(true).open(port).map_err(|e| format!("{port} : {e}"))?;
        f.write_all(format!("{ligne}\n").as_bytes()).map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0u8; 512];
            while let Ok(n) = f.read(&mut b) {
                if n == 0 || tx.send(String::from_utf8_lossy(&b[..n]).to_string()).is_err() {
                    break;
                }
            }
        });
        let fin = Instant::now() + Duration::from_secs(secs);
        let mut tout = String::new();
        while Instant::now() < fin {
            if let Ok(t) = rx.recv_timeout(Duration::from_millis(200)) {
                tout.push_str(&t);
                if tout.contains("\"ok\"") || tout.contains("\"inconnu\"") {
                    break;
                }
            }
        }
        Ok(tout)
    }
}

fn un_port_esp(port: Option<String>) -> Option<String> {
    if port.is_some() {
        return port;
    }
    let l = cartes::lister();
    let v: Vec<String> = l["ports"].as_array().cloned().unwrap_or_default().iter().filter(|p| est_esp(p)).filter_map(|p| p["port"].as_str().map(String::from)).collect();
    (v.len() == 1).then(|| v[0].clone())
}

/// xb xerbot wifi [--port P] [--ssid S --mdp M] : donne au xion le Wi-Fi de cet ordinateur (ou celui donné), par le port série.
/// Le mot de passe ne s'affiche jamais et ne s'écrit dans aucun fichier : il va du profil Wi-Fi de l'ordinateur à l'EEPROM du xion.
pub fn wifi(port: Option<String>, ssid: Option<String>, mdp: Option<String>) -> i32 {
    let Some(port) = un_port_esp(port) else {
        println!("  ✗ pas de xion en USB (ou plusieurs : --port …)");
        return 1;
    };
    let (ssid, mdp) = match ssid {
        Some(s) => (s, mdp.unwrap_or_default()),
        None => match wifi_d_ici() {
            Some(x) => x,
            None => {
                println!("  ✗ cet ordinateur n'est pas en Wi-Fi (ou le profil n'est pas lisible) : --ssid … --mdp …, ou le partage de connexion du téléphone");
                return 1;
            }
        },
    };
    println!("  ◌ le Wi-Fi « {ssid} » pour le xion sur {port}…");
    match serie(&port, &format!("wifi {ssid}\t{mdp}"), 6) {
        Ok(r) if r.contains("\"ok\":\"wifi\"") => {
            println!("  {} reçu : il redémarre et rejoint « {ssid} » ; dans 10 s, xb xerbot le voit sur le réseau (et il prend l'heure : π passera le Nouvel An)", term::vert("✓"));
            0
        }
        Ok(_) => {
            println!("  ✗ pas de réponse du xion : son firmware est-il à jour (xb xerbot flasher) ?");
            1
        }
        Err(e) => {
            println!("  ✗ {e}");
            1
        }
    }
}
