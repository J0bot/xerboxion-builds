//! xb xion tmux (07.12.2026). RS-7 : « tmux, en vrai, c'est déjà le xion » ; « si tu marques xion tmux sans session, ça envoie à toutes
//! les sessions tmux que tu as » ; « on met un texte, et c'est comme envoyer à RS-7 : ça part direct dans la console ; s'il y a une
//! faute dans la commande, ça la parse, ça check, puis ça l'envoie ». C'est le vrai coord : l'accès direct aux consoles.
//!
//!   xb xion tmux                         la liste des sessions (et ce qui tourne dans chacune)
//!   xb xion tmux <session> <texte…>      l'envoie à cette session (puis Entrée)
//!   xb xion tmux tout <texte…>           l'envoie à toutes les sessions
//!   xb xion tmux <texte…>                pareil, sans nommer de session (xb tmux : le même raccourci)
//! Le contrôle : si la console attend une commande (un shell), le premier mot doit exister ; une faute d'une lettre est corrigée
//! (et dite) ; sinon rien ne part. Si un programme tourne dedans (un agent, un éditeur), le texte part tel quel, comme un message.
//! Sous Windows, tmux vit dans WSL : `wsl tmux …`. Les autres machines (le W11, le Pi) : plus tard par le protocole xion.

use crate::{conf, term};
use std::process::Command;

/// La distribution WSL qui a des sessions tmux (Windows) : la première qui répond.
fn distro() -> Option<String> {
    static D: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        let o = Command::new("wsl").args(["-l", "-q"]).output().ok()?;
        // wsl -l écrit en UTF-16
        let u: Vec<u16> = o.stdout.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
        let noms: Vec<String> = String::from_utf16_lossy(&u).lines().map(|l| l.trim().trim_matches('\0').to_string()).filter(|l| !l.is_empty() && !l.starts_with("docker-desktop")).collect();
        noms.into_iter().find(|n| Command::new("wsl").args(["-d", n, "-e", "tmux", "list-sessions"]).output().map(|o| o.status.success() && !o.stdout.is_empty()).unwrap_or(false))
    })
    .clone()
}

fn tmux() -> Command {
    if cfg!(windows) {
        let mut c = Command::new("wsl");
        if let Some(d) = distro() {
            c.args(["-d", &d]);
        }
        c.args(["-e", "tmux"]);
        c
    } else {
        Command::new("tmux")
    }
}

#[derive(Clone)]
pub struct Session {
    pub nom: String,
    pub programme: String,
    /// la machine distante (par SSH) ; vide = ici
    pub hote: String,
}

/// Les machines dont les consoles tmux font partie de ton xion (xb tmux ajouter <nom> <user@hôte>) : par SSH, avec tes clés SSH.
fn distants() -> Vec<(String, String)> {
    conf::lire().get("tmux_distants").and_then(|v| v.as_object()).map(|o| o.iter().filter_map(|(k, v)| v.as_str().map(|h| (k.clone(), h.to_string()))).collect()).unwrap_or_default()
}

fn ssh(hote: &str) -> Command {
    let mut c = ssh_base(hote, true);
    c.arg("tmux");
    c
}

/// SSH vers une machine du xion ; sans_mdp = BatchMode (jamais de question), sinon il peut demander le mot de passe (une seule fois, à l'ajout).
pub(crate) fn ssh_base(hote: &str, sans_mdp: bool) -> Command {
    let mut c = Command::new("ssh");
    // accept-new : la première fois, la clé de l'hôte est apprise (sinon BatchMode refuse en silence) ; ensuite elle est vérifiée
    // ConnectTimeout : chez SSH, la PREMIÈRE valeur gagne (le 07.12, un « 5 » posé avant coupait Tor) : une seule, selon le chemin
    let delai = if hote.ends_with(".onion") { "ConnectTimeout=40" } else { "ConnectTimeout=3" };
    c.args(["-o", if sans_mdp { "BatchMode=yes" } else { "BatchMode=no" }, "-o", delai, "-o", "StrictHostKeyChecking=accept-new"]);
    // (07.12, RS-7 : « le but, c'est que notre OS chille ») : une seule connexion par machine, réutilisée 2 min (multiplexage SSH) ;
    // Windows (OpenSSH) ne sait pas le faire : là, une connexion par appel
    if !cfg!(windows) {
        if let Some(h) = std::env::var_os("HOME") {
            let d = std::path::PathBuf::from(h).join(".ssh");
            c.args(["-o", "ControlMaster=auto", "-o", "ControlPersist=120"]).arg("-o").arg(format!("ControlPath={}/xb-%C", d.display()));   // (10.12) %C : une empreinte courte (une adresse .onion dépassait la limite d un socket Unix)
        }
    }
    // une adresse .onion : par le Tor de cette machine (SOCKS 127.0.0.1:9050)
    if hote.ends_with(".onion") {
        // le relais Tor, c'est xb lui-même (xb xion socks %h %p) : ni nc ni ncat à installer, Windows compris
        // Windows : le SSH lit « \\ » comme un échappement (C:\\Users → C:Users) : le chemin en « / », que Windows comprend aussi
        let xb = std::env::current_exe().map(|p| p.display().to_string().replace(" (deleted)", "").replace('\\', "/")).unwrap_or_else(|_| "xb".into());
        c.arg("-o").arg(format!("ProxyCommand=\"{xb}\" xion socks %h %p"));
    }
    c.arg(hote);
    c
}

/// Le genre d'un chemin, pour le dire.
pub fn genre(h: &str) -> &'static str {
    let h = h.rsplit('@').next().unwrap_or(h);
    if h.ends_with(".onion") { return "tor"; }
    if h.ends_with(".local") { return "réseau local, mDNS"; }
    if h.starts_with("10.77.") { return "le xion (vpn)"; }   // (10.12) le tunnel du xion : joignable de partout
    if let Ok(ip) = h.parse::<std::net::IpAddr>() {
        let prive = match ip { std::net::IpAddr::V4(a) => a.is_private() || a.is_link_local(), std::net::IpAddr::V6(a) => (a.segments()[0] & 0xfe00) == 0xfc00 || (a.segments()[0] & 0xffc0) == 0xfe80 };
        if prive { return "réseau local"; }
    }
    "internet"
}

fn rang(h: &str) -> u8 {
    match genre(h) { "réseau local" | "le xion (vpn)" => 0, "réseau local, mDNS" => 1, "internet" => 2, _ => 3 }
}

fn fichier_chemins() -> std::path::PathBuf {
    conf::home().join("etat").join("chemins.json")
}

