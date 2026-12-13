//! ◈ Le gardien et son hôte (12.12.2026). Tout ce qui dépend du système, et rien d'autre : le cœur (gardien.rs) n'en dépend pas. RS-7 :
//! ce code deviendra la base du vrai OS du xerboxion ; le jour où le xerboxion démarre sur sa propre machine, seul ce fichier change.
//!   · lancer un programme sans fenêtre (Windows), ou hors du groupe du terminal (Unix : un Ctrl+C ne l'emporte pas) ;
//!   · la passerelle par défaut, pour l'état (Linux : /proc/net/route ; Windows : route print ; macOS : route get) ;
//!   · une session graphique est-elle ouverte (Linux : DISPLAY ou WAYLAND_DISPLAY, ici ou dans systemd --user) ;
//!   · le démarrage avec la machine, sans droits d'administrateur (plan §1.4, pas 3) : Windows, un .vbs dans le dossier Démarrage et une
//!     tâche planifiée de l'utilisateur toutes les 5 min qui le relance s'il est mort ; Linux, systemd --user (Restart=always) et linger,
//!     sinon le démarrage de session (XDG autostart) ; macOS, un LaunchAgent (KeepAlive) ;
//!   · ce qui démarre déjà par ailleurs (les anciens .vbs, les unités xb-*), montré sans être tenu.

use crate::{conf, term};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const NOM: &str = "xb-gardien";

/// Lancé par un superviseur qui relance un gardien sorti (systemd --user, launchd) : le gardien attend alors son tour au lieu de sortir.
pub fn supervise() -> bool {
    std::env::var_os("XB_GARDIEN_HOTE").is_some()
}

/// Windows : sans fenêtre (CREATE_NO_WINDOW : une console cachée, que ses propres enfants reçoivent aussi).
pub fn sans_fenetre(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = c;
}

/// Le gardien lancé par xb labo ou par lui-même : sans fenêtre, et à part du terminal qui l'a lancé.
pub fn detacher(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_0200); // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
}

fn sortie(c: &mut Command) -> Option<(bool, String)> {
    sans_fenetre(c);
    let o = c.stdin(Stdio::null()).output().ok()?;
    Some((o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))))
}

fn reussit(c: &mut Command) -> bool {
    sans_fenetre(c);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

// ─────────────────────────────────────────── le réseau et la session

/// La passerelle par défaut (pour l'état seulement : savoir si Internet est là passe par une sonde, pas par elle).
pub fn passerelle(locale: Option<IpAddr>) -> Option<IpAddr> {
    locale?;
    if cfg!(target_os = "linux") {
        let t = std::fs::read_to_string("/proc/net/route").ok()?;
        for l in t.lines().skip(1) {
            let f: Vec<&str> = l.split_whitespace().collect();
            let drapeaux = f.get(3).and_then(|x| u32::from_str_radix(x, 16).ok()).unwrap_or(0);
            if f.len() > 3 && f[1] == "00000000" && drapeaux & 0x3 == 0x3 {
                let g = u32::from_str_radix(f[2], 16).ok()?;
                return Some(IpAddr::from(g.to_le_bytes()));
            }
        }
        None
    } else if cfg!(windows) {
        let (_, t) = sortie(Command::new("route").args(["print", "-4", "0.0.0.0"]))?;
        let lignes: Vec<Vec<&str>> = t.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|f| f.len() >= 4 && f[0] == "0.0.0.0" && f[1] == "0.0.0.0").collect();
        let bonne = lignes.iter().find(|f| locale.map(|i| f[3] == i.to_string()).unwrap_or(false)).or_else(|| lignes.first());
        bonne.and_then(|f| f[2].parse().ok())
    } else if cfg!(target_os = "macos") {
        let (_, t) = sortie(Command::new("route").args(["-n", "get", "default"]))?;
        t.lines().find_map(|l| l.trim().strip_prefix("gateway:").and_then(|g| g.trim().parse().ok()))
    } else {
        None
    }
}

