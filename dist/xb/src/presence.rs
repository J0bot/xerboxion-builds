//! La présence d'un appareil xb dans le xion (07.12.2026). RS-7 : « il faut que ça marche partout avec xb, le xion : le xion, c'est tous les
//! appareils du xeroction ». Un PC, un Pi, WSL : chacun s'annonce comme un xion de l'ESP.
//!
//!   xb xion veille [--service] [--role boxion|xerboxion|cubion|xerbot]   (--service = --installer : au démarrage, en fond)
//!   xb xion veille [--installer]   annonce cette machine : sur le réseau local (le même bonjour UDP 8731 que les xions ESP, toutes les 5 s),
//!                                   répond aux « ping » (UDP 8732, pour mesurer le chemin), et bat au nexus (le registre des appareils de ton
//!                                   compte, toutes les 30 s : ainsi tes appareils se voient même sur des réseaux différents)
//! Rien ne s'exécute à distance par ici : on répond à « ping », et c'est tout (les commandes passeront par des messages signés).

use crate::{conf, term};
use serde_json::json;
use std::net::UdpSocket;
use std::time::{Duration, Instant};

pub fn nom_machine() -> String {
    std::env::var("COMPUTERNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into())
}

fn wsl() -> bool {
    std::fs::read_to_string("/proc/version").map(|v| v.to_lowercase().contains("microsoft")).unwrap_or(false)
}

pub fn etat(debut: Instant) -> serde_json::Value {
    // seulement les consoles d'ICI (sans réseau) : avant, chaque battement (5 s) listait celles de toutes les machines par SSH
    let sessions: Vec<String> = crate::tmux::sessions_locales();
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    json!({
        "nom": nom_machine(),
        "puce": format!("xb · {}{} {}", std::env::consts::OS, if wsl() { " (WSL)" } else { "" }, std::env::consts::ARCH),
        "type": "xb",
        "role": conf::chaine(&conf::lire(), "role").unwrap_or("appareil"),
        "version": env!("CARGO_PKG_VERSION"),
        "uptime": debut.elapsed().as_secs(),
        "cubionlink": { "version": 0, "pi_depth": crate::pi::profondeur(unix), "annee": 2000 + crate::pi::profondeur(unix) },
        "tmux": sessions,
        "voisins": [],
    })
}

/// La clé SSH publique de cette machine (créée si elle manque : ed25519, sans phrase, ~/.ssh/id_ed25519).
pub fn cle_ssh() -> Option<String> {
    let h = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(std::path::PathBuf::from)?;
    let d = h.join(".ssh");
    let pubf = d.join("id_ed25519.pub");
    if !pubf.is_file() {
        let _ = std::fs::create_dir_all(&d);
        let _ = std::process::Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", ""]).arg("-f").arg(d.join("id_ed25519")).arg("-C").arg(format!("xion:{}", nom_machine())).status();
    }
    std::fs::read_to_string(pubf).ok().map(|s| s.trim().to_string())
}

/// L'adresse SSH de cette machine pour les autres (user@hôte) : conf « adresse » si posée (xb xion adresse <hôte>), sinon le nom de la machine.
/// L'adresse IP de cette machine sur son réseau (celle par laquelle elle sortirait vers Internet ; rien n'est envoyé).
pub fn ip_locale() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// Les adresses de cette machine : celle de sortie (IPv4 et IPv6), et l'IPv4 publique vue d'Internet (derrière un NAT, elles diffèrent).
pub fn ips_publiques() -> Vec<String> {
    let mut v: Vec<String> = vec![];
    if let Some(i) = ip_locale() { v.push(i); }
    if let Ok(s) = UdpSocket::bind("[::]:0") {
        if s.connect("[2606:4700:4700::1111]:80").is_ok() {
            if let Ok(a) = s.local_addr() { v.push(a.ip().to_string()); }
        }
    }
    if let Ok(r) = ureq::get("https://api.ipify.org").timeout(Duration::from_secs(4)).call() {
        if let Ok(t) = r.into_string() { v.push(t.trim().to_string()); }
    }
    v
}

/// (07.12, RS-7 : « toutes les manières d'y accéder doivent être notées ») : tous les chemins SSH de cette machine, du plus rapide au plus lent :
/// l'IP du réseau local, son nom mDNS (<nom>.local), son nom public, son onion.
/// l'adresse de cette machine dans le VPN du xion (10.77.x.y), si le tunnel est monté
pub(crate) fn ip_vpn() -> Option<String> {
    // (11.12) partout (Windows aussi : RINCAX dans le VPN ne le savait pas) : par où partirait un paquet vers le hub (10.77.0.1) ? Aucun
    // paquet n'est envoyé (un connect UDP ne fait que choisir la route) ; l'adresse d'ici sur cette route est 10.77.x.y si le tunnel est monté
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("10.77.0.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip().to_string();
    ip.starts_with("10.77.").then_some(ip)
}

/// (11.12, RS-7 « régler le problème de stabilité de la connexion de babyfoot.local ») : l'adresse la plus sûre d'un appareil, vue d'ici.
/// Les noms .local (mDNS) se résolvent mal sous Windows et ne traversent jamais le VPN : si les deux machines sont dans le VPN du xion,
/// son adresse 10.77.x.y, tirée de sa clé WireGuard (même un vieux xb qui ne l'annonce pas) ; sinon rien (on garde ce qu'il annonce).
pub fn ip_vpn_de(a: &serde_json::Value) -> Option<String> {
    ip_vpn()?;
    a["infos"]["vpn_cle"].as_str().filter(|c| c.len() == 44).map(crate::vpn::ip_de)
}

/// une URL annoncée par un appareil (sa caméra : http://babyfoot.local:8742/) avec l'hôte le plus sûr : l'IP du VPN quand on y est tous
/// les deux ; sinon un nom .local remplacé par son IP du réseau local, s'il l'annonce
pub fn url_sure(a: &serde_json::Value, url: &str) -> String {
    let Some((schema, reste)) = url.split_once("://") else { return url.to_string() };
    let (hp, chemin) = reste.split_once('/').map(|(x, y)| (x, format!("/{y}"))).unwrap_or((reste, String::new()));
    let (hote, port) = hp.rsplit_once(':').map(|(h, p)| (h, format!(":{p}"))).unwrap_or((hp, String::new()));
    // sur le même réseau local (le partage de RINCAX : 192.168.137.x des deux côtés) : son IP locale, le flux reste ici ; ailleurs : le VPN
    // (sinon la vidéo ferait l'aller-retour par le hub) ; en dernier, un nom .local remplacé par son IP locale annoncée
    let sienne = a["infos"]["ip"].as_str().filter(|s| !s.is_empty()).map(String::from);
    let p24 = |s: &str| s.rsplitn(2, '.').nth(1).unwrap_or("").to_string();
    let meme_lan = match (ip_locale(), &sienne) { (Some(m), Some(s)) => p24(&m) == p24(s), _ => false };
    let nouvel = if meme_lan { sienne.clone() } else { ip_vpn_de(a).or_else(|| hote.ends_with(".local").then(|| sienne.clone()).flatten()) };
    match nouvel { Some(h) if h != hote => format!("{schema}://{h}{port}{chemin}"), _ => url.to_string() }
}
pub fn chemins_ssh() -> Vec<String> {
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "moi".into());
    let k = conf::lire();
    let seul = |h: &str| h.rsplit('@').next().unwrap_or(h).to_string();
    let mut v: Vec<String> = vec![];
    if let Some(ip) = ip_locale() { v.push(ip); }
    // (10.12, RS-7 « le xion-2 sur mon partage de connexion : visible, mais injoignable ») : son adresse dans le VPN du xion (wg-xion,
    // 10.77.x.y) ; le boxion et les autres machines du xion la joignent par le tunnel, même derrière le partage de l'iPhone
    if let Some(ip) = ip_vpn() { v.push(ip); }
    v.push(format!("{}.local", nom_machine()));
    for cle in ["adresse", "onion"] {
        if let Some(h) = conf::chaine(&k, cle) { v.push(seul(h)); }
    }
    let mut r: Vec<String> = vec![];
    for h in v { let a = format!("{user}@{h}"); if !r.contains(&a) { r.push(a); } }
    r
}

pub fn adresse_ssh() -> String {
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "moi".into());
    // le nom public s'il y en a un ; sinon l'onion (une machine sans adresse publique : un Pi, un PC derrière une box) ; sinon son nom local
    let k = conf::lire();
    // sans nom public ni onion : son adresse IP sur le réseau local (un nom local comme « xion-2 » ne se résout pas partout, Windows surtout)
    let h = conf::chaine(&k, "adresse").or_else(|| conf::chaine(&k, "onion")).map(String::from).or_else(ip_locale).unwrap_or_else(nom_machine);
    // (07.12) une adresse posée avec son utilisateur (« j0bot@….onion ») ne le double pas
    let h = h.rsplit('@').next().unwrap_or(&h).to_string();
    format!("{user}@{h}")
}