/// Tous les chemins connus vers une machine : celui qu'on a (ajouté à la main ou annoncé), ceux que la machine annonce (ssh_chemins),
/// triés du plus rapide au plus lent ; celui qui a marché la dernière fois d'abord.
pub(crate) fn chemins_de(hote: &str) -> Vec<String> {
    let mut v = vec![hote.to_string()];
    // (11.12) un nom .xb : d'abord son adresse résolue (la meilleure vue d'ici)
    if hote.contains(".xb") { let r = crate::presence::resoudre(hote); if r != hote { v.insert(0, r); } }
    let seul = |h: &str| h.rsplit('@').next().unwrap_or(h).to_string();
    for a in crate::presence::appareils() {
        let i = &a["infos"];
        let annonces: Vec<String> = i["ssh_chemins"].as_str().unwrap_or("").split(',').filter(|x| !x.is_empty()).map(String::from).collect();
        let siens = i["ssh"].as_str().map(|x| seul(x) == seul(hote)).unwrap_or(false) || annonces.iter().any(|x| seul(x) == seul(hote));
        if siens {
            // (11.12) son adresse dans le VPN, tirée de sa clé, quand on y est tous les deux : elle marche de partout, sans mDNS
            if let Some(ip) = crate::presence::ip_vpn_de(&a) { let u = annonces.iter().chain(std::iter::once(&hote.to_string())).find_map(|x| x.split_once('@').map(|(u, _)| u.to_string())).unwrap_or_else(|| "debian".into()); let c = format!("{u}@{ip}"); if !v.contains(&c) { v.push(c); } }
            for c in annonces { if !v.contains(&c) { v.push(c); } }
        }
    }
    v.sort_by_key(|h| rang(h));
    let meilleur: Option<String> = std::fs::read_to_string(fichier_chemins()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|j| j[hote].as_str().map(String::from));
    // (07.12) celui qui a marché la dernière fois ne passe devant que les chemins du MÊME genre : un Tor retenu ne doit jamais
    // cacher le réseau local qui vient d'apparaître (le réseau local s'essaie en 3 s, ça ne coûte presque rien)
    if let Some(m) = meilleur.filter(|m| v.contains(m)) {
        v.sort_by_key(|h| (rang(h), h != &m));
    }
    v
}