/// Une session graphique est-elle ouverte ? Windows et macOS : oui (le gardien tourne dans la session). Linux : DISPLAY ou
/// WAYLAND_DISPLAY ici, ou dans l'environnement de systemd --user (le gardien d'un service y voit arriver la session de bureau).
pub fn session_graphique() -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    let ici = |k: &str| std::env::var_os(k).map(|v| !v.is_empty()).unwrap_or(false);
    if ici("DISPLAY") || ici("WAYLAND_DISPLAY") {
        return true;
    }
    sortie(Command::new("systemctl").args(["--user", "show-environment"]))
        .map(|(ok, t)| ok && t.lines().any(|l| l.starts_with("DISPLAY=") || l.starts_with("WAYLAND_DISPLAY=")))
        .unwrap_or(false)
}

// ─────────────────────────────────────────── le démarrage avec la machine (pas 3)

fn demarrage_windows() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup"))
}

fn unite_linux() -> PathBuf {
    conf::dossier_perso().join(".config").join("systemd").join("user").join(format!("{NOM}.service"))
}

fn autostart_linux() -> PathBuf {
    conf::dossier_perso().join(".config").join("autostart").join(format!("{NOM}.desktop"))
}

fn agent_macos() -> PathBuf {
    conf::dossier_perso().join("Library").join("LaunchAgents").join("ch.xerboxion.gardien.plist")
}

fn systemd_user() -> bool {
    cfg!(target_os = "linux") && reussit(Command::new("systemctl").args(["--user", "show-environment"]))
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Le démarrage installé ? Sans rien lancer (des fichiers seulement) : pour l'état que le gardien écrit toutes les 5 min.
pub fn demarrage_vite() -> (bool, String) {
    if cfg!(windows) {
        let vbs = demarrage_windows().map(|d| d.join(format!("{NOM}.vbs")));
        let la = vbs.as_ref().map(|f| f.is_file()).unwrap_or(false);
        (la, if la { "le dossier Démarrage et la tâche xb-gardien (toutes les 5 min)".into() } else { "ni le dossier Démarrage ni la tâche planifiée".into() })
    } else if cfg!(target_os = "macos") {
        let la = agent_macos().is_file();
        (la, if la { "launchd (KeepAlive)".into() } else { "pas de LaunchAgent".into() })
    } else if unite_linux().is_file() {
        (true, "systemd --user, xb-gardien.service (relancé en 5 s)".into())
    } else if autostart_linux().is_file() {
        (true, "le démarrage de session (XDG autostart)".into())
    } else {
        (false, "ni systemd --user ni le démarrage de session".into())
    }
}

/// Le démarrage installé, vérifié pour de vrai (xb gardien) : la tâche planifiée existe, l'unité est activée, linger…
pub fn demarrage() -> (bool, String) {
    if cfg!(windows) {
        let vbs = demarrage_windows().map(|d| d.join(format!("{NOM}.vbs")).is_file()).unwrap_or(false);
        let tache = reussit(Command::new("schtasks").args(["/query", "/tn", NOM]));
        match (vbs, tache) {
            (true, true) => (true, "le dossier Démarrage (à l'ouverture de session) + la tâche xb-gardien (toutes les 5 min, s'il est mort)".into()),
            (true, false) => (true, "le dossier Démarrage seulement (la tâche xb-gardien manque : xb gardien installer)".into()),
            (false, true) => (true, "la tâche xb-gardien seulement (le .vbs manque : xb gardien installer)".into()),
            _ => (false, "ni le dossier Démarrage ni la tâche planifiée".into()),
        }
    } else if cfg!(target_os = "linux") && unite_linux().is_file() {
        let actif = sortie(Command::new("systemctl").args(["--user", "is-enabled", &format!("{NOM}.service")])).map(|(_, t)| t.trim().to_string()).unwrap_or_default();
        let linger = linger();
        (actif == "enabled", format!("systemd --user ({actif}){}", if linger { ", linger : il tourne même sans session ouverte" } else { ", sans linger : seulement pendant ta session (sudo loginctl enable-linger $USER, une fois)" }))
    } else {
        demarrage_vite()
    }
}

fn linger() -> bool {
    let qui = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).unwrap_or_default();
    if qui.is_empty() {
        return false;
    }
    std::path::Path::new("/var/lib/systemd/linger").join(&qui).exists()
        || sortie(Command::new("loginctl").args(["show-user", &qui, "-p", "Linger"])).map(|(_, t)| t.contains("Linger=yes")).unwrap_or(false)
}

