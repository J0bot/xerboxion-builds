//! xb devenir coureur (07.12.2026) : un boxion devient un coureur du nexus. RS-7 : « le but c'est que ça soit fait automatiquement si la
//! machine est un boxion ; on peut choisir si on veut devenir un runner, parce que git.j0bot.ch c'est le nexus, et le nexus c'est la
//! moitié du compute de chaque appareil du xion ; donc si on veut que le nexus existe, il faut que ce soit des runners également, comme
//! ça on pourra aussi tester sur toutes les machines pour voir si ça fonctionne ».
//!
//!   xb devenir coureur --jeton T [--nom N] [--sans-service]   télécharge le coureur Gitea officiel (gitea.com/gitea/runner, empreinte
//!                                                          vérifiée), l'enregistre auprès de la forge du nexus, l'installe en service
//!   xb coureur                                               où il en est
//! L'étiquette suit la machine (windows-x64, linux-x64, linux-arm64, macos-arm64…) : un build demande la sienne (runs-on), donc chaque
//! sorte de machine teste ce qui la concerne. La MOITIÉ de la machine, pas plus : un seul build à la fois (capacity: 1) ; Linux : le
//! service est plafonné à la moitié des cœurs et de la mémoire (CPUQuota, MemoryMax) ; Windows : basse priorité, sur la moitié des cœurs
//! (start /BELOWNORMAL /AFFINITY). Le jeton d'enregistrement vient de la forge (Paramètres → Actions → Coureurs → Créer) ; il ne sert
//! qu'une fois et n'est écrit nulle part (le coureur garde ensuite son propre identifiant dans .runner, 0600).

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;

const VERSION: &str = "6.2.0";
const FORGE: &str = "https://git.j0bot.ch";

pub struct Opts {
    pub jeton: Option<String>,
    /// (12.12) le compte de la forge, pour s'enregistrer par mot de passe
    pub compte: Option<String>,
    pub nom: Option<String>,
    pub sans_service: bool,
}

fn dossier() -> PathBuf {
    crate::conf::home().join("coureur")
}

/// (nom du fichier chez gitea.com, étiquette du coureur) pour cette machine
fn plateforme() -> Option<(String, &'static str)> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let (g_os, g_arch, etiquette) = match (os, arch) {
        ("windows", "x86_64") => ("windows", "amd64", "windows-x64"),
        ("windows", "aarch64") => ("windows", "arm64", "windows-arm64"),
        ("linux", "x86_64") => ("linux", "amd64", "linux-x64"),
        ("linux", "aarch64") => ("linux", "arm64", "linux-arm64"),
        ("linux", "arm") => ("linux", "arm-7", "linux-arm"),
        ("linux", "riscv64") => ("linux", "riscv64", "linux-riscv64"),
        ("macos", "aarch64") => ("darwin", "arm64", "macos-arm64"),
        ("macos", "x86_64") => ("darwin", "amd64", "macos-x64"),
        _ => return None,
    };
    let ext = if os == "windows" { ".exe" } else { "" };
    Some((format!("gitea-runner-{VERSION}-{g_os}-{g_arch}{ext}"), etiquette))
}

fn telecharger(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let r = ureq::get(url).timeout(std::time::Duration::from_secs(300)).call().map_err(|e| format!("{url} : {e}"))?;
    let mut v = vec![];
    r.into_reader().take(max).read_to_end(&mut v).map_err(|e| format!("{url} : {e}"))?;
    Ok(v)
}

