//! xb cartes (07.12.2026) : reconnaître toutes les cartes branchées. RS-7 : « PlatformIO ça marche mais xb c'est encore nul pour
//! reconnaître les cartes, parce que le but c'est que ça fonctionne vraiment avec tout » (ce soir : une ESP8266 derrière un FTDI prise pour
//! une MKR ; un RP2040 en BOOTSEL qui n'apparaît pas en COM).
//!
//! Lecture seule. Chaque port série USB est lu avec son identifiant matériel (VID:PID, fabricant, produit, numéro de série) ; la table dit
//! la puce probable et l'outil pour la flasher (Rust d'abord : espflash, probe-rs). Les cartes en mode chargeur USB (UF2 : RP2040 en
//! BOOTSEL, cartes Adafruit) sont des disques, pas des ports : elles sont cherchées à part (le fichier INFO_UF2.TXT).
//! Linux : /sys/class/tty (sans libudev) ; Windows et macOS : la crate serialport.

use serde_json::{json, Value};

#[derive(Debug, Clone, Default)]
pub struct Port {
    pub nom: String,
    pub vid: u16,
    pub pid: u16,
    pub fabricant: String,
    pub produit: String,
    pub serie: String,
}

/// Ce que dit un VID:PID : (famille, puce ou carte probable, l'outil pour la flasher).
pub fn reconnaitre(vid: u16, pid: u16) -> (&'static str, &'static str, &'static str) {
    match (vid, pid) {
        (0x2341 | 0x2a03, 0x8054 | 0x0054) => ("Arduino", "MKR WiFi 1010 (SAMD21 + NINA-W102)", "arduino-cli (cœur arduino:samd) ; double-clic sur RESET = le chargeur"),
        (0x2341 | 0x2a03, 0x8057 | 0x0057) => ("Arduino", "Nano 33 IoT (SAMD21)", "arduino-cli (arduino:samd)"),
        (0x2341 | 0x2a03, 0x0043 | 0x0001 | 0x0243) => ("Arduino", "Uno (ATmega328P)", "arduino-cli (arduino:avr:uno) ; en Rust : avr-hal + ravedude"),
        (0x2341 | 0x2a03, 0x0042 | 0x0010) => ("Arduino", "Mega 2560", "arduino-cli (arduino:avr:mega)"),
        (0x2341 | 0x2a03, 0x0058) => ("Arduino", "Nano Every (ATmega4809)", "arduino-cli (arduino:megaavr)"),
        (0x2341 | 0x2a03, _) => ("Arduino", "une carte Arduino officielle", "arduino-cli board list donne le modèle exact"),
        (0x0403, 0x6001 | 0x6010 | 0x6011 | 0x6014 | 0x6015) => ("FTDI", "adaptateur USB-série : souvent une ESP8266/ESP32 (Huzzah, NodeMCU) ou une carte AVR", "xb sonde la puce (espflash board-info) ; ESP : espflash / esptool / PlatformIO"),
        (0x1a86, 0x7523 | 0x5523) => ("CH340", "un clone : D1 mini, NodeMCU, Nano chinois", "ESP : espflash / esptool ; AVR : arduino-cli (--carte arduino:avr:nano:cpu=atmega328old)"),
        (0x1a86, 0x55d4 | 0x55d3) => ("CH9102", "un clone récent (USB-C) : D1 mini v4, ESP32 DevKit", "espflash / esptool"),
        (0x10c4, 0xea60 | 0xea70) => ("CP210x", "une ESP32 DevKit (ou NodeMCU v2)", "espflash (Rust) / esptool / PlatformIO"),
        (0x303a, 0x1001) => ("Espressif", "ESP32-C3 / S3 / C6 en USB natif (série + JTAG)", "espflash (Rust) : la carte des bions"),
        (0x303a, _) => ("Espressif", "une puce Espressif en USB natif", "espflash (Rust)"),
        (0x2e8a, 0x0003) => ("Raspberry Pi", "RP2040 en BOOTSEL (chargeur USB)", "copier le .uf2 sur le disque RPI-RP2 (ou picotool) ; en Rust : elf2uf2-rs, probe-rs"),
        (0x2e8a, 0x000f) => ("Raspberry Pi", "RP2350 en BOOTSEL (Pico 2)", "copier le .uf2 sur le disque RP2350"),
        (0x2e8a, 0x0005 | 0x000a | 0x0009) => ("Raspberry Pi", "Pico / RP2040 (série : MicroPython ou un programme)", "BOOTSEL appuyé au branchement → le disque RPI-RP2"),
        (0x2e8a, _) => ("Raspberry Pi", "une carte Raspberry Pi (RP2040/RP2350)", "BOOTSEL au branchement → UF2"),
        (0x239a, _) => ("Adafruit", "une carte Adafruit (souvent UF2 : double-clic sur RESET)", "UF2, ou arduino-cli / PlatformIO"),
        (0x0483, 0x374b | 0x374e | 0x3748 | 0x3752) => ("ST", "ST-Link (une carte STM32 Nucleo / Discovery)", "probe-rs (Rust)"),
        (0x0483, 0x5740) => ("ST", "STM32 en USB série (CDC)", "probe-rs, ou dfu-util en mode DFU"),
        (0x0483, 0xdf11) => ("ST", "STM32 en mode DFU", "dfu-util / probe-rs"),
        (0x1366, _) => ("SEGGER", "sonde J-Link", "probe-rs (Rust)"),
        (0x0d28, 0x0204) => ("Arm", "DAPLink (micro:bit, cartes mbed)", "probe-rs (Rust) ; ou copier le .hex sur le disque"),
        (0x16c0, 0x0483 | 0x0478) => ("PJRC", "Teensy", "teensy_loader_cli"),
        (0x1d50, 0x6018) => ("Black Magic", "Black Magic Probe", "gdb"),
        (0x067b, 0x2303) => ("Prolific", "adaptateur USB-série PL2303", "selon la carte derrière"),
        _ => ("inconnu", "inconnue", "envoie l'identifiant (VID:PID) : il entre dans la table"),
    }
}