/// xb gardien installer : au démarrage, sans droits d'administrateur. Rend les lignes à dire.
pub fn installer(xb: &Path) -> Result<Vec<String>, String> {
    let mut dit = vec![];
    let xb_s = xb.display().to_string();
    let home = std::env::var_os("XERBOXION_HOME").filter(|v| !v.is_empty()).map(|v| PathBuf::from(v).display().to_string());
    if cfg!(windows) {
        let dem = demarrage_windows().ok_or("le dossier Démarrage est introuvable (APPDATA)")?;
        std::fs::create_dir_all(&dem).map_err(|e| format!("{} : {e}", dem.display()))?;
        let vbs = dem.join(format!("{NOM}.vbs"));
        let mut t = String::from("' xb gardien (12.12.2026) : ce que tu as allumé reste allumé, et revient seul avec le réseau. xb gardien retirer pour l'enlever.\r\n");
        t.push_str("Set s = CreateObject(\"WScript.Shell\")\r\n");
        if let Some(h) = &home {
            t.push_str("Set e = s.Environment(\"PROCESS\")\r\n");
            t.push_str(&format!("e.Item(\"XERBOXION_HOME\") = \"{h}\"\r\n"));
        }
        t.push_str(&format!("s.Run \"\"\"{xb_s}\"\" gardien lancer\", 0, False\r\n"));
        std::fs::write(&vbs, t).map_err(|e| format!("{} : {e}", vbs.display()))?;
        dit.push(format!("  {} au démarrage de ta session : {}", term::vert("✓"), vbs.display()));
        // la tâche planifiée de l'utilisateur : toutes les 5 min, le même .vbs (le gardien vivant, son verrou fait que rien ne se passe ;
        // mort, il revient en 5 min au plus). Le XML d'abord : il permet de tourner sur batterie (le défaut de schtasks l'interdit).
        let arg = format!("\"{}\"", vbs.display());
        let tache = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n<RegistrationInfo><Description>xb gardien : le relance s'il est mort (toutes les 5 min)</Description></RegistrationInfo>\r\n<Triggers><TimeTrigger><Repetition><Interval>PT5M</Interval><StopAtDurationEnd>false</StopAtDurationEnd></Repetition><StartBoundary>2026-12-12T00:00:00</StartBoundary><Enabled>true</Enabled></TimeTrigger></Triggers>\r\n<Principals><Principal id=\"Author\"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>\r\n<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><StartWhenAvailable>true</StartWhenAvailable><RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable><IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings><AllowStartOnDemand>true</AllowStartOnDemand><Enabled>true</Enabled><Hidden>true</Hidden><RunOnlyIfIdle>false</RunOnlyIfIdle><ExecutionTimeLimit>PT0S</ExecutionTimeLimit></Settings>\r\n<Actions Context=\"Author\"><Exec><Command>wscript.exe</Command><Arguments>{}</Arguments></Exec></Actions>\r\n</Task>\r\n",
            xml(&arg)
        );
        let f = conf::home().join("etat").join("xb-gardien-tache.xml");
        let _ = std::fs::create_dir_all(f.parent().unwrap_or(Path::new(".")));
        let mut octets: Vec<u8> = vec![0xFF, 0xFE];
        for u in tache.encode_utf16() {
            octets.extend_from_slice(&u.to_le_bytes());
        }
        let par_xml = std::fs::write(&f, octets).is_ok() && reussit(Command::new("schtasks").args(["/create", "/tn", NOM, "/xml"]).arg(&f).arg("/f"));
        let par_ligne = par_xml || reussit(Command::new("schtasks").args(["/create", "/tn", NOM, "/sc", "minute", "/mo", "5", "/tr", &format!("wscript.exe {arg}"), "/f"]));
        if par_ligne {
            dit.push(format!("  {} la tâche planifiée {NOM} (la tienne, sans administrateur) : toutes les 5 min, le relance s'il est mort{}", term::vert("✓"), if par_xml { "" } else { " (sur secteur seulement : le XML a été refusé)" }));
        } else {
            dit.push(format!("  {} la tâche planifiée n'a pas pu être créée (schtasks) : le dossier Démarrage suffit au démarrage, sans relance toutes les 5 min", term::jaune("◇")));
        }
        dit.push(format!("    {}", term::pale("les anciens .vbs (xb-xion-veille, xb-boxion…) restent où ils sont : le gardien les montre, sans les tenir (le pas suivant)")));
        return Ok(dit);
    }
    if cfg!(target_os = "macos") {
        let f = agent_macos();
        let _ = std::fs::create_dir_all(f.parent().unwrap_or(Path::new(".")));
        let env_home = home.as_ref().map(|h| format!("<key>XERBOXION_HOME</key><string>{}</string>", xml(h))).unwrap_or_default();
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>ch.xerboxion.gardien</string>\n<key>ProgramArguments</key><array><string>{}</string><string>gardien</string><string>lancer</string></array>\n<key>EnvironmentVariables</key><dict><key>XB_GARDIEN_HOTE</key><string>1</string>{env_home}</dict>\n<key>RunAtLoad</key><true/>\n<key>KeepAlive</key><true/>\n<key>ProcessType</key><string>Background</string>\n</dict></plist>\n",
            xml(&xb_s)
        );
        std::fs::write(&f, plist).map_err(|e| format!("{} : {e}", f.display()))?;
        let ok = reussit(Command::new("launchctl").args(["load", "-w"]).arg(&f));
        dit.push(format!("  {} launchd : {} {}", if ok { term::vert("✓") } else { term::jaune("◇") }, f.display(), if ok { "(chargé ; relancé s'il meurt)" } else { "(posé ; launchctl load -w l'active)" }));
        return Ok(dit);
    }
    // Linux : systemd --user s'il est là, sinon le démarrage de session
    if systemd_user() {
        let f = unite_linux();
        std::fs::create_dir_all(f.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
        let exe = if xb_s.contains(' ') { format!("\"{xb_s}\"") } else { xb_s.clone() };
        let env_home = home.as_ref().map(|h| format!("Environment=\"XERBOXION_HOME={h}\"\n")).unwrap_or_default();
        let unite = format!(
            "[Unit]\nDescription=xb gardien : ce que tu as allumé reste allumé (le pousseur de tsoins, l'ordion, le partage)\nStartLimitIntervalSec=0\n\n[Service]\nExecStart={exe} gardien lancer\nEnvironment=XB_GARDIEN_HOTE=1\n{env_home}Restart=always\nRestartSec=5\nNice=10\n\n[Install]\nWantedBy=default.target\n"
        );
        std::fs::write(&f, unite).map_err(|e| format!("{} : {e}", f.display()))?;
        let ok = reussit(Command::new("systemctl").args(["--user", "daemon-reload"])) && reussit(Command::new("systemctl").args(["--user", "enable", "--now", &format!("{NOM}.service")]));
        dit.push(format!("  {} systemd --user : {} {}", if ok { term::vert("✓") } else { term::jaune("◇") }, f.display(), if ok { "(activé ; relancé 5 s après sa mort)" } else { "(posé ; systemctl --user enable --now xb-gardien)" }));
        let _ = reussit(Command::new("loginctl").args(["enable-linger"]));
        if linger() {
            dit.push(format!("  {} linger : il tourne même sans session ouverte", term::vert("✓")));
        } else {
            dit.push(format!("  {} sans linger, il ne tourne que pendant ta session : sudo loginctl enable-linger $USER (une fois)", term::jaune("◇")));
        }
        return Ok(dit);
    }
    let f = autostart_linux();
    std::fs::create_dir_all(f.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let exe = if xb_s.contains(' ') { format!("\"{xb_s}\"") } else { xb_s };
    let env_home = home.map(|h| format!("env XERBOXION_HOME={h} ")).unwrap_or_default();
    std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=xb gardien\nComment=ce que tu as allumé reste allumé\nExec={env_home}{exe} gardien lancer\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n")).map_err(|e| format!("{} : {e}", f.display()))?;
    dit.push(format!("  {} pas de systemd --user ici : au démarrage de ta session de bureau ({})", term::jaune("◇"), f.display()));
    Ok(dit)
}

/// xb gardien retirer : plus rien au démarrage (le gardien lui-même est arrêté par l'appelant).
pub fn retirer() -> Vec<String> {
    let mut dit = vec![];
    if cfg!(windows) {
        if let Some(f) = demarrage_windows().map(|d| d.join(format!("{NOM}.vbs"))) {
            if std::fs::remove_file(&f).is_ok() {
                dit.push(format!("  {} {} retiré", term::vert("✓"), f.display()));
            }
        }
        if reussit(Command::new("schtasks").args(["/delete", "/tn", NOM, "/f"])) {
            dit.push(format!("  {} la tâche planifiée {NOM} retirée", term::vert("✓")));
        }
        let _ = std::fs::remove_file(conf::home().join("etat").join("xb-gardien-tache.xml"));
    } else if cfg!(target_os = "macos") {
        let f = agent_macos();
        if f.is_file() {
            let _ = reussit(Command::new("launchctl").args(["unload", "-w"]).arg(&f));
            let _ = std::fs::remove_file(&f);
            dit.push(format!("  {} {} retiré", term::vert("✓"), f.display()));
        }
    } else {
        if unite_linux().is_file() {
            let _ = reussit(Command::new("systemctl").args(["--user", "disable", "--now", &format!("{NOM}.service")]));
            let _ = std::fs::remove_file(unite_linux());
            let _ = reussit(Command::new("systemctl").args(["--user", "daemon-reload"]));
            dit.push(format!("  {} systemd --user : {NOM}.service retiré", term::vert("✓")));
        }
        if std::fs::remove_file(autostart_linux()).is_ok() {
            dit.push(format!("  {} le démarrage de session retiré", term::vert("✓")));
        }
    }
    if dit.is_empty() {
        dit.push(format!("  {} rien n'était installé au démarrage", term::pale("◇")));
    }
    dit
}

/// Le gardien installé comme service (Linux) : le démarrer par l'hôte, pour qu'il n'y en ait qu'un, le sien.
pub fn demarrer_par_l_hote() -> bool {
    cfg!(target_os = "linux") && unite_linux().is_file() && reussit(Command::new("systemctl").args(["--user", "start", &format!("{NOM}.service")]))
}

/// L'arrêter par l'hôte (sinon systemd le relancerait 5 s plus tard). Rend vrai si un service a été arrêté.
pub fn arreter_par_l_hote() -> bool {
    cfg!(target_os = "linux")
        && unite_linux().is_file()
        && reussit(Command::new("systemctl").args(["--user", "is-active", "--quiet", &format!("{NOM}.service")]))
        && reussit(Command::new("systemctl").args(["--user", "stop", &format!("{NOM}.service")]))
}

/// Ce qui démarre par ailleurs (montré, pas tenu) : Windows, les autres xb-* du dossier Démarrage (lancés une fois à l'ouverture de
/// session : un mort y reste mort) ; Linux, les unités xb-* de systemd --user et leur état.
pub fn ailleurs() -> Vec<(String, String)> {
    if cfg!(windows) {
        let Some(d) = demarrage_windows() else { return vec![] };
        let Ok(l) = std::fs::read_dir(d) else { return vec![] };
        let mut v: Vec<(String, String)> = l
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(String::from))
            .filter(|n| n.starts_with("xb-") && !n.starts_with(NOM))
            .map(|n| (n, "à l'ouverture de session, une fois".to_string()))
            .collect();
        v.sort();
        return v;
    }
    if cfg!(target_os = "linux") {
        let Some(d) = unite_linux().parent().map(Path::to_path_buf) else { return vec![] };
        let Ok(l) = std::fs::read_dir(d) else { return vec![] };
        let mut noms: Vec<String> = l.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).filter(|n| n.starts_with("xb-") && n.ends_with(".service") && !n.starts_with(NOM)).collect();
        noms.sort();
        if noms.is_empty() {
            return vec![];
        }
        let etats: Vec<String> = sortie(Command::new("systemctl").args(["--user", "is-active"]).args(&noms)).map(|(_, t)| t.lines().map(|l| l.trim().to_string()).collect()).unwrap_or_default();
        return noms.into_iter().enumerate().map(|(i, n)| (n, etats.get(i).cloned().unwrap_or_else(|| "?".into()))).collect();
    }
    vec![]
}
