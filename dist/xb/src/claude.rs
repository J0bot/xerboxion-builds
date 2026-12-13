//! xb claude (07.12.2026). RS-7 : « la commande xb claude : l'auto-update de Claude, l'auto-resume de la session Claude dans tmux, tous les
//! bails pour gérer le genre loop check coord et go, et chill-tekk ; et chill : rien ne prompte tant qu'on est en mode chill ; xerboxion pour
//! tous les tsoins connectés, xeroction pour le mode xb ; claude tmux à gauche et coord à droite ».
//!
//!   xb claude                     la session tmux « claude » : Claude Code à gauche (la dernière conversation reprise), coord à droite
//!   xb claude maj                 mettre Claude Code à jour (claude update)
//!   xb claude loop ["prompt"]     envoyer la boucle à Claude (défaut : /loop check coord et la boucle et go), dans la session « claude »
//!   xb claude mode [chill|xeroction|xerboxion]   chill : rien n'est envoyé tout seul ; xeroction : la boucle de coord ; xerboxion : la boucle
//!                                 de tous les tsoins connectés (coord, la file de l'atelier, les machines du xion)
//!   xb claude veille              (à lancer une fois, en fond) : toutes les minutes, si Claude est tombé, il le relance (--continue) puis
//!                                 renvoie la boucle du mode ; une fois par jour, claude update
//!   xb claude sessions            les conversations de Claude ici : quand, combien de messages, la première demande
//! Une seule console visée : « claude » (jamais une autre : la règle de xb tmux).

use crate::{conf, term};
use std::process::Command;

const SESSION: &str = "claude";

fn tmux(args: &[&str]) -> bool {
    Command::new("tmux").args(args).status().map(|s| s.success()).unwrap_or(false)
}

