//! ⇶ les liens (12.12.2026), le premier pilote réseau de xb. RS-7 : « le Wi-Fi xion, c'est la fibre : on peut faire de vrais benchmarks,
//! et des tsoins plus gros, qu'on peut envoyer » ; « le Wi-Fi est gros, mais le RJ45 c'est énorme : il faut utiliser le plus possible, et
//! avec le Wi-Fi aussi ; mon premier driver : tous les ports internet en même temps ; un vrai tsoin ».
//! Chaque carte réseau (le câble, le Wi-Fi…) est un lien ; une connexion part d'un lien précis (la socket est liée à son adresse : Windows
//! l'envoie par cette carte), en HTTPS (rustls, les racines de webpki : les mêmes que ureq). Puis tous à la fois : les débits s'ajoutent.
//!   xb reseau banc [--secondes 8]    chaque lien seul (descendre, monter), puis tous ensemble ; le résultat est un tsoin
//!                                    (<xerboxion>/tsoins/banc-reseau-<machine>.jsonl) : le pousseur l'envoie au boxion comme les autres
use crate::{conf, term};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// la mesure : speed.cloudflare.com (un octet de toi n'y part pas : des zéros, et ton adresse IP, comme tout site)
pub const HOTE_MESURE: &str = "speed.cloudflare.com";

#[derive(Clone, Debug, PartialEq)]
pub struct Lien { pub nom: String, pub ip: Ipv4Addr, pub sorte: &'static str }

/// la sorte d'une carte, d'après son nom (Windows : « Ethernet », « Wi-Fi » ; Linux : eth0, enp3s0, wlan0, wlp2s0)
pub fn sorte(nom: &str) -> Option<&'static str> {
    let n = nom.to_lowercase();
    let virtuel = ["vethernet", "wsl", "hyper-v", "virtualbox", "vmware", "loopback", "docker", "veth", "br-", "tailscale", "zerotier", "wireguard", "wg", "xion", "tun", "tap", "bluetooth", "npcap"];
    if virtuel.iter().any(|v| n.contains(v)) { return None; }
    if n.contains("wi-fi") || n.contains("wifi") || n.contains("wlan") || n.contains("wireless") || n.starts_with("wl") { return Some("wifi"); }
    if n.contains("ethernet") || n.starts_with("eth") || n.starts_with("en") || n.contains("lan") { return Some("cable"); }
    if n.contains("cellular") || n.contains("mobile") || n.starts_with("ww") || n.contains("rndis") { return Some("mobile"); }
    Some("autre")
}

/// les liens vers dehors : chaque carte IPv4 réelle (ni boucle, ni lien local, ni carte virtuelle)
pub fn liens() -> Vec<Lien> {
    let mut l: Vec<Lien> = vec![];
    for i in if_addrs::get_if_addrs().unwrap_or_default() {
        let std::net::IpAddr::V4(ip) = i.ip() else { continue };
        if ip.is_loopback() || ip.is_link_local() { continue; }
        let Some(s) = sorte(&i.name) else { continue };
        if !l.iter().any(|x| x.ip == ip) { l.push(Lien { nom: i.name.clone(), ip, sorte: s }); }
    }
    l.sort_by_key(|x| (match x.sorte { "cable" => 0, "wifi" => 1, "mobile" => 2, _ => 3 }, x.nom.clone()));
    l
}

type Flux = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

fn config() -> Arc<rustls::ClientConfig> {
    let racines = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    Arc::new(
        rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions().expect("tls")
            .with_root_certificates(racines)
            .with_no_client_auth(),
    )
}

