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

pub fn adresse_ssh() -> String {
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "moi".into());
    // le nom public s'il y en a un ; sinon l'onion (une machine sans adresse publique : un Pi, un PC derrière une box) ; sinon son nom local
    let k = conf::lire();
    let h = conf::chaine(&k, "adresse").or_else(|| conf::chaine(&k, "onion")).map(String::from).unwrap_or_else(nom_machine);
    format!("{user}@{h}")
}

fn battre(e: &serde_json::Value) -> bool {
    let k = conf::lire();
    let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else { return false };
    let corps = json!({
        "nom": e["nom"], "version": e["version"], "os": e["puce"], "cmds": [],
        "infos": {
            "xion": "oui",
            "role": conf::chaine(&conf::lire(), "role").unwrap_or("appareil").to_string(),
            "tmux": e["tmux"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
            // les consoles partagées (xb tmux add) : les autres appareils du compte peuvent y écrire
            "tmux_partages": conf::lire().get("tmux_partages").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")).unwrap_or_default(),
            "ssh": adresse_ssh(),
            "ssh_cle": cle_ssh().unwrap_or_default(),
            "pi": e["cubionlink"]["pi_depth"].to_string(),
            "ip": ip_locale().unwrap_or_default()
        },
    });
    crate::connexion::agent_jeton(10).post(&format!("{}/xb/appareil/battement", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").set("Content-Type", "application/json").send_string(&corps.to_string()).is_ok()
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
    loop {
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
    for a in appareils() {
        let c = a["infos"]["ssh_cle"].as_str().unwrap_or("").trim().to_string();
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
