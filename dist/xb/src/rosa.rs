//! xb rosa (09.12.2026). RS-7 : « le xion 3.0, c'est Rosa ; tout avec xb ça devra fonctionner ». xb passe la main au programme `rosa`
//! (xerboxion-rt/dist/spiderbot, le binaire « rosa ») : scan du mux, pince, doigts, servos, gestes. On le cherche dans <xerboxion>/bin,
//! à côté de xb, dans ~ puis dans le PATH.
use std::path::PathBuf;
use std::io::Read;
use std::process::Command;

fn trouver() -> Option<PathBuf> {
    let mut c = vec![crate::conf::home().join("bin").join("rosa")];
    if let Ok(x) = std::env::current_exe() {
        if let Some(d) = x.parent() {
            c.push(d.join("rosa"));
        }
    }
    if let Some(h) = std::env::var_os("HOME") {
        let h = PathBuf::from(h);
        c.push(h.join("rosa"));
        c.push(h.join("rosa-aarch64"));
    }
    if let Some(p) = c.into_iter().find(|p| p.is_file()) {
        return Some(p);
    }
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("rosa")).find(|p| p.is_file()))
}

/// rosa manque : on le télécharge du labo (downloads/xb-rust/rosa-linux-<arch>), l'empreinte sha256 vérifiée, dans <xerboxion>/bin/rosa.
fn telecharger() -> Option<PathBuf> { telecharger_(true) }
fn telecharger_(bavard: bool) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    let arch = match std::env::consts::ARCH { "aarch64" => "aarch64", "x86_64" => "x86_64", _ => return None };
    let base = format!("{}/downloads/xb-rust/rosa-linux-{arch}", crate::conf::url(&crate::conf::lire()));
    if bavard { eprintln!("  ◌ le programme rosa n'est pas ici : je le télécharge ({base})…"); }
    let attendu = ureq::get(&format!("{base}.sha256")).timeout(std::time::Duration::from_secs(30)).call().ok()?.into_string().ok()?;
    let attendu = attendu.split_whitespace().next()?.to_lowercase();
    let mut b = vec![];
    ureq::get(&base).timeout(std::time::Duration::from_secs(300)).call().ok()?.into_reader().read_to_end(&mut b).ok()?;
    let vu: String = Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
    if vu != attendu {
        if bavard { eprintln!("  ✗ l'empreinte ne correspond pas ({} ≠ {}) : je ne l'installe pas", &vu[..16], &attendu[..16.min(attendu.len())]); }
        return None;
    }
    let cible = crate::conf::home().join("bin").join("rosa");
    std::fs::create_dir_all(cible.parent()?).ok()?;
    // (10.12) à côté puis renommé : un rosa qui tourne (le service) garde l'ancien, sans « fichier occupé »
    let neuf = cible.with_extension("neuf");
    std::fs::write(&neuf, &b).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&neuf, std::fs::Permissions::from_mode(0o755)).ok()?;
    }
    if let Err(e) = std::fs::rename(&neuf, &cible) { if bavard { eprintln!("  ✗ rosa n'a pas pu être remplacé : {e}"); } return None; }
    if bavard { eprintln!("  ✓ rosa installé : {} ({})", cible.display(), &vu[..16]); }
    Some(cible)
}

/// Le rosa de <xerboxion>/bin est-il le dernier ? (l'empreinte en ligne, 3 s au plus ; hors ligne : on garde celui-ci)
fn a_jour(bin: &PathBuf) -> bool {
    use sha2::{Digest, Sha256};
    if *bin != crate::conf::home().join("bin").join("rosa") {
        return true; // un rosa posé à la main (développement) : on n'y touche pas
    }
    let arch = match std::env::consts::ARCH { "aarch64" => "aarch64", "x86_64" => "x86_64", _ => return true };
    let url = format!("{}/downloads/xb-rust/rosa-linux-{arch}.sha256", crate::conf::url(&crate::conf::lire()));
    let Some(attendu) = ureq::get(&url).timeout(std::time::Duration::from_secs(3)).call().ok().and_then(|r| r.into_string().ok()) else { return true };
    let Ok(b) = std::fs::read(bin) else { return true };
    let vu: String = Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
    attendu.split_whitespace().next().map(|a| a.to_lowercase() == vu).unwrap_or(true)
}

