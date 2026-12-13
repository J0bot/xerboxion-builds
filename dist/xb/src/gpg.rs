//! GPG pour xb (07.12.2026). RS-7 : « il faut que xb installe gpg automatiquement ». Le bion GPG : l'historique chiffré du xion, les scripts
//! signés de la clé USB. xb trouve gpg (le PATH, puis les dossiers où ses installeurs le posent) et, s'il manque, l'installe :
//! Windows : winget (GnuPG.GnuPG) ; Debian/Ubuntu : apt ; Arch : pacman ; Fedora : dnf ; macOS : brew.
//!   xb gpg          gpg est-il là (sinon l'installer), et les clés qu'il connaît

use crate::term;
use std::path::PathBuf;
use std::process::Command;

pub fn trouver() -> Option<PathBuf> {
    let nom = if cfg!(windows) { "gpg.exe" } else { "gpg" };
    if let Some(p) = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(nom)).find(|f| f.is_file())) {
        return Some(p);
    }
    let mut lieux: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for base in [r"C:\Program Files (x86)\GnuPG\bin", r"C:\Program Files\GnuPG\bin", r"C:\Program Files (x86)\Gpg4win\bin", r"C:\Program Files\Gpg4win\bin"] {
            lieux.push(PathBuf::from(base).join(nom));
        }
    } else {
        for base in ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"] {
            lieux.push(PathBuf::from(base).join(nom));
        }
    }
    lieux.into_iter().find(|p| p.is_file())
}

/// gpg, installé s'il le faut (rend None si l'installation échoue).
pub fn assurer() -> Option<PathBuf> {
    if let Some(p) = trouver() {
        return Some(p);
    }
    println!("  ◌ gpg n'est pas là : je l'installe…");
    let ok = if cfg!(windows) {
        Command::new("winget").args(["install", "--id", "GnuPG.GnuPG", "-e", "--silent", "--accept-package-agreements", "--accept-source-agreements"]).status().map(|s| s.success()).unwrap_or(false)
    } else if cfg!(target_os = "macos") {
        Command::new("brew").args(["install", "gnupg"]).status().map(|s| s.success()).unwrap_or(false)
    } else {
        let essais: [(&str, &[&str]); 3] = [("apt-get", &["install", "-y", "gnupg"]), ("pacman", &["-S", "--noconfirm", "gnupg"]), ("dnf", &["install", "-y", "gnupg2"])];
        essais.iter().any(|(pm, a)| Command::new("which").arg(pm).output().map(|o| o.status.success()).unwrap_or(false) && Command::new("sudo").arg(pm).args(*a).status().map(|s| s.success()).unwrap_or(false))
    };
    match trouver() {
        Some(p) if ok || p.is_file() => {
            println!("  {} gpg installé : {}", term::vert("✓"), p.display());
            Some(p)
        }
        _ => {
            println!("  ✗ gpg ne s'est pas installé{}", if cfg!(windows) { " (winget install GnuPG.GnuPG, ou Gpg4win : gpg4win.org)" } else { "" });
            None
        }
    }
}

/// La commande gpg à lancer (installée s'il le faut ; sinon « gpg », qui échouera proprement).
pub fn cmd() -> Command {
    Command::new(assurer().unwrap_or_else(|| PathBuf::from("gpg")))
}

pub fn lancer() -> i32 {
    let Some(g) = assurer() else { return 1 };
    println!("  {} {}", term::vert("●"), g.display());
    let o = Command::new(&g).args(["--list-keys", "--keyid-format", "long"]).output();
    let t = o.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    print!("{t}");
    if !t.contains("pub ") { println!("  {}", term::pale("pas encore de clé ? sur ta clé USB : gpg --homedir E:\\gnupg --quick-gen-key \"RS-7\" ed25519 sign,cert ; puis xb xion cle ma-cle.asc (la publique)")); }
    0
}

/// (07.12) Lancer gpg et lire sa sortie SANS tuyau : sa sortie va dans un fichier. Un tuyau reste ouvert tant que l'agent de gpg (lancé au
/// premier appel, gpg-agent ou keyboxd) vit, et l'attendre bloquait xb pour toujours. Rend (réussi, stdout).
pub fn sortie(args: &[&std::ffi::OsStr]) -> Option<(bool, Vec<u8>)> {
    use std::process::Stdio;
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let f = crate::conf::home().join("etat").join(format!("gpg-{}-{n}.out", std::process::id()));
    let _ = std::fs::create_dir_all(f.parent()?);
    let fic = std::fs::File::create(&f).ok()?;
    let st = cmd().args(args).stdin(Stdio::null()).stdout(fic).stderr(Stdio::null()).status().ok();
    let b = std::fs::read(&f).unwrap_or_default();
    let _ = std::fs::remove_file(&f);
    st.map(|s| (s.success(), b))
}
