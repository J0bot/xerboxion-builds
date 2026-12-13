//! ◈ xb pilote (12.12.2026). RS-7 : « pouvoir contrôler WLED avec les mains, et avec le bion : chaque position du bion, c'est une position
//! différente du WLED et du Home Assistant ». Le bion (son orientation, UDP 8733, partagé avec xb labo et xb cube) et les mains (xb mains,
//! UDP 127.0.0.1:8758) pilotent les rubans WLED et ton Home Assistant :
//!   xb pilote bion [--nom bion-1] [--continu]   chaque face vers le haut fait une chose (la table) ; --continu : tourner = la couleur,
//!                                               pencher = la luminosité (les WLED)
//!   xb pilote mains                             OUVERTE allume, POING éteint, DEUX l'effet suivant, POUCE une couleur ; POINTE : la hauteur
//!                                               de l'index = la luminosité ; PINCE : sa place de gauche à droite = la couleur
//!   xb pilote                                   la table (<xerboxion>/etat/pilote.json, à éditer : les mêmes mots que les commandes,
//!                                               « couleur rose », « lum 40 », « effet 9 », « ha scene soirée », « ha allumer salon »)
//! Aussi : xb wled bion, xb wled mains, xb ha bion, xb ha mains. Les mains tournent là où sont les caméras (RINCAX04 : sa webcam, la GoPro).
use crate::{conf, term};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const PORT_MAINS: u16 = 8758;

pub fn table_par_defaut() -> Value {
    json!({
        "faces": { "dessus": "couleur chaud", "dessous": "eteindre", "avant": "couleur rose", "arriere": "couleur violet", "gauche": "couleur orange", "droite": "couleur bleu" },
        "mains": { "OUVERTE": "allumer", "POING": "eteindre", "DEUX": "effet suivant", "POUCE": "couleur rose" }
    })
}

fn fichier() -> std::path::PathBuf { conf::home().join("etat").join("pilote.json") }

/// la table (créée la première fois, avec les valeurs de départ)
pub fn table() -> Value {
    if let Some(v) = std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) { return v; }
    let v = table_par_defaut();
    if let Some(p) = fichier().parent() { let _ = std::fs::create_dir_all(p); }
    let _ = std::fs::write(fichier(), serde_json::to_string_pretty(&v).unwrap_or_default());
    v
}

/// la face du bion tournée vers le haut, depuis son roulis et son tangage (en degrés)
pub fn face(roulis: f32, tangage: f32) -> &'static str {
    if tangage > 50.0 { return "avant"; }
    if tangage < -50.0 { return "arriere"; }
    let r = ((roulis + 180.0).rem_euclid(360.0)) - 180.0;
    if r.abs() <= 45.0 { "dessus" } else if r.abs() >= 135.0 { "dessous" } else if r > 0.0 { "droite" } else { "gauche" }
}

/// une teinte (0 à 360°) en RGB, saturée et pleine
pub fn teinte(h: f32) -> [u8; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let x = 1.0 - ((h % 2.0) - 1.0).abs();
    let (r, g, b) = match h as u32 { 0 => (1.0, x, 0.0), 1 => (x, 1.0, 0.0), 2 => (0.0, 1.0, x), 3 => (0.0, x, 1.0), 4 => (x, 0.0, 1.0), _ => (1.0, 0.0, x) };
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

/// une valeur qui ne compte que si elle tient `ms` millisecondes, et seulement quand elle change
pub struct Stable { pub ms: u64, pub courant: Option<(String, u64)>, pub dernier: Option<String> }
impl Stable {
    pub fn new(ms: u64) -> Self { Stable { ms, courant: None, dernier: None } }
    pub fn voir(&mut self, v: &str, t: u64) -> Option<String> {
        match &self.courant { Some((c, _)) if c == v => {}, _ => self.courant = Some((v.to_string(), t)) }
        let (c, depuis) = self.courant.clone()?;
        if t.saturating_sub(depuis) >= self.ms && self.dernier.as_deref() != Some(c.as_str()) { self.dernier = Some(c.clone()); return Some(c); }
        None
    }
}

/// faire une action de la table : une chaîne (« couleur rose », « ha scene soirée ») ou une liste de chaînes
pub fn agir(a: &Value) {
    let liste: Vec<String> = match a { Value::String(s) => vec![s.clone()], Value::Array(l) => l.iter().filter_map(|x| x.as_str().map(String::from)).collect(), _ => vec![] };
    for s in liste {
        let mots: Vec<String> = s.split_whitespace().map(String::from).collect();
        if mots.is_empty() { continue; }
        if mots[0] == "ha" { crate::home_assistant::lancer(&mots[1..], None, false); } else { crate::wled::lancer(&mots, false); }
    }
}

/// (12.12) le port des gyroscopes (8733), partagé : xb bion manette s'en sert aussi
pub fn ecoute_bion() -> Option<std::net::UdpSocket> { ecoute(8733, true) }

/// (12.12, la sécurité du réseau) un paquet du bion ne compte que s'il vient d'ici, du réseau local ou du VPN du xion (10/8, 172.16/12,
/// 192.168/16, 169.254/16, 127/8 ; en IPv6 fc00::/7, fe80::/10, ::1) ; jamais d'Internet
pub fn du_reseau_local(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        std::net::IpAddr::V6(a) => a.is_loopback() || (a.segments()[0] & 0xfe00) == 0xfc00 || (a.segments()[0] & 0xffc0) == 0xfe80
            || a.to_ipv4_mapped().map(|m| m.is_private() || m.is_loopback() || m.is_link_local()).unwrap_or(false),
    }
}

