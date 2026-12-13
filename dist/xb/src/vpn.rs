//! xb xion vpn : le xion dans un tunnel WireGuard dont le hub est le boxion (08.12.2026). RS-7 : « un bon VPN, mes devices automatiquement
//! dedans, et le VPN c'est le boxion ; peu importe le réseau sur lequel ils sont, ils voient les machines autour et sont en même temps dans
//! le VPN » ; « xb xion vpn, c'est le vrai xb ordion » ; « partout : le W11, l'iPhone, les Pi ».
//!
//!   xb xion vpn [--tout]     cette machine entre dans le xion : sa clé naît ici (la privée ne sort jamais), sa publique part au nexus avec
//!                            le battement, le hub l'ajoute (30 s au plus) ; son adresse est fixe, tirée de sa clé (10.77.x.y)
//!                            --tout : internet aussi passe par le boxion (le film à la HEIG) ; le réseau local reste visible
//!   xb xion vpn etat · stop  où en est le tunnel · le couper
//!   xb xion vpn iphone [nom] [--tout]   un appareil sans xb (l'iPhone : l'app WireGuard) : un QR à scanner, sa clé privée n'est gardée nulle part
//!   xb xion vpn hub [--installer]   (le boxion) le hub : wg-xion sur l'UDP 443, 10.77.0.1, chaque appareil du compte en pair
//! Le tunnel : WireGuard (le module du noyau sous Linux, l'app officielle sous Windows et iOS). Le post-quantique (Rosenpass) : la suite.

use crate::{conf, term};
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::process::Command;

const RESEAU: &str = "10.77.0.0/16";
const HUB_IP: &str = "10.77.0.1";
/// (08.12) l'UDP 443 est déjà au proxy du labo (le HTTP/3) : 4500, le port des VPN IPsec d'entreprise, celui qui passe le mieux un réseau
/// d'école ; conf vpn_port pour un autre
fn port() -> u16 {
    conf::lire().get("vpn_port").and_then(|v| v.as_u64()).map(|p| p as u16).unwrap_or(4500)
}
const INTERFACE: &str = "wg-xion";

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// Une paire de clés WireGuard (x25519) : (privée, publique), en base64.
fn paire() -> (String, String) {
    let mut s = [0u8; 32];
    let _ = getrandom::getrandom(&mut s);
    let sec = x25519_dalek::StaticSecret::from(s);
    let publ = x25519_dalek::PublicKey::from(&sec);
    (b64(&sec.to_bytes()), b64(publ.as_bytes()))
}

fn publique_de(privee: &str) -> Option<String> {
    let b = base64::engine::general_purpose::STANDARD.decode(privee.trim()).ok()?;
    let a: [u8; 32] = b.try_into().ok()?;
    Some(b64(x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(a)).as_bytes()))
}

/// L'adresse d'un appareil dans le xion : tirée de sa clé publique (la même partout, sans registre).
pub fn ip_de(cle: &str) -> String {
    let h = Sha256::digest(cle.trim().as_bytes());
    format!("10.77.{}.{}", 1 + h[0] % 254, 1 + h[1] % 254)
}

fn etat_dir() -> PathBuf {
    let d = conf::home().join("etat");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn proteger(f: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o600));
    }
    let _ = f;
}

/// La clé de cette machine (créée la première fois) : (privée, publique).
fn ma_cle(fichier: &str) -> (String, String) {
    let f = etat_dir().join(fichier);
    if let Some(p) = std::fs::read_to_string(&f).ok().filter(|t| !t.trim().is_empty()) {
        if let Some(publ) = publique_de(&p) {
            return (p.trim().to_string(), publ);
        }
    }
    let (p, publ) = paire();
    let _ = std::fs::write(&f, &p);
    proteger(&f);
    (p, publ)
}