/// (10.12, RS-7 « sur le xerbot-1, plein d'anciens trucs tournent ; au sudo reboot, je veux arriver directement sur rosa »)
/// xb rosa demarrage : rosa serveur au démarrage (un service système), et les anciens qui se battent pour l'écran et le bus I2C mis en
/// pause (désactivés, pas effacés : xb rosa demarrage --non les rend). xb rosa demarrage --non : l'inverse.
const ANCIENS: [&str; 3] = ["xb-oled.service", "xb-balade.service", "xerboxion-ecran.service"];
fn sudo(args: &[&str]) -> bool { Command::new("sudo").args(args).status().map(|s| s.success()).unwrap_or(false) }
fn actif(u: &str) -> bool { Command::new("systemctl").args(["is-active", u]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim() == "active").unwrap_or(false) }
fn demarrage(non: bool) -> i32 {
    if cfg!(not(target_os = "linux")) { println!("  ✗ xb rosa demarrage : sur le xerbot (Linux, systemd)"); return 1; }
    if non {
        let _ = sudo(&["systemctl", "disable", "--now", "rosa.service"]);
        for u in ANCIENS { let _ = sudo(&["systemctl", "enable", "--now", u]); }
        println!("  ✓ rosa ne démarre plus seul ; les anciens services sont rendus (ceux qui existaient)");
        return 0;
    }
    let Some(bin) = binaire() else { println!("  ✗ pas de programme rosa (xb rosa le télécharge)"); return 1 };
    // les anciens : arrêtés et désactivés (système et utilisateur), pas effacés
    for u in ANCIENS {
        let existe = Command::new("systemctl").args(["cat", u]).output().map(|o| o.status.success()).unwrap_or(false);
        let _ = Command::new("systemctl").args(["--user", "disable", "--now", u]).output();
        if existe { let ok = sudo(&["systemctl", "disable", "--now", u]); println!("  {} {u} : en pause", if ok { "◌" } else { "✗" }); }
    }
    let user = std::env::var("USER").unwrap_or_else(|_| "pi".into());
    let home = std::env::var("HOME").unwrap_or_else(|_| format!("/home/{user}"));
    let unit = format!("[Unit]\nDescription=rosa : le xer du xerbot (l'écran, le menu, les capteurs, :8766)\nAfter=network.target\n\n[Service]\nType=simple\nUser={user}\nSupplementaryGroups=i2c gpio input\nEnvironment=HOME={home}\nEnvironment=ROSA_TSOINS={}\nEnvironmentFile=-{home}/.config/rosa/env\nExecStart={} serveur\nRestart=always\nRestartSec=3\n\n[Install]\nWantedBy=multi-user.target\n",
        crate::conf::home().join("tsoins").display(), bin.display());
    let tmp = std::env::temp_dir().join("rosa.service");
    if std::fs::write(&tmp, unit).is_err() || !sudo(&["cp", &tmp.to_string_lossy(), "/etc/systemd/system/rosa.service"]) { println!("  ✗ le service n'a pas pu être posé (sudo ?)"); return 1; }
    let _ = std::fs::remove_file(&tmp);
    let ok = sudo(&["systemctl", "daemon-reload"]) && sudo(&["systemctl", "enable", "--now", "rosa.service"]);
    if !ok { println!("  ✗ systemctl enable rosa.service a échoué : journalctl -u rosa -n 30"); return 1; }
    println!("  ✓ rosa démarre avec le xerbot (rosa.service) : l'écran, le menu, la manette, :8766 pour xb labo");
    println!("    tes réglages (ROSA_BOUTONS=…, ROSA_PCA=…) : une ligne chacun dans ~/.config/rosa/env");
    println!("    xb tsoin record parle à ce rosa-là · journalctl -u rosa -f · xb rosa demarrage --non pour revenir");
    0
}

pub fn lancer(args: &[String]) -> i32 {
    // (11.12) le programme rosa est celui du Pi de Rosa (Linux) : ailleurs, xb rosa lui parle par le réseau
    if !cfg!(target_os = "linux") { return distant(args); }
    if args.first().map(|s| s == "maj").unwrap_or(false) { return maj(!args.iter().any(|a| a == "--fond")); }
    if args.first().map(|s| s == "demarrage" || s == "boot").unwrap_or(false) { return demarrage(args.iter().any(|a| a == "--non" || a == "non")); }
    if args.first().map(|s| s == "serveur" || s == "xer").unwrap_or(false) && cfg!(target_os = "linux") && actif("rosa.service") {
        println!("  ◌ rosa tourne déjà au démarrage (rosa.service) : l'écran est à lui. journalctl -u rosa -f pour le voir, sudo systemctl stop rosa pour le reprendre à la main");
        return 0;
    }
    let trouve = trouver();
    if let Some(b) = &trouve { maj_en_fond(b.clone()); }
    let Some(bin) = trouve.or_else(telecharger) else {
        eprintln!("✗ le programme rosa n'est pas ici, et je n'ai pas pu le télécharger : le poser dans {}", crate::conf::home().join("bin").display());
        return 1;
    };
    match Command::new(&bin).args(args).status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("✗ {} : {e}", bin.display());
            1
        }
    }
}