#[cfg(target_os = "linux")]
fn ports() -> Vec<Port> {
    let mut v = vec![];
    let Ok(d) = std::fs::read_dir("/sys/class/tty") else { return v };
    for e in d.flatten() {
        let nom = e.file_name().to_string_lossy().to_string();
        if !(nom.starts_with("ttyUSB") || nom.starts_with("ttyACM")) {
            continue;
        }
        let Ok(mut p) = std::fs::canonicalize(e.path().join("device")) else { continue };
        let lire = |dir: &std::path::Path, f: &str| std::fs::read_to_string(dir.join(f)).map(|s| s.trim().to_string()).unwrap_or_default();
        // on remonte jusqu'au périphérique USB (celui qui a idVendor)
        let mut port = Port { nom: format!("/dev/{nom}"), ..Default::default() };
        for _ in 0..6 {
            if p.join("idVendor").is_file() {
                port.vid = u16::from_str_radix(&lire(&p, "idVendor"), 16).unwrap_or(0);
                port.pid = u16::from_str_radix(&lire(&p, "idProduct"), 16).unwrap_or(0);
                port.fabricant = lire(&p, "manufacturer");
                port.produit = lire(&p, "product");
                port.serie = lire(&p, "serial");
                break;
            }
            if !p.pop() {
                break;
            }
        }
        v.push(port);
    }
    v.sort_by(|a, b| a.nom.cmp(&b.nom));
    v
}

#[cfg(not(target_os = "linux"))]
fn ports() -> Vec<Port> {
    let mut v = vec![];
    if let Ok(l) = serialport::available_ports() {
        for p in l {
            let mut port = Port { nom: p.port_name.clone(), ..Default::default() };
            if let serialport::SerialPortType::UsbPort(u) = p.port_type {
                port.vid = u.vid;
                port.pid = u.pid;
                port.fabricant = u.manufacturer.unwrap_or_default();
                port.produit = u.product.unwrap_or_default();
                port.serie = u.serial_number.unwrap_or_default();
            }
            v.push(port);
        }
    }
    v
}