/// L'empreinte attendue, lue dans checksums.txt de la version (une ligne « <sha256>  <fichier> »).
fn empreinte_attendue(fichier: &str) -> Result<String, String> {
    let t = telecharger(&format!("https://gitea.com/gitea/runner/releases/download/v{VERSION}/checksums.txt"), 1 << 20)?;
    String::from_utf8_lossy(&t)
        .lines()
        .find_map(|l| {
            let mut it = l.split_whitespace();
            let (h, f) = (it.next()?, it.next()?);
            (f == fichier).then(|| h.to_lowercase())
        })
        .ok_or_else(|| format!("{fichier} absent de checksums.txt"))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn executable() -> PathBuf {
    dossier().join(if cfg!(windows) { "gitea-runner.exe" } else { "gitea-runner" })
}

fn installer_binaire() -> Result<(), String> {
    let (fichier, _) = plateforme().ok_or("pas de coureur Gitea pour cette machine")?;
    let attendu = empreinte_attendue(&fichier)?;
    let exe = executable();
    if let Ok(b) = std::fs::read(&exe) {
        if hex(&Sha256::digest(&b)) == attendu {
            return Ok(());
        }
    }
    println!("  ◌ le coureur Gitea {VERSION} ({fichier})…");
    let b = telecharger(&format!("https://gitea.com/gitea/runner/releases/download/v{VERSION}/{fichier}"), 200 << 20)?;
    let vu = hex(&Sha256::digest(&b));
    if vu != attendu {
        return Err(format!("empreinte fausse pour {fichier} : {vu} au lieu de {attendu} (rien n'est installé)"));
    }
    std::fs::create_dir_all(dossier()).map_err(|e| e.to_string())?;
    std::fs::write(&exe, &b).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755));
    }
    println!("  ✓ empreinte vérifiée ({})", &vu[..16]);
    Ok(())
}

fn nom_machine() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().filter(|s| !s.is_empty()).or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "boxion".into())
}

/// La configuration : un seul build à la fois (la moitié de la machine, pas plus), les étiquettes de cette machine en mode hôte.
fn ecrire_config(etiquette: &str) -> Result<PathBuf, String> {
    let f = dossier().join("config.yaml");
    let t = format!(
        "# xb devenir coureur ({}) : la moitié de cette machine pour le nexus, un build à la fois\nlog:\n  level: info\nrunner:\n  file: .runner\n  capacity: 1\n  timeout: 3h\n  labels:\n    - \"{etiquette}:host\"\ncache:\n  enabled: true\nhost:\n  workdir_parent: {}\n",
        crate::conf::maintenant(),
        dossier().join("travail").display().to_string().replace('\\', "/")
    );
    std::fs::write(&f, t).map_err(|e| e.to_string())?;
    Ok(f)
}

#[cfg(target_os = "linux")]
fn service() -> Result<String, String> {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    let quota = (n * 100 / 2).max(50);
    let unit = crate::conf::dossier_perso().join(".config/systemd/user/xb-coureur.service");
    std::fs::create_dir_all(unit.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(
        &unit,
        format!(
            "[Unit]\nDescription=xb coureur : la moitié de cette machine pour le nexus (git.j0bot.ch)\nAfter=network-online.target\n\n[Service]\nWorkingDirectory={d}\nExecStart={e} daemon --config {d}/config.yaml\nRestart=always\nRestartSec=10\nNice=10\n# rustup met cargo dans ~/.cargo/bin, que seul le shell ajoute au PATH : le service le reçoit ici\nEnvironment=PATH=%h/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin\nCPUQuota={quota}%\nMemoryMax=50%\n\n[Install]\nWantedBy=default.target\n",
            d = dossier().display(),
            e = executable().display()
        ),
    )
    .map_err(|e| e.to_string())?;
    let ok = Command::new("systemctl").args(["--user", "daemon-reload"]).status().map(|s| s.success()).unwrap_or(false)
        && Command::new("systemctl").args(["--user", "enable", "--now", "xb-coureur.service"]).status().map(|s| s.success()).unwrap_or(false)
        // refaire « xb devenir coureur » relance le service avec la nouvelle unité (enable --now ne relance pas un service qui tourne)
        && Command::new("systemctl").args(["--user", "restart", "xb-coureur.service"]).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err("systemd absent : lance « gitea-runner daemon » dans le dossier coureur, à la main".into());
    }
    Ok(format!("service systemd xb-coureur (CPUQuota {quota}% sur {n} cœurs, MemoryMax 50 %)"))
}

