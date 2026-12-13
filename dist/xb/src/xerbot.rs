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
    crate::bion::noter(&vus);   // (11.12) xb ou : le dernier endroit de chaque appareil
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
        let quoi = if est_esp(p) { "le xion de l'ESP8266" } else if p["carte"].as_str().unwrap_or("").contains("MKR") { "le xerbot MKR" } else { "" };
        let nom = nom_de(p).map(|n| term::vert(&format!("◈ {n}  "))).unwrap_or_default();
        println!("    {} {}  {nom}{}  {}", term::vert("⇄"), p["port"].as_str().unwrap_or(""), p["carte"].as_str().unwrap_or(""), term::pale(quoi));
    }
    if ports.iter().any(|p| role_de(p).is_some()) {
        println!("    {}", term::pale("tout flasher à la suite : xb xerbot flasher tout · donner un nom : xb xerbot nommer <port> <nom>"));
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

pub fn pio_public() -> Option<PathBuf> {
    pio()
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
    flasher_avec(port, nom, wifi, mdp, ap_mdp, None)
}

/// (11.12.2026, RS-7 : « il a un ESP32 et xb xerbot flasher ne marche pas encore sur son truc ; il faut améliorer la commande pour les
/// xerbots ») : la puce derrière ce port, demandée à la carte (esptool, le paquet de PlatformIO), et l'env de platformio.ini qui lui va.
/// XB_PUCE (ou --puce) la force : esp8266, esp32, esp32c3, esp32s3.
fn puce(pio: &std::path::Path, port: &str) -> Option<(String, &'static str)> {
    if let Ok(f) = std::env::var("XB_PUCE") { return env_de(&f).map(|e| (f.to_uppercase(), e)); }
    let o = Command::new(pio).args(["pkg", "exec", "-p", "platformio/tool-esptoolpy", "--", "esptool.py", "--port", port, "chip_id"]).output().ok()?;
    let t = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let l = t.lines().find(|l| l.contains("Chip is"))?.split("Chip is").nth(1)?.trim().to_string();
    env_de(&l).map(|e| (l, e))
}

fn env_de(puce: &str) -> Option<&'static str> {
    let p = puce.to_uppercase().replace(['-', '_', ' '], "");
    if p.starts_with("ESP32C3") { Some("esp32c3") } else if p.starts_with("ESP32S3") { Some("esp32s3") } else if p.starts_with("ESP32S2") || p.starts_with("ESP32C6") || p.starts_with("ESP32H2") { None }
    else if p.starts_with("ESP8266") || p == "D1MINI" { Some("d1_mini") } else if p.starts_with("ESP32") { Some("esp32dev") } else { None }
}

