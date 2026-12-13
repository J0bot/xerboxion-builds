//! xb build (07.12.2026). RS-7 : « mon ordi babyfoot n'a pas les builds du labo, ça ne build pas le xb xer ; il faut xb build xer, xb build
//! labo, xb build cubion, xb build xerboxion, xb build xeroction : ça te build tout selon ton palier et ça installe toutes les dépendances,
//! toutes les crates ; les vrais builds, c'est pas GitHub Actions, c'est que ça run sur ma machine ».
//!
//!   xb build [xb|labo|xer|xion|cubion|xerboxion|xeroction|tout] [--sans-installer]
//! 1. le source : <xerboxion>/src/xerboxion-rt (cloné de la forge du nexus avec ta clé SSH, sinon git pull) ;
//! 2. Rust : cargo trouvé, sinon installé (rustup : winget sous Windows, sh.rustup.rs ailleurs) ; sous Linux, les paquets système des
//!    fenêtres et du son (apt, avec sudo) ;
//! 3. cargo build --release de chaque crate du palier ; les binaires posés dans <xerboxion>/bin (l'ancien gardé en .old).
//! Publier ce build (les releases, l'installeur) : c'est la suite (xb build … --publier, avec le jeton de la forge).

use crate::{conf, term};
use std::path::{Path, PathBuf};
use std::process::Command;

const DEPOT: &str = "git@git.j0bot.ch:admin_j0bot/xerboxion-rt.git";

/// Les crates d'un palier : (dossier dans le dépôt, binaires produits)
fn palier(p: &str) -> Option<Vec<(&'static str, &'static [&'static str])>> {
    let xb: (&str, &[&str]) = ("dist/xb", &["xb"]);
    let labo: (&str, &[&str]) = ("dist/xer-natif", &["xer-natif"]);
    let core: (&str, &[&str]) = (".", &["xerboxion-rt"]);
    Some(match p {
        "xb" | "xion" => vec![xb],
        "labo" | "xer" | "cubion" => vec![xb, labo],
        "xerboxion" | "xeroction" | "tout" => vec![xb, labo, core],
        _ => return None,
    })
}

fn ok(c: &mut Command) -> bool {
    c.status().map(|s| s.success()).unwrap_or(false)
}

fn cargo() -> Option<PathBuf> {
    let nom = if cfg!(windows) { "cargo.exe" } else { "cargo" };
    if let Some(p) = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(nom)).find(|f| f.is_file())) {
        return Some(p);
    }
    let h = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)?;
    let p = h.join(".cargo").join("bin").join(nom);
    p.is_file().then_some(p)
}

fn assurer_rust() -> Option<PathBuf> {
    if let Some(c) = cargo() {
        return Some(c);
    }
    println!("  ◌ Rust n'est pas là : je l'installe (rustup)…");
    if cfg!(windows) {
        ok(Command::new("winget").args(["install", "--id", "Rustlang.Rustup", "-e", "--silent", "--accept-package-agreements", "--accept-source-agreements"]));
        println!("    {}", term::pale("Rust sous Windows demande aussi les outils de build de Visual Studio (le linker) : winget install Microsoft.VisualStudio.2022.BuildTools --override \"--quiet --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended\""));
    } else {
        ok(Command::new("sh").args(["-c", "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"]));
    }
    let c = cargo();
    if c.is_none() {
        println!("  ✗ Rust ne s'est pas installé : rustup.rs, puis relance xb build");
    }
    c
}

