//! Les chemins vers un appareil du xion (07.12.2026). RS-7 : « il faut que ça trouve tous les chemins pour y arriver : Bluetooth, Wi-Fi,
//! port série, USB… ; que ça les liste, les benchmarke, prenne le plus optimisé et garde les autres comme redondance au cas où le principal
//! tombe ; automatiquement ».
//!
//!   xb xion liens [appareil]          tous les chemins trouvés vers chaque xion (ou celui-là), mesurés, le meilleur en tête
//!   xb xion dire <appareil> <texte>   envoie une commande par le meilleur chemin ; s'il tombe, par le suivant
//! Les chemins cherchés : le port série (USB), le Wi-Fi (son adresse annoncée en UDP 8731), son nom mDNS (<nom>.local). Bluetooth : pas sur
//! l'ESP8266 (la puce n'en a pas) ; à venir pour l'ESP32 et le téléphone. Le classement est gardé dans <xerboxion>/etat/liens.json.

use crate::{cartes, conf, term};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Lien {
    pub genre: String,
    pub adresse: String,
    pub ms: Option<f64>,
}

/// Une ligne au port série, la réponse JSON (la première ligne qui commence par « { » et contient `attendu`).
pub fn serie(port: &str, ligne: &str, attendu: &str, delai: Duration) -> Option<String> {
    let fin = Instant::now() + delai;
    let mut tout = String::new();
    let trouve = |t: &str| t.lines().find(|l| l.trim_start().starts_with('{') && l.contains(attendu) && l.trim_end().ends_with('}')).map(String::from);
    #[cfg(not(target_os = "linux"))]
    {
        use std::io::{Read, Write};
        let mut p = serialport::new(port, 115200).timeout(Duration::from_millis(100)).open().ok()?;
        p.write_all(format!("{ligne}\n").as_bytes()).ok()?;
        let mut b = [0u8; 1024];
        while Instant::now() < fin {
            if let Ok(n) = p.read(&mut b) {
                tout.push_str(&String::from_utf8_lossy(&b[..n]));
                if let Some(l) = trouve(&tout) {
                    return Some(l);
                }
            }
        }
        None
    }
    #[cfg(target_os = "linux")]
    {
        use std::io::{Read, Write};
        let _ = std::process::Command::new("stty").args(["-F", port, "115200", "raw", "-echo"]).status();
        let mut f = std::fs::OpenOptions::new().read(true).write(true).open(port).ok()?;
        f.write_all(format!("{ligne}\n").as_bytes()).ok()?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0u8; 1024];
            while let Ok(n) = f.read(&mut b) {
                if n == 0 || tx.send(String::from_utf8_lossy(&b[..n]).to_string()).is_err() {
                    break;
                }
            }
        });
        while Instant::now() < fin {
            if let Ok(t) = rx.recv_timeout(Duration::from_millis(50)) {
                tout.push_str(&t);
                if let Some(l) = trouve(&tout) {
                    return Some(l);
                }
            }
        }
        None
    }
}

fn http(hote: &str, cmd: &str) -> Option<String> {
    let u = format!("http://{hote}/cmd?l={}", cmd.replace(' ', "%20").replace('?', "%3F"));
    ureq::get(&u).timeout(Duration::from_secs(3)).call().ok()?.into_string().ok()
}