static PRIS: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Le chemin par lequel on a joint la machine (pour l'afficher).
pub fn pris(hote: &str) -> Option<String> {
    PRIS.lock().ok().and_then(|m| m.get(hote).cloned())
}

/// SSH vers une machine par le meilleur chemin : chacun est essayé (le réseau local en 3 s, Tor en 40 s) ; un chemin qui ne répond pas
/// (code 255 : la connexion) passe au suivant ; celui qui marche est retenu pour la prochaine fois.
fn ssh_par_le_meilleur(hote: &str, args: &[&str]) -> Option<std::process::Output> {
    let mut derniere = None;
    for h in chemins_de(hote) {
        let Ok(o) = ssh(&h).args(args).output() else { continue };
        if o.status.code() == Some(255) {
            derniere = Some(o);
            continue;
        }
        if let Ok(mut m) = PRIS.lock() { m.insert(hote.to_string(), h.clone()); }
        let mut j: serde_json::Value = std::fs::read_to_string(fichier_chemins()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
        if j[hote].as_str() != Some(h.as_str()) {
            j[hote] = serde_json::Value::String(h.clone());
            let _ = std::fs::create_dir_all(conf::home().join("etat"));
            let _ = std::fs::write(fichier_chemins(), j.to_string());
        }
        return Some(o);
    }
    derniere
}

static ERREURS: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Les consoles d'une machine (ici si hote est vide, sinon par SSH) : (nom, programme).
fn lister_sur(hote: &str) -> Option<Vec<(String, String)>> {
    let f = "#{session_name}\t#{pane_active}\t#{pane_current_command}";
    let o = if hote.is_empty() {
        tmux().args(["list-panes", "-a", "-F", f]).output().ok()?
    } else {
        // par SSH, la commande passe par un shell distant : le format (« # » y commencerait un commentaire) va entre apostrophes
        ssh_par_le_meilleur(hote, &["list-panes", "-a", "-F", &format!("'{f}'")])?
    };
    if !o.status.success() && !hote.is_empty() {
        // la raison (la dernière ligne de SSH), montrée à côté de « injoignable »
        let e = String::from_utf8_lossy(&o.stderr).lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("").trim().to_string();
        if let Ok(mut m) = ERREURS.lock() { m.insert(hote.to_string(), e); }
        return None;
    }
    let mut v: Vec<(String, String)> = vec![];
    for l in String::from_utf8_lossy(&o.stdout).lines() {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() == 3 && p[1] == "1" && !v.iter().any(|x| x.0 == p[0]) {
            v.push((p[0].to_string(), p[2].to_string()));
        }
    }
    Some(v)
}

fn cache() -> std::path::PathBuf {
    conf::home().join("etat").join("tmux-distants.json")
}

/// (07.12, RS-7 : « il faut que xb tmux fonctionne parfaitement ») : les machines distantes sont interrogées EN PARALLÈLE ; une machine
/// qui ne répond pas sur le moment garde ses consoles de la dernière fois (dans la liste, marquées « hors ligne »), au lieu de disparaître.
pub fn sessions() -> Vec<Session> {
    let mut v: Vec<Session> = lister_sur("").unwrap_or_default().into_iter().map(|(nom, programme)| Session { nom, programme, hote: String::new() }).collect();
    // les machines à joindre : celles ajoutées à la main, puis celles de ton compte qui partagent des consoles
    let mut cibles: Vec<(String, String)> = distants();
    crate::presence::annoncer_si_vieux();
    // une machine « nexus » ne voit que ses consoles
    if crate::presence::confiance() == "nexus" {
        return v;
    }
    let moi = crate::presence::nom_machine();
    let mon_ip = crate::presence::ip_locale();
    // (07.12, le nexus se voyait lui-même sous un autre nom : « nexus » et « nexus:xerb » par n1.j0bot.ch) : cette machine, c'est aussi sa clé
    // SSH et ses adresses publiques
    let ma_cle = crate::presence::cle_ssh().unwrap_or_default();
    // ses adresses, sans rien demander à Internet (ipify prendrait 4 s à chaque xb tmux)
    let mut mes_ips: Vec<String> = mon_ip.clone().into_iter().collect();
    if let Ok(s6) = std::net::UdpSocket::bind("[::]:0") {
        if s6.connect("[2606:4700:4700::1111]:80").is_ok() {
            if let Ok(a) = s6.local_addr() {
                mes_ips.push(a.ip().to_string());
            }
        }
    }
    let mut ips: Vec<String> = vec![];
    for a in crate::presence::appareils() {
        let i = &a["infos"];
        let (Some(h), Some(p)) = (i["ssh"].as_str(), i["tmux_partages"].as_str()) else { continue };
        let nom = a["nom"].as_str().unwrap_or("").to_string();
        if p.is_empty() || nom == moi || cibles.iter().any(|c| c.1 == h) || !a["vivant"].as_bool().unwrap_or(false) {
            continue;
        }
        if !ma_cle.is_empty() && i["ssh_cle"].as_str().map(|c| c.trim() == ma_cle.trim()).unwrap_or(false) {
            continue;
        }
        // deux noms qui mènent à la même machine (ou à celle-ci) : une seule fois
        let hote_seul = h.rsplit('@').next().unwrap_or(h);
        if let Some(ip) = std::net::ToSocketAddrs::to_socket_addrs(&(hote_seul, 22)).ok().and_then(|mut v| v.next()).map(|x| x.ip().to_string()) {
            if ips.contains(&ip) || mon_ip.as_deref() == Some(ip.as_str()) || mes_ips.contains(&ip) {
                continue;
            }
            ips.push(ip);
        }
        cibles.push((nom, h.to_string()));
    }
    // en parallèle
    let fils: Vec<_> = cibles.into_iter().map(|(n, h)| std::thread::spawn(move || { let r = lister_sur(&h); (n, h, r) })).collect();
    let mut ancien: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(cache()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    for f in fils {
        let Ok((n, h, r)) = f.join() else { continue };
        match r {
            Some(l) => {
                ancien.insert(n.clone(), serde_json::json!({ "hote": h, "sessions": l.iter().map(|x| [x.0.clone(), x.1.clone()]).collect::<Vec<_>>() }));
                for (s, p) in l {
                    v.push(Session { nom: format!("{n}:{s}"), programme: p, hote: h.clone() });
                }
            }
            None => {
                // pas de réponse : ce qu'on savait d'elle ; et si on ne savait rien, on la montre quand même (injoignable, et par où)
                let avant = ancien.get(&n).and_then(|c| c["sessions"].as_array().cloned()).unwrap_or_default();
                if avant.is_empty() {
                    let pourquoi = ERREURS.lock().ok().and_then(|m| m.get(&h).cloned()).unwrap_or_default();
                    let pourquoi = if pourquoi.contains("Permission denied") { "injoignable : ta clé vient d'être annoncée, elle y entre dans 30 s (sa veille) ; relance xb tmux".to_string() } else if pourquoi.is_empty() { "injoignable".to_string() } else { format!("injoignable : {pourquoi}") };
                    v.push(Session { nom: format!("{n}:?"), programme: pourquoi, hote: h.clone() });
                }
                for x in avant {
                    v.push(Session { nom: format!("{n}:{}", x[0].as_str().unwrap_or("")), programme: format!("{} · hors ligne", x[1].as_str().unwrap_or("")), hote: h.clone() });
                }
            }
        }
    }
    let _ = std::fs::create_dir_all(cache().parent().unwrap());
    let _ = std::fs::write(cache(), serde_json::to_string(&ancien).unwrap_or_default());
    v
}

/// xb tmux ajouter <nom> <user@hôte> : les consoles de cette machine entrent dans ton xion (par SSH) ; xb tmux retirer <nom>.
pub fn ajouter(nom: &str, hote: Option<&str>) -> i32 {
    let mut k = conf::lire();
    let mut d = k.get("tmux_distants").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    match hote {
        Some(h) => {
            let h = &{ let p: Vec<&str> = h.split('@').collect(); if p.len() > 2 { format!("{}@{}", p[0], p[p.len() - 1]) } else { h.to_string() } };
            let mut ok = ssh(h).arg("list-sessions").output().map(|o| o.status.success()).unwrap_or(false);
            // (07.12, RS-7 : « j'utilise un mot de passe pour le Pi ») : pas de clé acceptée là-bas → son mot de passe UNE fois, pour y poser
            // la clé de cette machine (comme ssh-copy-id) ; ensuite, plus jamais de mot de passe. Le mot de passe va à SSH, jamais à xb.
            if !ok && term::interactif() {
                if let Some(cle) = crate::presence::cle_ssh().filter(|c| c.starts_with("ssh-") && !c.contains('\'') && !c.contains('\n')) {
                    println!("  ◌ {h} ne connaît pas encore cette machine : son mot de passe une fois (pour y poser la clé de cette machine)");
                    let poser = format!("umask 077; mkdir -p ~/.ssh; grep -qxF '{cle}' ~/.ssh/authorized_keys 2>/dev/null || echo '{cle}' >> ~/.ssh/authorized_keys; command -v tmux >/dev/null || echo 'xion : tmux manque ici (sudo apt install tmux)'");
                    let posee = ssh_base(h, false).arg(poser).status().map(|s| s.success()).unwrap_or(false);
                    if posee {
                        ok = ssh(h).arg("list-sessions").output().map(|o| o.status.success()).unwrap_or(false);
                    }
                }
            }
            d.insert(nom.into(), serde_json::Value::String(h.into()));
            println!("  {} {nom} → {h}{}", term::vert("✓"), if ok { " : joignable, sans mot de passe" } else { " (pas encore joignable : xb tmux montre pourquoi)" });
        }
        None => {
            // (07.12, RS-7 : « le rm marche pas ») : une machine ajoutée à la main, sinon une console d'ICI (fermée, et plus partagée)
            if d.remove(nom).is_some() {
                println!("  {} {nom} retiré de ton xion", term::vert("✓"));
            } else if sessions_locales().iter().any(|x| x == nom) {
                let ferme = tmux().args(["kill-session", "-t", nom]).status().map(|x| x.success()).unwrap_or(false);
                let mut l: Vec<serde_json::Value> = k.get("tmux_partages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                l.retain(|v| v != nom);
                k.insert("tmux_partages".into(), serde_json::Value::Array(l));
                println!("  {} console « {nom} » {}", if ferme { term::vert("✓") } else { "✗".into() }, if ferme { "fermée ici" } else { "pas fermée (tmux a refusé)" });
            } else {
                println!("  ✗ rien qui s'appelle « {nom} » ici (xb tmux pour la liste) ; une console d'une autre machine se ferme là-bas");
                return 1;
            }
        }
    }
    k.insert("tmux_distants".into(), serde_json::Value::Object(d));
    if conf::ecrire(&k).is_err() {
        return 1;
    }
    0
}

fn est_shell(p: &str) -> bool {
    matches!(p, "bash" | "zsh" | "sh" | "fish" | "dash" | "ash" | "pwsh" | "powershell")
}

fn existe(cmd: &str) -> bool {
    if matches!(cmd, "cd" | "export" | "source" | "." | "exit" | "alias" | "echo" | "set" | "unset" | "history" | "clear") {
        return true;
    }
    if cmd.contains('/') {
        return std::path::Path::new(cmd).exists();
    }
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file())).unwrap_or(false)
}

/// Distance de Damerau (une lettre en trop, en moins, changée, ou deux lettres inversées = 1).
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for i in 0..=n { d[i][0] = i; }
    for j in 0..=m { d[0][j] = j; }
    for i in 1..=n {
        for j in 1..=m {
            let c = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + c);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[n][m]
}

/// Le contrôle d'une commande pour un shell : Ok(texte, éventuellement corrigé) ou Err(pourquoi).
pub fn verifier(texte: &str) -> Result<(String, Option<String>), String> {
    let t = texte.trim();
    let premier = t.split_whitespace().next().unwrap_or("");
    if premier.is_empty() {
        return Err("rien à envoyer".into());
    }
    if existe(premier) {
        return Ok((t.to_string(), None));
    }
    let mut proches: Vec<String> = ["cd", "export", "echo", "source", "exit", "history", "clear"].iter().filter(|b| distance(b, premier) == 1).map(|b| b.to_string()).collect();
    if let Some(p) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&p) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if distance(&n, premier) == 1 && !proches.contains(&n) {
                    proches.push(n);
                }
            }
        }
    }
    match proches.len() {
        1 => {
            let c = format!("{}{}", proches[0], &t[premier.len()..]);
            Ok((c, Some(format!("« {premier} » → « {} »", proches[0]))))
        }
        0 => Err(format!("« {premier} » n'existe pas ici")),
        _ => Err(format!("« {premier} » n'existe pas ; tu voulais : {} ?", proches.join(", "))),
    }
}

