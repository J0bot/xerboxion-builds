//! ◈ xb wled (12.12.2026). RS-7, devant sa télé et ses rubans de LED : « xb wled, xb home assistant, voir les xerbots de l'ordion ».
//! Les rubans WLED du réseau local, par leur API JSON (http://<ip>/json) : rien à installer, rien ne passe par Internet.
//!   xb wled                         les WLED d'ici (trouvés une fois, gardés dans <xerboxion>/etat/wled.json) : allumé, luminosité, couleur
//!   xb wled chercher                chercher à nouveau sur chaque réseau local (/24, port 80, /json/info)
//!   xb wled allumer|eteindre|basculer [nom|tous]
//!   xb wled couleur <rose|violet|orange|…|#ff00aa> [nom|tous]
//!   xb wled lum <0 à 100> [nom|tous]
//!   xb wled effet <numéro|nom> [nom|tous]      (xb wled effets : la liste)
use crate::{conf, term};
use serde_json::{json, Value};
use std::time::Duration;

fn fichier() -> std::path::PathBuf { conf::home().join("etat").join("wled.json") }

/// les WLED connus : nom → ip
pub fn connus() -> Vec<(String, String)> {
    let v: Value = std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut l: Vec<(String, String)> = v.as_object().map(|m| m.iter().filter_map(|(k, x)| x["ip"].as_str().map(|ip| (k.clone(), ip.to_string()))).collect()).unwrap_or_default();
    l.sort();
    l
}

fn garder(l: &[(String, String)]) {
    let m: serde_json::Map<String, Value> = l.iter().map(|(n, ip)| (n.clone(), json!({ "ip": ip, "vu": conf::maintenant() }))).collect();
    if let Some(p) = fichier().parent() { let _ = std::fs::create_dir_all(p); }
    let _ = std::fs::write(fichier(), serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default());
}

/// un GET en JSON (ureq est compilé sans sa fonction json : le texte, puis serde_json)
fn obtenir(url: &str, ms: u64) -> Option<Value> { serde_json::from_str(&agent(ms).get(url).call().ok()?.into_string().ok()?).ok() }

fn agent(ms: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_millis(ms)).timeout(Duration::from_millis(ms * 6)).build()
}

/// une adresse est-elle un WLED ? (son nom)
pub fn sonder(hote: &str, ms: u64) -> Option<String> {
    let v: Value = obtenir(&format!("http://{hote}/json/info"), ms)?;
    let est = v["brand"].as_str() == Some("WLED") || (v["ver"].is_string() && v["leds"].is_object());
    est.then(|| v["name"].as_str().unwrap_or("WLED").to_string())
}

/// chercher sur chaque réseau local (le /24 de chaque carte IPv4), 64 adresses à la fois
pub fn chercher() -> Vec<(String, String)> {
    let mut cibles: Vec<String> = vec![];
    for i in if_addrs::get_if_addrs().unwrap_or_default() {
        if let std::net::IpAddr::V4(a) = i.ip() {
            if a.is_loopback() || a.is_link_local() { continue; }
            let o = a.octets();
            for d in 1..=254u8 { if d != o[3] { cibles.push(format!("{}.{}.{}.{d}", o[0], o[1], o[2])); } }
        }
    }
    cibles.dedup();
    let mut trouves: Vec<(String, String)> = vec![];
    for paquet in cibles.chunks(64) {
        let fils: Vec<_> = paquet.iter().cloned().map(|ip| std::thread::spawn(move || sonder(&ip, 300).map(|n| (n, ip)))).collect();
        for f in fils { if let Ok(Some(x)) = f.join() { trouves.push(x); } }
    }
    // deux rubans du même nom : le second prend son IP en suffixe
    let mut l: Vec<(String, String)> = vec![];
    for (n, ip) in trouves { let n = if l.iter().any(|x| x.0 == n) { format!("{n} ({ip})") } else { n }; l.push((n, ip)); }
    l.sort();
    l
}

/// une couleur : un nom (français) ou #rrggbb
pub fn couleur(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().to_lowercase();
    let nommee = match s.as_str() {
        "rouge" => [255, 0, 0], "orange" => [255, 100, 0], "jaune" => [255, 200, 0], "vert" => [0, 255, 0], "cyan" => [0, 255, 255],
        "bleu" => [0, 0, 255], "violet" => [140, 0, 255], "rose" => [255, 0, 140], "magenta" => [255, 0, 255], "blanc" => [255, 255, 255],
        "chaud" => [255, 170, 80], "froid" => [200, 220, 255],
        _ => {
            let h = s.trim_start_matches('#');
            if h.len() != 6 { return None; }
            let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
            [p(0)?, p(2)?, p(4)?]
        }
    };
    Some(nommee)
}

fn etat(ip: &str) -> Option<Value> { obtenir(&format!("http://{ip}/json/state"), 800) }