/// La même chose ; `journal` : la sortie de la compilation va dans ce fichier (le flash en parallèle : une carte par fil, sans mélanger).
pub fn flasher_avec(port: Option<String>, nom: Option<String>, wifi: Option<String>, mdp: Option<String>, ap_mdp: Option<String>, journal: Option<PathBuf>) -> i32 {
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
    let nom_d = nom.clone().unwrap_or_else(|| "xion-3".into());
    // (07.12) un dossier par carte : le nom est compilé dedans, et deux cartes se compilent en même temps sans se marcher dessus
    let d = conf::home().join("xion-esp8266").join(nom_d.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>());
    if std::fs::create_dir_all(d.join("src")).is_err() || std::fs::write(d.join("platformio.ini"), INI).is_err() || std::fs::write(d.join("src").join("main.cpp"), MAIN).is_err() || std::fs::write(d.join("src").join("pi_chiffres.h"), PI_H).is_err() {
        println!("  ✗ impossible d'écrire {}", d.display());
        return 1;
    }
    let nom = nom.unwrap_or_else(|| "xion-3".into());
    let avec_wifi = wifi.is_some();
    // la puce : demandée à la carte ; sans réponse, l'ESP8266 (la D1 mini) comme avant
    let (laquelle, env) = match puce(&pio, &port) {
        Some(x) => x,
        None => {
            if std::env::var("XB_PUCE").is_ok() { println!("  ✗ --puce : esp8266, esp32, esp32c3 ou esp32s3"); return 1; }
            println!("    {}", term::pale("◇ la carte n'a pas dit sa puce (le port pris ? le bouton BOOT ?) : je compile pour l'ESP8266 ; une ESP32 : --puce esp32"));
            ("ESP8266 ?".to_string(), "d1_mini")
        }
    };
    println!("  ◌ {} « {nom} » pour la puce {laquelle} (env {env}) sur {port} ({})…", if nom.starts_with("bion-") { "le bion" } else { "le xion" }, if wifi.is_some() { "il rejoindra ton Wi-Fi" } else { "en point d'accès" });
    let (w, m, a) = (wifi.unwrap_or_default(), mdp.unwrap_or_default(), ap_mdp.unwrap_or_default());
    // (10.12) la clé du xion : le firmware rejoint n'importe quel xion-* avec elle, et en fait la clé de son propre point d'accès
    let cle = crate::joindre::cle().unwrap_or_default();
    if cle.is_empty() { println!("    {}", term::pale("◇ pas de clé du xion ici (xb xion cle-wifi) : il ne rejoindra que le Wi-Fi donné")); }
    let essai = || {
        let mut c = Command::new(&pio);
        c.args(["run", "-e", env, "-t", "upload", "--upload-port", &port]).current_dir(&d).env("XION_NOM", &nom).env("XION_WIFI", &w).env("XION_MDP", &m).env("XION_AP_MDP", &a).env("XION_CLE", &cle);
        if let Some(j) = &journal {
            if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(j) {
                if let Ok(f2) = f.try_clone() {
                    c.stdout(f).stderr(f2);
                }
            }
        }
        c.status().map(|s| s.success()).unwrap_or(false)
    };
    // (07.12, COM16 : « PermissionError 13, un périphérique ne fonctionne pas correctement ») : un port USB-série qui refuse une fois
    // (le clone CH340 juste après un autre flash) passe souvent au deuxième essai
    let mut ok = essai();
    if !ok {
        println!("  ◌ {nom} : le flash a raté, je réessaie dans 3 s…");
        std::thread::sleep(Duration::from_secs(3));
        ok = essai();
    }
    if !ok {
        println!("  ✗ le flash a échoué (puce {laquelle}, env {env}). Pistes : forcer la puce (--puce esp32, esp32c3, esp32s3, esp8266) ; le port pris par un moniteur série (ferme-le) ; maintiens BOOT au branchement (une ESP32 qui ne passe pas seule en mode flash)");
        return 1;
    }
    crate::historique::ajouter("xerbot flasher", &format!("{nom} sur {port}"));
    // (07.12, RS-7 : « on peut juste envoyer automatiquement le login du wifi de l'ordi ; c'est bien plus simple que tout soit automatique »)
    if !avec_wifi {
        std::thread::sleep(Duration::from_secs(3));
        if let Some((ss, mm)) = wifi_pour_xions() {
            let _ = self::wifi(Some(port.clone()), Some(ss), Some(mm));
        }
    }
    println!("  {} {nom} flashé. Il dit bonjour toutes les 5 s : xb xerbot le voit (même réseau), ou rejoins son Wi-Fi « {nom} » puis http://192.168.4.1/", term::vert("✓"));
    0
}

/// la seule ESP branchée en USB (sinon un message, et le code de sortie)
fn port_esp() -> Result<String, i32> {
    let l = cartes::lister();
    let esps: Vec<String> = l["ports"].as_array().cloned().unwrap_or_default().iter().filter(|p| est_esp(p)).filter_map(|p| p["port"].as_str().map(String::from)).collect();
    match esps.len() {
        1 => Ok(esps[0].clone()),
        0 => { println!("  ✗ aucune ESP en USB (xb xerbot pour voir ce qui est branché)"); Err(1) }
        _ => { println!("  ✗ plusieurs ESP branchées : {} ; choisis : --port …", esps.join(", ")); Err(1) }
    }
}

