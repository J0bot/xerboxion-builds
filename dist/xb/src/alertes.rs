//! xb xion alertes (08.12.2026). RS-7 : « faire les tests d'autonomie aujourd'hui et recevoir des notifs du xion s'il n'y a plus de
//! batterie, s'il s'est connecté automatiquement à un réseau, s'il a détecté un nouveau xerbot, un cubion, une télécommande ; comme ça c'est
//! la vraie chill-tekk, mon xion ».
//!
//! Tourne sur le boxion (là où coord est joignable) : toutes les minutes, il relit les appareils du compte (leurs battements) et compare
//! avec ce qu'il a vu : un appareil qui se tait (la batterie, sans doute : il dit combien de temps il a tenu), qui revient, qui change de
//! réseau, qui manque de courant (le Pi le dit lui-même), un appareil nouveau. Chaque événement part dans coord, fil #xion ; ceux qui
//! demandent un geste avec --ping (la notification du téléphone).

use crate::{conf, term};
use std::collections::BTreeMap;

#[derive(Clone, Default)]
struct Vu {
    vivant: bool,
    ssid: String,
    sous_tension: bool,
    uptime: u64,
    depuis: i64,
    /// (08.12, RS-7 : « le Discord, ça spamme beaucoup trop ») : combien de tours de suite il est muet ; tu = son silence a été annoncé ;
    /// ping = le dernier ping pour lui (un par heure au plus)
    muet: u32,
    tu: bool,
    ping: i64,
}

/// Muet depuis 5 tours (5 minutes) : là seulement, il s'est tu ; avant, c'est le battement qui hésite.
const TOURS_SILENCE: u32 = 5;

fn maintenant() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn duree(s: u64) -> String {
    let (h, m) = (s / 3600, (s % 3600) / 60);
    if h > 0 { format!("{h} h {m:02}") } else { format!("{m} min") }
}

fn dire(msg: &str, ping: bool) {
    println!("  {msg}");
    // sur le boxion : coord directement (artisan) ; ailleurs : xb coord (le jeton coord de l'appareil)
    let mut c = std::process::Command::new("sudo");
    c.args(["-n", "docker", "exec", "mw2-labo-app", "php", "artisan", "coord:say", "xion", msg, "--topic=xion"]);
    if ping { c.arg("--ping"); }
    let ok = c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        crate::passer_ou_dire(&["coord".into(), msg.to_string()]);
    }
}

fn lire_etat() -> BTreeMap<String, Vu> {
    let j: serde_json::Value = std::fs::read_to_string(conf::home().join("etat").join("alertes.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    j.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), Vu {
        vivant: v["vivant"].as_bool().unwrap_or(false),
        ssid: v["ssid"].as_str().unwrap_or("").to_string(),
        sous_tension: v["sous_tension"].as_bool().unwrap_or(false),
        uptime: v["uptime"].as_u64().unwrap_or(0),
        depuis: v["depuis"].as_i64().unwrap_or(0),
        muet: v["muet"].as_u64().unwrap_or(0) as u32,
        tu: v["tu"].as_bool().unwrap_or(false),
        ping: v["ping"].as_i64().unwrap_or(0),
    })).collect()).unwrap_or_default()
}

fn ecrire_etat(e: &BTreeMap<String, Vu>) {
    let mut o = serde_json::Map::new();
    for (k, v) in e {
        o.insert(k.clone(), serde_json::json!({ "vivant": v.vivant, "ssid": v.ssid, "sous_tension": v.sous_tension, "uptime": v.uptime, "depuis": v.depuis, "muet": v.muet, "tu": v.tu, "ping": v.ping }));
    }
    let _ = std::fs::create_dir_all(conf::home().join("etat"));
    let _ = std::fs::write(conf::home().join("etat").join("alertes.json"), serde_json::Value::Object(o).to_string());
}