/// Ce que le battement annonce du VPN (presence.rs) : la clé de l'appareil, celle du hub, les invités.
pub fn infos() -> Vec<(String, String)> {
    let mut v = vec![];
    if let Some(p) = std::fs::read_to_string(etat_dir().join("vpn.key")).ok().and_then(|p| publique_de(&p)) {
        v.push(("vpn_cle".into(), p));
    }
    if let Some(h) = std::fs::read_to_string(etat_dir().join("vpn-hub.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        v.push(("vpn_hub_cle".into(), h["cle"].as_str().unwrap_or("").into()));
        v.push(("vpn_hub_point".into(), h["point"].as_str().unwrap_or("").into()));
    }
    let inv: Vec<Value> = std::fs::read_to_string(etat_dir().join("vpn-invites.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if !inv.is_empty() {
        let s: Vec<String> = inv.iter().filter_map(|i| Some(format!("{}:{}", i["nom"].as_str()?, i["cle"].as_str()?))).collect();
        v.push(("vpn_invites".into(), s.join(",").chars().take(200).collect()));
    }
    v
}

fn hub() -> Option<(String, String)> {
    crate::presence::appareils().into_iter().find_map(|a| {
        let i = &a["infos"];
        let c = i["vpn_hub_cle"].as_str().filter(|s| !s.is_empty())?;
        let p = i["vpn_hub_point"].as_str().filter(|s| !s.is_empty())?;
        Some((c.to_string(), p.to_string()))
    })
}

/// Les plages d'adresses « tout internet, sauf … » : 0.0.0.0/0 moins les exclusions (le découpage CIDR).
fn sauf(exclus: &[(u32, u8)]) -> Vec<(u32, u8)> {
    fn couper(base: u32, l: u8, exclus: &[(u32, u8)], out: &mut Vec<(u32, u8)>) {
        let masque = |n: u8| if n == 0 { 0 } else { u32::MAX << (32 - n) };
        let dedans = |(b, n): &(u32, u8)| *n <= l && (base & masque(*n)) == (*b & masque(*n));
        let touche = |(b, n): &(u32, u8)| *n > l && (*b & masque(l)) == base;
        if exclus.iter().any(dedans) {
            return;
        }
        if !exclus.iter().any(touche) {
            out.push((base, l));
            return;
        }
        couper(base, l + 1, exclus, out);
        couper(base | (1u32 << (31 - l)), l + 1, exclus, out);
    }
    let mut out = vec![];
    couper(0, 0, exclus, &mut out);
    out
}

fn ip4(s: &str) -> Option<u32> {
    s.parse::<std::net::Ipv4Addr>().ok().map(u32::from)
}

fn conf_texte(privee: &str, ip: &str, hub_cle: &str, point: &str, tout: bool) -> String {
    // --tout (08.12, RS-7 : « ça a brické mon PC ») : tout internet SAUF l'adresse du hub (sinon le tunnel passe dans le tunnel et tout tombe)
    // et sauf les réseaux locaux (10/8, 172.16/12, 192.168/16, le lien local, le multicast) : le LAN reste visible ; le xion (10.77/16) en plus
    let permis = if tout {
        use std::net::ToSocketAddrs;
        let hub_ip = point.to_socket_addrs().ok().and_then(|mut a| a.find(|x| x.is_ipv4())).and_then(|a| ip4(&a.ip().to_string()));
        let mut ex: Vec<(u32, u8)> = vec![(ip4("10.0.0.0").unwrap(), 8), (ip4("172.16.0.0").unwrap(), 12), (ip4("192.168.0.0").unwrap(), 16), (ip4("169.254.0.0").unwrap(), 16), (ip4("127.0.0.0").unwrap(), 8), (ip4("224.0.0.0").unwrap(), 3)];
        if let Some(h) = hub_ip {
            ex.push((h, 32));
        }
        let mut v: Vec<String> = sauf(&ex).into_iter().map(|(b, l)| format!("{}/{l}", std::net::Ipv4Addr::from(b))).collect();
        v.push(RESEAU.to_string());
        v.join(", ")
    } else {
        RESEAU.to_string()
    };
    let dns = if tout { "DNS = 9.9.9.9\n" } else { "" };
    format!("# le xion (xb xion vpn) : le hub est le boxion\n[Interface]\nPrivateKey = {privee}\nAddress = {ip}/16\n{dns}\n[Peer]\nPublicKey = {hub_cle}\nEndpoint = {point}\nAllowedIPs = {permis}\nPersistentKeepalive = 25\n")
}

fn ok(c: &mut Command) -> bool {
    c.status().map(|s| s.success()).unwrap_or(false)
}

fn wireguard_windows() -> Option<PathBuf> {
    let p = PathBuf::from(r"C:\Program Files\WireGuard\wireguard.exe");
    p.is_file().then_some(p)
}

fn hub_repond() -> bool {
    let ping = if cfg!(windows) { Command::new("ping").args(["-n", "1", "-w", "2000", HUB_IP]).output() } else { Command::new("ping").args(["-c", "1", "-W", "2", HUB_IP]).output() };
    ping.map(|o| o.status.success()).unwrap_or(false)
}

/// (08.12, RS-7 : « ça a brické mon PC, ça marche plus ») : --tout fait passer tout internet par le tunnel ; si le hub ne répond pas, plus
/// rien ne sort. Donc : d'abord le xion seul, vérifier que le hub répond (45 s au plus), et seulement alors --tout ; sinon on reste en xion seul.
pub fn entrer(tout: bool) -> i32 {
    // (11.12, RS-7 « on ramène le boxion en ordion ») : la machine qui porte le hub (wg-xion, 10.77.0.1) est déjà dans le xion ; un client de
    // plus sur elle-même doublerait la route de 10.77.0.0/16 (et passerait par la boucle locale) : on le dit, et on ne le crée pas
    if cfg!(target_os = "linux") && std::path::Path::new("/sys/class/net/wg-xion").exists() {
        println!("  {} cette machine EST le hub du xion : 10.77.0.1, déjà dedans (rien à faire)", term::vert("◈"));
        println!("    {}", term::pale("tes appareils la joignent à 10.77.0.1 ; elle les joint par leur adresse du xion (xb xion liens) ; les noms .local ne traversent pas le VPN"));
        if std::path::Path::new("/sys/class/net/xion").exists() { println!("    {}", term::pale("un client « xion » tourne aussi ici, en double : xb ordion stop le retire")); }
        return 0;
    }
    if tout {
        let c = entrer_mode(false);
        if c != 0 {
            return c;
        }
        println!("  ◓ avant de faire passer internet par le tunnel, je vérifie que le hub répond (45 s au plus) …");
        let mut ok_hub = false;
        for _ in 0..15 {
            if hub_repond() {
                ok_hub = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
        if !ok_hub {
            println!("  ✗ le hub ne répond pas dans le tunnel : je reste en xion seul (internet ne passe PAS par le boxion), ta connexion est intacte");
            println!("    {}", term::pale("le pare-feu de l'hébergeur doit laisser passer l'UDP du hub ; xb xion vpn etat pour voir"));
            return 1;
        }
        let c = entrer_mode(true);
        // le filet : après le passage, le hub doit toujours répondre ; sinon, retour au xion seul (internet par le réseau d'ici)
        let mut vivant = false;
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if hub_repond() {
                vivant = true;
                break;
            }
        }
        if !vivant {
            println!("  ✗ avec internet dans le tunnel, le hub ne répond plus : je reviens au xion seul (ta connexion revient)");
            entrer_mode(false);
            return 1;
        }
        return c;
    }
    entrer_mode(false)
}

fn entrer_mode(tout: bool) -> i32 {
    let (privee, publ) = ma_cle("vpn.key");
    let ip = ip_de(&publ);
    // la clé publique part au nexus maintenant (le hub la lit au battement suivant)
    crate::presence::annoncer();
    let Some((hub_cle, point)) = hub() else {
        println!("  ✗ pas de hub au nexus (le boxion : xb xion vpn hub --installer) ; ta clé est annoncée, relance quand il y est");
        return 1;
    };
    let texte = conf_texte(&privee, &ip, &hub_cle, &point, tout);
    if cfg!(windows) {
        let wg = match wireguard_windows() {
            Some(w) => w,
            None => {
                println!("  ◌ WireGuard n'est pas là : je l'installe (winget)…");
                // (12.12, coord #5392) : la source « msstore » de winget renvoie une erreur de certificat (0x8a15005e) : la source winget seule
                let _ = ok(Command::new("winget").args(["install", "--id", "WireGuard.WireGuard", "-e", "--silent", "--source", "winget", "--accept-package-agreements", "--accept-source-agreements"]));
                match wireguard_windows() {
                    Some(w) => w,
                    None => {
                        // (12.12) sans WireGuard, l'ordion marche quand même sur le réseau local (ordion_local, juste après)
                        println!("  ◇ WireGuard ne s'est pas installé (wireguard.com/install) : le VPN attendra ; l'ordion marche sur ton réseau local");
                        return 1;
                    }
                }
            }
        };
        let f = etat_dir().join("xion.conf");
        let _ = std::fs::write(&f, &texte);
        let _ = Command::new(&wg).args(["/uninstalltunnelservice", "xion"]).output();
        // (08.12) le retrait est asynchrone : attendre que le service ait disparu, sinon « Tunnel already installed and running »
        for _ in 0..30 {
            let reste = Command::new("sc").args(["query", "WireGuardTunnel$xion"]).output().map(|o| o.status.success()).unwrap_or(false);
            if !reste {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        if !ok(Command::new(&wg).arg("/installtunnelservice").arg(&f)) {
            println!("  ✗ le tunnel demande les droits : PowerShell en administrateur, puis xb xion vpn{}", if tout { " --tout" } else { "" });
            return 1;
        }
    } else if cfg!(target_os = "macos") {
        let f = etat_dir().join("xion.conf");
        let _ = std::fs::write(&f, &texte);
        println!("  ◇ macOS : importe {} dans l'app WireGuard (App Store)", f.display());
        return 0;
    } else {
        if !ok(Command::new("sh").args(["-c", "command -v wg-quick >/dev/null"])) {
            println!("  ◌ wireguard-tools manque : sudo apt install wireguard-tools");
            if !ok(Command::new("sudo").args(["apt-get", "install", "-y", "wireguard-tools"])) {
                return 1;
            }
        }
        let poser = format!("umask 077; cat > /etc/wireguard/xion.conf <<'XB'\n{texte}XB");
        if !ok(Command::new("sudo").args(["sh", "-c", &poser])) {
            println!("  ✗ /etc/wireguard/xion.conf ne s'écrit pas (sudo ?)");
            return 1;
        }
        let _ = Command::new("sudo").args(["wg-quick", "down", "xion"]).output();
        if !ok(Command::new("sudo").args(["wg-quick", "up", "xion"])) {
            println!("  ✗ wg-quick up xion a échoué (la sortie au-dessus)");
            return 1;
        }
        let _ = Command::new("sudo").args(["systemctl", "enable", "wg-quick@xion"]).output();
    }
    let _ = std::fs::write(etat_dir().join("vpn.json"), json!({ "ip": ip, "tout": tout }).to_string());
    println!("  {} cette machine est dans le xion : {ip}{} · le hub l'ajoute en 30 s au plus ; puis ping {HUB_IP}", term::vert("◈"), if tout { ", internet passe par le boxion" } else { "" });
    0
}

/// xb xion vpn trafic (08.12, RS-7 : « je veux pouvoir voir le trafic ») : ce qui passe dans le tunnel, par pair (reçu, envoyé, la dernière
/// poignée de main) ; sur le boxion, chaque appareil du xion ; relu toutes les 2 s (Ctrl+C pour sortir)
pub fn trafic() -> i32 {
    let (prog, args): (String, Vec<&str>) = if cfg!(windows) {
        (r"C:\Program Files\WireGuard\wg.exe".to_string(), vec!["show", "xion", "dump"])
    } else if std::path::Path::new("/sys/class/net/wg-xion").exists() {
        ("sudo".to_string(), vec!["wg", "show", INTERFACE, "dump"])
    } else {
        ("sudo".to_string(), vec!["wg", "show", "xion", "dump"])
    };
    let noms: Vec<(String, String)> = crate::presence::appareils().into_iter().filter_map(|a| Some((a["infos"]["vpn_cle"].as_str()?.to_string(), a["nom"].as_str()?.to_string()))).collect();
    let mut avant: std::collections::HashMap<String, (u64, u64)> = Default::default();
    loop {
        let Ok(o) = Command::new(&prog).args(&args).output() else {
            println!("  ✗ wg ne se lance pas (le tunnel est-il ouvert ? xb xion vpn)");
            return 1;
        };
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        if t.trim().is_empty() {
            println!("  ◌ pas de tunnel ouvert ici (xb xion vpn)");
            return 1;
        }
        print!("\x1b[2J\x1b[H");
        println!("  {} le trafic du xion (toutes les 2 s, Ctrl+C pour sortir)", term::cyan("◈"));
        let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        for l in t.lines().skip(1) {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 7 {
                continue;
            }
            let (cle, point, poignee, recu, envoye) = (c[0], c[2], c[4].parse::<u64>().unwrap_or(0), c[5].parse::<u64>().unwrap_or(0), c[6].parse::<u64>().unwrap_or(0));
            let nom = noms.iter().find(|n| n.0 == cle).map(|n| n.1.clone()).unwrap_or_else(|| if cle.len() > 8 { format!("{}…", &cle[..8]) } else { cle.into() });
            let (r0, e0) = avant.get(cle).copied().unwrap_or((recu, envoye));
            let debit = |a: u64, b: u64| format!("{:.1} ko/s", (a.saturating_sub(b)) as f64 / 2048.0);
            let age = if poignee == 0 { "jamais".to_string() } else { format!("il y a {} s", maintenant.saturating_sub(poignee)) };
            println!("  ▸ {:<20} {:<22} ↓ {:>9.1} Mo ({:>10})  ↑ {:>9.1} Mo ({:>10})  poignée {}", nom, point, recu as f64 / 1e6, debit(recu, r0), envoye as f64 / 1e6, debit(envoye, e0), age);
            avant.insert(cle.to_string(), (recu, envoye));
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

pub fn stop() -> i32 {
    if cfg!(windows) {
        if let Some(wg) = wireguard_windows() {
            let _ = Command::new(wg).args(["/uninstalltunnelservice", "xion"]).status();
        }
    } else {
        let _ = Command::new("sudo").args(["wg-quick", "down", "xion"]).status();
        let _ = Command::new("sudo").args(["systemctl", "disable", "wg-quick@xion"]).output();
    }
    println!("  ✓ le tunnel est coupé (ta clé reste : xb xion vpn le rouvre)");
    0
}

pub fn etat() -> i32 {
    match std::fs::read_to_string(etat_dir().join("vpn.key")).ok().and_then(|p| publique_de(&p)) {
        Some(publ) => println!("  ◈ ici : {} (clé {}…)", ip_de(&publ), &publ[..12]),
        None => println!("  ◌ cette machine n'est pas encore dans le xion : xb xion vpn"),
    }
    match hub() {
        Some((c, p)) => println!("  ◈ le hub : {p} (clé {}…), {HUB_IP}", &c[..12.min(c.len())]),
        None => println!("  ◌ pas de hub annoncé au nexus"),
    }
    let ping = if cfg!(windows) { Command::new("ping").args(["-n", "1", "-w", "2000", HUB_IP]).output() } else { Command::new("ping").args(["-c", "1", "-W", "2", HUB_IP]).output() };
    let vivant = ping.map(|o| o.status.success()).unwrap_or(false);
    println!("  {} le hub {}", if vivant { term::vert("●") } else { "◌".into() }, if vivant { "répond dans le tunnel" } else { "ne répond pas dans le tunnel (xb xion vpn pour entrer)" });
    for a in crate::presence::appareils() {
        if let Some(c) = a["infos"]["vpn_cle"].as_str() {
            println!("    ▸ {:<22} {}", a["nom"].as_str().unwrap_or("?"), ip_de(c));
        }
    }
    0
}

pub fn invite(nom: &str, tout: bool) -> i32 {
    let Some((hub_cle, point)) = hub() else {
        println!("  ✗ pas de hub au nexus");
        return 1;
    };
    let nom: String = nom.chars().filter(|c| c.is_alphanumeric() || *c == '-').collect();
    let (privee, publ) = paire();
    let f = etat_dir().join("vpn-invites.json");
    let mut v: Vec<Value> = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    v.retain(|i| i["nom"].as_str() != Some(nom.as_str()));
    v.push(json!({ "nom": nom, "cle": publ }));
    let _ = std::fs::write(&f, serde_json::to_string(&v).unwrap_or_default());
    crate::presence::annoncer();
    let ip = ip_de(&publ);
    let texte = conf_texte(&privee, &ip, &hub_cle, &point, tout);
    println!("  ◈ {nom} entre dans le xion ({ip}) : l'app WireGuard › + › scanner un QR :");
    if let Some(q) = crate::qr::faire(&texte) {
        for l in crate::qr::lignes(&q) {
            println!("{l}");
        }
    }
    println!("  {}", term::pale("sa clé privée n'est que dans ce QR : rien n'est gardé ici ; un nouveau QR remplace l'ancien"));
    0
}

/// Le hub (sur le boxion) : l'interface, le NAT pour --tout, puis toutes les 30 s les pairs du compte.
pub fn hub_lancer(installer: bool) -> i32 {
    if installer {
        let xb = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "xb".into());
        let user = std::env::var("USER").unwrap_or_else(|_| "debian".into());
        let unite = format!("[Unit]\nDescription=xb xion vpn hub (le xion : WireGuard UDP {})\nAfter=network-online.target\n\n[Service]\nUser={user}\nExecStart={xb} xion vpn hub\nRestart=always\nRestartSec=10\n\n[Install]\nWantedBy=multi-user.target\n", port());
        let bon = ok(Command::new("sudo").args(["sh", "-c", &format!("cat > /etc/systemd/system/xb-vpn-hub.service <<'XB'\n{unite}XB")]))
            && ok(Command::new("sudo").args(["systemctl", "daemon-reload"]))
            && ok(Command::new("sudo").args(["systemctl", "enable", "--now", "xb-vpn-hub.service"]));
        println!("  {} le hub {}", if bon { term::vert("✓") } else { "✗".into() }, if bon { "tourne en service (xb-vpn-hub)" } else { "ne s'est pas installé" });
        return if bon { 0 } else { 1 };
    }
    let (_, publ) = ma_cle("vpn-hub.key");
    let cle_f = etat_dir().join("vpn-hub.key");
    let point = format!("{}:{}", conf::chaine(&conf::lire(), "vpn_point").unwrap_or("labo.j0bot.ch"), port());
    let _ = std::fs::write(etat_dir().join("vpn-hub.json"), json!({ "cle": publ, "point": point }).to_string());
    let s = |a: &[&str]| ok(Command::new("sudo").args(a));
    if !s(&["ip", "link", "show", INTERFACE]) {
        s(&["ip", "link", "add", INTERFACE, "type", "wireguard"]);
        s(&["ip", "addr", "add", &format!("{HUB_IP}/16"), "dev", INTERFACE]);
    }
    s(&["wg", "set", INTERFACE, "listen-port", &port().to_string(), "private-key", &cle_f.display().to_string()]);
    if !s(&["ip", "link", "set", INTERFACE, "up"]) {
        println!("  ✗ {INTERFACE} ne monte pas : l'UDP {} est-il déjà pris ? (sudo ss -ulpn | grep {})", port(), port());
    }
    // --tout : le NAT vers internet, et le passage (Docker met la chaîne FORWARD à DROP)
    let sortie = String::from_utf8_lossy(&Command::new("ip").args(["route", "show", "default"]).output().map(|o| o.stdout).unwrap_or_default()).split_whitespace().skip_while(|w| *w != "dev").nth(1).unwrap_or("ens3").to_string();
    for r in [
        vec!["-t", "nat", "POSTROUTING", "-s", RESEAU, "-o", &sortie, "-j", "MASQUERADE"],
        vec!["FORWARD", "-i", INTERFACE, "-j", "ACCEPT"],
        vec!["FORWARD", "-o", INTERFACE, "-m", "state", "--state", "RELATED,ESTABLISHED", "-j", "ACCEPT"],
    ] {
        let (table, reste): (Vec<&str>, Vec<&str>) = if r[0] == "-t" { (r[..2].to_vec(), r[2..].to_vec()) } else { (vec![], r.clone()) };
        let mut chk = vec!["iptables"];
        chk.extend(&table);
        chk.push("-C");
        chk.extend(&reste);
        if !s(&chk) {
            let mut ins = vec!["iptables"];
            ins.extend(&table);
            ins.push("-I");
            ins.extend(&reste);
            s(&ins);
        }
    }
    let _ = std::fs::write("/dev/null", "");
    s(&["sysctl", "-qw", "net.ipv4.ip_forward=1"]);
    println!("  {} le hub du xion : {INTERFACE} {HUB_IP}/16, UDP {}, sortie {sortie} · clé {}…", term::vert("◈"), port(), &publ[..12]);
    loop {
        crate::presence::annoncer();
        // les pairs voulus : chaque appareil du compte qui a une clé, et leurs invités (l'iPhone…)
        let mut voulus: Vec<(String, String)> = vec![];
        let refuses = crate::presence::refuses();
        for a in crate::presence::appareils() {
            // (12.12) un appareil refusé ici (xb xion refuser), et ses invités, n'entrent pas
            if a["nom"].as_str().map(|n| refuses.iter().any(|r| r == n)).unwrap_or(false) { continue; }
            let i = &a["infos"];
            if let Some(c) = i["vpn_cle"].as_str().filter(|c| c.len() == 44) {
                voulus.push((c.to_string(), a["nom"].as_str().unwrap_or("?").to_string()));
            }
            for inv in i["vpn_invites"].as_str().unwrap_or("").split(',') {
                if let Some((n, c)) = inv.split_once(':') {
                    if c.len() == 44 {
                        voulus.push((c.to_string(), n.to_string()));
                    }
                }
            }
        }
        let presents: Vec<String> = String::from_utf8_lossy(&Command::new("sudo").args(["wg", "show", INTERFACE, "peers"]).output().map(|o| o.stdout).unwrap_or_default()).lines().map(String::from).collect();
        for (c, n) in &voulus {
            if c == &publ {
                continue;
            }
            if !presents.contains(c) {
                println!("  + {n} {}", ip_de(c));
            }
            s(&["wg", "set", INTERFACE, "peer", c, "allowed-ips", &format!("{}/32", ip_de(c))]);
        }
        for p in presents {
            if !voulus.iter().any(|(c, _)| c == &p) {
                s(&["wg", "set", INTERFACE, "peer", &p, "remove"]);
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tout_sauf_le_hub_et_le_lan() {
        let ex = vec![(ip4("10.0.0.0").unwrap(), 8), (ip4("192.168.0.0").unwrap(), 16), (ip4("83.228.206.118").unwrap(), 32)];
        let v = sauf(&ex);
        let dedans = |ip: &str| { let a = ip4(ip).unwrap(); v.iter().any(|(b, l)| { let m = if *l == 0 { 0 } else { u32::MAX << (32 - l) }; a & m == *b }) };
        assert!(dedans("1.1.1.1") && dedans("83.228.206.117") && dedans("8.8.8.8"));
        assert!(!dedans("83.228.206.118") && !dedans("10.1.2.3") && !dedans("192.168.137.1"));
    }
}


/// (12.12, RS-7 « xb ordion le fait, pas une commande à part » ; « sur l'autre machine ça marche pas parce que je peux pas installer
/// WireGuard ») : la part locale de l'ordion, qui ne dépend ni du VPN ni d'Internet : le pare-feu de Windows ouvert une fois pour les ports
/// de l'ordion (un seul clic de confirmation), puis xb ordion lien (les bonjours, l'heure, les tsoins entre voisins) lancé s'il ne tourne pas
pub fn ordion_local() -> i32 {
    if cfg!(windows) {
        let existe = Command::new("netsh").args(["advfirewall", "firewall", "show", "rule", "name=xerboxion ordion"]).output().map(|o| o.status.success()).unwrap_or(false);
        if !existe {
            println!("  ◌ le pare-feu de Windows : j'ouvre les ports de l'ordion (TCP 8742, 8755 ; UDP 8754, 8757), un clic de confirmation…");
            let regles = "New-NetFirewallRule -DisplayName 'xerboxion ordion' -Direction Inbound -Protocol TCP -LocalPort 8742,8755 -Action Allow -Profile Any; New-NetFirewallRule -DisplayName 'xerboxion ordion udp' -Direction Inbound -Protocol UDP -LocalPort 8754,8757 -Action Allow -Profile Any";
            let lance = format!("Start-Process powershell -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile','-Command',\"{regles}\"");
            let _ = Command::new("powershell").args(["-NoProfile", "-Command", &lance]).status();
            let ok = Command::new("netsh").args(["advfirewall", "firewall", "show", "rule", "name=xerboxion ordion"]).output().map(|o| o.status.success()).unwrap_or(false);
            println!("  {} le pare-feu {}", if ok { term::vert("✓") } else { term::jaune("◇") }, if ok { "laisse passer l'ordion" } else { "n'a pas été changé (le clic refusé ?) : relance xb ordion" });
        }
    }
    // xb ordion lien : un seul par machine (son verrou UDP) ; détaché
    if let Ok(moi) = std::env::current_exe() {
        let mut c = Command::new(moi);
        c.args(["ordion", "lien"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000 | 0x0000_0008); }
        let _ = c.spawn();
        println!("  {} l'ordion local : les bonjours, l'heure et les tsoins entre tes machines (sans VPN, sans Internet)", term::vert("◈"));
    }
    0
}
