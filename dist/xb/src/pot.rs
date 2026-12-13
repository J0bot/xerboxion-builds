//! ⚠ xb pot : le pot de miel (12.12.2026). RS-7, après la vérification de la sécurité du réseau : « il faut avoir des honeypot pour gérer
//! du zbeul ». De faux services que personne de légitime n'appelle : telnet (23, 2323), le bureau à distance (3389), VNC (5900), une
//! base (3306). Dans le xion (le Wi-Fi, le VPN), personne n'a de raison d'y frapper : chaque visite est un intrus (ou un appareil
//! infecté) qui fouille. Elle est notée dans le tsoin <xerboxion>/tsoins/pot-<machine>.jsonl (l'heure, d'où, le port, ce qu'il a envoyé)
//! et dite tout de suite ; la machine à tsoins (et Qwen) la lisent avec le reste.
//!   xb pot [--ports 23,2323,3389,5900,3306]   tendre le pot sur cette machine (Ctrl+C pour finir)
//!   xb pot journal                             les dernières visites
//! Ce qui vient d'Internet (une adresse publique : les robots qui scannent tout) est compté, pas crié : seul le réseau local et le VPN
//! alertent. Rien ne répond jamais au visiteur (aucune bannière, aucun mot de passe demandé) : il ne peut rien obtenir ici.
use crate::{conf, term};
use std::io::Read;
use std::net::{IpAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

const PORTS: [u16; 5] = [23, 2323, 3389, 5900, 3306];

fn machine() -> String {
    std::env::var("COMPUTERNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into())
}

fn fichier() -> PathBuf {
    conf::home().join("tsoins").join(format!("pot-{}.jsonl", machine()))
}

fn ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// ce que le visiteur a envoyé, lisible (le reste en \xNN), 160 caractères au plus
pub fn lisible(b: &[u8]) -> String {
    b.iter().take(160).map(|&c| if (0x20..0x7f).contains(&c) { (c as char).to_string() } else { format!("\\x{c:02x}") }).collect()
}

/// la ligne du tsoin d'une visite
pub fn visite(de: IpAddr, port: u16, recu: &[u8]) -> serde_json::Value {
    serde_json::json!({ "t": ms(), "quoi": "pot", "machine": machine(), "de": de.to_string(), "port": port,
        "local": crate::pilote::du_reseau_local(de), "recu": lisible(recu) })
}

pub fn lancer(ports: Option<String>) -> i32 {
    let ports: Vec<u16> = ports.map(|p| p.split(',').filter_map(|x| x.trim().parse().ok()).collect()).unwrap_or_else(|| PORTS.to_vec());
    let _ = std::fs::create_dir_all(conf::home().join("tsoins"));
    tendre(ports, fichier())
}

fn tendre(ports: Vec<u16>, fichier: PathBuf) -> i32 {
    let mut tendus = vec![];
    for p in ports {
        match TcpListener::bind(("0.0.0.0", p)) {
            Ok(l) => {
                tendus.push(p);
                let fichier = fichier.clone();
                std::thread::spawn(move || {
                    for c in l.incoming().flatten() {
                        let Ok(de) = c.peer_addr() else { continue };
                        let fichier = fichier.clone();
                        std::thread::spawn(move || {
                            let mut c = c;
                            let _ = c.set_read_timeout(Some(Duration::from_secs(3)));
                            let mut b = [0u8; 256];
                            let n = c.read(&mut b).unwrap_or(0);
                            let v = visite(de.ip(), p, &b[..n]);
                            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&fichier) {
                                let _ = std::io::Write::write_all(&mut f, format!("{v}\n").as_bytes());
                            }
                            if crate::pilote::du_reseau_local(de.ip()) {
                                println!("  {} une visite dans le pot : {} sur le port {p}{}", term::rouge("⚠"), de.ip(),
                                    if n > 0 { format!(" · « {} »", lisible(&b[..n.min(40)])) } else { String::new() });
                            }
                        });
                    }
                });
            }
            Err(e) => println!("  {} le port {p} : {e} (pris, ou il faut des droits)", term::pale("◌")),
        }
    }
    if tendus.is_empty() { println!("  ✗ aucun port tendu"); return 1; }
    println!("  {} le pot est tendu sur {} : {:?} · les visites : {} · Ctrl+C pour finir", term::vert("⚠"), machine(), tendus, fichier.display());
    loop { std::thread::sleep(Duration::from_secs(3600)); }
}

pub fn journal() -> i32 {
    let t = std::fs::read_to_string(fichier()).unwrap_or_default();
    let l: Vec<serde_json::Value> = t.lines().filter_map(|x| serde_json::from_str(x).ok()).collect();
    if l.is_empty() { println!("  ◌ aucune visite dans le pot de {}", machine()); return 0; }
    let locales = l.iter().filter(|v| v["local"].as_bool() == Some(true)).count();
    println!("  {} {} visite(s), dont {locales} du réseau local ou du VPN", term::cyan("⚠"), l.len());
    for v in l.iter().rev().take(20) {
        println!("    {} {:<15} port {:<5} {}", if v["local"].as_bool() == Some(true) { term::rouge("⚠") } else { term::pale("·") },
            v["de"].as_str().unwrap_or("?"), v["port"], v["recu"].as_str().unwrap_or("").chars().take(60).collect::<String>());
    }
    0
}

#[cfg(test)]
mod tests {
    #[test]
    fn une_visite() {
        let v = super::visite("10.77.1.2".parse().unwrap(), 23, b"root\r\n\x00");
        assert_eq!(v["recu"], "root\\x0d\\x0a\\x00");
        assert_eq!(v["local"], true);
        assert_eq!(super::visite("8.8.8.8".parse().unwrap(), 23, b"")["local"], false, "Internet : compté, pas crié");
    }

    #[test]
    fn le_pot_note_la_visite() {
        // un port libre pour le test : le pot écoute, on frappe, la visite arrive dans le tsoin
        let f = std::env::temp_dir().join(format!("xb-pot-{}.jsonl", std::process::id()));
        let f2 = f.clone();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let p = l.local_addr().unwrap().port();
        drop(l);
        std::thread::spawn(move || super::tendre(vec![p], f2));
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut c = std::net::TcpStream::connect(("127.0.0.1", p)).unwrap();
        std::io::Write::write_all(&mut c, b"admin").unwrap();
        drop(c);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let t = std::fs::read_to_string(&f).unwrap_or_default();
        assert!(t.contains("\"recu\":\"admin\"") && t.contains(&format!("\"port\":{p}")), "{t}");
        let _ = std::fs::remove_file(f);
    }
}