fn envoyer(ip: &str, corps: &Value) -> Result<(), String> {
    agent(800).post(&format!("http://{ip}/json/state")).set("Content-Type", "application/json").send_string(&corps.to_string()).map(|_| ()).map_err(|e| e.to_string())
}

/// (le pilote : le bion, les mains) un ordre à tous les WLED connus, chacun dans son fil : un ruban lent ne retient pas les autres
pub fn envoyer_a_tous(corps: &Value) {
    for (_, ip) in connus() { let c = corps.clone(); std::thread::spawn(move || { let _ = envoyer(&ip, &c); }); }
}

/// les rubans visés : un nom (ou le début d'un nom), « tous », ou rien (tous)
fn vises<'a>(l: &'a [(String, String)], qui: Option<&str>) -> Vec<&'a (String, String)> {
    match qui.map(|q| q.to_lowercase()) {
        None => l.iter().collect(),
        Some(q) if q == "tous" || q == "tout" => l.iter().collect(),
        Some(q) => l.iter().filter(|x| x.0.to_lowercase() == q || x.1 == q || x.0.to_lowercase().starts_with(&q)).collect(),
    }
}

fn ligne(nom: &str, ip: &str) {
    match etat(ip) {
        Some(s) => {
            let c = s["seg"][0]["col"][0].as_array().map(|c| c.iter().filter_map(|x| x.as_u64()).map(|x| format!("{x:02x}")).collect::<String>()).unwrap_or_default();
            let on = s["on"].as_bool() == Some(true);
            println!("    {} {:<18} {:<15} {} · {} % · #{c} · effet {}", if on { term::vert("●") } else { term::pale("○") }, nom, ip,
                if on { "allumé" } else { "éteint" }, s["bri"].as_u64().unwrap_or(0) * 100 / 255, s["seg"][0]["fx"]);
        }
        None => println!("    {} {:<18} {:<15} ne répond pas (éteint au secteur ? xb wled chercher)", term::rouge("✗"), nom, ip),
    }
}