/// Envoie à une session ; rend ce qui s'est passé (une ligne).
fn nom_court(n: &str) -> &str {
    n.rsplit(':').next().unwrap_or(n)
}

pub fn envoyer(s: &Session, texte: &str) -> String {
    // Sécu (n1, 07.12) : avec send-keys -l, un saut de ligne vaut Entrée : la 2e ligne partirait sans
    // le contrôle du premier mot. Une ligne à la fois.
    if texte.contains('\n') || texte.contains('\r') {
        return format!("✗ {} : une seule ligne à la fois, rien n'est parti", s.nom);
    }
    // (07.12, RS-7 : « le truc corrigé, on s'en fout, il faut juste que ça marche ») : vers une autre machine, le texte part tel quel
    // (ce qui existe ici ne dit rien de là-bas) ; ici, seule une faute d'une lettre est corrigée, sans le dire
    let (t, note): (String, Option<String>) = if !s.hote.is_empty() {
        (texte.trim().to_string(), None)
    } else if est_shell(&s.programme) {
        match verifier(texte) {
            Ok(x) => x,
            // (07.12, RS-7 : « truc » refusé) : un mot qui n'est pas une commande part quand même, tel quel ; on le dit
            Err(_) => (texte.trim().to_string(), None),
        }
    } else {
        (texte.trim().to_string(), None)
    };
    let ok = if s.hote.is_empty() {
        tmux().args(["send-keys", "-t", &s.nom, "-l", &t]).status().map(|x| x.success()).unwrap_or(false)
            && tmux().args(["send-keys", "-t", &s.nom, "Enter"]).status().map(|x| x.success()).unwrap_or(false)
    } else {
        // par SSH, par le meilleur chemin ; le texte passe dans une ligne de commande distante : entre apostrophes, échappées
        let cible = s.nom.split_once(':').map(|x| x.1.to_string()).unwrap_or_default();
        let t_envoi = format!("'{}'", t.replace('\'', "'\\''"));
        ssh_par_le_meilleur(&s.hote, &["send-keys", "-t", &cible, "-l", &t_envoi]).map(|o| o.status.success()).unwrap_or(false)
            && ssh_par_le_meilleur(&s.hote, &["send-keys", "-t", &cible, "Enter"]).map(|o| o.status.success()).unwrap_or(false)
    };
    let par = if s.hote.is_empty() { String::new() } else { pris(&s.hote).map(|h| format!(" par {} ({h})", genre(&h))).unwrap_or_default() };
    if ok {
        crate::historique::ajouter(&format!("tmux {}", s.nom), &t);
    }
    let _ = note;
    let n = String::new();
    if ok { format!("✓ {} ({}){par}{n}", s.nom, s.programme) } else if pris(&s.hote).is_none() && !s.hote.is_empty() { format!("✗ {} : aucun chemin ne répond ({})", s.nom, chemins_de(&s.hote).iter().map(|h| genre(h)).collect::<Vec<_>>().join(", ")) } else { format!("✗ {} : tmux a refusé", s.nom) }
}

pub fn lancer(args: &[String]) -> i32 {
    let att = term::Attente::new("je cherche tes consoles…");
    let ss = sessions();
    drop(att);
    lancer_sur(ss, args)
}

/// La même chose, avec la liste déjà faite (send : une seule liste, pas deux).
fn lancer_sur(ss: Vec<Session>, args: &[String]) -> i32 {
    if args.is_empty() {
        if ss.is_empty() {
            println!("  ◌ aucune session tmux ici{}", if cfg!(windows) { " (tmux vit dans WSL)" } else { "" });
            if cfg!(windows) {
                // le diagnostic : quelles distributions WSL, et ce que tmux y répond
                if let Ok(o) = Command::new("wsl").args(["-l", "-q"]).output() {
                    let u: Vec<u16> = o.stdout.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
                    for n in String::from_utf16_lossy(&u).lines().map(|l| l.trim().trim_matches('\0').to_string()).filter(|l| !l.is_empty()) {
                        let r = Command::new("wsl").args(["-d", &n, "-e", "tmux", "list-sessions"]).output();
                        let t = r.map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)).trim().replace('\n', " · ")).unwrap_or_else(|e| e.to_string());
                        println!("    {}", term::pale(&format!("WSL {n} : {}", if t.is_empty() { "rien".into() } else { t })));
                    }
                }
            }
            println!("    {}", term::pale("une nouvelle : xb tmux new <nom>"));
            return 0;
        }
        for s in &ss {
            let par = if s.hote.is_empty() { String::new() } else { let h = pris(&s.hote).unwrap_or_else(|| s.hote.clone()); format!("  ({} · {h})", genre(&h)) };
            println!("  ⧉ {:<24} {}{}", s.nom, term::pale(&s.programme), term::pale(&par));
        }
        println!("  {}", term::pale("xb tmux xion (le shell : tout voir, envoyer à une ou à toutes) · xb tmux send <console> \"texte\" · xb tmux new <nom> · xb tmux add <nom> · xb tmux aide"));
        return 0;
    }
    // « xb xion tmux <session> <texte> », « xb xion tmux tout <texte> », et sans session : « xb xion tmux <texte> » = à toutes
    // (RS-7 : « si tu ne mets pas de session, ça envoie à toutes les sessions que tu as dans ta liste »)
    if args[0].starts_with("--") || (args.len() == 1 && matches!(args[0].as_str(), "aide" | "help" | "?" | "liste" | "list" | "ls")) {
        if args[0] != "aide" && args[0] != "help" && args[0] != "?" {
            return lancer(&[]);
        }
        println!("  xb tmux                     la liste (ici + les machines ajoutées)");
        println!("  xb tmux <session> <texte>   à une session ;  xb tmux tout <texte> : à toutes");
        println!("  xb tmux <texte>             à toutes (sauf si le 1er mot ressemble à une session : alors rien ne part)");
        println!("  xb tmux add <session> | add <nom> <user@hôte> | retirer <nom>");
        return 0;
    }
    // (07.12, relu par rs-n #4635) une session mal nommée (« xb tmux nexsu ls ») ne doit pas partir partout, agents compris :
    // si le 1er mot ressemble à une session (une ou deux lettres de différence), on refuse et on propose
    if args.len() > 1 && args[0] != "tout" && args[0] != "toutes" && !ss.iter().any(|s| s.nom == args[0]) {
        if let Some(proche) = ss.iter().find(|s| distance(&s.nom, &args[0]) <= 2) {
            println!("  ✗ « {} » n'est pas une session ; tu voulais « {} » ? (rien n'est parti ; « xb tmux tout … » pour toutes)", args[0], proche.nom);
            return 1;
        }
    }
    let (cibles, texte): (Vec<&Session>, String) = if args[0] == "tout" || args[0] == "toutes" {
        (ss.iter().collect(), args[1..].join(" "))
    } else if ss.iter().any(|s| s.nom == args[0]) && args.len() > 1 {
        (ss.iter().filter(|s| s.nom == args[0]).collect(), args[1..].join(" "))
    } else {
        // Sécu (n1, 07.12) : « xb tmux nexsu ls » partait dans TOUTES les sessions (agents compris).
        // Si le premier mot ressemble à une session sans en être une, on s'arrête et on le dit.
        let premier = args[0].as_str();
        if let Some(s) = ss.iter().find(|s| premier.chars().count() >= 3 && distance(premier, nom_court(&s.nom)) <= 2) {
            println!("  ✗ « {premier} » n'est pas une session : voulais-tu « {} » ? rien n'est parti (à toutes : xb tmux tout <texte>)", s.nom);
            return 1;
        }
        (ss.iter().collect(), args.join(" "))
    };
    if texte.trim().is_empty() {
        println!("  ✗ rien à envoyer");
        return 1;
    }
    if cibles.is_empty() {
        println!("  ✗ aucune session tmux ici");
        return 1;
    }
    let mut code = 0;
    // (07.12, RS-7 : « ça n'envoie pas au même moment à toutes les machines ») : toutes en même temps, une par fil
    // un fil PAR MACHINE (pas par console) : les consoles d'une même machine partent l'une après l'autre, par sa connexion
    let mut par_hote: Vec<(String, Vec<Session>)> = vec![];
    for c in cibles {
        match par_hote.iter_mut().find(|x| x.0 == c.hote) {
            Some(x) => x.1.push(c.clone()),
            None => par_hote.push((c.hote.clone(), vec![c.clone()])),
        }
    }
    let att = term::Attente::new("j'envoie…");
    let fils: Vec<_> = par_hote.into_iter().map(|(_, ss)| { let t = texte.clone(); std::thread::spawn(move || ss.iter().map(|s| envoyer(s, &t)).collect::<Vec<String>>()) }).collect();
    let resultats: Vec<_> = fils.into_iter().map(|f| f.join()).collect();
    drop(att);
    for f in resultats {
        for r in f.unwrap_or_else(|_| vec!["✗ un envoi s'est arrêté".into()]) {
            if r.starts_with('✗') {
                code = 1;
            }
            println!("  {r}");
        }
    }
    code
}