/// Les paquets système (Linux) : le compilateur C, pkg-config, OpenSSL, le son (ALSA), les fenêtres (X11, Wayland, xkbcommon)
fn assurer_paquets() {
    if cfg!(windows) || cfg!(target_os = "macos") {
        return;
    }
    let paquets = ["build-essential", "pkg-config", "libssl-dev", "libasound2-dev", "libxkbcommon-dev", "libwayland-dev", "libx11-dev", "libxcursor-dev", "libxrandr-dev", "libxi-dev", "libgl1-mesa-dev", "git"];
    let manque: Vec<&str> = paquets.iter().copied().filter(|p| !Command::new("dpkg").args(["-s", p]).output().map(|o| o.status.success()).unwrap_or(true)).collect();
    if manque.is_empty() {
        return;
    }
    println!("  ◌ les paquets système qui manquent : {} (sudo apt)", manque.join(" "));
    let mut c = Command::new("sudo");
    c.args(["apt-get", "install", "-y"]).args(&manque);
    if !ok(&mut c) {
        println!("    {}", term::jaune("◇ apt n'a pas tout posé : le build dira ce qui manque"));
    }
}

fn source() -> Option<PathBuf> {
    let d = conf::home().join("src").join("xerboxion-rt");
    if d.join(".git").is_dir() {
        println!("  ◌ le source : git pull ({})", d.display());
        if !ok(Command::new("git").args(["-C"]).arg(&d).args(["pull", "--ff-only", "-q"])) {
            println!("    {}", term::jaune("◇ git pull n'a pas pu (hors ligne ? des changements locaux ?) : je construis ce qui est là"));
        }
        return Some(d);
    }
    let _ = std::fs::create_dir_all(d.parent()?);
    println!("  ◌ le source : je clone la forge du nexus ({DEPOT})");
    if ok(Command::new("git").args(["clone", "--depth", "1", DEPOT]).arg(&d)) {
        return Some(d);
    }
    println!("  ✗ le clone a échoué : ta clé SSH doit être sur la forge (git.j0bot.ch › Paramètres › Clés SSH ; ta clé : xb cle)");
    None
}

fn poser(cible: &Path, binaire: &str) -> bool {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let f = cible.join("target").join("release").join(format!("{binaire}{ext}"));
    if !f.is_file() {
        return false;
    }
    let bin = conf::home().join("bin");
    let _ = std::fs::create_dir_all(&bin);
    let dest = bin.join(format!("{binaire}{ext}"));
    if dest.is_file() {
        // un exécutable qui tourne ne s'écrase pas sous Windows : il se renomme
        let _ = std::fs::remove_file(bin.join(format!("{binaire}.old{ext}")));
        let _ = std::fs::rename(&dest, bin.join(format!("{binaire}.old{ext}")));
    }
    std::fs::copy(&f, &dest).is_ok()
}

pub fn lancer(args: &[String], sans_installer: bool) -> i32 {
    let p = args.first().map(|s| s.as_str()).unwrap_or("labo");
    let Some(crates) = palier(p) else {
        println!("  ✗ xb build {p} : xb, xion, labo, xer, cubion, xerboxion, xeroction, tout");
        return 1;
    };
    println!("  {} xb build {p} : {}", term::cyan("▣"), crates.iter().map(|c| c.0).collect::<Vec<_>>().join(", "));
    if !sans_installer {
        assurer_paquets();
    }
    let Some(cargo) = assurer_rust() else { return 1 };
    let Some(src) = source() else { return 1 };
    let mut echecs = 0;
    for (dir, bins) in crates {
        let d = src.join(dir);
        let t = std::time::Instant::now();
        println!("  ◓ cargo build --release · {dir}");
        let bon = ok(Command::new(&cargo).args(["build", "--release"]).current_dir(&d));
        if !bon {
            println!("  ✗ {dir} ne compile pas ici : la sortie au-dessus dit pourquoi (envoie-la dans coord)");
            echecs += 1;
            continue;
        }
        for b in bins.iter() {
            if poser(&d, b) {
                println!("  {} {b} construit en {} s, posé dans {}", term::vert("✓"), t.elapsed().as_secs(), conf::home().join("bin").display());
            } else {
                println!("  {} {b} : pas trouvé dans {}", term::jaune("◇"), d.join("target/release").display());
            }
        }
    }
    if echecs == 0 { 0 } else { 1 }
}