/// Tous les xions trouvés, avec leurs chemins (non mesurés) : nom → chemins.
pub fn trouver() -> Vec<(String, Vec<Lien>)> {
    let mut v: Vec<(String, Vec<Lien>)> = vec![];
    let mut ajouter = |nom: String, l: Lien| match v.iter_mut().find(|x| x.0 == nom) {
        Some(x) => {
            if !x.1.iter().any(|y| y.genre == l.genre && y.adresse == l.adresse) {
                x.1.push(l)
            }
        }
        None => v.push((nom, vec![l])),
    };
    // le port série : on demande « ? » à chaque carte ESP
    let ports = cartes::lister()["ports"].as_array().cloned().unwrap_or_default();
    for p in ports.iter().filter(|p| matches!(p["famille"].as_str().unwrap_or(""), "CH340" | "CH9102" | "CP210x" | "FTDI" | "Espressif")) {
        let port = p["port"].as_str().unwrap_or("").to_string();
        if let Some(r) = serie(&port, "?", "\"nom\"", Duration::from_secs(3)) {
            if let Some(nom) = serde_json::from_str::<Value>(&r).ok().and_then(|j| j["nom"].as_str().map(String::from)) {
                ajouter(nom, Lien { genre: "série".into(), adresse: port, ms: None });
            }
        }
    }
    // le Wi-Fi : les bonjours UDP
    for (ip, t) in crate::xerbot::ecouter(6) {
        let j: Value = serde_json::from_str(&t).unwrap_or_default();
        if let Some(nom) = j["nom"].as_str().map(String::from) {
            if j["type"] == "xb" {
                ajouter(nom, Lien { genre: "udp".into(), adresse: ip, ms: None });
            } else {
                ajouter(nom.clone(), Lien { genre: "wifi".into(), adresse: ip, ms: None });
                ajouter(nom.clone(), Lien { genre: "mdns".into(), adresse: format!("{nom}.local"), ms: None });
            }
        }
    }
    v
}

/// Mesure un chemin : 5 allers-retours « ping », la médiane en ms (None = il ne répond pas).
pub fn mesurer(l: &Lien) -> Option<f64> {
    if l.genre == "udp" {
        return crate::presence::ping_udp(&l.adresse);
    }
    let mut t: Vec<f64> = vec![];
    for _ in 0..5 {
        let d = Instant::now();
        let ok = match l.genre.as_str() {
            "série" => serie(&l.adresse, "ping", "pong", Duration::from_secs(2)).is_some(),
            _ => http(&l.adresse, "ping").map(|r| r.contains("pong")).unwrap_or(false),
        };
        if !ok {
            return None;
        }
        t.push(d.elapsed().as_secs_f64() * 1000.0);
    }
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(t[t.len() / 2])
}

fn garder(classement: &[(String, Vec<Lien>)]) {
    let f = conf::home().join("etat").join("liens.json");
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let mut m = serde_json::Map::new();
    for (n, ls) in classement {
        m.insert(n.clone(), Value::Array(ls.iter().map(|l| json!({"genre": l.genre, "adresse": l.adresse, "ms": l.ms})).collect()));
    }
    let _ = std::fs::write(f, serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default());
}

fn lus() -> Vec<(String, Vec<Lien>)> {
    let f = conf::home().join("etat").join("liens.json");
    let v: Value = std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    v.as_object().map(|o| o.iter().map(|(n, ls)| (n.clone(), ls.as_array().cloned().unwrap_or_default().iter().map(|l| Lien { genre: l["genre"].as_str().unwrap_or("").into(), adresse: l["adresse"].as_str().unwrap_or("").into(), ms: l["ms"].as_f64() }).collect())).collect()).unwrap_or_default()
}