/// xb tmux add <session> (une console d'ici) | xb tmux add <nom> <user@hôte> (une machine distante).
pub fn add(args: &[String]) -> i32 {
    match args {
        [nom, hote] => ajouter(nom, Some(hote)),
        [session] => {
            let ici = sessions().into_iter().find(|s| s.hote.is_empty() && s.nom == *session);
            if ici.is_none() {
                // pas une session d'ici : la créer (une console du xion, toujours là)
                let ok = tmux().args(["new-session", "-d", "-s", session]).status().map(|x| x.success()).unwrap_or(false);
                if !ok {
                    println!("  ✗ pas de session « {session} » ici, et tmux ne la crée pas (tmux est-il installé ?)");
                    return 1;
                }
                println!("  {} session « {session} » créée ici", term::vert("✓"));
            }
            let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "moi".into());
            let hote = std::fs::read_to_string("/etc/hostname").map(|h| h.trim().to_string()).or_else(|_| std::env::var("COMPUTERNAME")).unwrap_or_else(|_| "cette-machine".into());
            let mut k = conf::lire();
            let mut l: Vec<serde_json::Value> = k.get("tmux_partages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            if !l.iter().any(|v| v == session.as_str()) {
                l.push(serde_json::Value::String(session.clone()));
            }
            k.insert("tmux_partages".into(), serde_json::Value::Array(l));
            let _ = conf::ecrire(&k);
            let _ = (&user, &hote);
            println!("  {} « {session} » fait partie de ton xion : tes appareils connectés à ton compte la voient dans xb tmux", term::vert("⧉"));
            println!("    {}", term::pale("(xb xion veille sur cette machine : il annonce la console au nexus et laisse entrer les clés de tes appareils, verrouillées)"));
            if crate::conf::chaine(&crate::conf::lire(), "adresse").is_none() {
                println!("    {}", term::pale("si cette machine a un nom public (ex. un serveur), xb xion adresse <nom> : sinon les autres la cherchent par son nom local"));
            }

            0
        }
        _ => {
            println!("  ✗ xb tmux add <session>  ·  xb tmux add <nom> <user@hôte>");
            1
        }
    }
}

/// xb tmux new <nom> : une nouvelle console (sous Windows, dans WSL).
pub fn nouvelle(nom: &str) -> i32 {
    if !assurer_tmux() {
        println!("  ✗ tmux n'a pas pu être installé ici");
        return 1;
    }
    let ok = tmux().args(["new-session", "-d", "-s", nom]).status().map(|s| s.success()).unwrap_or(false);
    if ok {
        println!("  {} « {nom} » créée : xb tmux {nom} <texte> ; partagée avec ton xion : xb tmux add {nom}", term::vert("⧉"));
        if cfg!(target_os = "linux") && demarrage_liste().is_empty() { println!("    {}", term::pale("au redémarrage, elle revient : xb tmux demarrage")); }
        else if cfg!(target_os = "linux") { let mut l = demarrage_liste(); if !l.iter().any(|x| x == nom) { l.push(nom.to_string()); let _ = std::fs::write(fichier_demarrage(), l.join("\n")); println!("    {}", term::pale("elle reviendra au redémarrage (xb tmux demarrage)")); } }
        0
    } else {
        println!("  ✗ tmux n'a pas créé « {nom} » (tmux est-il installé ? ce nom existe-t-il déjà ?)");
        1
    }
}

/// Les consoles de cette machine seulement (sans réseau).
pub fn sessions_locales() -> Vec<String> {
    lister_sur("").unwrap_or_default().into_iter().map(|x| x.0).collect()
}

/// tmux est-il là ? sinon l'installer (Linux : apt, pacman ou dnf ; Windows : dans WSL ; macOS : brew).
pub fn assurer_tmux() -> bool {
    if tmux().arg("-V").output().map(|o| o.status.success()).unwrap_or(false) {
        return true;
    }
    println!("  ◌ tmux n'est pas là : je l'installe…");
    let ok = if cfg!(windows) {
        Command::new("wsl").args(["-u", "root", "-e", "apt-get", "install", "-y", "tmux"]).status().map(|s| s.success()).unwrap_or(false)
    } else if cfg!(target_os = "macos") {
        Command::new("brew").args(["install", "tmux"]).status().map(|s| s.success()).unwrap_or(false)
    } else {
        let essais: [(&str, &[&str]); 3] = [("apt-get", &["install", "-y", "tmux"]), ("pacman", &["-S", "--noconfirm", "tmux"]), ("dnf", &["install", "-y", "tmux"])];
        essais.iter().any(|(pm, a)| Command::new("which").arg(pm).output().map(|o| o.status.success()).unwrap_or(false) && Command::new("sudo").arg(pm).args(*a).status().map(|s| s.success()).unwrap_or(false))
    };
    if ok { println!("  {} tmux installé", term::vert("✓")); }
    ok
}