/// le chemin stable d'un port série (Linux : /dev/serial/by-id/…, qui ne change pas d'un branchement à l'autre)
fn port_stable(port: &str) -> String {
    let c = std::fs::canonicalize(port).ok();
    std::fs::read_dir("/dev/serial/by-id").ok().and_then(|d| d.flatten().map(|e| e.path()).find(|p| std::fs::canonicalize(p).ok() == c && c.is_some()))
        .map(|p| p.display().to_string()).unwrap_or_else(|| port.to_string())
}

/// (11.12.2026, RS-7 : « xb rosa flasher : ça va tout lui donner pour qu'il devienne un élément en plus de Rosa ») : sur le Pi de Rosa, l'ESP
/// branchée en USB reçoit le xion (sa puce demandée à la carte), puis devient un élément de Rosa : inscrite sous son port stable
/// (rosa element ajouter), ouverte par Rosa (son état, ses commandes : xb rosa element <nom> "esc p=13 us=1000"). Rosa est arrêtée pendant le
/// flash (deux programmes sur un port série se volent les octets), puis relancée.
pub fn flasher_rosa(port: Option<String>, nom: Option<String>, wifi: Option<String>, mdp: Option<String>) -> i32 {
    let port = match port { Some(p) => p, None => match port_esp() { Ok(p) => p, Err(c) => return c } };
    let bin = crate::rosa::binaire();
    let inscrits = bin.as_ref().and_then(|b| Command::new(b).args(["element"]).output().ok()).map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let nom = nom.unwrap_or_else(|| (1..).map(|i| format!("rosa-esp-{i}")).find(|n| !inscrits.contains(&format!("{n} "))).unwrap_or_else(|| "rosa-esp-1".into()));
    let active = Command::new("systemctl").args(["is-active", "rosa.service"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim() == "active").unwrap_or(false);
    if active { println!("  ◌ rosa s'arrête le temps du flash"); let _ = Command::new("sudo").args(["-n", "systemctl", "stop", "rosa.service"]).status(); }
    let code = flasher_avec(Some(port.clone()), Some(nom.clone()), wifi, mdp, None, None);
    let mut fin = code;
    if code == 0 && (!cfg!(target_os = "linux") || bin.is_none()) {
        // (11.12) l'ESP est branchée ici, pas sur le Pi de Rosa : elle rejoint le Wi-Fi, et Rosa l'inscrit à son adresse réseau
        println!("  ◌ j'attends que {nom} dise bonjour sur le réseau (25 s au plus)…");
        let t0 = std::time::Instant::now();
        let mut ip = None;
        while ip.is_none() && t0.elapsed().as_secs() < 25 { ip = ecouter(5).into_iter().find(|(_, t)| t.contains(&format!("\"nom\":\"{nom}\""))).map(|x| x.0); }
        fin = match ip {
            Some(ip) => crate::rosa::inscrire_distant(&[], &nom, &format!("http://{ip}")),
            None => { println!("  ✗ {nom} ne s'est pas montré sur le réseau : xb xerbot wifi --port {port}, puis xb rosa element ajouter {nom} http://<son ip>"); 1 }
        };
        if fin == 0 { println!("  {} {nom} est un élément de Rosa (par le Wi-Fi). Essaie : xb rosa element {nom} gpio · xb rosa element {nom} \"esc p=D5 us=1000\"", term::vert("✓")); }
        return fin;
    }
    if code == 0 {
        let stable = port_stable(&port);
        match &bin {
            Some(b) if Command::new(b).args(["element", "ajouter", &nom, &stable]).status().map(|s| s.success()).unwrap_or(false) => {}
            _ => { println!("  ✗ je n'ai pas pu l'inscrire chez Rosa : rosa element ajouter {nom} {stable}"); fin = 1; }
        }
    }
    if active { let ok = Command::new("sudo").args(["-n", "systemctl", "restart", "rosa.service"]).status().map(|s| s.success()).unwrap_or(false); println!("  {} rosa relancée", if ok { "◈" } else { "✗ (sudo systemctl restart rosa)" }); }
    if fin == 0 {
        println!("  {} {nom} est un élément de Rosa. Essaie : xb rosa element {nom} gpio · xb rosa element {nom} \"esc p=13 us=1000\"", term::vert("✓"));
    }
    fin
}

/// (07.12, RS-7 : « ils n'arrivent pas à se connecter à mon Wi-Fi local avec mon PC ») : le Wi-Fi à donner aux xions. D'abord le partage de
/// connexion de cet ordinateur (xb reseau : son nom et son mot de passe sont dans la config de xb) : il marche partout, à la HEIG comme au
/// Chill Out. Sinon le Wi-Fi où l'ordinateur est connecté, sauf un réseau d'entreprise (HEIG-VD, eduroam : identifiant + mot de passe,
/// qu'une ESP8266 ne sait pas rejoindre).
/// (12.12, RS-7 : « le xion, c'est le Wi-Fi actuel, il s'appelle xion : c'est le premier vrai xion, parce que c'est avec de la fibre ;
/// le Wi-Fi xion doit être envoyé au bion-1 ») : le réseau qui s'appelle « xion » passe avant tout, dès que ce PC le connaît (son profil
/// enregistré), même branché par câble ou sur le partage de connexion.
pub const WIFI_XION: &str = "xion";

pub fn wifi_pour_xions() -> Option<(String, String)> {
    if let Some(x) = wifi_nomme(WIFI_XION) { return Some(x); }
    let k = conf::lire();
    if let Some(r) = k.get("reseau") {
        if let (Some(s), Some(m)) = (r["ssid"].as_str(), r["mdp"].as_str()) {
            if !s.is_empty() && m.len() >= 8 {
                return Some((s.to_string(), m.to_string()));
            }
        }
    }
    wifi_d_ici().filter(|_| !wifi_entreprise())
}

/// Le Wi-Fi de cet ordinateur est-il un réseau d'entreprise (802.1X) ?
fn wifi_entreprise() -> bool {
    if cfg!(windows) {
        let t = Command::new("netsh").args(["wlan", "show", "interfaces"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        t.lines().any(|l| (l.contains("Authenti") || l.contains("Authentifizierung")) && (l.contains("Entreprise") || l.contains("Enterprise") || l.contains("Unternehmen") || l.contains("802.1X")))
    } else {
        let t = Command::new("nmcli").args(["-t", "-f", "active,security", "dev", "wifi"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        t.lines().any(|l| l.starts_with("yes:") && l.contains("802.1X"))
    }
}

/// Un Wi-Fi que ce PC connaît (son profil enregistré, et son mot de passe), qu'il y soit connecté ou pas
pub fn wifi_nomme(ssid: &str) -> Option<(String, String)> {
    let mdp = if cfg!(windows) {
        let o = Command::new("netsh").args(["wlan", "show", "profile", &format!("name={ssid}"), "key=clear"]).output().ok()?;
        if !o.status.success() { return None; }
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        t.lines().find(|l| l.contains("Key Content") || l.contains("Contenu de la cl") || l.contains("Schlüsselinhalt")).and_then(|l| l.split_once(':')).map(|x| x.1.trim().to_string())?
    } else {
        let o = Command::new("nmcli").args(["-s", "-g", "802-11-wireless-security.psk", "connection", "show", ssid]).output().ok()?;
        if !o.status.success() { return None; }
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    (mdp.len() >= 8).then(|| (ssid.to_string(), mdp))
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
        None => match wifi_pour_xions() {
            Some(x) => x,
            None => {
                println!("  ✗ pas de Wi-Fi à donner : lance le partage de connexion de ce PC (xb reseau), ou --ssid … --mdp … (un réseau d'entreprise comme HEIG-VD ou eduroam ne marche pas pour une ESP8266)");
                return 1;
            }
        },
    };
    println!("  ◌ le Wi-Fi « {ssid} » pour le xion sur {port}…");
    // (11.12) juste après un flash, l'ESP redémarre encore : trois essais, 3 s entre chacun
    let mut r = serie(&port, &format!("wifi {ssid}\t{mdp}"), 6);
    for _ in 0..2 {
        if matches!(&r, Ok(x) if x.contains("\"ok\":\"wifi\"")) { break; }
        std::thread::sleep(std::time::Duration::from_secs(3));
        r = serie(&port, &format!("wifi {ssid}\t{mdp}"), 6);
    }
    match r {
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

// ---------- le nom de chaque carte, et tout flasher à la suite (07.12) ----------
// RS-7 : « ça doit flasher chaque xerbot l'un après l'autre, vu que tout est connecté ; ou labelliser les xerbots ou les xions, parce qu'il
// y a des différences ». Une carte est reconnue par son numéro de série USB (il la suit d'un port à l'autre) ; sans numéro (les clones
// CH340), par son port. Son nom et son rôle sont gardés dans la config de xb ; une carte sans nom en reçoit un au premier flash, que xb dit
// (à écrire sur une étiquette, la P-touch).

fn cle(p: &serde_json::Value) -> String {
    match p["serie"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(s) => format!("usb:{}:{s}", p["vid_pid"].as_str().unwrap_or("")),
        None => format!("port:{}:{}", p["vid_pid"].as_str().unwrap_or(""), p["port"].as_str().unwrap_or("")),
    }
}

fn role_de(p: &serde_json::Value) -> Option<&'static str> {
    let c = p["carte"].as_str().unwrap_or("");
    if c.contains("MKR") || c.contains("Nano 33") {
        Some("xerbot-mkr")
    } else if est_esp(p) {
        Some("xion-esp8266")
    } else {
        None
    }
}

fn noms() -> serde_json::Map<String, serde_json::Value> {
    conf::lire().get("cartes_noms").and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

/// Le nom donné à cette carte, s'il y en a un.
pub fn nom_de(p: &serde_json::Value) -> Option<String> {
    noms().get(&cle(p)).and_then(|v| v["nom"].as_str().map(String::from))
}

fn poser_nom(p: &serde_json::Value, nom: &str, role: &str) -> bool {
    let mut k = conf::lire();
    let mut n = noms();
    n.insert(cle(p), serde_json::json!({ "nom": nom, "role": role, "vu": p["carte"], "le": conf::maintenant() }));
    k.insert("cartes_noms".into(), serde_json::Value::Object(n));
    conf::ecrire(&k).is_ok()
}

/// xb xerbot nommer <port> <nom> : donner un nom à la carte branchée sur ce port.
pub fn nommer(port: Option<&str>, nom: Option<&str>) -> i32 {
    let (Some(port), Some(nom)) = (port, nom) else {
        println!("  xb xerbot nommer <port> <nom>   (ex. xb xerbot nommer COM16 xion-5) ; xb xerbot montre les ports");
        return 1;
    };
    let l = cartes::lister();
    let Some(p) = l["ports"].as_array().and_then(|v| v.iter().find(|p| p["port"].as_str().map(|x| x.eq_ignore_ascii_case(port)).unwrap_or(false)).cloned()) else {
        println!("  ✗ rien sur {port} (xb xerbot pour la liste)");
        return 1;
    };
    let role = role_de(&p).unwrap_or("autre");
    if !poser_nom(&p, nom, role) {
        println!("  ✗ la config de xb ne s'écrit pas");
        return 1;
    }
    let suit = if cle(&p).starts_with("usb:") { "son numéro de série : le nom la suit sur n'importe quel port" } else { "pas de numéro de série (un clone) : le nom tient à ce port, garde-la sur le même" };
    println!("  {} {port} s'appelle {nom} ({role}) ; {suit}", term::vert("✓"));
    0
}

/// xb xerbot flasher tout : chaque carte reconnue, TOUTES EN MÊME TEMPS (07.12, RS-7 : « c'est déjà une dinguerie le flash à la série, il
/// faut maintenant flasher en parallèle ») : un fil par carte ; chaque ESP se compile dans son dossier et écrit dans son journal
/// (<xerboxion>/etat/flash-<nom>.log), la MKR passe par le xb JS. Une carte sans nom en reçoit un (xion-3, puis le prochain libre), gardé et
/// dit. Un échec n'arrête pas les autres.
pub fn flasher_tout() -> i32 {
    let l = cartes::lister();
    let ports: Vec<serde_json::Value> = l["ports"].as_array().cloned().unwrap_or_default().into_iter().filter(|p| role_de(p).is_some()).collect();
    if ports.is_empty() {
        println!("  ✗ aucune carte à flasher (ni ESP, ni MKR) : xb xerbot montre ce qui est branché");
        return 1;
    }
    let mut pris: Vec<String> = noms().values().filter_map(|v| v["nom"].as_str().map(String::from)).collect();
    let prochain = |pris: &mut Vec<String>| -> String {
        let mut i = 3;
        loop {
            let n = format!("xion-{i}");
            if !pris.contains(&n) {
                pris.push(n.clone());
                return n;
            }
            i += 1;
        }
    };
    let wifi = wifi_pour_xions();
    match &wifi {
        Some((ss, _)) => println!("  {} les xions rejoindront « {ss} »", term::vert("◈")),
        None => println!("  {} pas de Wi-Fi à leur donner (xb reseau lance le partage de connexion de ce PC) : ils resteront en point d'accès", term::jaune("◇")),
    }
    let mut taches = vec![];
    for p in &ports {
        let port = p["port"].as_str().unwrap_or("").to_string();
        let role = role_de(p).unwrap_or("").to_string();
        let nom = match nom_de(p) {
            Some(n) => n,
            None => {
                let n = if role == "xerbot-mkr" { "xerbot-mkr".to_string() } else { prochain(&mut pris) };
                poser_nom(p, &n, &role);
                println!("    {} {port} n'avait pas de nom : {n} (écris-le sur une étiquette)", term::jaune("◇"));
                n
            }
        };
        taches.push((nom, port, role));
    }
    let journaux = conf::home().join("etat");
    let _ = std::fs::create_dir_all(&journaux);
    println!("  {} {} carte(s) en même temps :", term::cyan("⇄"), taches.len());
    for (n, p, _) in &taches {
        println!("    ▸ {n} sur {p}  {}", term::pale(&format!("(son journal : {})", journaux.join(format!("flash-{n}.log")).display())));
    }
    let att = term::Attente::new("je compile et je flashe, en parallèle (la première fois : quelques minutes)…");
    let fils: Vec<_> = taches
        .into_iter()
        .map(|(nom, port, role)| {
            let j = journaux.join(format!("flash-{nom}.log"));
            let _ = std::fs::write(&j, "");
            let wifi = wifi.clone();
            std::thread::spawn(move || {
                let code = if role == "xerbot-mkr" {
                    // le croquis du xerbot (xb JS) : il trouve la carte lui-même ; le port seulement (07.12 : « --carte » le faisait trébucher)
                    crate::passer_ou_dire(&["xerbot".into(), "flasher".into(), "--port".into(), port.clone()])
                } else {
                    let (w, m) = wifi.map(|(a, b)| (Some(a), Some(b))).unwrap_or((None, None));
                    flasher_avec(Some(port.clone()), Some(nom.clone()), w, m, None, Some(j))
                };
                (nom, port, code == 0)
            })
        })
        .collect();
    let bilan: Vec<(String, String, bool)> = fils.into_iter().filter_map(|f| f.join().ok()).collect();
    drop(att);
    println!();
    for (n, p, ok) in &bilan {
        let j = journaux.join(format!("flash-{n}.log"));
        println!("  {} {n} ({p}){}", if *ok { term::vert("✓") } else { "✗".to_string() }, if *ok { String::new() } else { term::pale(&format!("  le journal : {}", j.display())) });
    }
    if bilan.iter().all(|b| b.2) { 0 } else { 1 }
}
