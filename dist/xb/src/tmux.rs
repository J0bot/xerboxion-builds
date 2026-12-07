//! xb xion tmux (07.12.2026). RS-7 : « tmux, en vrai, c'est déjà le xion » ; « si tu marques xion tmux sans session, ça envoie à toutes
//! les sessions tmux que tu as » ; « on met un texte, et c'est comme envoyer à RS-7 : ça part direct dans la console ; s'il y a une
//! faute dans la commande, ça la parse, ça check, puis ça l'envoie ». C'est le vrai coord : l'accès direct aux consoles.
//!
//!   xb xion tmux                         la liste des sessions (et ce qui tourne dans chacune)
//!   xb xion tmux <session> <texte…>      l'envoie à cette session (puis Entrée)
//!   xb xion tmux tout <texte…>           l'envoie à toutes les sessions
//! Le contrôle : si la console attend une commande (un shell), le premier mot doit exister ; une faute d'une lettre est corrigée
//! (et dite) ; sinon rien ne part. Si un programme tourne dedans (un agent, un éditeur), le texte part tel quel, comme un message.
//! Sous Windows, tmux vit dans WSL : `wsl tmux …`. Les autres machines (le W11, le Pi) : plus tard par le protocole xion.

use crate::term;
use std::process::Command;

fn tmux() -> Command {
    if cfg!(windows) {
        let mut c = Command::new("wsl");
        c.arg("tmux");
        c
    } else {
        Command::new("tmux")
    }
}

pub struct Session {
    pub nom: String,
    pub programme: String,
}

pub fn sessions() -> Vec<Session> {
    let Ok(o) = tmux().args(["list-panes", "-a", "-F", "#{session_name}\t#{pane_active}\t#{pane_current_command}"]).output() else { return vec![] };
    let mut v: Vec<Session> = vec![];
    for l in String::from_utf8_lossy(&o.stdout).lines() {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() == 3 && p[1] == "1" && !v.iter().any(|s| s.nom == p[0]) {
            v.push(Session { nom: p[0].into(), programme: p[2].into() });
        }
    }
    v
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
pub fn envoyer(s: &Session, texte: &str) -> String {
    let (t, note) = if est_shell(&s.programme) {
        match verifier(texte) {
            Ok(x) => x,
            Err(e) => return format!("✗ {} : {e}, rien n'est parti", s.nom),
        }
    } else {
        (texte.trim().to_string(), None)
    };
    let ok = tmux().args(["send-keys", "-t", &s.nom, "-l", &t]).status().map(|x| x.success()).unwrap_or(false)
        && tmux().args(["send-keys", "-t", &s.nom, "Enter"]).status().map(|x| x.success()).unwrap_or(false);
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
            return 0;
        }
        for s in &ss {
            println!("  ⧉ {:<20} {}", s.nom, term::pale(&s.programme));
        }
        println!("  {}", term::pale("xb xion tmux <session> <texte> · xb xion tmux tout <texte>"));
        return 0;
    }
    let texte = args[1..].join(" ");
    if texte.trim().is_empty() {
        println!("  ✗ rien à envoyer");
        return 1;
    }
    let cibles: Vec<&Session> = if args[0] == "tout" || args[0] == "toutes" { ss.iter().collect() } else { ss.iter().filter(|s| s.nom == args[0]).collect() };
    if cibles.is_empty() {
        println!("  ✗ pas de session « {} » (xb xion tmux pour la liste)", args[0]);
        return 1;
    }
    let mut code = 0;
    for s in cibles {
        let r = envoyer(s, &texte);
        if r.starts_with('✗') {
            code = 1;
        }
        println!("  {r}");
    }
    code
}