/// Crée une console sans rien dire (la veille) ; rend vrai si elle existe ensuite.
pub fn nouvelle_discrete(nom: &str) -> bool {
    tmux().args(["new-session", "-d", "-s", nom]).status().map(|s| s.success()).unwrap_or(false)
}

/// L'aide de xb tmux (la même pour xb xion tmux).
pub fn aide() {
    let c = |x: &str| term::cyan(x);
    println!();
    println!("  {}  xb tmux   {}", term::cyan("⧉"), term::pale("tes consoles, ici et sur tes machines (xb xion tmux : la même chose)"));
    for (cmd, quoi) in [
        ("xb tmux", "la liste : ici, puis tes machines (par ton compte)"),
        ("xb tmux new <nom>", "une nouvelle console ici"),
        ("xb tmux add <nom>", "la partager : tes appareils la voient et peuvent lui écrire"),
        ("xb tmux add <nom> <user@hôte>", "ajouter à la main une machine (par SSH)"),
        ("xb tmux rm <nom>", "retirer une machine ajoutée, ou fermer une console d'ici"),
        ("xb tmux demarrage [nom…] · non", "les consoles d'ici reviennent au redémarrage (Linux, un service)"),
        ("xb tmux send <console> \"texte\"", "envoyer à une console (le texte entre guillemets, comme un commit)"),
        ("xb tmux send tout \"texte\"", "envoyer à toutes"),
        ("xb xion send <appareil> \"texte\"", "pareil, et aussi vers un xion (xion-3 : par le meilleur chemin)"),
    ] {
        println!("    {:<36} {}", c(cmd), quoi);
    }
    println!("\n    {}\n", term::pale("le texte part tel quel, par le chemin le plus rapide (réseau local, internet, puis Tor)"));
}

/// xb tmux <…> : la liste, new, add, rm, send ; tout autre mot montre l'aide (plus rien ne part par accident).
pub fn commande(args: &[String], option: bool) -> i32 {
    let v: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    match v.as_slice() {
        _ if option => { aide(); 0 }
        [] | ["liste" | "list" | "ls"] => lancer(&[]),
        ["aide" | "help" | "?"] => { aide(); 0 }
        ["new" | "nouvelle", nom] => nouvelle(nom),
        ["add" | "ajouter", rest @ ..] if !rest.is_empty() => add(&args[1..]),
        ["rm" | "retirer", nom] => ajouter(nom, None),
        ["send" | "envoyer" | "dire", ..] => send(&args[1..]),
        ["xion" | "shell"] => xion(),
        ["demarrage" | "boot", ..] => demarrage(&args[1..]),
        ["recreer"] => { recreer(); 0 }
        [mot, ..] => {
            println!("  ✗ xb tmux {mot} : je ne connais pas ce mot. Pour écrire : xb tmux send <console> \"texte\" (rien n'est parti)");
            aide();
            1
        }
    }
}

/// xb tmux send [<cible>] "texte" : la cible est une console (« vps:xerb »), « tout », ou un appareil du xion (xion-3). Sans cible : toutes.
/// Le texte est UN argument (entre guillemets) ; plusieurs mots sans guillemets : on refuse, pour qu'une commande ne parte jamais à moitié.
pub fn send(args: &[String]) -> i32 {
    let (cible, texte) = match args {
        [t] => ("tout".to_string(), t.clone()),
        [c, t] => (c.clone(), t.clone()),
        [] => { println!("  ✗ xb tmux send <console> \"texte\""); return 1; }
        _ => {
            println!("  ✗ mets le texte entre guillemets : xb tmux send {} \"{}\" (rien n'est parti)", args[0], args[1..].join(" "));
            return 1;
        }
    };
    if texte.trim().is_empty() {
        println!("  ✗ rien à envoyer");
        return 1;
    }
    let att = term::Attente::new("je cherche tes consoles…");
    let ss = sessions();
    drop(att);
    if cible == "tout" || cible == "toutes" || ss.iter().any(|s| s.nom == cible) {
        return lancer_sur(ss, &[cible, texte]);
    }
    // (07.12, RS-7 : « xb tmux send xion-2 "test" ») : le nom d'une machine suffit quand elle a UNE console ; plusieurs : on les nomme
    let de_la_machine: Vec<&Session> = ss.iter().filter(|s| s.nom.starts_with(&format!("{cible}:")) && !s.nom.ends_with(":?")).collect();
    match de_la_machine.len() {
        1 => { let n = de_la_machine[0].nom.clone(); return lancer_sur(ss.clone(), &[n, texte]); }
        n if n > 1 => {
            let noms: Vec<&str> = de_la_machine.iter().map(|s| s.nom.as_str()).collect();
            println!("  ✗ « {cible} » a {n} consoles : {} (rien n'est parti)", noms.join(", "));
            return 1;
        }
        _ => {}
    }
    // pas une console : un appareil du xion (xion-3…), par le meilleur chemin
    if crate::liens::connu(&cible) {
        return crate::liens::dire(&cible, &texte);
    }
    if let Some(s) = ss.iter().find(|s| distance(&cible, &s.nom) <= 2 || s.nom.ends_with(&format!(":{cible}"))) {
        println!("  ✗ « {cible} » : pas de console ni d'appareil de ce nom ; tu voulais « {} » ? (rien n'est parti)", s.nom);
    } else {
        println!("  ✗ « {cible} » : pas de console ni d'appareil de ce nom (xb tmux pour la liste ; rien n'est parti)");
    }
    1
}


/// Une session ouverte vers une machine (xb tmux xion) : on écrit une ligne, on lit une ligne.
struct Ouverte {
    entree: std::process::ChildStdin,
    sortie: std::sync::mpsc::Receiver<String>,
    _fils: std::process::Child,
    par: String,
}

impl Ouverte {
    fn ouvrir(hote: &str) -> Option<Ouverte> {
        use std::io::BufRead;
        for h in chemins_de(hote) {
            let mut c = ssh_base(&h, true);
            c.args(["xion", "session"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
            let Ok(mut fils) = c.spawn() else { continue };
            let (Some(entree), Some(out)) = (fils.stdin.take(), fils.stdout.take()) else { continue };
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                for l in std::io::BufReader::new(out).lines() {
                    let Ok(l) = l else { break };
                    if tx.send(l).is_err() {
                        break;
                    }
                }
            });
            let delai = if h.ends_with(".onion") { 45 } else { 8 };
            if rx.recv_timeout(std::time::Duration::from_secs(delai)).map(|l| l.starts_with("xion-session")).unwrap_or(false) {
                if let Ok(mut m) = PRIS.lock() { m.insert(hote.to_string(), h.clone()); }
                return Some(Ouverte { entree, sortie: rx, _fils: fils, par: h });
            }
            let _ = fils.kill();
        }
        None
    }
    fn demander(&mut self, ligne: &str) -> Option<String> {
        use std::io::Write;
        writeln!(self.entree, "{ligne}").ok()?;
        self.entree.flush().ok()?;
        self.sortie.recv_timeout(std::time::Duration::from_secs(20)).ok()
    }
    /// L'écran d'une console là-bas (ses 40 dernières lignes) ; None si elle n'est pas partagée ou si la machine ne connaît pas « voir ».
    fn voir(&mut self, console: &str) -> Option<Vec<String>> {
        use std::io::Write;
        writeln!(self.entree, "voir\t{console}").ok()?;
        self.entree.flush().ok()?;
        let mut v = vec![];
        loop {
            let l = self.sortie.recv_timeout(std::time::Duration::from_secs(20)).ok()?;
            if l == "." {
                return Some(v);
            }
            if l == "non" && v.is_empty() {
                return None;
            }
            v.push(l.strip_prefix('|').unwrap_or(&l).to_string());
        }
    }
    fn liste(&mut self) -> Option<Vec<(String, String)>> {
        use std::io::Write;
        writeln!(self.entree, "liste").ok()?;
        self.entree.flush().ok()?;
        let mut v = vec![];
        loop {
            let l = self.sortie.recv_timeout(std::time::Duration::from_secs(20)).ok()?;
            if l == "." {
                return Some(v);
            }
            if let Some((a, b)) = l.split_once('\t') {
                v.push((a.to_string(), b.to_string()));
            }
        }
    }
}

