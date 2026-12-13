//! ◈ xb bion (11.12.2026). RS-7 : « et maintenant c'est pas pour le xion, c'est pour le premier bion de xerboxion ». La D1 mini du cube de 64
//! (son GY-521) reçoit le même firmware que les xions, sous un nom bion-N : elle se dit « bion » dans son état et son bonjour, son gyroscope
//! part en UDP 8733 (xb cube, le cubion de xb labo, xbxr).
//!   xb bion flasher [--port P] [--nom bion-1] [--wifi NOM --mdp MDP]   flasher le premier bion libre, l'attendre, montrer son gyroscope
//!
//! ⌖ xb ou [nom] : RS-7 « il faut que ça marche comme Tile : chaque truc physique n'existe qu'une fois ; savoir où il a été connecté en dernier,
//! son adresse IP, parce que des fois ça crashe et tu ne sais pas à quelle adresse il est ». Chaque bonjour entendu (xb xerbot, xb bion,
//! xb cube) est noté dans <xerboxion>/etat/vus.json : son nom, sa sorte, son IP, sa MAC, sa puce, quand, et depuis quel ordinateur.
use crate::{conf, term};
use std::time::{Duration, Instant};

fn ici() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into())
}

fn fichier() -> std::path::PathBuf { conf::home().join("etat").join("vus.json") }

fn lire() -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

/// Les bonjours entendus (ip, json) : chaque appareil nommé est noté (le dernier endroit l'emporte, l'IP d'avant est gardée)
pub fn noter(vus: &[(String, String)]) {
    if vus.is_empty() { return; }
    let mut m = lire();
    let (quand, depuis) = (conf::maintenant(), ici());
    for (ip, t) in vus {
        let Ok(j) = serde_json::from_str::<serde_json::Value>(t) else { continue };
        let Some(nom) = j["nom"].as_str() else { continue };
        let avant = m.get(nom).cloned().unwrap_or_default();
        let mut e = serde_json::json!({
            "sorte": j["sorte"].as_str().unwrap_or(if nom.starts_with("bion-") { "bion" } else { "xion" }),
            "ip": ip, "mac": j["mac"], "puce": j["puce"], "wifi": j["wifi"], "vu": quand, "depuis": depuis,
        });
        if avant["ip"].as_str().is_some_and(|a| a != ip) { e["ip_avant"] = avant["ip"].clone(); }
        m.insert(nom.to_string(), e);
    }
    if let Some(p) = fichier().parent() { let _ = std::fs::create_dir_all(p); }
    let _ = std::fs::write(fichier(), serde_json::to_string_pretty(&serde_json::Value::Object(m)).unwrap_or_default());
}

/// xb ou [nom] : où est chaque appareil (écoute 6 s, puis le registre)
pub fn ou(nom: Option<&str>, json_out: bool) -> i32 {
    noter(&crate::xerbot::ecouter(6));
    let m = lire();
    if json_out { println!("{}", serde_json::to_string_pretty(&serde_json::Value::Object(m)).unwrap_or_default()); return 0; }
    let mut l: Vec<_> = m.iter().filter(|(n, _)| nom.map(|x| n.contains(x)).unwrap_or(true)).collect();
    l.sort_by(|a, b| b.1["vu"].as_str().cmp(&a.1["vu"].as_str()));
    if l.is_empty() { println!("  ◌ {}", if nom.is_some() { "jamais vu sous ce nom (xb xerbot l'écoute ; il dit bonjour toutes les 5 s)" } else { "personne n'a encore dit bonjour ici" }); return 1; }
    println!("  {} où sont les appareils (le dernier bonjour entendu)", term::vert("⌖"));
    for (n, e) in l {
        let ip = e["ip"].as_str().unwrap_or("?");
        let avant = e["ip_avant"].as_str().map(|a| format!(" (avant {a})")).unwrap_or_default();
        println!("    {:<16} {:<5} {:<16} {}  {} {}{}", n, e["sorte"].as_str().unwrap_or(""), ip, e["vu"].as_str().unwrap_or("").replace('T', " ").trim_end_matches('Z'), term::pale("depuis"), e["depuis"].as_str().unwrap_or("?"), term::pale(&avant));
    }
    println!("    {}", term::pale("http://<nom>.local aussi (mDNS) ; xb ou --json pour le registre"));
    0
}