/// une connexion HTTPS qui part de ce lien (sa socket est liée à son adresse)
pub fn connecter(depuis: Option<Ipv4Addr>, hote: &str) -> Result<Flux, String> {
    use socket2::{Domain, Protocol, Socket, Type};
    let cible: SocketAddr = (hote, 443).to_socket_addrs().map_err(|e| format!("{hote} : {e}"))?.find(|a| a.is_ipv4()).ok_or(format!("{hote} : pas d'adresse IPv4"))?;
    let so = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).map_err(|e| e.to_string())?;
    if let Some(ip) = depuis { so.bind(&SocketAddr::from((ip, 0)).into()).map_err(|e| format!("lier {ip} : {e}"))?; }
    so.connect_timeout(&cible.into(), Duration::from_secs(5)).map_err(|e| format!("{hote} : {e}"))?;
    let tcp: TcpStream = so.into();
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(10)));
    let nom = rustls::pki_types::ServerName::try_from(hote.to_string()).map_err(|e| e.to_string())?;
    let c = rustls::ClientConnection::new(config(), nom).map_err(|e| e.to_string())?;
    Ok(rustls::StreamOwned::new(c, tcp))
}

/// descendre pendant `duree` : les octets reçus. Cloudflare donne 25 Mo par demande au plus : les demandes s'enchaînent sur la même
/// connexion (keep-alive, sans refaire la poignée de main TLS) jusqu'à la fin du temps
pub fn descendre(depuis: Option<Ipv4Addr>, duree: Duration) -> Result<u64, String> {
    const PAR_DEMANDE: u64 = 25_000_000;
    let fin = Instant::now() + duree;
    let mut n = 0u64;
    let mut b = vec![0u8; 256 * 1024];
    'connexions: while Instant::now() < fin {
        let mut f = connecter(depuis, HOTE_MESURE)?;
        while Instant::now() < fin {
            write!(f, "GET /__down?bytes={PAR_DEMANDE} HTTP/1.1\r\nHost: {HOTE_MESURE}\r\nUser-Agent: xb\r\nConnection: keep-alive\r\n\r\n").map_err(|e| e.to_string())?;
            // l'en-tête (son code, sa longueur), puis exactement le corps
            let mut tete = vec![];
            let mut un = [0u8; 1];
            while !tete.ends_with(b"\r\n\r\n") {
                match f.read(&mut un) { Ok(1) => tete.push(un[0]), _ => continue 'connexions }
                if tete.len() > 16384 { return Err("en-tête trop long".into()); }
            }
            let t = String::from_utf8_lossy(&tete).to_lowercase();
            if !t.starts_with("http/1.1 200") { return Err(t.lines().next().unwrap_or("").to_string()); }
            let mut reste: u64 = t.lines().find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0);
            while reste > 0 {
                if Instant::now() >= fin { break 'connexions; }
                let k = (reste as usize).min(b.len());
                match f.read(&mut b[..k]) { Ok(0) | Err(_) => continue 'connexions, Ok(m) => { n += m as u64; reste -= m as u64; } }
            }
        }
    }
    Ok(n)
}

/// monter pendant `duree` : les octets envoyés (des zéros)
pub fn monter(depuis: Option<Ipv4Addr>, duree: Duration) -> Result<u64, String> {
    let mut f = connecter(depuis, HOTE_MESURE)?;
    write!(f, "POST /__up HTTP/1.1\r\nHost: {HOTE_MESURE}\r\nUser-Agent: xb\r\nContent-Type: application/octet-stream\r\nContent-Length: 2000000000\r\nConnection: close\r\n\r\n").map_err(|e| e.to_string())?;
    let fin = Instant::now() + duree;
    let b = vec![0u8; 256 * 1024];
    let mut n = 0u64;
    while Instant::now() < fin {
        match f.write(&b) { Ok(0) => break, Ok(k) => n += k as u64, Err(_) => break }
    }
    Ok(n)
}

pub fn mbps(octets: u64, d: Duration) -> f64 { octets as f64 * 8.0 / d.as_secs_f64().max(0.001) / 1e6 }

/// une mesure, sur des liens en même temps : (mbit/s par lien), la somme
fn ensemble(l: &[Option<Ipv4Addr>], d: Duration, sens_monter: bool) -> Vec<Result<f64, String>> {
    let fils: Vec<_> = l.iter().map(|ip| { let ip = *ip; std::thread::spawn(move || {
        let t = Instant::now();
        let r = if sens_monter { monter(ip, d) } else { descendre(ip, d) };
        r.map(|n| mbps(n, t.elapsed()))
    }) }).collect();
    fils.into_iter().map(|f| f.join().unwrap_or_else(|_| Err("le fil est tombé".into()))).collect()
}

fn machine() -> String { std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "machine".into()) }