/// Un tour : relit les appareils, compare, dit ce qui a changé. Le premier tour (aucun état) ne fait que noter.
fn tour(etat: &mut BTreeMap<String, Vu>) -> usize {
    let apps = crate::presence::appareils();
    if apps.is_empty() { return 0; }
    let premier = etat.is_empty();
    let t = maintenant();
    let mut n = 0;
    // un même nom peut avoir plusieurs fiches (anciennes clés) : la vivante gagne
    let mut actuels: BTreeMap<String, Vu> = BTreeMap::new();
    for a in &apps {
        let nom = a["nom"].as_str().unwrap_or("?").to_string();
        let i = &a["infos"];
        let s = |k: &str| i[k].as_str().map(|x| x.to_string()).or_else(|| i[k].as_i64().map(|x| x.to_string())).unwrap_or_default();
        let v = Vu {
            vivant: a["vivant"].as_bool().unwrap_or(false),
            ssid: s("ssid"),
            sous_tension: s("sous_tension") == "oui",
            uptime: s("uptime").parse().unwrap_or(0),
            depuis: t,
            muet: 0,
            tu: false,
            ping: 0,
        };
        // un même nom, plusieurs fiches : il est vivant si UNE l'est
        match actuels.get(&nom) {
            Some(x) if x.vivant => {}
            _ => { actuels.insert(nom, v); }
        }
    }
    let peut_ping = |v: &Vu| t - v.ping >= 3600;
    if !premier {
        for (nom, v) in actuels.iter_mut() {
            let Some(avant) = etat.get(nom).cloned() else {
                dire(&format!("◈ Un appareil nouveau dans le xion : {nom}{}.", if v.vivant { " (en ligne)" } else { "" }), true);
                v.ping = t;
                n += 1;
                continue;
            };
            v.ping = avant.ping;
            v.tu = avant.tu;
            v.muet = if v.vivant { 0 } else { avant.muet + 1 };
            if !v.vivant && v.muet == TOURS_SILENCE && !avant.tu {
                let tenu = if avant.uptime > 0 { format!(" après {} de marche", duree(avant.uptime)) } else { String::new() };
                let p = peut_ping(&avant);
                dire(&format!("✗ {nom} s'est tu{tenu} (muet depuis {TOURS_SILENCE} min) : la batterie, sans doute."), p);
                if p { v.ping = t; }
                v.tu = true;
                n += 1;
            } else if v.vivant && avant.tu {
                dire(&format!("✓ {nom} est revenu."), false);
                v.tu = false;
                n += 1;
            }
            if v.vivant && !v.ssid.is_empty() && !avant.ssid.is_empty() && v.ssid != avant.ssid {
                dire(&format!("⧉ {nom} a changé de réseau : {} → {}.", avant.ssid, v.ssid), false);
                n += 1;
            }
            if v.sous_tension && !avant.sous_tension {
                let p = peut_ping(v);
                dire(&format!("⚠ {nom} manque de courant (sous-tension) : la batterie faiblit, ou le câble."), p);
                if p { v.ping = t; }
                n += 1;
            }
        }
    }
    // garder la trace de ceux qui ne sont plus listés
    for (nom, v) in actuels { 
        let garde_ssid = v.ssid.is_empty();
        let ancien = etat.get(&nom).cloned();
        let mut v = v;
        if garde_ssid { if let Some(a) = &ancien { v.ssid = a.ssid.clone(); } }
        if !v.vivant { if let Some(a) = &ancien { v.uptime = a.uptime; } }
        etat.insert(nom, v);
    }
    n
}

pub fn lancer(une_fois: bool) -> i32 {
    let mut etat = lire_etat();
    if une_fois {
        let n = tour(&mut etat);
        ecrire_etat(&etat);
        println!("  {} {} appareils suivis, {} événement(s)", term::vert("✓"), etat.len(), n);
        return 0;
    }
    println!("  {} les alertes du xion : chaque minute, dans coord (#xion) ; Ctrl+C pour arrêter", term::vert("◈"));
    loop {
        tour(&mut etat);
        ecrire_etat(&etat);
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

/// Le réseau Wi-Fi de cet appareil (Linux : iwgetid ; Windows : netsh ; macOS : rien de simple, vide).
pub fn ssid() -> String {
    let sortie = |p: &str, a: &[&str]| std::process::Command::new(p).args(a).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    if cfg!(windows) {
        let t = sortie("netsh", &["wlan", "show", "interfaces"]);
        return t.lines().find(|l| l.trim_start().starts_with("SSID") && !l.contains("BSSID")).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
    }
    sortie("iwgetid", &["-r"]).trim().to_string()
}

/// Le Pi dit s'il manque de courant (vcgencmd get_throttled : le bit 0 = sous-tension maintenant).
pub fn sous_tension() -> Option<bool> {
    let o = std::process::Command::new("vcgencmd").arg("get_throttled").output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout);
    let h = t.trim().split('=').nth(1)?.trim_start_matches("0x");
    let v = u64::from_str_radix(h, 16).ok()?;
    Some(v & 1 == 1)
}