#[cfg(windows)]
fn service() -> Result<String, String> {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    let moitie = (n / 2).max(1);
    let masque: u64 = if moitie >= 64 { u64::MAX } else { (1u64 << moitie) - 1 };
    let demarrage = std::env::var("APPDATA").map(|a| PathBuf::from(a).join("Microsoft/Windows/Start Menu/Programs/Startup")).map_err(|_| "APPDATA absent")?;
    let vbs = demarrage.join("xb-coureur.vbs");
    let d = dossier().display().to_string();
    let e = executable().display().to_string();
    // en VBS, "" = un guillemet ; start /BELOWNORMAL /AFFINITY : basse priorité, sur la moitié des cœurs
    // (07.12) SANS fenêtre (start /B dans un cmd caché) : une console visible se fige dès qu'on y sélectionne du texte (le titre
    // « Select … ») et le coureur avec elle ; la sortie va dans coureur.log
    let ligne = format!("cmd /c cd /d \"\"{d}\"\" && start \"\"xb-coureur\"\" /B /BELOWNORMAL /AFFINITY {masque:X} \"\"{e}\"\" daemon --config config.yaml >> coureur.log 2>&1");
    std::fs::write(&vbs, format!("' xb coureur : la moitié de cette machine pour le nexus, à l'ouverture de ta session. Supprimer ce fichier = l'arrêter au prochain démarrage.\r\nCreateObject(\"WScript.Shell\").Run \"{ligne}\", 0, False\r\n")).map_err(|e| e.to_string())?;
    let _ = Command::new("wscript.exe").arg(&vbs).spawn();
    Ok(format!("démarre avec ta session (basse priorité, {moitie} cœurs sur {n}) : {}", vbs.display()))
}

#[cfg(not(any(target_os = "linux", windows)))]
fn service() -> Result<String, String> {
    Err("le service sur cette machine n'est pas encore écrit : lance « gitea-runner daemon --config config.yaml » dans le dossier coureur".into())
}

fn cargo_present() -> bool {
    let local = crate::conf::dossier_perso().join(".cargo/bin").join(if cfg!(windows) { "cargo.exe" } else { "cargo" });
    local.is_file() || Command::new("cargo").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

/// (07.12, RS-7 : « xb devenir coureur doit installer Rust automatiquement : tout le système va tourner en Rust, il doit de toute façon
/// être installé partout, donc toutes les dépendances font partie de xb devenir coureur ») : rustup (empreinte vérifiée, profil minimal),
/// et les outils de compilation de la machine (Linux : build-essential, perl, pkg-config par apt ; Windows : les Build Tools C++ par winget).
/// Les outils dont un coureur a besoin, vérifiés à chaque fois (compilateur C, perl, pkg-config, git, node).
fn outils() {
    // 1. les outils de compilation de la machine
    if cfg!(windows) {
        let winget = Command::new("winget").arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
        if winget {
            for (id, bin) in [("Git.Git", "git"), ("OpenJS.NodeJS.LTS", "node")] {
                if !Command::new(bin).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
                    println!("  ◌ {bin} (pour le coureur), par winget…");
                    let _ = Command::new("winget").args(["install", "--id", id, "-e", "--accept-package-agreements", "--accept-source-agreements"]).status();
                }
            }
            println!("  ◌ les Build Tools C++ de Microsoft (link.exe), par winget : Windows peut demander l'autorisation…");
            let _ = Command::new("winget")
                .args(["install", "--id", "Microsoft.VisualStudio.2022.BuildTools", "-e", "--accept-package-agreements", "--accept-source-agreements", "--override", "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"])
                .status();
        } else {
            println!("  ◌ winget absent : installe les « Build Tools for Visual Studio » (charge de travail C++) à la main");
        }
    } else if cfg!(target_os = "linux") {
        // (07.12, xion-2 : « exec: "git": executable file not found ») : un coureur a aussi besoin de git (récupérer le code) et de
        // node (les actions comme checkout sont en JavaScript)
        let manque = ["cc", "perl", "pkg-config", "git", "node"].iter().any(|b| !Command::new("sh").args(["-c", &format!("command -v {b}")]).output().map(|o| o.status.success()).unwrap_or(false));
        let existe = |b: &str| Command::new("sh").args(["-c", &format!("command -v {b}")]).output().map(|o| o.status.success()).unwrap_or(false);
        // (07.12) Debian/Ubuntu (apt), Arch (pacman), Fedora (dnf) : les outils de compilation, sudo peut demander ton mot de passe
        let paquets: Option<Vec<&str>> = if existe("apt-get") {
            Some(vec!["apt-get", "install", "-y", "build-essential", "perl", "pkg-config", "git", "nodejs"])
        } else if existe("pacman") {
            Some(vec!["pacman", "-S", "--needed", "--noconfirm", "base-devel", "perl", "pkgconf", "git", "nodejs"])
        } else if existe("dnf") {
            Some(vec!["dnf", "install", "-y", "gcc", "gcc-c++", "make", "perl", "pkgconf-pkg-config", "git", "nodejs"])
        } else {
            None
        };
        if manque {
            match paquets {
                Some(p) => {
                    println!("  ◌ les outils de compilation ({}) : sudo peut demander ton mot de passe…", p[0]);
                    let _ = Command::new("sudo").args(&p).status();
                }
                None => println!("  ◌ installe un compilateur C, perl et pkg-config avec le gestionnaire de paquets de ta distribution"),
            }
        }
    }
}