pub fn banc(secondes: u64, json_out: bool) -> i32 {
    let d = Duration::from_secs(secondes.clamp(2, 60));
    let l = liens();
    if l.is_empty() { println!("  ✗ aucune carte réseau vers dehors"); return 1; }
    if !json_out {
        println!("  {} le banc du réseau : chaque lien seul, puis tous ensemble ({} s par mesure, {HOTE_MESURE})", term::cyan("⇶"), d.as_secs());
        for x in &l { println!("    · {:<6} {:<28} {}", x.sorte, x.nom, x.ip); }
    }
    let mut lignes = vec![];
    for x in &l {
        let desc = ensemble(&[Some(x.ip)], d, false).remove(0);
        let monte = ensemble(&[Some(x.ip)], d, true).remove(0);
        if !json_out {
            let f = |r: &Result<f64, String>| match r { Ok(v) => format!("{v:>8.1} Mbit/s"), Err(e) => format!("✗ {}", e.chars().take(40).collect::<String>()) };
            println!("  {} {:<6} {:<20} ↓ {}   ↑ {}", term::vert("◈"), x.sorte, x.nom.chars().take(20).collect::<String>(), f(&desc), f(&monte));
        }
        lignes.push(serde_json::json!({ "nom": x.nom, "ip": x.ip.to_string(), "sorte": x.sorte, "descendre_mbps": desc.as_ref().ok(), "monter_mbps": monte.as_ref().ok() }));
    }
    let tous: Vec<Option<Ipv4Addr>> = l.iter().map(|x| Some(x.ip)).collect();
    let (sd, sm) = if tous.len() > 1 {
        let sd: f64 = ensemble(&tous, d, false).iter().filter_map(|r| r.as_ref().ok()).sum();
        let sm: f64 = ensemble(&tous, d, true).iter().filter_map(|r| r.as_ref().ok()).sum();
        if !json_out { println!("  {} tous ensemble ({} liens)      ↓ {sd:>8.1} Mbit/s   ↑ {sm:>8.1} Mbit/s", term::vert("⇶"), tous.len()); }
        (Some(sd), Some(sm))
    } else { (None, None) };
    let t = serde_json::json!({ "t": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0), "machine": machine(), "secondes": d.as_secs(), "mesure": HOTE_MESURE, "liens": lignes, "ensemble": { "descendre_mbps": sd, "monter_mbps": sm } });
    let f = conf::home().join("tsoins").join(format!("banc-reseau-{}.jsonl", machine()));
    if let Some(p) = f.parent() { let _ = std::fs::create_dir_all(p); }
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) { let _ = writeln!(o, "{t}"); }
    if json_out { println!("{t}"); } else { println!("  {}", term::pale(&format!("le tsoin de ce banc : {} (le pousseur l'envoie au boxion)", f.display()))); }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_sortes_de_cartes() {
        assert_eq!(sorte("Ethernet"), Some("cable"));
        assert_eq!(sorte("Ethernet 2"), Some("cable"));
        assert_eq!(sorte("Wi-Fi"), Some("wifi"));
        assert_eq!(sorte("wlp2s0"), Some("wifi"));
        assert_eq!(sorte("enp3s0"), Some("cable"));
        assert_eq!(sorte("eth0"), Some("cable"));
        assert_eq!(sorte("vEthernet (WSL)"), None);
        assert_eq!(sorte("docker0"), None);
        assert_eq!(sorte("xion"), None, "le tunnel du VPN n'est pas un lien vers dehors");
        assert_eq!(sorte("Loopback Pseudo-Interface 1"), None);
    }

    #[test]
    fn les_debits() {
        assert!((mbps(125_000_000, Duration::from_secs(1)) - 1000.0).abs() < 0.01);
    }
}
