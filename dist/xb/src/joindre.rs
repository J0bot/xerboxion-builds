//! ⬡ rejoindre le xion (10.12.2026). RS-7 : « il faut vraiment que n'importe quel objet du xion trouve un moyen de se connecter à un xion ».
//!
//! Le protocole, le même pour tous (les Pi et les Linux ici ; l'ESP8266, l'ESP32 et le MKR dans leur firmware) :
//!   1. un Wi-Fi connu (gardé ici, ou reçu du maillage) : on le garde ;
//!   2. sinon, un réseau du xion à portée (xion-*, xerboxion-*, xerbot-*) : on le rejoint avec LA CLÉ DU XION (une seule pour tout le compte) ;
//!   3. sinon, au bout de 3 minutes sans rien : on ouvre son propre point d'accès xion-<nom>, avec la même clé : les autres objets le rejoignent
//!      (et on regarde toutes les 10 minutes si un réseau est revenu).
//! La clé du xion : née une fois (xb xion cle-wifi), publiée au labo par le maillage (une entrée « xion-* »), gardée sur chaque appareil dans
//! <xerboxion>/etat/cle-wifi-xion (600). Elle n'est jamais affichée (--montrer : pour la taper sur un téléphone), jamais dans un fichier du dépôt ;
//! les firmwares la reçoivent au flash (XION_CLE, une variable d'environnement).
//!
//!   xb xion cle-wifi [--montrer]   la clé du xion (la crée et la publie si le compte n'en a pas)
//!   xb xion joindre                 une fois : rejoindre un xion (1, 2, 3) ; xb xion veille le fait toute seule
use crate::{conf, term};
use std::process::Command;

const MOTIFS: [&str; 3] = ["xion-", "xerboxion-", "xerbot-"];
pub const SSID_CLE: &str = "xion-*";

fn fichier_cle() -> std::path::PathBuf { conf::home().join("etat").join("cle-wifi-xion") }

/// les réseaux du maillage (le labo) : (ssid, mdp)
fn maillage() -> Option<Vec<(String, String)>> {
    let k = conf::lire();
    let (url, jeton) = (conf::chaine(&k, "url")?.to_string(), conf::chaine(&k, "jeton")?.to_string());
    let r = crate::connexion::agent_jeton(8).get(&format!("{}/xb/appareil/reseaux", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").call().ok()?;
    let j: serde_json::Value = serde_json::from_str(&r.into_string().ok()?).ok()?;
    Some(j["reseaux"].as_array()?.iter().filter_map(|x| Some((x["ssid"].as_str()?.to_string(), x["mdp"].as_str()?.to_string()))).collect())
}

/// la clé du xion : celle gardée ici, sinon celle du labo (gardée ensuite)
pub fn cle() -> Option<String> {
    if let Some(m) = maillage().and_then(|l| l.into_iter().find(|x| x.0 == SSID_CLE).map(|x| x.1)) {
        let f = fichier_cle();
        if std::fs::read_to_string(&f).ok().as_deref() != Some(m.as_str()) {
            let _ = std::fs::create_dir_all(conf::home().join("etat"));
            let _ = std::fs::write(&f, &m);
            #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)); }
        }
        return Some(m);
    }
    std::fs::read_to_string(fichier_cle()).ok().map(|s| s.trim().to_string()).filter(|s| s.len() >= 8)
}

fn nouvelle_cle() -> String {
    // 20 caractères lisibles (sans 0/O/1/l), tirés de /dev/urandom (ou de l'horloge, à défaut)
    let alpha = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut o = [0u8; 20];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut o)).is_err() {
        let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        for b in o.iter_mut() { x ^= x << 13; x ^= x >> 7; x ^= x << 17; *b = x as u8; }
    }
    o.iter().map(|b| alpha[*b as usize % alpha.len()] as char).collect()
}