/// Les cartes en mode chargeur UF2 : un disque qui contient INFO_UF2.TXT (RP2040 en BOOTSEL, Adafruit, micro:bit…).
fn disques_uf2() -> Vec<(String, String)> {
    let mut lieux: Vec<std::path::PathBuf> = vec![];
    if cfg!(windows) {
        for l in b'D'..=b'Z' {
            lieux.push(std::path::PathBuf::from(format!("{}:\\", l as char)));
        }
    } else {
        // les points de montage (/media/<user>/RPI-RP2, /run/media/…, /Volumes/RPI-RP2)
        if let Ok(t) = std::fs::read_to_string("/proc/mounts") {
            for l in t.lines() {
                if let Some(m) = l.split_whitespace().nth(1) {
                    if m.starts_with("/media") || m.starts_with("/run/media") || m.starts_with("/mnt") {
                        lieux.push(m.replace("\\040", " ").into());
                    }
                }
            }
        }
        if let Ok(d) = std::fs::read_dir("/Volumes") {
            lieux.extend(d.flatten().map(|e| e.path()));
        }
    }
    let mut v = vec![];
    for l in lieux {
        let f = l.join("INFO_UF2.TXT");
        if let Ok(t) = std::fs::read_to_string(&f) {
            let carte = t.lines().find_map(|x| x.strip_prefix("Board-ID:")).map(|s| s.trim().to_string()).or_else(|| t.lines().nth(1).map(|s| s.trim().to_string())).unwrap_or_default();
            v.push((l.display().to_string(), carte));
        }
    }
    v
}

pub fn lister() -> Value {
    let ps: Vec<Value> = ports()
        .iter()
        .map(|p| {
            let (famille, carte, outil) = reconnaitre(p.vid, p.pid);
            json!({ "port": p.nom, "vid_pid": format!("{:04x}:{:04x}", p.vid, p.pid), "fabricant": p.fabricant, "produit": p.produit,
                    "serie": p.serie, "famille": famille, "carte": carte, "outil": outil })
        })
        .collect();
    let uf2: Vec<Value> = disques_uf2().iter().map(|(l, c)| json!({ "disque": l, "carte": c, "outil": "copier le .uf2 sur ce disque" })).collect();
    json!({ "ports": ps, "uf2": uf2 })
}

pub fn lancer(json_out: bool) -> i32 {
    let r = lister();
    if json_out {
        println!("{r}");
        return 0;
    }
    use crate::term;
    println!();
    let ps = r["ports"].as_array().cloned().unwrap_or_default();
    let uf2 = r["uf2"].as_array().cloned().unwrap_or_default();
    if ps.is_empty() && uf2.is_empty() {
        println!("  {} aucune carte en USB", term::jaune("◌"));
        println!("  {}", term::pale("1. le câble : beaucoup ne font que charger (essaie celui d'un téléphone qui transfère des fichiers)"));
        println!("  {}", term::pale("2. le pilote (Windows) : CH340/CH9102 → pilote WCH ; CP210x → pilote Silicon Labs ; FTDI → Windows Update"));
        println!("  {}", term::pale("3. un RP2040 : BOOTSEL appuyé en branchant → un disque RPI-RP2 ; une MKR : double-clic sur RESET"));
        println!();
        return 0;
    }
    for p in &ps {
        let qui = [p["fabricant"].as_str().unwrap_or(""), p["produit"].as_str().unwrap_or("")].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        println!("  {} {}  {}  {}", term::vert("⇄"), p["port"].as_str().unwrap_or(""), term::pale(p["vid_pid"].as_str().unwrap_or("")), term::pale(&qui));
        println!("      {} {}", term::cyan(p["famille"].as_str().unwrap_or("")), p["carte"].as_str().unwrap_or(""));
        println!("      {}", term::pale(&format!("→ {}", p["outil"].as_str().unwrap_or(""))));
    }
    for u in &uf2 {
        println!("  {} {}  {}", term::vert("⊟"), u["disque"].as_str().unwrap_or(""), term::pale("chargeur UF2"));
        println!("      {} {}", term::cyan("UF2"), u["carte"].as_str().unwrap_or(""));
        println!("      {}", term::pale("→ copier le .uf2 sur ce disque"));
    }
    println!();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_table() {
        assert_eq!(reconnaitre(0x0403, 0x6001).0, "FTDI");
        assert!(reconnaitre(0x2341, 0x8054).1.contains("MKR WiFi 1010"));
        assert!(reconnaitre(0x2e8a, 0x0003).1.contains("BOOTSEL"));
        assert!(reconnaitre(0x303a, 0x1001).1.contains("ESP32-C3"));
        assert_eq!(reconnaitre(0xdead, 0xbeef).0, "inconnu");
    }
}