pub fn liens(qui: Option<&str>) -> i32 {
    let att = term::Attente::new("je cherche les chemins : le port série, le Wi-Fi, mDNS, le nexus…");
    let mut tout = trouver();
    if let Some(q) = qui {
        tout.retain(|x| x.0 == q);
    }
    if tout.is_empty() {
        println!("  ◌ aucun xion trouvé ici (branché en USB, ou sur le même réseau)");
    }
    for (nom, ls) in tout.iter_mut() {
        for l in ls.iter_mut() {
            att.dire(&format!("je mesure {nom} par {} ({})…", l.genre, l.adresse));
            l.ms = mesurer(l);
        }
        ls.sort_by(|a, b| a.ms.unwrap_or(f64::MAX).partial_cmp(&b.ms.unwrap_or(f64::MAX)).unwrap());
    }
    att.dire("je demande au nexus les appareils de ton compte…");
    let nx = crate::presence::du_nexus();
    drop(att);
    for (nom, ls) in tout.iter() {
        println!("\n  {} {nom}", term::cyan("⬡"));
        for (i, l) in ls.iter().enumerate() {
            let role = if l.ms.is_none() { term::pale("ne répond pas") } else if i == 0 { term::vert("le principal") } else { term::pale("en secours") };
            println!("    {:<6} {:<22} {:>9}  {role}", l.genre, l.adresse, l.ms.map(|m| format!("{m:.1} ms")).unwrap_or("—".replace('—', "-")));
        }
    }
    // les appareils de ton compte, vus par le nexus (même sur d'autres réseaux)
    if !nx.is_empty() {
        // les vivants (dédoublonnés par nom), avec leur adresse, leur rôle et ce qu'ils partagent ; les endormis seulement comptés
        let tous = crate::presence::appareils();
        let mut vivants: Vec<(String, String)> = vec![];
        let mut endormis: Vec<String> = vec![];
        for (n, v, os) in nx {
            if v { if !vivants.iter().any(|x| x.0 == n) { vivants.push((n, os)); } } else if !endormis.contains(&n) { endormis.push(n); }
        }
        endormis.retain(|n| !vivants.iter().any(|x| &x.0 == n));
        println!("\n  {} au nexus (ton compte, même sur d'autres réseaux)", term::cyan("◈"));
        for (n, os) in &vivants {
            let a = tous.iter().find(|a| a["nom"].as_str() == Some(n.as_str())).cloned().unwrap_or_default();
            let i = &a["infos"];
            // « ip » (xb Rust) ; sinon la 1re des « adresses » du xb JS (« eth0 172.30.1.2 · wlan0 … ») : son adresse seule
            let ip = i["ip"].as_str().map(String::from).unwrap_or_else(|| i["adresses"].as_str().unwrap_or("").split(" · ").next().unwrap_or("").split_whitespace().last().unwrap_or("").to_string());
            let mut plus: Vec<String> = vec![];
            if let Some(r) = i["role"].as_str().filter(|r| !r.is_empty() && *r != "appareil") { plus.push(r.to_string()); }
            if let Some(p) = i["tmux_partages"].as_str().filter(|p| !p.is_empty()) { plus.push(format!("⧉ {p}")); }
            if let Some(h) = i["ssh"].as_str() { plus.push(format!("ssh {h}")); }
            println!("    {} {:<22} {:<16} {}  {}", term::vert("●"), n, ip, term::pale(os), term::pale(&plus.join(" · ")));
        }
        if !endormis.is_empty() {
            println!("    {}", term::pale(&format!("◌ {} endormi(s) : {}", endormis.len(), endormis.join(", "))));
        }
    }
    println!("\n    {}", term::pale("bluetooth : l'ESP8266 n'en a pas ; à venir avec l'ESP32 et le téléphone · une machine xb s'annonce avec xb xion veille"));
    garder(&tout);
    0
}

/// Envoie une commande à un appareil par le meilleur chemin connu, puis les suivants s'il ne répond pas.
pub fn dire(qui: &str, texte: &str) -> i32 {
    let mut ls = lus().into_iter().find(|x| x.0 == qui).map(|x| x.1).unwrap_or_default();
    if ls.is_empty() {
        ls = trouver().into_iter().find(|x| x.0 == qui).map(|x| x.1).unwrap_or_default();
    }
    if ls.is_empty() {
        println!("  ✗ {qui} : aucun chemin connu (xb xion liens)");
        return 1;
    }
    for l in &ls {
        let r = match l.genre.as_str() {
            "série" => serie(&l.adresse, texte, "{", Duration::from_secs(3)).or_else(|| serie(&l.adresse, texte, "", Duration::from_secs(1))),
            _ => http(&l.adresse, texte),
        };
        if let Some(r) = r {
            println!("  {} {qui} par {} ({}) : {}", term::vert("✓"), l.genre, l.adresse, r.trim());
            crate::historique::ajouter(&format!("dire {qui}"), texte);
            return 0;
        }
        println!("  {} {} ({}) ne répond pas, le suivant…", term::jaune("◇"), l.genre, l.adresse);
    }
    println!("  ✗ {qui} : aucun chemin ne répond");
    1
}

/// Un appareil du xion dont on connaît un chemin (le classement gardé de xb xion liens).
pub fn connu(qui: &str) -> bool {
    lus().iter().any(|x| x.0 == qui)
}