fn ecoute(port: u16, partage: bool) -> Option<std::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let so = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
    if partage { let _ = so.set_reuse_address(true); #[cfg(unix)] { let _ = so.set_reuse_port(true); } }
    let _ = so.set_broadcast(true);
    let ici: [u8; 4] = if partage { [0, 0, 0, 0] } else { [127, 0, 0, 1] };
    if let Err(e) = so.bind(&std::net::SocketAddr::from((ici, port)).into()) { println!("  ✗ le port {port} : {e}"); return None; }
    let s: std::net::UdpSocket = so.into();
    let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
    Some(s)
}

/// en continu : la couleur et la luminosité vers tous les WLED, 7 fois par seconde au plus, seulement quand ça change vraiment
struct Continu { dernier: Instant, couleur: Option<[u8; 3]>, lum: Option<u8> }
impl Continu {
    fn new() -> Self { Continu { dernier: Instant::now() - Duration::from_secs(1), couleur: None, lum: None } }
    fn envoyer(&mut self, couleur: Option<[u8; 3]>, lum: Option<u8>) {
        if self.dernier.elapsed() < Duration::from_millis(150) { return; }
        let bouge_c = match (couleur, self.couleur) { (Some(a), Some(b)) => a.iter().zip(b).any(|(x, y)| (*x as i32 - y as i32).abs() > 12), (Some(_), None) => true, _ => false };
        let bouge_l = match (lum, self.lum) { (Some(a), Some(b)) => (a as i32 - b as i32).abs() >= 3, (Some(_), None) => true, _ => false };
        if !bouge_c && !bouge_l { return; }
        let mut corps = json!({ "on": true, "tt": 1 });
        if bouge_c { if let Some(c) = couleur { corps["seg"] = json!([{ "col": [c], "fx": 0 }]); self.couleur = Some(c); } }
        if bouge_l { if let Some(l) = lum { corps["bri"] = json!((l as u32 * 255 / 100).max(1)); self.lum = Some(l); } }
        crate::wled::envoyer_a_tous(&corps);
        self.dernier = Instant::now();
    }
}

fn ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }

pub fn bion(nom: Option<String>, continu: bool) -> i32 {
    let t = table();
    let Some(s) = ecoute(8733, true) else { return 1 };
    println!("  {} le bion pilote les lumières{} · Ctrl+C pour arrêter", term::cyan("◈"), if continu { " : tourner = la couleur, pencher = la luminosité" } else { " : chaque face vers le haut" });
    if !continu { for (f, a) in t["faces"].as_object().into_iter().flatten() { println!("    {f:<8} {}", a); } }
    let mut stable = Stable::new(400);
    let mut c = Continu::new();
    let mut b = [0u8; 2048];
    // (12.12, RS-7 « si pas de clé USB, on peut rien faire ») : sans la clé USB appairée branchée ici, le bion ne touche pas aux lumières
    let mut porte = crate::porte::Suivi::new();
    loop {
        let Ok((n, de)) = s.recv_from(&mut b) else { continue };
        if !du_reseau_local(de.ip()) { continue; }
        let Ok(j) = serde_json::from_slice::<Value>(&b[..n]) else { continue };
        if let Some(want) = &nom { if j["nom"].as_str() != Some(want.as_str()) { continue; } }
        let (ouverte, change) = porte.regarder();
        if let Some(o) = change { crate::porte::dire(o, "le bion (les lumières)"); }
        if !ouverte { continue; }
        let imu: Vec<f32> = j["imu"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
        if imu.len() < 3 { continue; }
        if continu {
            c.envoyer(Some(teinte(imu[2])), Some((((imu[1] + 60.0) / 120.0).clamp(0.0, 1.0) * 100.0) as u8));
            continue;
        }
        if let Some(f) = stable.voir(face(imu[0], imu[1]), ms()) {
            println!("  {} {} : face {f}", term::vert("◈"), j["nom"].as_str().unwrap_or("bion"));
            agir(&t["faces"][f.as_str()]);
        }
    }
}

pub fn mains() -> i32 {
    let t = table();
    let Some(s) = ecoute(PORT_MAINS, false) else { return 1 };
    println!("  {} tes mains pilotent les lumières (xb mains doit tourner, sur la machine des caméras) · Ctrl+C pour arrêter", term::cyan("✋"));
    for (p, a) in t["mains"].as_object().into_iter().flatten() { println!("    {p:<8} {a}"); }
    println!("    POINTE   la hauteur de l'index = la luminosité · PINCE : de gauche à droite = la couleur");
    let mut stable = Stable::new(500);
    let mut c = Continu::new();
    let mut b = [0u8; 65536];
    let mut vu = Instant::now() - Duration::from_secs(10);
    let mut porte = crate::porte::Suivi::new();
    loop {
        let Ok((n, _)) = s.recv_from(&mut b) else {
            if vu.elapsed() > Duration::from_secs(5) && vu.elapsed() < Duration::from_secs(6) { println!("  ◌ rien de xb mains (lance-le : xb mains)"); }
            continue;
        };
        vu = Instant::now();
        let (ouverte, change) = porte.regarder();
        if let Some(o) = change { crate::porte::dire(o, "tes mains (les lumières)"); }
        if !ouverte { continue; }
        let Ok(j) = serde_json::from_slice::<Value>(&b[..n]) else { continue };
        let Some(pose) = j["pose"].as_str() else { continue };
        let (u, v) = (j["u"].as_f64().unwrap_or(0.5) as f32, j["v"].as_f64().unwrap_or(0.5) as f32);
        match pose {
            "POINTE" => c.envoyer(None, Some((((1.0 - v) * 1.2 - 0.1).clamp(0.0, 1.0) * 100.0) as u8)),
            "PINCE" => c.envoyer(Some(teinte(u * 330.0)), None),
            _ => {}
        }
        if let Some(p) = stable.voir(pose, ms()) {
            if let Some(a) = t["mains"].get(p.as_str()) { println!("  {} {p}", term::vert("✋")); agir(a); }
        }
    }
}

pub fn lancer(mots: &[String], nom: Option<String>, continu: bool) -> i32 {
    match mots.first().map(|s| s.as_str()).unwrap_or("") {
        "bion" | "cube" => bion(nom, continu),
        "mains" | "main" => mains(),
        _ => {
            let t = table();
            println!("  {} la table du pilote : {}", term::cyan("◈"), term::pale(&fichier().display().to_string()));
            println!("  {}", term::cyan("le bion (la face vers le haut)"));
            for (f, a) in t["faces"].as_object().into_iter().flatten() { println!("    {f:<8} {a}"); }
            println!("  {}", term::cyan("les mains"));
            for (p, a) in t["mains"].as_object().into_iter().flatten() { println!("    {p:<8} {a}"); }
            println!("  {}", term::pale("xb pilote bion [--continu] · xb pilote mains · les mots : couleur rose, lum 40, effet 9, eteindre, ha scene soirée, ha allumer salon"));
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_faces() {
        assert_eq!(face(0.0, 0.0), "dessus");
        assert_eq!(face(178.0, 5.0), "dessous");
        assert_eq!(face(-179.0, 0.0), "dessous");
        assert_eq!(face(90.0, 10.0), "droite");
        assert_eq!(face(-80.0, -20.0), "gauche");
        assert_eq!(face(20.0, 70.0), "avant");
        assert_eq!(face(0.0, -65.0), "arriere");
        assert_eq!(face(370.0, 0.0), "dessus", "un roulis hors bornes se ramène");
    }

    #[test]
    fn les_teintes() {
        assert_eq!(teinte(0.0), [255, 0, 0]);
        assert_eq!(teinte(120.0), [0, 255, 0]);
        assert_eq!(teinte(240.0), [0, 0, 255]);
        assert_eq!(teinte(360.0), [255, 0, 0]);
    }

    #[test]
    fn une_position_qui_tient() {
        let mut s = Stable::new(400);
        assert_eq!(s.voir("dessus", 0), None);
        assert_eq!(s.voir("dessus", 300), None, "pas encore 400 ms");
        assert_eq!(s.voir("dessus", 450), Some("dessus".into()));
        assert_eq!(s.voir("dessus", 900), None, "une seule fois");
        assert_eq!(s.voir("gauche", 1000), None, "passer par une face sans s'y arrêter ne fait rien");
        assert_eq!(s.voir("avant", 1100), None);
        assert_eq!(s.voir("avant", 1600), Some("avant".into()));
    }

    #[test]
    fn la_table_de_depart() {
        let t = table_par_defaut();
        for f in ["dessus", "dessous", "avant", "arriere", "gauche", "droite"] { assert!(t["faces"][f].is_string(), "{f}"); }
        for p in ["OUVERTE", "POING", "DEUX", "POUCE"] { assert!(t["mains"][p].is_string(), "{p}"); }
    }
}
