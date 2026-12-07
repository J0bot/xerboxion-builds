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
    let mut c = Command::new("ssh");
    // accept-new : la première fois, la clé de l'hôte est apprise (sinon BatchMode refuse en silence) ; ensuite elle est vérifiée
    c.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=5", "-o", "StrictHostKeyChecking=accept-new"]);
    // (07.12, RS-7 : « le but, c'est que notre OS chille ») : une seule connexion par machine, réutilisée 2 min (multiplexage SSH) ;
    // Windows (OpenSSH) ne sait pas le faire : là, une connexion par appel
    if !cfg!(windows) {
        if let Some(h) = std::env::var_os("HOME") {
            let d = std::path::PathBuf::from(h).join(".ssh");
            c.args(["-o", "ControlMaster=auto", "-o", "ControlPersist=120"]).arg("-o").arg(format!("ControlPath={}/xb-%r@%h:%p", d.display()));
        }
    }
    // une adresse .onion : par le Tor de cette machine (SOCKS 127.0.0.1:9050)
    if hote.ends_with(".onion") {
        // le relais Tor, c'est xb lui-même (xb xion socks %h %p) : ni nc ni ncat à installer, Windows compris
        let xb = std::env::current_exe().map(|p| p.display().to_string().replace(" (deleted)", "")).unwrap_or_else(|_| "xb".into());
        c.arg("-o").arg(format!("ProxyCommand=\"{xb}\" xion socks %h %p"));
        c.args(["-o", "ConnectTimeout=30"]);
    }
    c.args([hote, "tmux"]);
    c
}

/// Les consoles d'une machine (ici si hote est vide, sinon par SSH) : (nom, programme).
fn lister_sur(hote: &str) -> Option<Vec<(String, String)>> {
    let f = "#{session_name}\t#{pane_active}\t#{pane_current_command}";
    let o = if hote.is_empty() {
        tmux().args(["list-panes", "-a", "-F", f]).output().ok()?
    } else {
        // par SSH, la commande passe par un shell distant : le format (« # » y commencerait un commentaire) va entre apostrophes
        ssh(hote).args(["list-panes", "-a", "-F", &format!("'{f}'")]).output().ok()?
    };
    if !o.status.success() && !hote.is_empty() {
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
    let moi = crate::presence::nom_machine();
    let mon_ip = crate::presence::ip_locale();
    let mut ips: Vec<String> = vec![];
    for a in crate::presence::appareils() {
        let i = &a["infos"];
        let (Some(h), Some(p)) = (i["ssh"].as_str(), i["tmux_partages"].as_str()) else { continue };
        let nom = a["nom"].as_str().unwrap_or("").to_string();
        if p.is_empty() || nom == moi || cibles.iter().any(|c| c.1 == h) || !a["vivant"].as_bool().unwrap_or(false) {
            continue;
        }
        // deux noms qui mènent à la même machine (ou à celle-ci) : une seule fois
        let hote_seul = h.rsplit('@').next().unwrap_or(h);
        if let Some(ip) = std::net::ToSocketAddrs::to_socket_addrs(&(hote_seul, 22)).ok().and_then(|mut v| v.next()).map(|x| x.ip().to_string()) {
            if ips.contains(&ip) || mon_ip.as_deref() == Some(ip.as_str()) {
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
                // pas de réponse : ce qu'on savait d'elle
                if let Some(c) = ancien.get(&n) {
                    for x in c["sessions"].as_array().cloned().unwrap_or_default() {
                        v.push(Session { nom: format!("{n}:{}", x[0].as_str().unwrap_or("")), programme: format!("{} · hors ligne", x[1].as_str().unwrap_or("")), hote: h.clone() });
                    }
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
            let ok = ssh(h).arg("list-sessions").output().map(|o| o.status.success()).unwrap_or(false);
            d.insert(nom.into(), serde_json::Value::String(h.into()));
            println!("  {} {nom} → {h}{}", term::vert("✓"), if ok { "" } else { " (pas encore joignable : une clé SSH sans mot de passe, et tmux là-bas)" });
        }
        None => {
            d.remove(nom);
            println!("  {} {nom} retiré", term::vert("✓"));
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
    let (t, note) = if est_shell(&s.programme) {
        match verifier(texte) {
            Ok(x) => x,
            // (07.12, RS-7 : « truc » refusé) : un mot qui n'est pas une commande part quand même, tel quel ; on le dit
            Err(e) => (texte.trim().to_string(), Some(format!("{e} : envoyé tel quel"))),
        }
    } else {
        (texte.trim().to_string(), None)
    };
    let (mut c1, mut c2, cible) = if s.hote.is_empty() { (tmux(), tmux(), s.nom.clone()) } else { (ssh(&s.hote), ssh(&s.hote), s.nom.split_once(':').map(|x| x.1.to_string()).unwrap_or_default()) };
    // par SSH, le texte passe dans une ligne de commande distante : entre apostrophes, échappées
    let t_envoi = if s.hote.is_empty() { t.clone() } else { format!("'{}'", t.replace('\'', "'\\''")) };
    let ok = c1.args(["send-keys", "-t", &cible, "-l", &t_envoi]).status().map(|x| x.success()).unwrap_or(false)
        && c2.args(["send-keys", "-t", &cible, "Enter"]).status().map(|x| x.success()).unwrap_or(false);
    if ok {
        crate::historique::ajouter(&format!("tmux {}", s.nom), &t);
    }
    let n = note.map(|n| format!(" (corrigé : {n})")).unwrap_or_default();
    if ok { format!("✓ {} ({}){n}", s.nom, s.programme) } else { format!("✗ {} : tmux a refusé", s.nom) }
}

pub fn lancer(args: &[String]) -> i32 {
    let ss = sessions();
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
            println!("  ⧉ {:<24} {}{}", s.nom, term::pale(&s.programme), if s.hote.is_empty() { String::new() } else { term::pale(&format!("  ({})", s.hote)) });
        }
        println!("  {}", term::pale("xb tmux send <console> \"texte\" · xb tmux new <nom> · xb tmux add <nom> · xb tmux aide"));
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
    let fils: Vec<_> = par_hote.into_iter().map(|(_, ss)| { let t = texte.clone(); std::thread::spawn(move || ss.iter().map(|s| envoyer(s, &t)).collect::<Vec<String>>()) }).collect();
    for f in fils {
        for r in f.join().unwrap_or_else(|_| vec!["✗ un envoi s'est arrêté".into()]) {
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
        ("xb tmux rm <nom>", "retirer une machine ajoutée à la main"),
        ("xb tmux send <console> \"texte\"", "envoyer à une console (le texte entre guillemets, comme un commit)"),
        ("xb tmux send tout \"texte\"", "envoyer à toutes"),
        ("xb xion send <appareil> \"texte\"", "pareil, et aussi vers un xion (xion-3 : par le meilleur chemin)"),
    ] {
        println!("    {:<36} {}", c(cmd), quoi);
    }
    println!("\n    {}\n", term::pale("le texte part tel quel ; si la console attend une commande, une faute d'une lettre est corrigée, sinon rien ne part"));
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
    let ss = sessions();
    if cible == "tout" || cible == "toutes" || ss.iter().any(|s| s.nom == cible) {
        return lancer(&[cible, texte]);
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