fn installer_rust() -> Result<(), String> {
    let triple = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        _ => return Err("pas de rustup pour cette machine".into()),
    };
    // 2. rustup, empreinte vérifiée
    let exe = if cfg!(windows) { "rustup-init.exe" } else { "rustup-init" };
    let url = format!("https://static.rust-lang.org/rustup/dist/{triple}/{exe}");
    let attendu = String::from_utf8_lossy(&telecharger(&format!("{url}.sha256"), 1024)?).split_whitespace().next().unwrap_or("").to_lowercase();
    println!("  ◌ Rust (rustup, {triple})…");
    let b = telecharger(&url, 64 << 20)?;
    if hex(&Sha256::digest(&b)) != attendu {
        return Err("empreinte fausse pour rustup-init : rien n'est installé".into());
    }
    let f = std::env::temp_dir().join(exe);
    std::fs::write(&f, &b).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755));
    }
    let ok = Command::new(&f).args(["-y", "--profile", "minimal"]).status().map(|s| s.success()).unwrap_or(false);
    let _ = std::fs::remove_file(&f);
    if ok { Ok(()) } else { Err("rustup-init a échoué".into()) }
}

/// les routes de la forge (Gitea 1.25) qui donnent un jeton d'enregistrement : pour toute la forge (un compte admin), sinon pour tes dépôts
pub const ROUTES_JETON: [&str; 2] = ["/api/v1/admin/runners/registration-token", "/api/v1/user/actions/runners/registration-token"];

/// l'en-tête d'un compte et de son mot de passe (HTTP Basic)
pub fn basique(compte: &str, mdp: &str) -> String {
    use base64::Engine;
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{compte}:{mdp}")))
}

fn jeton_par_mot_de_passe(compte: Option<String>) -> Result<String, String> {
    let compte = match compte {
        Some(c) => c,
        None => {
            print!("  ton compte de la forge (git.j0bot.ch) : ");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            let mut l = String::new();
            std::io::stdin().read_line(&mut l).map_err(|e| e.to_string())?;
            l.trim().to_string()
        }
    };
    if compte.is_empty() { return Err("un compte de la forge, ou --jeton".into()); }
    let mdp = rpassword::prompt_password(format!("  le mot de passe de « {compte} » (jamais gardé) : ")).map_err(|e| e.to_string())?;
    let auth = basique(&compte, &mdp);
    for route in ROUTES_JETON {
        match ureq::get(&format!("{FORGE}{route}")).set("Authorization", &auth).set("Accept", "application/json").call() {
            Ok(r) => {
                let v: serde_json::Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                if let Some(t) = v["token"].as_str().filter(|t| !t.is_empty()) {
                    println!("  ✓ la forge donne un jeton d'enregistrement ({})", if route.contains("/admin/") { "toute la forge" } else { "tes dépôts" });
                    return Ok(t.to_string());
                }
            }
            Err(ureq::Error::Status(401, _)) => return Err("la forge refuse ce compte ou ce mot de passe (avec la double authentification : --jeton)".into()),
            Err(ureq::Error::Status(_, _)) => continue,
            Err(e) => return Err(format!("la forge ne répond pas : {e}")),
        }
    }
    Err("ce compte ne peut pas créer de coureur (un compte admin de la forge, ou --jeton)".into())
}