/// une valeur pour une URL (le Wi-Fi et son mot de passe vont au bion par http://<ip>/wifi)
fn encoder(t: &str) -> String { t.bytes().map(|b| match b { b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(), _ => format!("%{b:02X}") }).collect() }

/// l'adresse de /wifi d'un bion (sans le mot de passe dans ce qu'on affiche)
pub fn url_wifi(ip: &str, ssid: &str, mdp: &str, cle: &str) -> String {
    format!("http://{ip}/wifi?ssid={}&mdp={}&cle={}", encoder(ssid), encoder(mdp), encoder(cle))
}

/// (12.12, RS-7 : « le Wi-Fi xion doit être envoyé au bion-1 ») xb bion wifi [nom] [--ssid S --mdp M] : le Wi-Fi « xion » (ou celui
/// demandé) part au bion. Par le câble s'il est en USB ; sinon par le réseau, à sa dernière adresse (etat/vus.json) ou à celle de son
/// bonjour ; s'il est seul dans son point d'accès (bion-N), rejoins-le d'abord : 192.168.4.1. Le bion en retient 5, il prend le plus fort.
pub fn wifi(nom: Option<&str>, ssid: Option<String>, mdp: Option<String>, port: Option<String>) -> i32 {
    let nom = nom.unwrap_or("bion-1");
    let (ssid, mdp) = match ssid {
        Some(s) => (s, mdp.unwrap_or_default()),
        None => match crate::xerbot::wifi_pour_xions() {
            Some(x) => x,
            None => { println!("  ✗ ce PC ne connaît pas le Wi-Fi « {} » : connecte-le une fois, ou --ssid … --mdp …", crate::xerbot::WIFI_XION); return 1; }
        },
    };
    // par le câble d'abord
    if port.is_some() || crate::cartes::lister()["ports"].as_array().map(|v| !v.is_empty()).unwrap_or(false) {
        if crate::xerbot::wifi(port, Some(ssid.clone()), Some(mdp.clone())) == 0 { return 0; }
    }
    let cle = crate::joindre::cle().unwrap_or_default();
    if cle.len() < 8 { println!("  ✗ pas de clé du xion ici (xb xion cle-wifi) : le bion ne prend un Wi-Fi par le réseau qu'avec elle"); return 1; }
    // par le réseau : son bonjour d'abord (l'adresse d'aujourd'hui), sinon la dernière notée, sinon son point d'accès
    let att = term::Attente::new(&format!("je cherche {nom} sur le réseau (6 s)…"));
    let vus = crate::xerbot::ecouter(6);
    drop(att);
    noter(&vus);
    let mut ips: Vec<String> = vus.iter().filter(|(_, t)| serde_json::from_str::<serde_json::Value>(t).ok().and_then(|j| j["nom"].as_str().map(|n| n == nom)).unwrap_or(false)).map(|x| x.0.clone()).collect();
    if let Some(ip) = lire().get(nom).and_then(|e| e["ip"].as_str().map(String::from)) { if !ips.contains(&ip) { ips.push(ip); } }
    ips.push("192.168.4.1".into());
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(3)).timeout(Duration::from_secs(8)).build();
    for ip in &ips {
        match agent.get(&url_wifi(ip, &ssid, &mdp, &cle)).call() {
            Ok(r) if r.status() == 200 => {
                println!("  {} {nom} ({ip}) retient « {ssid} » : il le rejoint au prochain démarrage, ou tout de suite s'il le voit ; xb ou {nom} pour le retrouver", term::vert("✓"));
                return 0;
            }
            Ok(r) => println!("  ◌ {ip} répond {} (la clé du xion ?)", r.status()),
            Err(ureq::Error::Status(c, _)) => println!("  ◌ {ip} répond {c} (la clé du xion ?)"),
            Err(_) => {}
        }
    }
    println!("  ✗ {nom} introuvable : branche-le en USB (xb bion wifi {nom}), ou rejoins son Wi-Fi « {nom} » (son point d'accès) et relance");
    1
}