/// le programme rosa, le dernier (téléchargé s'il manque ou s'il a vieilli) : pour xb tsoin
pub(crate) fn binaire() -> Option<PathBuf> { if !cfg!(target_os = "linux") { return None; } trouver().or_else(telecharger) }

/// (10.12, RS-7 « xb rosa capteurs retélécharge entièrement rosa, et si j'ai pas de co la commande se lance juste pas : il faut jamais faire
/// comme ça ») : rosa se lance tout de suite ; la mise à jour se cherche en fond, au plus une fois par heure, pour la fois d'après.
fn maj_en_fond(_bin: PathBuf) {
    let marque = crate::conf::home().join("etat").join("rosa-maj");
    let recent = std::fs::metadata(&marque).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() < 3600).unwrap_or(false);
    if recent { return; }
    // (10.12) un processus à part, détaché : il finit même si la commande, elle, finit en une seconde (xb rosa capteurs)
    if let Ok(moi) = std::env::current_exe() {
        let mut c = Command::new(moi); c.args(["rosa", "maj", "--fond"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(unix)] { use std::os::unix::process::CommandExt; c.process_group(0); }
        let _ = c.spawn();
    }
}

/// xb rosa maj : le dernier rosa, tout de suite (et la marque d'une heure)
fn maj(bavard: bool) -> i32 {
    let marque = crate::conf::home().join("etat").join("rosa-maj");
    let bin = trouver();
    let ok = match &bin { Some(b) if a_jour(b) => { if bavard { println!("  ◈ rosa à jour ({})", b.display()); } true }
        _ => { let r = telecharger_(bavard);
            // (10.12, RS-7 « que ça se mette à jour directement ») : rosa.service relancé tout seul
            if r.is_some() && cfg!(target_os = "linux") && actif("rosa.service") { let ok = sudo(&["-n", "systemctl", "restart", "rosa.service"]); if bavard { println!("  {}", if ok { "◈ rosa.service relancé" } else { "◇ relance-le : sudo systemctl restart rosa" }); } }
            r.is_some() } };
    if ok { let _ = std::fs::create_dir_all(marque.parent().unwrap_or(&marque)); let _ = std::fs::write(&marque, b""); }
    if ok { 0 } else { 1 }
}
/// pour xb maj : rosa mis à jour s'il est sur cet appareil (dans <xerboxion>/bin)
pub(crate) fn maj_si_present() -> Option<String> {
    let b = crate::conf::home().join("bin").join("rosa");
    if !b.is_file() { return None; }
    // (11.12) sous Windows, ce rosa-là était le programme Linux du Pi, posé par erreur : on l'enlève
    if !cfg!(target_os = "linux") { let _ = std::fs::remove_file(&b); return Some(format!("{}  rosa   retiré d'ici (c'est le programme du Pi de Rosa) : xb rosa parle à Rosa par le réseau", crate::term::cyan("◈"))); }
    if a_jour(&b) { return Some(format!("{}  rosa   {}", crate::term::cyan("◈"), crate::term::vert("à jour"))); }
    let ok = telecharger_(false).is_some();
    let actif = Command::new("systemctl").args(["is-active", "rosa.service"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim() == "active").unwrap_or(false);
    if ok && actif { let _ = Command::new("sudo").args(["-n", "systemctl", "restart", "rosa.service"]).status(); }
    Some(if ok { format!("{}  rosa   {}{}", crate::term::cyan("◈"), crate::term::vert("mis à jour"), if actif { " · rosa.service relancé" } else { "" }) } else { format!("◇  rosa   la mise à jour a échoué (xb rosa maj)") })
}


// ---------- (11.12) xb rosa depuis un autre ordinateur : par le réseau ----------
// RS-7, sous Windows : « xb rosa : %1 n'est pas une application Win32 valide ». Le programme rosa tourne sur le Pi de Rosa ; d'ici, xb parle
// à son serveur (port 8766) avec le code à 6 chiffres de son écran (--code, ROSA_CODE, ou gardé une fois par xb rosa code 123456).
//   xb rosa code 123456 · xb rosa element · xb rosa element ajouter <nom> <http://ip> · xb rosa element <nom> "<commande>"   [--rosa xerbot1.xb]

fn arg_de(a: &[String], k: &str) -> Option<String> { a.iter().position(|x| x == k).and_then(|i| a.get(i + 1).cloned()) }
fn fichier_code() -> PathBuf { crate::conf::home().join("etat").join("rosa-code") }

pub(crate) fn code(a: &[String]) -> Option<String> {
    arg_de(a, "--code").or_else(|| std::env::var("ROSA_CODE").ok()).or_else(|| std::fs::read_to_string(fichier_code()).ok().map(|s| s.trim().to_string())).filter(|c| c.len() == 6)
}

pub(crate) fn base(a: &[String]) -> String {
    let h = crate::presence::resoudre(&arg_de(a, "--rosa").unwrap_or_else(|| "xerbot1.xb".into()));
    let h = h.trim_start_matches("http://").trim_end_matches('/').to_string();
    if h.contains(':') { format!("http://{h}") } else { format!("http://{h}:8766") }
}

fn enc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

/// une ESP du réseau devient un élément de Rosa (elle l'appelle à son adresse)
pub(crate) fn inscrire_distant(a: &[String], nom: &str, adresse: &str) -> i32 {
    let Some(c) = code(a) else { println!("  ✗ le code de Rosa (les 6 chiffres de son écran) : xb rosa code 123456, une fois ; puis xb rosa element ajouter {nom} {adresse}"); return 2 };
    let b = base(a);
    match ureq::post(&format!("{b}/element/ajouter?nom={}&adresse={}", enc(nom), enc(adresse))).set("X-Rosa-Code", &c).timeout(std::time::Duration::from_secs(6)).call() {
        Ok(_) => { println!("  {} {nom} ({adresse}) est un élément de Rosa : xb rosa element {nom} gpio", crate::term::vert("✓")); 0 }
        Err(ureq::Error::Status(404, _)) => { println!("  ✗ Rosa ne connaît pas encore les éléments par le réseau : sur xerbot1, xb maj (rosa se met à jour)"); 1 }
        Err(e) => { println!("  ✗ Rosa ({b}) : {e}"); 1 }
    }
}

fn distant(a: &[String]) -> i32 {
    let pos: Vec<&String> = { let mut v = vec![]; let mut i = 0; while i < a.len() { if a[i] == "--code" || a[i] == "--rosa" { i += 2; continue; } v.push(&a[i]); i += 1; } v };
    let b = base(a);
    match pos.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        ["code", c] if c.len() == 6 && c.chars().all(|x| x.is_ascii_digit()) => {
            let f = fichier_code(); let _ = std::fs::create_dir_all(f.parent().unwrap_or(&f));
            match std::fs::write(&f, c) { Ok(_) => { println!("  {} le code de Rosa est gardé ici", crate::term::vert("✓")); 0 } Err(e) => { println!("  ✗ {e}"); 1 } }
        }
        ["element"] | ["elements"] => match ureq::get(&format!("{b}/elements")).timeout(std::time::Duration::from_secs(5)).call().ok().and_then(|r| r.into_string().ok()) {
            Some(j) => { println!("{j}"); 0 }
            None => { println!("  ✗ Rosa ne répond pas ({b}) : est-elle allumée, sur le même réseau ? (--rosa <adresse>)"); 1 }
        },
        ["element", "ajouter", nom, adresse] => inscrire_distant(a, nom, adresse),
        ["element", nom, reste @ ..] if !reste.is_empty() => {
            let Some(c) = code(a) else { println!("  ✗ le code de Rosa : xb rosa code 123456"); return 2 };
            match ureq::post(&format!("{b}/element?nom={}&l={}", enc(nom), enc(&reste.join(" ")))).set("X-Rosa-Code", &c).timeout(std::time::Duration::from_secs(6)).call() {
                Ok(r) => { println!("{}", r.into_string().unwrap_or_default()); 0 }
                Err(ureq::Error::Status(_, r)) => { println!("  ✗ {}", r.into_string().unwrap_or_default()); 1 }
                Err(e) => { println!("  ✗ Rosa ({b}) : {e}"); 1 }
            }
        }
        _ => {
            println!("  ◌ le programme rosa tourne sur le Pi de Rosa (xerbot1) ; d'ici, par le réseau ({b}) :");
            println!("    xb rosa code 123456                       le code de son écran, gardé ici");
            println!("    xb rosa element                           ses éléments");
            println!("    xb rosa element ajouter <nom> http://<ip>  une ESP du réseau devient un élément");
            println!("    xb rosa element <nom> \"esc p=D5 us=1000\"   une commande à un élément");
            println!("    xb tmux xerbot1                           sa console, pour tout le reste");
            0
        }
    }
}