pub fn devenir(o: Opts) -> i32 {
    let Some((_, etiquette)) = plateforme() else { crate::sortie::stop("pas de coureur Gitea pour cette machine") };
    if let Err(e) = installer_binaire() {
        crate::sortie::stop(&e);
    }
    let config = match ecrire_config(etiquette) {
        Ok(c) => c,
        Err(e) => crate::sortie::stop(&e),
    };
    let deja = dossier().join(".runner").is_file();
    if !deja {
        // (12.12, RS-7 « ce runner-là, ce sera le xion : il faut qu'il fonctionne par mot de passe, parce que c'est un runner du nexus ») :
        // sans --jeton, ton compte de la forge et son mot de passe (tapé sans écho, jamais gardé) donnent un jeton d'enregistrement frais
        let jeton = match o.jeton.clone().or_else(|| std::env::var("XB_COUREUR_JETON").ok()) {
            Some(j) => j,
            None => match jeton_par_mot_de_passe(o.compte.clone()) { Ok(j) => j, Err(e) => crate::sortie::stop(&e) },
        };
        let nom = o.nom.clone().unwrap_or_else(nom_machine);
        let st = Command::new(executable())
            .current_dir(dossier())
            .args(["register", "--no-interactive", "--instance", FORGE, "--token", &jeton, "--name", &nom, "--labels", &format!("{etiquette}:host"), "--config"])
            .arg(&config)
            .status();
        if !st.map(|s| s.success()).unwrap_or(false) {
            crate::sortie::stop("l'enregistrement a échoué (le jeton ? il ne sert qu'une fois)");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dossier().join(".runner"), std::fs::Permissions::from_mode(0o600));
        }
        println!("  ✓ enregistré sur {FORGE} : {nom} [{etiquette}]");
    } else {
        println!("  ✓ déjà enregistré (dossier {})", dossier().display());
    }
    outils();
    if !cargo_present() {
        match installer_rust() {
            Ok(()) => println!("  ✓ Rust installé (le coureur le trouve dans ~/.cargo/bin)"),
            Err(e) => println!("  ◌ Rust : {e} ; les builds échoueront tant qu'il manque"),
        }
    } else {
        println!("  ✓ Rust est là");
    }
    if o.sans_service {
        println!("  à la main : cd {} ; gitea-runner daemon --config config.yaml", dossier().display());
        return 0;
    }
    match service() {
        Ok(m) => {
            println!("  ✓ {m}");
            0
        }
        Err(e) => {
            println!("  ◌ {e}");
            1
        }
    }
}

pub fn etat(json_out: bool) -> i32 {
    let d = dossier();
    let enregistre = d.join(".runner").is_file();
    let p = plateforme().map(|p| p.1).unwrap_or("?");
    if json_out {
        println!("{}", serde_json::json!({ "dossier": d.display().to_string(), "enregistre": enregistre, "etiquette": p, "forge": FORGE, "version": VERSION }));
        return 0;
    }
    if enregistre {
        println!("  ✓ coureur du nexus [{p}] : {} → {FORGE}", d.display());
    } else {
        println!("  ◌ pas coureur : xb devenir coureur --jeton <jeton de la forge>  (étiquette de cette machine : {p})");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cette_machine_a_une_etiquette() {
        let (f, e) = plateforme().expect("plateforme");
        assert!(f.starts_with("gitea-runner-6.2.0-"));
        assert!(e.contains('-'));
    }
}

#[cfg(test)]
mod tests_mot_de_passe {
    #[test]
    fn l_en_tete_basic() {
        assert_eq!(super::basique("admin", "secret"), "Basic YWRtaW46c2VjcmV0");
        assert!(super::ROUTES_JETON[0].contains("/admin/"));
    }
}