pub fn lancer(mots: &[String], json_out: bool) -> i32 {
    let verbe = mots.first().map(|s| s.as_str()).unwrap_or("");
    let mut l = connus();
    if l.is_empty() || matches!(verbe, "chercher" | "scanner") {
        let att = term::Attente::new("je cherche les WLED sur le réseau local…");
        l = chercher();
        drop(att);
        if !l.is_empty() { garder(&l); }
    }
    if l.is_empty() {
        println!("  ◌ aucun WLED sur ce réseau (même Wi-Fi que les rubans ? son adresse : xb wled ajouter <ip>)");
        return 1;
    }
    let arg = |i: usize| mots.get(i).map(|s| s.as_str());
    let appliquer = |corps: Value, qui: Option<&str>| -> i32 {
        let v = vises(&l, qui);
        if v.is_empty() { println!("  ✗ aucun WLED ne s'appelle « {} » (xb wled : la liste)", qui.unwrap_or("")); return 1; }
        let mut rc = 0;
        for (n, ip) in v { match envoyer(ip, &corps) { Ok(()) => println!("  {} {n}", term::vert("✓")), Err(e) => { println!("  {} {n} : {e}", term::rouge("✗")); rc = 1; } } }
        rc
    };
    match verbe {
        "" | "liste" | "chercher" | "scanner" => {
            if json_out { println!("{}", json!(l.iter().map(|(n, ip)| json!({ "nom": n, "ip": ip, "etat": etat(ip) })).collect::<Vec<_>>())); return 0; }
            println!("  {}", term::cyan("◈ les WLED d'ici"));
            for (n, ip) in &l { ligne(n, ip); }
            println!("  {}", term::pale("xb wled allumer | eteindre | couleur rose | lum 40 | effet 9 [nom]"));
            0
        }
        "ajouter" => match arg(1).and_then(|ip| sonder(ip, 1500).map(|n| (n, ip.to_string()))) {
            Some(x) => { l.retain(|y| y.1 != x.1); println!("  {} {} ({})", term::vert("✓"), x.0, x.1); l.push(x); garder(&l); 0 }
            None => { println!("  ✗ pas de WLED à cette adresse"); 1 }
        },
        "allumer" | "on" => appliquer(json!({ "on": true }), arg(1)),
        "eteindre" | "éteindre" | "off" => appliquer(json!({ "on": false }), arg(1)),
        "basculer" | "toggle" => appliquer(json!({ "on": "t" }), arg(1)),
        "couleur" | "color" => match arg(1).and_then(couleur) {
            Some([r, g, b]) => appliquer(json!({ "on": true, "seg": [{ "col": [[r, g, b]], "fx": 0 }] }), arg(2)),
            None => { println!("  ✗ une couleur : rouge, orange, jaune, vert, cyan, bleu, violet, rose, magenta, blanc, chaud, froid, ou #ff00aa"); 1 }
        },
        "lum" | "luminosite" | "luminosité" | "bri" => match arg(1).and_then(|x| x.trim_end_matches('%').parse::<u64>().ok()).filter(|x| *x <= 100) {
            Some(p) => appliquer(json!({ "on": p > 0, "bri": (p * 255 / 100).max(1) }), arg(2)),
            None => { println!("  ✗ xb wled lum <0 à 100>"); 1 }
        },
        "effets" => {
            let Some((_, ip)) = l.first() else { return 1 };
            let e: Value = obtenir(&format!("http://{ip}/json/eff"), 1500).unwrap_or_default();
            for (i, n) in e.as_array().into_iter().flatten().enumerate() { println!("    {i:>3} {}", n.as_str().unwrap_or("")); }
            0
        }
        "effet" | "fx" => {
            let Some(x) = arg(1) else { println!("  ✗ xb wled effet <numéro|nom> (xb wled effets : la liste)"); return 1 };
            // (12.12, le pilote : la main en DEUX) « suivant » : l'effet d'après celui du premier ruban
            let fx = if x == "suivant" {
                let ip = l.first().map(|y| y.1.clone()).unwrap_or_default();
                let n = obtenir(&format!("http://{ip}/json/eff"), 1500).and_then(|e| e.as_array().map(|a| a.len() as u64)).unwrap_or(100).max(1);
                etat(&ip).and_then(|s| s["seg"][0]["fx"].as_u64()).map(|f| (f + 1) % n)
            } else { None };
            let fx = fx.or_else(|| x.parse::<u64>().ok()).or_else(|| {
                let ip = &l.first()?.1;
                let e: Value = obtenir(&format!("http://{ip}/json/eff"), 1500)?;
                e.as_array()?.iter().position(|n| n.as_str().map(|n| n.to_lowercase().contains(&x.to_lowercase())).unwrap_or(false)).map(|p| p as u64)
            });
            match fx { Some(fx) => appliquer(json!({ "on": true, "seg": [{ "fx": fx }] }), arg(2)), None => { println!("  ✗ pas d'effet « {x} »"); 1 } }
        }
        x => { println!("  ✗ xb wled {x} : allumer, eteindre, basculer, couleur, lum, effet, effets, chercher, ajouter"); 2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_couleurs() {
        assert_eq!(couleur("rose"), Some([255, 0, 140]));
        assert_eq!(couleur("#FF00aa"), Some([255, 0, 170]));
        assert_eq!(couleur("Magenta"), Some([255, 0, 255]));
        assert_eq!(couleur("pas une couleur"), None);
        assert_eq!(couleur("#12345"), None);
    }

    #[test]
    fn viser_un_ruban() {
        let l = vec![("télé".to_string(), "192.168.1.30".to_string()), ("bar".to_string(), "192.168.1.31".to_string())];
        assert_eq!(vises(&l, None).len(), 2);
        assert_eq!(vises(&l, Some("tous")).len(), 2);
        assert_eq!(vises(&l, Some("Té")).iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), vec!["192.168.1.30"]);
        assert_eq!(vises(&l, Some("192.168.1.31")).len(), 1);
        assert!(vises(&l, Some("cuisine")).is_empty());
    }

    #[test]
    fn un_faux_wled() {
        // un faux WLED : /json/info, puis /json/state (GET et POST)
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let adr = l.local_addr().unwrap().to_string();
        let recus = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let r2 = recus.clone();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for s in l.incoming().take(3) {
                let mut s = s.unwrap();
                let mut d = vec![]; let mut b = [0u8; 4096];
                loop {
                    let n = s.read(&mut b).unwrap_or(0); if n == 0 { break; } d.extend_from_slice(&b[..n]);
                    let t = String::from_utf8_lossy(&d).to_string();
                    if let Some((h, c)) = t.split_once("\r\n\r\n") { let lg: usize = h.lines().find_map(|x| x.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0); if c.len() >= lg { break; } }
                }
                let t = String::from_utf8_lossy(&d).to_string();
                r2.lock().unwrap().push(t.clone());
                let corps = if t.starts_with("GET /json/info") { r#"{"ver":"0.14.4","brand":"WLED","name":"télé","leds":{"count":120}}"# } else if t.starts_with("GET /json/state") { r#"{"on":true,"bri":128,"seg":[{"col":[[255,0,140]],"fx":0}]}"# } else { r#"{"success":true}"# };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}", corps.len());
            }
        });
        assert_eq!(sonder(&adr, 1000), Some("télé".to_string()));
        assert_eq!(etat(&adr).unwrap()["bri"], 128);
        envoyer(&adr, &json!({ "on": true, "seg": [{ "col": [[255, 0, 140]], "fx": 0 }] })).unwrap();
        let r = recus.lock().unwrap();
        assert!(r[2].starts_with("POST /json/state") && r[2].contains("\"on\":true"), "{}", r[2]);
    }
}