/// (07.12) Annoncer cette machine (et sa clé SSH) au nexus une fois, sans veille : xb tmux le fait au plus toutes les 10 min, pour que
/// les serveurs du compte acceptent la clé d'un PC neuf (leur veille la pose dans authorized_keys au battement suivant, 30 s).
/// Annoncer maintenant (xb xion vpn : la clé doit arriver au hub sans attendre la veille).
pub fn annoncer() {
    let _ = battre(&etat(Instant::now()));
}

pub fn annoncer_si_vieux() {
    let f = conf::home().join("etat").join("annonce");
    let vieux = std::fs::metadata(&f).and_then(|m| m.modified()).map(|t| t.elapsed().map(|d| d.as_secs() > 600).unwrap_or(true)).unwrap_or(true);
    if vieux && battre(&etat(Instant::now())) {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(&f, "");
    }
}

fn battre(e: &serde_json::Value) -> bool {
    let k = conf::lire();
    let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else { return false };
    let corps = json!({
        "nom": e["nom"], "version": e["version"], "os": e["puce"], "cmds": [],
        "infos": {
            "xion": "oui",
            "role": conf::chaine(&conf::lire(), "role").unwrap_or("appareil").to_string(),
            // (07.12, RS-7 : « le baby-foot ne doit pas avoir accès à toutes mes sessions xb tmux : xeroction nexus, pas xeroction proche »)
            "confiance": confiance(),
            "tmux": e["tmux"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
            // les consoles partagées (xb tmux add) : les autres appareils du compte peuvent y écrire
            "tmux_partages": conf::lire().get("tmux_partages").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")).unwrap_or_default(),
            "ssh": adresse_ssh(),
            "ssh_cle": cle_ssh().unwrap_or_default(),
            "ssh_chemins": chemins_ssh().join(","),
            "pi": e["cubionlink"]["pi_depth"].to_string(),
            "ip": ip_locale().unwrap_or_default(),
            "camera": crate::camera::annonce().unwrap_or_default(),   // (10.12) une caméra servie ici (xb camera servir) : xb obs cameras la trouve
            // (08.12) pour les alertes du xion : depuis combien de temps il tourne (l'autonomie), son réseau, son courant
            "uptime": std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split('.').next().map(String::from)).unwrap_or_else(|| e["uptime"].to_string()),
            "ssid": crate::alertes::ssid(),
            "sous_tension": match crate::alertes::sous_tension() { Some(true) => "oui", Some(false) => "non", None => "" }
        },
    });
    // (08.12) le VPN du xion : la clé publique de l'appareil, celle du hub, les invités
    let mut corps = corps;
    for (k, v) in crate::vpn::infos() {
        corps["infos"][k] = serde_json::Value::String(v);
    }
    let Ok(r) = crate::connexion::agent_jeton(10).post(&format!("{}/xb/appareil/battement", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").set("Content-Type", "application/json").send_string(&corps.to_string()) else { return false };
    // (07.12) les clés des xeroctions avec qui cet appareil est partagé (xb xion <appareil> share <compte>) : gardées pour synchroniser_cles
    if let Some(inv) = r.into_string().ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|j| j.get("invites").cloned()) {
        let _ = std::fs::create_dir_all(conf::home().join("etat"));
        let _ = std::fs::write(conf::home().join("etat").join("invites.json"), inv.to_string());
    }
    true
}

/// xb xion [<appareil>] share <compte> [--retirer] : partager un appareil de ton compte (celui-ci, ou un autre par son nom) avec un
/// xeroction ; il le voit dans ses appareils, ses consoles partagées dans xb tmux, et ses clés entrent ici (verrouillées sur xb xion ssh-tmux).
pub fn partager(appareil: Option<&str>, compte: Option<&str>, retirer: bool) -> i32 {
    let k = conf::lire();
    let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else {
        println!("  ✗ pas connecté : xb login");
        return 1;
    };
    let corps = json!({ "pseudo": compte.unwrap_or(""), "retirer": retirer, "appareil": appareil.unwrap_or("") });
    let r = crate::connexion::agent_jeton(10).post(&format!("{}/xb/appareil/partager", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").set("Content-Type", "application/json").send_string(&corps.to_string());
    let j: serde_json::Value = match r {
        Ok(r) => r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
        Err(ureq::Error::Status(_, r)) => r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
        Err(e) => { println!("  ✗ le nexus ne répond pas : {e}"); return 1; }
    };
    if !j["ok"].as_bool().unwrap_or(false) {
        println!("  ✗ {}", j["erreur"].as_str().unwrap_or("refusé"));
        return 1;
    }
    let avec: Vec<&str> = j["avec"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
    let quoi = appareil.unwrap_or("cet appareil");
    match compte {
        None => println!("  ⧉ {quoi} est partagé avec : {}", if avec.is_empty() { "personne".to_string() } else { avec.join(", ") }),
        Some(c) if retirer => println!("  {} {quoi} n'est plus partagé avec {c}", term::vert("✓")),
        Some(c) => {
            println!("  {} {quoi} est partagé avec {c}", term::vert("✓"));
            println!("    {}", term::pale(&format!("{c} le voit dans ses appareils et ses consoles partagées dans xb tmux (il peut y écrire) ; ses clés entrent dans {quoi} au prochain battement de sa veille, verrouillées sur xb xion ssh-tmux")));
            println!("    {}", term::pale(&format!("le retirer : xb xion {} unshare {c}", appareil.unwrap_or(""))));
        }
    }
    0
}

pub fn veille(installer: bool) -> i32 {
    if installer {
        return installer_veille();
    }
    let debut = Instant::now();
    // le répondeur de ping (UDP 8732), dans son fil
    std::thread::spawn(|| {
        let Ok(s) = UdpSocket::bind("0.0.0.0:8732") else { return };
        let mut b = [0u8; 64];
        loop {
            if let Ok((n, de)) = s.recv_from(&mut b) {
                if &b[..n.min(4)] == b"ping" {
                    let _ = s.send_to(b"{\"pong\":1}", de);
                }
            }
        }
    });
    let s = UdpSocket::bind("0.0.0.0:0").ok();
    if let Some(s) = &s {
        let _ = s.set_broadcast(true);
    }
    println!("  {} {} s'annonce dans le xion (le réseau local, et le nexus) ; Ctrl+C pour arrêter", term::vert("⬡"), nom_machine());
    if wsl() {
        println!("    {}", term::pale("WSL : son réseau est isolé (NAT) ; pour qu'il voie et soit vu, %UserProfile%\\.wslconfig : [wsl2] networkingMode=mirrored"));
    }
    let mut dernier_battement: Option<Instant> = None;
    let mut garde = crate::joindre::Garde::new();   // (10.12) rejoindre le xion : toutes les minutes ; son point d'accès au bout de 3 min sans rien
    loop {
        garde.tour();
        // (07.12) « sur tous les appareils où il y a xb, il y a toujours une session tmux » : la console « xion » (si tmux est là)
        if crate::tmux::sessions_locales().is_empty() {
            let _ = crate::tmux::nouvelle_discrete("xion");
        }
        let e = etat(debut);
        if let Some(s) = &s {
            let _ = s.send_to(e.to_string().as_bytes(), "255.255.255.255:8731");
        }
        if dernier_battement.map(|d| d.elapsed() > Duration::from_secs(30)).unwrap_or(true) {
            battre(&e);
            if !cfg!(windows) {
                synchroniser_cles();
            }
            dernier_battement = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn installer_veille() -> i32 {
    let xb = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "xb".into());
    if cfg!(windows) {
        let Some(app) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else { return 1 };
        let f = app.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup").join("xb-xion-veille.vbs");
        if std::fs::write(&f, format!("CreateObject(\"WScript.Shell\").Run \"\"\"{xb}\"\" xion veille\", 0, False\r\n")).is_err() {
            return 1;
        }
        let _ = std::process::Command::new("wscript").arg(&f).spawn();
        println!("  {} xb xion veille démarre avec ta session (sans fenêtre)", term::vert("✓"));
        0
    } else {
        let Some(h) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return 1 };
        let d = h.join(".config/systemd/user");
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("xb-xion-veille.service"), format!("[Unit]\nDescription=xb xion veille (cette machine dans le xion)\n\n[Service]\nExecStart={xb} xion veille\nRestart=always\nRestartSec=5\n\n[Install]\nWantedBy=default.target\n"));
        let ok = std::process::Command::new("systemctl").args(["--user", "enable", "--now", "xb-xion-veille.service"]).status().map(|s| s.success()).unwrap_or(false);
        println!("  {} xb xion veille {}", if ok { term::vert("✓") } else { term::jaune("◇") }, if ok { "tourne et démarre avec la session (systemd --user)" } else { "posé ; systemctl --user enable --now xb-xion-veille" });
        println!("    {}", term::pale("sans session ouverte (un Pi) : loginctl enable-linger $USER"));
        0
    }
}

/// Mesure un appareil xb par son répondeur (UDP 8732) : la médiane de 5 allers-retours, en ms.
pub fn ping_udp(ip: &str) -> Option<f64> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
    let mut t = vec![];
    let mut b = [0u8; 64];
    for _ in 0..5 {
        let d = Instant::now();
        s.send_to(b"ping", format!("{ip}:8732")).ok()?;
        let (n, _) = s.recv_from(&mut b).ok()?;
        if !String::from_utf8_lossy(&b[..n]).contains("pong") {
            return None;
        }
        t.push(d.elapsed().as_secs_f64() * 1000.0);
    }
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(t[2])
}

/// Les appareils de ton compte, tels que le nexus les donne (le JSON de chacun, avec ses infos).
pub fn appareils() -> Vec<serde_json::Value> {
    let k = conf::lire();
    let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else { return vec![] };
    let Ok(r) = crate::connexion::agent_jeton(10).get(&format!("{}/mes-appareils", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").call() else { return vec![] };
    let j: serde_json::Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    j["appareils"].as_array().cloned().unwrap_or_default()
}

/// Les clés des autres appareils du compte entrent dans ~/.ssh/authorized_keys, chacune VERROUILLÉE : elle ne peut que lancer
/// « xb xion ssh-tmux » (lister les consoles partagées, y écrire) ; jamais un shell, ni un tunnel. Le bloc est entre deux marques.
pub fn synchroniser_cles() -> usize {
    let Some(h) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(std::path::PathBuf::from) else { return 0 };
    let moi = cle_ssh().unwrap_or_default();
    // le chemin STABLE de xb (celui de l'installation), jamais celui du processus en cours : après xb maj, il devient « … (deleted) »
    let installe = conf::home().join("bin").join(if cfg!(windows) { "xb.exe" } else { "xb" });
    let xb = if installe.is_file() { installe.display().to_string() } else { std::env::current_exe().map(|p| p.display().to_string().replace(" (deleted)", "")).unwrap_or_else(|_| "xb".into()) };
    let mut lignes: Vec<String> = vec![];
    // les clés des xeroctions invités sur CET appareil (le battement les a gardées)
    let invites: Vec<serde_json::Value> = std::fs::read_to_string(conf::home().join("etat").join("invites.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut toutes: Vec<String> = invites.iter().filter_map(|x| x["cle"].as_str().map(|c| c.trim().to_string())).collect();
    let refuses = refuses();
    for a in appareils() {
        // (12.12) un appareil refusé ici (xb xion refuser) n'entre jamais
        if a["nom"].as_str().map(|n| refuses.iter().any(|r| r == n)).unwrap_or(false) {
            continue;
        }
        // un appareil qu'ON M'A partagé n'entre jamais ici : le partage va dans un seul sens
        if a.get("partage_par").and_then(|v| v.as_str()).map(|v| !v.is_empty()).unwrap_or(false) {
            continue;
        }
        // une machine « nexus » (partagée, un lieu : le baby-foot) n'entre jamais dans les consoles des autres
        if a["infos"]["confiance"].as_str() == Some("nexus") {
            continue;
        }
        toutes.push(a["infos"]["ssh_cle"].as_str().unwrap_or("").trim().to_string());
    }
    for c in toutes {
        // (12.12) le refus vise aussi le nom écrit dans la clé (« xion:<nom> ») : une autre fiche du même appareil, sous un autre nom
        if c.split_whitespace().nth(2).and_then(|x| x.strip_prefix("xion:")).map(|n| refuses.iter().any(|r| r == n)).unwrap_or(false) {
            continue;
        }
        if c.starts_with("ssh-ed25519 ") && c != moi && !c.contains('"') && !c.contains('\n') {
            let l = format!("command=\"{xb} xion ssh-tmux\",restrict {c}");
            if !lignes.contains(&l) { lignes.push(l); }
        }
    }
    let f = h.join(".ssh").join("authorized_keys");
    let avant = std::fs::read_to_string(&f).unwrap_or_default();
    let (deb, fin) = ("# xion : debut (xb xion veille, ne pas modifier)", "# xion : fin");
    let mut garde: Vec<&str> = vec![];
    let mut dedans = false;
    for l in avant.lines() {
        if l == deb { dedans = true; continue; }
        if l == fin { dedans = false; continue; }
        if !dedans { garde.push(l); }
    }
    let mut t = garde.join("\n");
    if !t.is_empty() && !t.ends_with('\n') { t.push('\n'); }
    if !lignes.is_empty() {
        t.push_str(&format!("{deb}\n{}\n{fin}\n", lignes.join("\n")));
    }
    if t != avant {
        let _ = std::fs::create_dir_all(h.join(".ssh"));
        let _ = std::fs::write(&f, &t);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600));
        }
    }
    lignes.len()
}

/// La commande forcée d'une clé du xion (SSH_ORIGINAL_COMMAND) : seulement lister les consoles partagées et leur envoyer du texte.
pub fn ssh_tmux() -> i32 {
    let brut = std::env::var("SSH_ORIGINAL_COMMAND").unwrap_or_default();
    let a = mots(&brut);
    let partages: Vec<String> = conf::lire().get("tmux_partages").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let tmux = |args: &[&str]| std::process::Command::new("tmux").args(args).status().map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    match a.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        // (07.12, RS-7 : « xb tmux doit être plus rapide au lieu de refaire la co à chaque fois ») : une session qui reste ouverte ;
        // une ligne par demande, une ligne par réponse. Toujours seulement les consoles partagées.
        ["xion", "session"] => {
            use std::io::{BufRead, Write};
            println!("xion-session 1");
            let _ = std::io::stdout().flush();
            for l in std::io::stdin().lock().lines() {
                let Ok(l) = l else { break };
                let p: Vec<&str> = l.splitn(3, '\t').collect();
                let partages: Vec<String> = conf::lire().get("tmux_partages").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                match p.as_slice() {
                    ["liste"] => {
                        let o = std::process::Command::new("tmux").args(["list-panes", "-a", "-F", "#{session_name}\t#{pane_active}\t#{pane_current_command}"]).output();
                        let mut vus: Vec<String> = vec![];
                        if let Ok(o) = o {
                            for l in String::from_utf8_lossy(&o.stdout).lines() {
                                let c: Vec<&str> = l.split('\t').collect();
                                if c.len() == 3 && c[1] == "1" && partages.iter().any(|x| x == c[0]) && !vus.iter().any(|v| v == c[0]) {
                                    vus.push(c[0].to_string());
                                    println!("{}\t{}", c[0], c[2]);
                                }
                            }
                        }
                        println!(".");
                    }
                    ["envoyer", cible, texte] if partages.iter().any(|x| x == cible) && !texte.contains('\r') => {
                        let ok = std::process::Command::new("tmux").args(["send-keys", "-t", cible, "-l", texte]).status().map(|s| s.success()).unwrap_or(false)
                            && std::process::Command::new("tmux").args(["send-keys", "-t", cible, "Enter"]).status().map(|s| s.success()).unwrap_or(false);
                        println!("{}", if ok { "ok" } else { "non" });
                    }
                    // (07.12, RS-7 : « je veux voir ce qui se passe sur le tmux ») : l'écran d'une console partagée, ses 40 dernières
                    // lignes ; chaque ligne préfixée de « | » (une ligne « . » finirait la réponse), puis « . »
                    ["voir", cible] if partages.iter().any(|x| x == cible) => {
                        let o = std::process::Command::new("tmux").args(["capture-pane", "-p", "-J", "-t", cible, "-S", "-40"]).output();
                        if let Ok(o) = o {
                            for l in String::from_utf8_lossy(&o.stdout).trim_end().lines() {
                                println!("|{}", l.trim_end());
                            }
                        }
                        println!(".");
                    }
                    _ => println!("non"),
                }
                let _ = std::io::stdout().flush();
            }
            0
        }
        // (08.12, RS-7 : « la backup de la carte envoyée vers le xion-2 ») : recevoir un fichier sur l'entrée, rangé dans
        // <xerboxion>/sauvegardes/<nom> et nulle part ailleurs (le nom nettoyé : lettres, chiffres, . - _)
        ["xion", "recevoir", nom] => {
            use std::io::Write;
            let nom: String = nom.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
            if nom.is_empty() || nom.starts_with('.') {
                println!("non");
                return 1;
            }
            let d = conf::home().join("sauvegardes");
            let _ = std::fs::create_dir_all(&d);
            let f = d.join(&nom);
            let n = std::fs::File::create(&f).and_then(|mut o| {
                let n = std::io::copy(&mut std::io::stdin().lock(), &mut o)?;
                o.flush()?;
                Ok(n)
            });
            match n {
                Ok(n) => {
                    println!("ok {n} {}", f.display());
                    0
                }
                Err(e) => {
                    println!("non {e}");
                    1
                }
            }
        }
        ["tmux", "list-panes", "-a", "-F", f] => {
            // seulement les sessions partagées
            let o = std::process::Command::new("tmux").args(["list-panes", "-a", "-F", f]).output();
            if let Ok(o) = o {
                for l in String::from_utf8_lossy(&o.stdout).lines() {
                    if partages.iter().any(|p| l.split('\t').next() == Some(p.as_str())) {
                        println!("{l}");
                    }
                }
            }
            0
        }
        ["tmux", "list-sessions"] => { for p in &partages { println!("{p}"); } 0 }
        ["tmux", "send-keys", "-t", s, rest @ ..] if partages.iter().any(|p| p == s) => {
            let mut v = vec!["send-keys", "-t", s];
            v.extend(rest.iter().copied());
            tmux(&v)
        }
        _ => {
            eprintln!("xion : refusé (seulement les consoles partagées : lister, écrire)");
            1
        }
    }
}

/// Découpe une ligne de commande comme un shell simple (les apostrophes groupent, « '\'' » est une apostrophe).
fn mots(s: &str) -> Vec<String> {
    let mut v = vec![];
    let mut cur = String::new();
    let (mut dans, mut a_un) = (false, false);
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' if !dans => { if let Some(n) = it.next() { cur.push(n); a_un = true; } }
            '\'' => { dans = !dans; a_un = true; }
            ' ' if !dans => { if a_un || !cur.is_empty() { v.push(std::mem::take(&mut cur)); a_un = false; } }
            _ => cur.push(c),
        }
    }
    if a_un || !cur.is_empty() { v.push(cur); }
    v
}

/// Les appareils de ton compte vus par le nexus : (nom, vivant, système).
pub fn du_nexus() -> Vec<(String, bool, String)> {
    let k = conf::lire();
    let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else { return vec![] };
    let Ok(r) = crate::connexion::agent_jeton(10).get(&format!("{}/mes-appareils", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").call() else { return vec![] };
    let j: serde_json::Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    j["appareils"].as_array().cloned().unwrap_or_default().iter().map(|a| (a["nom"].as_str().unwrap_or("?").to_string(), a["vivant"].as_bool().unwrap_or(false), a["os"].as_str().unwrap_or("").to_string())).collect()
}

/// xb xion tor : le SSH de cette machine en service onion (sans adresse publique, sans port ouvert) ; l'adresse .onion est gardée
/// (conf « onion ») et annoncée à ton compte : tes appareils joignent ses consoles par Tor. Linux (un Pi, un PC) ; il faut sudo.
pub fn tor() -> i32 {
    if cfg!(windows) {
        println!("  ◌ Windows : pas encore (le SSH de Windows et Tor) ; dans WSL : xb xion tor là-bas");
        return 1;
    }
    let sh = |c: &str| std::process::Command::new("sh").arg("-c").arg(c).status().map(|s| s.success()).unwrap_or(false);
    if !sh("command -v tor >/dev/null") {
        println!("  ◌ Tor n'est pas là : je l'installe…");
        if !sh("sudo apt-get install -y tor netcat-openbsd || sudo pacman -S --noconfirm tor openbsd-netcat || sudo dnf install -y tor nmap-ncat") {
            println!("  ✗ Tor ne s'installe pas");
            return 1;
        }
    }
    if !sh("command -v sshd >/dev/null || test -x /usr/sbin/sshd") {
        println!("  ◌ le serveur SSH n'est pas là : je l'installe…");
        let _ = sh("sudo apt-get install -y openssh-server && sudo systemctl enable --now ssh");
    }
    let bloc = "\n# xb xion tor : le SSH de cette machine en service onion (le xion, sans port ouvert)\nHiddenServiceDir /var/lib/tor/xerboxion-ssh/\nHiddenServicePort 22 127.0.0.1:22\n";
    if !sh("sudo grep -q 'xerboxion-ssh' /etc/tor/torrc") {
        let ok = std::process::Command::new("sudo").args(["tee", "-a", "/etc/tor/torrc"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).spawn().and_then(|mut c| {
            use std::io::Write;
            if let Some(mut i) = c.stdin.take() { i.write_all(bloc.as_bytes())?; }
            c.wait()
        }).map(|s| s.success()).unwrap_or(false);
        if !ok { println!("  ✗ /etc/tor/torrc ne s'écrit pas (sudo ?)"); return 1; }
    }
    let _ = sh("sudo systemctl restart tor@default 2>/dev/null || sudo systemctl restart tor");
    let att = term::Attente::new("Tor fabrique l'adresse .onion de cette machine…");
    let mut onion = String::new();
    for _ in 0..40 {
        if let Ok(o) = std::process::Command::new("sudo").args(["cat", "/var/lib/tor/xerboxion-ssh/hostname"]).output() {
            onion = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if onion.ends_with(".onion") { break; }
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
    drop(att);
    if !onion.ends_with(".onion") {
        println!("  ✗ pas d'adresse .onion (journalctl -u tor)");
        return 1;
    }
    let mut k = conf::lire();
    k.insert("onion".into(), serde_json::Value::String(onion.clone()));
    let _ = conf::ecrire(&k);
    println!("  {} cette machine se joint par Tor : {}", term::vert("✓"), adresse_ssh());
    println!("    {}", term::pale("annoncée à ton compte par xb xion veille ; tes appareils la joignent avec Tor (xb xion tor chez eux aussi, ou Tor qui tourne)"));
    0
}

/// xb xion socks <hôte> <port> : le ProxyCommand de SSH vers un .onion, par le Tor de cette machine (SOCKS5 127.0.0.1:9050, ou 9150 :
/// le Tor Browser) ; l'entrée standard part dans la connexion, la connexion revient sur la sortie standard.
pub fn socks(hote: &str, port: u16) -> i32 {
    use std::io::{Read, Write};
    let mut s = None;
    for p in [9050u16, 9150] {
        if let Ok(c) = std::net::TcpStream::connect(("127.0.0.1", p)) { s = Some(c); break; }
    }
    let Some(mut s) = s else {
        eprintln!("xion : pas de Tor ici (127.0.0.1:9050 ou 9150) : xb devenir xeroction l'installe, ou le Tor Browser ouvert");
        return 1;
    };
    // SOCKS5 : sans authentification, puis CONNECT par nom (Tor résout le .onion)
    if s.write_all(&[5, 1, 0]).is_err() { return 1; }
    let mut r = [0u8; 2];
    if s.read_exact(&mut r).is_err() || r != [5, 0] { eprintln!("xion : Tor refuse"); return 1; }
    let h = hote.as_bytes();
    let mut req = vec![5, 1, 0, 3, h.len() as u8];
    req.extend_from_slice(h);
    req.extend_from_slice(&port.to_be_bytes());
    if s.write_all(&req).is_err() { return 1; }
    let mut rep = [0u8; 10];
    if s.read_exact(&mut rep).is_err() || rep[1] != 0 { eprintln!("xion : Tor ne joint pas {hote} (code {})", rep[1]); return 1; }
    let mut s2 = match s.try_clone() { Ok(x) => x, Err(_) => return 1 };
    std::thread::spawn(move || {
        let mut i = std::io::stdin();
        let _ = std::io::copy(&mut i, &mut s2);
        let _ = s2.shutdown(std::net::Shutdown::Write);
    });
    let mut o = std::io::stdout();
    let mut b = [0u8; 16384];
    loop {
        match s.read(&mut b) {
            Ok(0) | Err(_) => break,
            Ok(n) => { if o.write_all(&b[..n]).is_err() { break; } let _ = o.flush(); }
        }
    }
    0
}

/// La confiance de cette machine : « proche » (la tienne : elle entre dans tes consoles) ou « nexus » (une machine partagée, un lieu :
/// elle est dans le xion, mais n'entre dans aucune de tes consoles, et xb tmux n'y montre que les siennes).
pub fn confiance() -> String {
    conf::chaine(&conf::lire(), "confiance").unwrap_or("proche").to_string()
}

/// (12.12, RS-7 « regarder si j'ai eu une connexion depuis l'ordi du makelab, et la kill ») : les appareils refusés ICI (conf
/// « appareils_refuses ») n'entrent plus ni dans authorized_keys ni dans le VPN du hub, même s'ils sont du compte ; leurs sessions SSH
/// ouvertes sont coupées. xb xion refuser <nom> · xb xion accepter <nom> · xb xion refuses
pub fn refuses() -> Vec<String> {
    conf::lire().get("appareils_refuses").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

pub fn refuser(nom: Option<&str>, oui: bool) -> i32 {
    let mut l = refuses();
    let Some(n) = nom else {
        if l.is_empty() { println!("  ◌ aucun appareil refusé ici"); } else { for n in &l { println!("  ✗ {n}"); } }
        return 0;
    };
    if oui { if !l.iter().any(|x| x == n) { l.push(n.to_string()); } } else { l.retain(|x| x != n); }
    let mut k = conf::lire();
    k.insert("appareils_refuses".into(), serde_json::json!(l));
    if conf::ecrire(&k).is_err() { println!("  ✗ la config ne s'écrit pas"); return 1; }
    let n_cles = synchroniser_cles();
    if oui {
        // ses sessions SSH déjà ouvertes : coupées (leur commande forcée garde le nom de la clé dans le journal ; ici, les sshd de ses clés)
        let coupees = couper_sessions(n);
        println!("  {} {n} est refusé ici : plus de clé SSH ({n_cles} clé(s) d'appareils restent), plus de VPN au prochain tour du hub (30 s){}", crate::term::vert("✓"),
            if coupees > 0 { format!(", {coupees} session(s) coupée(s)") } else { String::new() });
    } else {
        println!("  {} {n} est de nouveau accepté (au prochain battement)", crate::term::vert("✓"));
    }
    0
}

/// les sessions SSH ouvertes par la clé d'un appareil (son nom est le commentaire « xion:<nom> » de sa clé) : on tue leurs sshd
fn couper_sessions(nom: &str) -> usize {
    #[cfg(unix)]
    {
        let Some(cle) = appareils().into_iter().find(|a| a["nom"].as_str() == Some(nom)).and_then(|a| a["infos"]["ssh_cle"].as_str().map(String::from)) else { return 0 };
        let Some(b64) = cle.split_whitespace().nth(1) else { return 0 };
        let Ok(octets) = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64) else { return 0 };
        use sha2::Digest;
        let emp = base64::Engine::encode(&base64::engine::general_purpose::STANDARD_NO_PAD, sha2::Sha256::digest(&octets));
        // le journal de sshd : « Accepted publickey for … from … port P ssh2: ED25519 SHA256:<emp> » ; on retrouve les ports encore ouverts
        let j = std::process::Command::new("sudo").args(["-n", "journalctl", "-u", "ssh", "--since", "-2days", "-o", "cat", "--no-pager"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        let ports: Vec<String> = j.lines().filter(|l| l.contains("Accepted") && l.contains(&format!("SHA256:{emp}"))).filter_map(|l| l.split(" port ").nth(1).and_then(|r| r.split_whitespace().next()).map(String::from)).collect();
        let ss = std::process::Command::new("sudo").args(["-n", "ss", "-tnpH", "state", "established", "( sport = :22 )"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        let mut n = 0;
        for l in ss.lines() {
            let pair = l.split_whitespace().nth(3).unwrap_or("");
            if ports.iter().any(|p| pair.ends_with(&format!(":{p}"))) {
                for pid in l.split("pid=").skip(1).filter_map(|x| x.split(',').next()) {
                    if std::process::Command::new("sudo").args(["-n", "kill", pid]).status().map(|s| s.success()).unwrap_or(false) { n += 1; }
                }
            }
        }
        n
    }
    #[cfg(not(unix))]
    { let _ = nom; 0 }
}

/// xb xion confiance [nexus|proche]
pub fn poser_confiance(v: Option<&str>) -> i32 {
    match v {
        None => {
            println!("  {} cette machine : {}", crate::term::vert("◈"), confiance());
            println!("    {}", crate::term::pale("proche : la tienne, elle entre dans tes consoles · nexus : partagée (un lieu), elle n'entre dans aucune · xb xion confiance nexus|proche"));
            0
        }
        Some(c) if c == "nexus" || c == "proche" => {
            let mut k = conf::lire();
            k.insert("confiance".into(), serde_json::Value::String(c.to_string()));
            if conf::ecrire(&k).is_err() {
                println!("  ✗ la config ne s'écrit pas");
                return 1;
            }
            // l'annoncer tout de suite : les autres machines retirent sa clé au prochain battement de leur veille (30 s)
            let _ = std::fs::remove_file(conf::home().join("etat").join("annonce"));
            annoncer_si_vieux();
            println!("  {} cette machine est « {c} »{}", crate::term::vert("✓"), if c == "nexus" { " : ses consoles restent dans le xion, mais elle n'entre plus dans les tiennes (30 s, le temps que tes machines l'apprennent)" } else { "" });
            0
        }
        Some(x) => {
            println!("  ✗ « {x} » : nexus ou proche");
            1
        }
    }
}


/// (11.12, RS-7 « au pire on fait babyfoot.xb, xion-2.xb, xerbot1.xb ») : les noms du xion. « <appareil>.xb » se résout ici, par la liste
/// des appareils du compte au nexus, en sa meilleure adresse vue d'ici (son IP locale si on est sur le même réseau, sinon celle du VPN) ;
/// jamais par mDNS. Un nom qui ne finit pas par .xb est rendu tel quel.
pub fn nom_xb(nom: &str) -> String { nom.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect() }

pub fn adresse_de(a: &serde_json::Value) -> Option<String> {
    let sienne = a["infos"]["ip"].as_str().filter(|s| !s.is_empty()).map(String::from);
    let p24 = |s: &str| s.rsplitn(2, '.').nth(1).unwrap_or("").to_string();
    let meme_lan = match (ip_locale(), &sienne) { (Some(m), Some(s)) => p24(&m) == p24(s), _ => false };
    if meme_lan { sienne } else { ip_vpn_de(a).or(sienne) }
}

pub fn resoudre(h: &str) -> String {
    let (avant, hote) = h.rsplit_once('@').map(|(u, x)| (format!("{u}@"), x.to_string())).unwrap_or((String::new(), h.to_string()));
    let (hote, port) = hote.split_once(':').map(|(x, p)| (x.to_string(), format!(":{p}"))).unwrap_or((hote, String::new()));
    let Some(stem) = hote.strip_suffix(".xb") else { return h.to_string() };
    appareils().iter().find(|a| a["nom"].as_str().map(nom_xb).as_deref() == Some(stem)).and_then(adresse_de).map(|ip| format!("{avant}{ip}{port}")).unwrap_or_else(|| h.to_string())
}

/// xb xion noms [--ecrire] : chaque appareil du compte en <nom>.xb et son adresse vue d'ici ; --ecrire les pose dans le fichier hosts (un
/// bloc entre deux marques, réécrit à chaque fois ; les droits d'administrateur : PowerShell en administrateur, ou sudo)
pub fn noms(ecrire: bool) -> i32 {
    let mut lignes: Vec<(String, String)> = vec![];
    for a in appareils() {
        let Some(n) = a["nom"].as_str() else { continue };
        if let Some(ip) = adresse_de(&a) { let x = format!("{}.xb", nom_xb(n)); if !lignes.iter().any(|l| l.1 == x) { lignes.push((ip, x)); } }
    }
    if ip_vpn().is_some() { lignes.push(("10.77.0.1".into(), "hub.xb".into())); }
    for (ip, n) in &lignes { println!("  ◈ {n:<24} {ip}"); }
    if !ecrire { println!("    {}", term::pale("xb xion noms --ecrire (en administrateur) : dans le fichier hosts, pour ping, OBS, le navigateur ; xb, lui, les connaît déjà")); return 0; }
    let f = if cfg!(windows) { std::path::PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts") } else { std::path::PathBuf::from("/etc/hosts") };
    let avant = std::fs::read_to_string(&f).unwrap_or_default();
    let (deb, fin) = ("# xion .xb : debut (xb xion noms --ecrire)", "# xion .xb : fin");
    let mut garde: Vec<&str> = vec![]; let mut dedans = false;
    for l in avant.lines() { if l == deb { dedans = true; continue; } if l == fin { dedans = false; continue; } if !dedans { garde.push(l); } }
    let mut t = garde.join(if cfg!(windows) { "\r\n" } else { "\n" });
    let nl = if cfg!(windows) { "\r\n" } else { "\n" };
    if !t.is_empty() && !t.ends_with('\n') { t.push_str(nl); }
    t.push_str(&format!("{deb}{nl}{}{nl}{fin}{nl}", lignes.iter().map(|(ip, n)| format!("{ip} {n}")).collect::<Vec<_>>().join(nl)));
    match std::fs::write(&f, t) {
        Ok(()) => { println!("  {} {} nom(s) .xb dans {}", term::vert("✓"), lignes.len(), f.display()); 0 }
        Err(e) => { println!("  ✗ {} : {e} ; {}", f.display(), if cfg!(windows) { "PowerShell en administrateur" } else { "sudo xb xion noms --ecrire" }); 1 }
    }
}