/// xb bion flasher : le premier bion-N libre (jamais vu ici), flashé, attendu sur le réseau, son gyroscope montré
pub fn flasher(port: Option<String>, nom: Option<String>, wifi: Option<String>, mdp: Option<String>) -> i32 {
    let connus = lire();
    let deja: Vec<&String> = connus.keys().filter(|n| n.starts_with("bion-")).collect();
    let nom = match nom {
        Some(n) => n,
        None => {
            let n = (1..).map(|i| format!("bion-{i}")).find(|n| !connus.contains_key(n)).unwrap_or_else(|| "bion-1".into());
            if !deja.is_empty() { println!("  {} déjà vus : {} ; pour reflasher l'un d'eux : --nom {}", term::pale("◇"), deja.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "), deja[0]); }
            n
        }
    };
    println!("  {} le bion « {nom} »{}", term::vert("◈"), if nom == "bion-1" { " : le premier bion du xerboxion" } else { "" });
    let code = crate::xerbot::flasher_avec(port, Some(nom.clone()), wifi, mdp, None, None);
    if code != 0 { return code; }
    println!("  ◌ j'attends que {nom} dise bonjour (25 s au plus ; en point d'accès : rejoins son Wi-Fi « {nom} »)…");
    let t0 = Instant::now();
    let mut vu = None;
    while vu.is_none() && t0.elapsed() < Duration::from_secs(25) {
        let l = crate::xerbot::ecouter(5);
        noter(&l);
        vu = l.into_iter().find(|(_, t)| t.contains(&format!("\"nom\":\"{nom}\"")));
    }
    let Some((ip, t)) = vu else { println!("  ◇ {nom} ne s'est pas encore montré : xb ou {nom} plus tard, ou http://{nom}.local"); return 0; };
    println!("  {} {nom} est là : http://{ip} (http://{nom}.local)", term::vert("✓"));
    // (11.12, RS-7 #5283) : tous les Wi-Fi, le point d'accès de secours, la mise à jour sans câble
    println!("  {} d'autres Wi-Fi (5 retenus, le plus fort pris) : http://{ip}/wifi (avec la clé du xion), ou par le câble : xb bion flasher --wifi …", term::pale("◇"));
    println!("  {} s'il ne trouve aucun réseau : son point d'accès « {nom} » (la clé du xion), puis http://192.168.4.1/wifi : le Wi-Fi de ton téléphone ou de ton ordi", term::pale("◇"));
    println!("  {} la mise à jour sans câble : http://{ip}/maj (utilisateur xion, la clé du xion) ; plus besoin de l'USB", term::pale("◇"));
    // le cubion de xb labo, c'est lui
    let e = conf::home().join("etat"); let _ = std::fs::create_dir_all(&e); let _ = std::fs::write(e.join("mon-cubion"), &nom);
    if t.contains("\"imu\"") {
        println!("  {} son gyroscope parle (UDP 8733) : xb cube pour le voir, xb cube piloter pour Rosa, le koin ⬡ cubion dans xb labo", term::vert("◈"));
    } else {
        println!("  {} pas de gyroscope vu : le GY-521 sur 3V3, GND, SDA sur D2, SCL sur D1 (la carte le cherche toutes les 5 s) ; ce qui répond sur le bus : http://{ip}/cmd?l=i2c", term::jaune("◇"));
    }
    0
}

#[cfg(test)]
mod tests_wifi {
    #[test]
    fn l_adresse_du_wifi() {
        assert_eq!(super::url_wifi("10.0.0.7", "xion", "a b&c", "cle12345"), "http://10.0.0.7/wifi?ssid=xion&mdp=a%20b%26c&cle=cle12345");
    }
}