/// xb tmux xion (07.12, RS-7 : « que xb tmux xion me donne un shell dans le tmux xion : voir toutes les consoles en même temps, et
/// soit j'envoie à tout le monde, soit juste à un ; plus rapide, sans refaire la connexion à chaque fois ») : une connexion par machine,
/// ouverte une fois (en parallèle) et gardée ; chaque envoi part tout de suite. Le texte ne part JAMAIS sans cible : « @console texte »,
/// « @tout texte », ou « @console » seul pour la choisir, puis le texte.
pub fn xion() -> i32 {
    use std::io::{BufRead, Write};
    if crate::presence::confiance() == "nexus" {
        println!("  ◌ cette machine est « nexus » (partagée) : elle n'entre pas dans tes consoles ; xb tmux montre les siennes");
        return 1;
    }
    let att = term::Attente::new("j'ouvre une connexion vers chaque machine…");
    let locales: Vec<Session> = lister_sur("").unwrap_or_default().into_iter().map(|(nom, programme)| Session { nom, programme, hote: String::new() }).collect();
    let mut hotes: Vec<(String, String)> = distants();
    let moi = crate::presence::nom_machine();
    for a in crate::presence::appareils() {
        let i = &a["infos"];
        let nom = a["nom"].as_str().unwrap_or("").to_string();
        let h = i["ssh"].as_str().unwrap_or("");
        if i["tmux_partages"].as_str().unwrap_or("").is_empty() || nom == moi || h.is_empty() || hotes.iter().any(|x| x.1 == h) || !a["vivant"].as_bool().unwrap_or(false) {
            continue;
        }
        hotes.push((nom, h.to_string()));
    }
    let fils: Vec<_> = hotes.into_iter().map(|(n, h)| std::thread::spawn(move || { let o = Ouverte::ouvrir(&h); (n, h, o) })).collect();
    let mut ouvertes: Vec<(String, String, Ouverte)> = vec![];
    let mut fermees: Vec<String> = vec![];
    for f in fils {
        if let Ok((n, h, o)) = f.join() {
            match o {
                Some(o) => ouvertes.push((n, h, o)),
                None => fermees.push(n),
            }
        }
    }
    drop(att);
    let lister = |ouvertes: &mut Vec<(String, String, Ouverte)>| -> Vec<Session> {
        let mut v: Vec<Session> = lister_sur("").unwrap_or_default().into_iter().map(|(nom, programme)| Session { nom, programme, hote: String::new() }).collect();
        for (n, h, o) in ouvertes.iter_mut() {
            for (s, p) in o.liste().unwrap_or_default() {
                v.push(Session { nom: format!("{n}:{s}"), programme: p, hote: h.clone() });
            }
        }
        v
    };
    let montrer = |ss: &[Session], ouvertes: &[(String, String, Ouverte)]| {
        for (i, s) in ss.iter().enumerate() {
            let par = if s.hote.is_empty() { "ici".to_string() } else { ouvertes.iter().find(|o| o.1 == s.hote).map(|o| genre(&o.2.par).to_string()).unwrap_or_default() };
            println!("  {:>2}  {:<28} {:<10} {}", i + 1, s.nom, s.programme, term::pale(&par));
        }
    };
    let _ = locales;
    let mut ss = lister(&mut ouvertes);
    println!("  {} le xion : {} consoles, {} machine(s) ouverte(s){}", term::vert("⧉"), ss.len(), ouvertes.len(), if fermees.is_empty() { String::new() } else { format!(" ; injoignable(s) : {}", fermees.join(", ")) });
    montrer(&ss, &ouvertes);
    println!("  {}", term::pale("@<n° ou nom> texte : à une console · @tout texte : à toutes · @<n° ou nom> seul : la choisir · v <n°> : voir son écran · l : la liste · q : sortir"));
    let mut cible: Option<String> = None;
    let entree = std::io::stdin();
    loop {
        print!("{} ", term::vert(&format!("xion{}>", cible.as_ref().map(|c| format!(" {c}")).unwrap_or_default())));
        let _ = std::io::stdout().flush();
        let mut l = String::new();
        if entree.lock().read_line(&mut l).unwrap_or(0) == 0 {
            println!();
            break;
        }
        let l = l.trim_end_matches(['\r', '\n']).to_string();
        let t = l.trim();
        match t {
            "" => continue,
            "q" | "quitter" | "exit" => break,
            "l" | "liste" => {
                ss = lister(&mut ouvertes);
                montrer(&ss, &ouvertes);
                continue;
            }
            _ => {}
        }
        // v <n° ou nom> : voir l'écran d'une console (ses 40 dernières lignes) ; v seul : celui de la cible ; v tout : toutes, l'une après l'autre
        if t == "v" || t.starts_with("v ") {
            let qui = t[1..].trim().trim_start_matches('@').to_string();
            let qui = if qui.is_empty() { cible.clone().unwrap_or_default() } else { qui };
            let visees: Vec<usize> = if qui == "tout" || qui == "toutes" {
                (0..ss.len()).collect()
            } else if let Ok(n) = qui.parse::<usize>() {
                if n >= 1 && n <= ss.len() { vec![n - 1] } else { vec![] }
            } else {
                ss.iter().enumerate().filter(|(_, s)| s.nom == qui || nom_court(&s.nom) == qui).map(|x| x.0).take(1).collect()
            };
            if visees.is_empty() {
                println!("  ✗ v <n° ou nom> (ou une cible choisie avec @), v tout");
                continue;
            }
            for i in visees {
                let s = &ss[i];
                let lignes = if s.hote.is_empty() {
                    std::process::Command::new("tmux").args(["capture-pane", "-p", "-J", "-t", &s.nom, "-S", "-40"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim_end().lines().map(String::from).collect::<Vec<_>>())
                } else {
                    let console = s.nom.split_once(':').map(|x| x.1.to_string()).unwrap_or_default();
                    ouvertes.iter_mut().find(|o| o.1 == s.hote).and_then(|o| o.2.voir(&console))
                };
                println!("  {} {} ({})", term::cyan("▣"), s.nom, s.programme);
                match lignes {
                    Some(v) => {
                        for l in v {
                            println!("  {} {l}", term::pale("│"));
                        }
                    }
                    None => println!("  {} pas d'écran (la machine a un xb plus vieux que 2.1.5 : xb maj là-bas)", term::jaune("◇")),
                }
            }
            continue;
        }
        let (qui, texte): (Option<String>, String) = if let Some(r) = t.strip_prefix('@') {
            let (a, b) = r.split_once(' ').map(|(a, b)| (a.to_string(), b.trim().to_string())).unwrap_or((r.to_string(), String::new()));
            (Some(a), b)
        } else {
            (cible.clone(), t.to_string())
        };
        let Some(qui) = qui else {
            println!("  {} pas de cible : @<console> texte, ou @tout texte (rien n'est parti)", term::jaune("◇"));
            continue;
        };
        let visees: Vec<usize> = if qui == "tout" || qui == "toutes" {
            (0..ss.len()).collect()
        } else if let Ok(n) = qui.parse::<usize>() {
            if n >= 1 && n <= ss.len() { vec![n - 1] } else { vec![] }
        } else {
            let exact: Vec<usize> = ss.iter().enumerate().filter(|(_, s)| s.nom == qui).map(|x| x.0).collect();
            if !exact.is_empty() { exact } else { ss.iter().enumerate().filter(|(_, s)| nom_court(&s.nom) == qui || s.nom.starts_with(&format!("{qui}:"))).map(|x| x.0).collect() }
        };
        if visees.is_empty() {
            println!("  ✗ « {qui} » : pas dans la liste (l pour la revoir ; rien n'est parti)");
            continue;
        }
        if visees.len() > 1 && qui != "tout" && qui != "toutes" {
            println!("  ✗ « {qui} » vise {} consoles : {} (rien n'est parti)", visees.len(), visees.iter().map(|&i| ss[i].nom.as_str()).collect::<Vec<_>>().join(", "));
            continue;
        }
        if texte.is_empty() {
            let nom = ss[visees[0]].nom.clone();
            println!("  {} la cible : {nom} (le texte tapé ensuite part là ; @tout pour toutes)", term::vert("◈"));
            cible = Some(nom);
            continue;
        }
        let texte = texte.replace('\t', " ");
        for i in visees {
            let s = &ss[i];
            if s.hote.is_empty() {
                println!("  {}", envoyer(s, &texte));
                continue;
            }
            let console = s.nom.split_once(':').map(|x| x.1.to_string()).unwrap_or_default();
            let r = ouvertes.iter_mut().find(|o| o.1 == s.hote).and_then(|o| o.2.demander(&format!("envoyer\t{console}\t{texte}")));
            match r.as_deref() {
                Some("ok") => {
                    crate::historique::ajouter(&format!("tmux {}", s.nom), &texte);
                    println!("  ✓ {} ({})", s.nom, s.programme);
                }
                Some(_) => println!("  ✗ {} : refusé là-bas (la console est-elle partagée ? xb tmux add)", s.nom),
                None => println!("  ✗ {} : la connexion est tombée (q puis xb tmux xion pour la rouvrir)", s.nom),
            }
        }
    }
    0
}


// (10.12, RS-7 « au redémarrage, ça ne remet pas la session tmux ») : xb tmux demarrage. Les consoles de cette machine (ou celles qu'on nomme)
// sont gardées dans <xerboxion>/etat/tmux-demarrage ; un service systemd utilisateur (xb-tmux.service, avec linger : il tourne sans session
// ouverte, un Pi sans écran) les recrée au démarrage par « xb tmux recreer ». « xb tmux demarrage non » l'enlève.
fn fichier_demarrage() -> std::path::PathBuf { conf::home().join("etat").join("tmux-demarrage") }
fn demarrage_liste() -> Vec<String> {
    std::fs::read_to_string(fichier_demarrage()).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}
/// recrée les consoles gardées qui manquent (le service, au démarrage)
pub fn recreer() {
    if !assurer_tmux() { return; }
    let la = sessions_locales();
    for n in demarrage_liste() { if !la.contains(&n) { let ok = nouvelle_discrete(&n); println!("  {} {n}", if ok { "⧉" } else { "✗" }); } }
}
fn demarrage(noms: &[String]) -> i32 {
    if !cfg!(target_os = "linux") { println!("  ◌ xb tmux demarrage : sous Linux (un Pi, un boxion) ; ailleurs, la veille de xb xion recrée les consoles"); return 1; }
    let sd = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config/systemd/user"); let unite = sd.join("xb-tmux.service");
    let systemctl = |a: &[&str]| Command::new("systemctl").arg("--user").args(a).status().map(|s| s.success()).unwrap_or(false);
    if noms.first().map(|s| s == "non" || s == "off").unwrap_or(false) {
        let _ = systemctl(&["disable", "xb-tmux.service"]); let _ = std::fs::remove_file(&unite); let _ = std::fs::remove_file(fichier_demarrage());
        println!("  {} les consoles ne reviendront plus au redémarrage (elles restent ouvertes maintenant)", term::vert("✓")); return 0;
    }
    if !assurer_tmux() { return 1; }
    let mut l: Vec<String> = if noms.is_empty() { sessions_locales() } else { noms.to_vec() };
    if l.is_empty() { l.push("xion".into()); }
    let _ = std::fs::create_dir_all(conf::home().join("etat"));
    if std::fs::write(fichier_demarrage(), l.join("\n")).is_err() { println!("  ✗ je n'ai pas pu écrire {}", fichier_demarrage().display()); return 1; }
    recreer();
    let moi = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| "xb".into());
    let _ = std::fs::create_dir_all(&sd);
    let texte = format!("[Unit]\nDescription=xb tmux : les consoles reviennent au démarrage\nAfter=network.target\n\n[Service]\nType=oneshot\nRemainAfterExit=yes\nKillMode=process\nExecStart={moi} tmux recreer\n\n[Install]\nWantedBy=default.target\n");
    if std::fs::write(&unite, texte).is_err() { println!("  ✗ je n'ai pas pu écrire {}", unite.display()); return 1; }
    let ok = systemctl(&["daemon-reload"]) && systemctl(&["enable", "xb-tmux.service"]);
    // sans linger, un service utilisateur ne démarre qu'à la connexion : sur un Pi sans écran, il ne démarrerait jamais
    let user = std::env::var("USER").unwrap_or_default();
    let linger = std::path::Path::new(&format!("/var/lib/systemd/linger/{user}")).exists()
        || Command::new("loginctl").args(["enable-linger", &user]).status().map(|s| s.success()).unwrap_or(false)
        || Command::new("sudo").args(["-n", "loginctl", "enable-linger", &user]).status().map(|s| s.success()).unwrap_or(false);
    println!("  {} au redémarrage, ces consoles reviennent : {}", if ok { term::vert("✓") } else { "✗".into() }, l.join(", "));
    if !linger { println!("    {}", term::pale("encore une fois, pour qu'il démarre sans session ouverte : sudo loginctl enable-linger $USER")); }
    if ok { 0 } else { 1 }
}