/// xb xion cle-wifi [--montrer]
pub fn cle_wifi(montrer: bool) -> i32 {
    let c = match cle() {
        Some(c) => c,
        None => {
            let c = nouvelle_cle();
            let k = conf::lire();
            let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else { println!("  ✗ cet appareil n'a pas de jeton (xb init)"); return 1 };
            let corps = serde_json::json!({ "ssid": SSID_CLE, "mdp": c });
            if crate::connexion::agent_jeton(10).post(&format!("{}/xb/appareil/reseau", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").set("Content-Type", "application/json").send_string(&corps.to_string()).is_err() {
                println!("  ✗ le labo n'a pas pris la clé"); return 1;
            }
            let _ = std::fs::create_dir_all(conf::home().join("etat")); let _ = std::fs::write(fichier_cle(), &c);
            #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(fichier_cle(), std::fs::Permissions::from_mode(0o600)); }
            println!("  {} la clé du xion est née : publiée à tes appareils (le maillage)", term::vert("✓"));
            c
        }
    };
    if montrer { println!("  la clé du xion : {c}"); } else { println!("  {} la clé du xion est là ({} caractères) · --montrer pour la voir", term::vert("⬡"), c.len()); }
    println!("    {}", term::pale("chaque point d'accès du xion (xion-<nom>) l'utilise ; les firmwares la reçoivent au flash (XION_CLE)"));
    0
}

fn nmcli(a: &[&str]) -> Option<String> {
    let o = Command::new("nmcli").args(a).output().ok()?;
    if o.status.success() { return Some(String::from_utf8_lossy(&o.stdout).to_string()); }
    let o = Command::new("sudo").arg("-n").arg("nmcli").args(a).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}
/// le Wi-Fi actif (client), s'il y en a un
fn connecte() -> Option<String> {
    // un câble Ethernet branché et connecté : on est dans un réseau, on ne touche à rien
    if nmcli(&["-t", "-f", "TYPE,STATE", "dev"]).map(|o| o.lines().any(|l| l.starts_with("ethernet:connected"))).unwrap_or(false) { return Some("ethernet".into()); }
    nmcli(&["-t", "-f", "ACTIVE,SSID,MODE", "dev", "wifi"])?.lines().find(|l| l.starts_with("yes:") && !l.ends_with(":AP")).map(|l| l.split(':').nth(1).unwrap_or("").to_string()).filter(|s| !s.is_empty())
}
fn point_ouvert() -> bool { nmcli(&["-t", "-f", "NAME", "connection", "show", "--active"]).map(|o| o.lines().any(|l| l == "xion-point")).unwrap_or(false) }

/// une tentative : 1 (connu) laissé à NetworkManager ; 2 un réseau du xion à portée ; rend le réseau rejoint
pub fn tenter(bavard: bool) -> Option<String> {
    if !cfg!(target_os = "linux") || nmcli(&["-v"]).is_none() { if bavard { println!("  ◌ xb xion joindre : sous Linux avec NetworkManager (un Pi) ; l'ESP et le MKR le font dans leur firmware"); } return None; }
    if let Some(s) = connecte() { if bavard { println!("  {} déjà sur « {s} »", term::vert("⬡")); } return Some(s); }
    let _ = nmcli(&["dev", "wifi", "rescan"]);
    let mut vus: Vec<(String, i32)> = nmcli(&["-t", "-f", "SSID,SIGNAL", "dev", "wifi", "list"]).unwrap_or_default().lines()
        .filter_map(|l| l.rsplit_once(':').map(|(s, q)| (s.replace("\\:", ":"), q.parse().unwrap_or(0)))).filter(|(s, _)| !s.is_empty()).collect();
    vus.sort_by(|a, b| b.1.cmp(&a.1));
    // 1 : un réseau connu, à portée (NetworkManager le ferait seul ; on l'aide après un réveil)
    let connus: Vec<String> = nmcli(&["-t", "-f", "NAME,TYPE", "connection", "show"]).unwrap_or_default().lines().filter(|l| l.contains("wireless")).map(|l| l.split(':').next().unwrap_or("").to_string()).collect();
    for (s, _) in &vus { if let Some(n) = connus.iter().find(|n| *n == s || n.strip_prefix("xion:") == Some(s.as_str())) { if nmcli(&["connection", "up", n]).is_some() { if bavard { println!("  {} « {s} » (connu)", term::vert("✓")); } return Some(s.clone()); } } }
    // 2 : un réseau du xion, avec la clé du xion
    let Some(cle) = cle() else { if bavard { println!("  ◌ pas de clé du xion ici (xb xion cle-wifi, une fois, sur un appareil connecté)"); } return None };
    for (s, _) in vus.iter().filter(|(s, _)| MOTIFS.iter().any(|m| s.starts_with(m))) {
        let nom = format!("xion:{s}");
        let _ = nmcli(&["connection", "delete", &nom]);
        if nmcli(&["connection", "add", "type", "wifi", "con-name", &nom, "ifname", "wlan0", "ssid", s, "wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.psk", &cle, "connection.autoconnect", "yes", "connection.autoconnect-priority", "-5"]).is_some()
            && nmcli(&["connection", "up", &nom]).is_some() {
            if bavard { println!("  {} « {s} » (un xion, avec la clé du xion)", term::vert("✓")); } return Some(s.clone());
        }
        let _ = nmcli(&["connection", "delete", &nom]);
    }
    if bavard { println!("  ◌ aucun réseau connu ni xion à portée ({} vus)", vus.len()); }
    None
}

/// 3 : son propre point d'accès xion-<nom> (la clé du xion) ; « non » le ferme
pub fn point(ouvrir: bool) -> bool {
    if !ouvrir { return nmcli(&["connection", "down", "xion-point"]).is_some(); }
    let Some(cle) = cle() else { return false };
    let ssid: String = format!("xion-{}", crate::presence::nom_machine()).chars().take(32).collect();
    let _ = nmcli(&["connection", "delete", "xion-point"]);
    nmcli(&["connection", "add", "type", "wifi", "con-name", "xion-point", "ifname", "wlan0", "ssid", &ssid, "802-11-wireless.mode", "ap", "802-11-wireless.band", "bg", "ipv4.method", "shared",
        "wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.psk", &cle, "connection.autoconnect", "no"]).is_some() && nmcli(&["connection", "up", "xion-point"]).is_some()
}

/// xb xion joindre
pub fn joindre() -> i32 { if tenter(true).is_some() { 0 } else { println!("    {}", term::pale("la veille (xb xion veille) réessaie chaque minute, puis ouvre son propre point d'accès xion-<nom> au bout de 3 minutes")); 1 } }

/// dans la veille, toutes les minutes : rejoindre ; au bout de 3 min sans rien, le point d'accès ; toutes les 10 min, on le ferme 30 s pour regarder
pub struct Garde { sans: Option<std::time::Instant>, point_depuis: Option<std::time::Instant>, dernier: Option<std::time::Instant> }
impl Garde {
    pub fn new() -> Self { Garde { sans: None, point_depuis: None, dernier: None } }
    pub fn tour(&mut self) {
        use std::time::{Duration, Instant};
        if !cfg!(target_os = "linux") || self.dernier.map(|d| d.elapsed() < Duration::from_secs(60)).unwrap_or(false) { return; }
        // une machine sans Wi-Fi (un serveur) : rien à faire
        if nmcli(&["-t", "-f", "TYPE", "dev"]).map(|o| !o.lines().any(|l| l == "wifi")).unwrap_or(true) { self.dernier = Some(Instant::now()); return; }
        self.dernier = Some(Instant::now());
        if let Some(t) = self.point_depuis {
            if t.elapsed() < Duration::from_secs(600) { return; }
            point(false); std::thread::sleep(Duration::from_secs(5));
            if tenter(false).is_some() { self.point_depuis = None; self.sans = None; return; }
            if point(true) { self.point_depuis = Some(Instant::now()); }
            return;
        }
        if point_ouvert() { return; }
        if tenter(false).is_some() { self.sans = None; return; }
        let s = *self.sans.get_or_insert_with(Instant::now);
        if s.elapsed() > Duration::from_secs(180) && point(true) { self.point_depuis = Some(Instant::now()); }
    }
}