fn sortie(args: &[&str]) -> String {
    Command::new("tmux").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

fn existe() -> bool {
    tmux(&["has-session", "-t", SESSION])
}

fn mode() -> String {
    conf::chaine(&conf::lire(), "claude_mode").unwrap_or("xeroction").to_string()
}

fn prompt_du_mode(m: &str) -> Option<String> {
    match m {
        "chill" | "chill-tekk" => None,
        "xerboxion" => Some("/loop check coord, la file de l'atelier (les tsoins), les machines du xion (xb tmux) et la boucle et go".into()),
        _ => Some("/loop check coord et la boucle et go".into()),
    }
}

/// Claude tourne-t-il dans le volet de gauche ?
fn claude_vivant() -> bool {
    let t = sortie(&["list-panes", "-t", &format!("{SESSION}:0.0"), "-F", "#{pane_current_command}"]);
    let c = t.trim().to_lowercase();
    c.contains("claude") || c.contains("node")
}

fn creer() -> bool {
    if existe() {
        return true;
    }
    if !tmux(&["new-session", "-d", "-s", SESSION, "-x", "220", "-y", "60", "claude --continue || claude"]) {
        return false;
    }
    // coord à droite, relu toutes les 20 s
    let _ = tmux(&["split-window", "-h", "-t", SESSION, "-l", "38%", "sh -c 'while true; do clear; xb coord 2>&1 | tail -n 80; sleep 20; done'"]);
    let _ = tmux(&["select-pane", "-t", &format!("{SESSION}:0.0")]);
    true
}

fn envoyer(texte: &str) -> bool {
    if !existe() {
        return false;
    }
    let cible = format!("{SESSION}:0.0");
    tmux(&["send-keys", "-t", &cible, "-l", texte]) && tmux(&["send-keys", "-t", &cible, "Enter"])
}

/// (07.12, RS-7 depuis le PC du MakeLab : « xb claude chill-tekk "on est à 78% de rate limit pour la semaine" ») : sans tmux ici
/// (Windows), xb claude parle au Claude du serveur par le xion : la console nommée claude_console (défaut « xerb »), via xb tmux send.
fn a_distance(args: &[String]) -> i32 {
    let console = conf::chaine(&conf::lire(), "claude_console").unwrap_or("ov-a3e706:xerb").to_string();
    let (mode, reste): (Option<&str>, &[String]) = match args.first().map(|s| s.as_str()) {
        Some(m @ ("chill" | "chill-tekk" | "xeroction" | "xerboxion")) => (Some(m), &args[1..]),
        Some("mode") => (args.get(1).map(|s| s.as_str()), args.get(2..).unwrap_or(&[])),
        Some("loop" | "boucle") => (None, &args[1..]),
        _ => (None, args),
    };
    let mut texte = reste.join(" ");
    if texte.is_empty() && args.first().map(|s| s == "loop" || s == "boucle").unwrap_or(false) {
        texte = prompt_du_mode(mode.unwrap_or("xeroction")).unwrap_or_default();
    }
    if let Some(m) = mode {
        texte = format!("[mode {m}{}] {texte}", if m.starts_with("chill") { " : moins de tours, des lots plus petits, rien de lourd" } else { "" }).trim().to_string();
    }
    if texte.is_empty() {
        println!("  ◈ xb claude, d'ici : le texte part au Claude du serveur (console {console}) · xb claude chill-tekk \"texte\" · xb claude loop · la console : xb conf claude_console <nom>");
        return 0;
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| "xb".into());
    let ok = Command::new(exe).args(["tmux", "send", &console, &texte]).status().map(|s| s.success()).unwrap_or(false);
    if ok { 0 } else { 1 }
}

pub fn lancer(args: &[String]) -> i32 {
    let tmux_ici = Command::new("tmux").arg("-V").output().map(|o| o.status.success()).unwrap_or(false);
    if cfg!(windows) || !tmux_ici || std::env::var_os("XB_CLAUDE_DISTANT").is_some() {
        return a_distance(args);
    }
    match args.first().map(|s| s.as_str()) {
        Some(m @ ("chill" | "chill-tekk" | "xeroction" | "xerboxion")) => {
            let mut k = conf::lire();
            k.insert("claude_mode".into(), serde_json::Value::String(m.to_string()));
            let _ = conf::ecrire(&k);
            println!("  {} mode {m}", term::vert("✓"));
            if args.len() > 1 && existe() {
                let _ = envoyer(&format!("[mode {m}] {}", args[1..].join(" ")));
            }
            0
        }
        None | Some("ouvrir") => {
            if !creer() {
                println!("  ✗ tmux n'a pas créé la session « {SESSION} » (tmux installé ? claude dans le PATH ?)");
                return 1;
            }
            println!("  {} la session « {SESSION} » : Claude à gauche, coord à droite · mode {} · tmux attach -t {SESSION}", term::vert("◈"), mode());
            if std::env::var_os("TMUX").is_none() && crate::term::interactif() {
                let _ = Command::new("tmux").args(["attach", "-t", SESSION]).status();
            }
            0
        }
        Some("maj" | "update") => {
            let ok = Command::new("claude").arg("update").status().map(|s| s.success()).unwrap_or(false);
            if ok { 0 } else { println!("  ✗ claude update a échoué"); 1 }
        }
        Some("loop" | "boucle") => {
            let texte = if args.len() > 1 { args[1..].join(" ") } else { prompt_du_mode(&mode()).unwrap_or_else(|| "/loop check coord et la boucle et go".into()) };
            if !creer() || !envoyer(&texte) {
                println!("  ✗ la session « {SESSION} » ne répond pas");
                return 1;
            }
            println!("  {} envoyé à Claude ({SESSION}) : {texte}", term::vert("✓"));
            0
        }
        Some("mode") => match args.get(1).map(|s| s.as_str()) {
            None => {
                println!("  ◈ mode {} · chill (rien n'est envoyé tout seul) · xeroction (la boucle de coord) · xerboxion (coord, les tsoins, les machines)", mode());
                0
            }
            Some(m @ ("chill" | "chill-tekk" | "xeroction" | "xerboxion")) => {
                let mut k = conf::lire();
                k.insert("claude_mode".into(), serde_json::Value::String(m.to_string()));
                let _ = conf::ecrire(&k);
                println!("  {} mode {m}{}", term::vert("✓"), if m.starts_with("chill") { " : plus aucun prompt envoyé tout seul" } else { "" });
                0
            }
            Some(x) => {
                println!("  ✗ « {x} » : chill, xeroction ou xerboxion");
                1
            }
        },
        Some("veille") => {
            println!("  {} la veille de Claude : relance si tombé, puis la boucle du mode ; claude update une fois par jour (Ctrl+C pour arrêter)", term::vert("◈"));
            let mut derniere_maj = std::time::Instant::now() - std::time::Duration::from_secs(86400);
            loop {
                if derniere_maj.elapsed().as_secs() >= 86400 {
                    let _ = Command::new("claude").arg("update").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
                    derniere_maj = std::time::Instant::now();
                }
                let m = mode();
                if !existe() || !claude_vivant() {
                    if existe() {
                        let _ = envoyer("claude --continue");
                    } else {
                        creer();
                    }
                    std::thread::sleep(std::time::Duration::from_secs(20));
                    if let Some(p) = prompt_du_mode(&m) {
                        let _ = envoyer(&p);
                        crate::historique::ajouter("claude", &format!("relancé, {p}"));
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        }
        Some("sessions" | "historique") => {
            let h = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default().join(".claude").join("projects");
            let mut v: Vec<(std::time::SystemTime, std::path::PathBuf)> = vec![];
            for d in std::fs::read_dir(&h).into_iter().flatten().flatten() {
                for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
                    let p = f.path();
                    if p.extension().map(|e| e == "jsonl").unwrap_or(false) {
                        if let Ok(t) = f.metadata().and_then(|m| m.modified()) {
                            v.push((t, p));
                        }
                    }
                }
            }
            v.sort_by(|a, b| b.0.cmp(&a.0));
            for (t, p) in v.iter().take(12) {
                let texte = std::fs::read_to_string(p).unwrap_or_default();
                let n = texte.lines().count();
                // la première demande : le premier message « user » avec du texte
                let premiere = texte
                    .lines()
                    .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                    .find(|j| j["type"] == "user" && j["message"]["content"].as_str().map(|s| !s.trim_start().starts_with('<')).unwrap_or(false))
                    .and_then(|j| j["message"]["content"].as_str().map(|s| s.chars().take(70).collect::<String>()))
                    .unwrap_or_default();
                let age = t.elapsed().map(|d| d.as_secs() / 60).unwrap_or(0);
                println!("  ▸ {}  {:>5} lignes · il y a {} min · {}", p.file_stem().map(|s| s.to_string_lossy().chars().take(8).collect::<String>()).unwrap_or_default(), n, age, premiere.replace('\n', " "));
            }
            println!("    {}", term::pale("reprendre une conversation : claude --resume <id> ; la dernière : xb claude (claude --continue)"));
            0
        }
        Some(x) => {
            println!("  ✗ xb claude {x} : ouvrir, maj, loop, mode, veille, sessions");
            1
        }
    }
}
