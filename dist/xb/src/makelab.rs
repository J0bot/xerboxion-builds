//! xb makelab : le xion-makelab (08.12.2026), un Raspberry Pi 4 au MakeLab qui tient les imprimantes. RS-7 : « le but, c'est que tous les
//! printers se connectent automatiquement à ça ; dès que je branche une clé USB sur le Pi, je choisis quel truc de la file d'impression va
//! sur la clé ; il n'y a pas d'écran sur ce Pi ; et dès que tu mets la clé sur une imprimante, ça la connecte au réseau du xion-makelab ».
//!
//!   xb makelab reseau [--ssid xion-makelab]     le Pi émet son Wi-Fi (un point d'accès, NetworkManager) ; le mot de passe est demandé une
//!                                              fois et gardé dans la conf de xb (c'est lui qui part sur les clés des imprimantes)
//!   xb makelab file                             la file d'impression du Pi (<xerboxion>/makelab/file) ; ✓ = choisie pour la prochaine clé
//!   xb makelab file ajouter <f.gcode…>          ajouter (depuis le Pi, ou xb chaoxion puis copier) ; xb makelab file choisir <n…> | vider
//!   xb makelab veille [--installer]             la veille des clés : une clé USB branchée est montée, reçoit prusa_printer_settings.ini
//!                                              (le Wi-Fi du Pi) et les pièces choisies, puis démontée ; la LED verte du Pi clignote :
//!                                              la clé est prête, on la retire et on la met dans l'imprimante
//! Choisir sans écran : depuis ton PC, xb tmux xion (la console du Pi), ou xb xion xion-makelab… ; le ploxion de la zone (le QR) suivra.

use crate::{conf, term};
use std::path::{Path, PathBuf};
use std::process::Command;

fn file_dir() -> PathBuf {
    conf::home().join("makelab").join("file")
}

fn choix_f() -> PathBuf {
    conf::home().join("etat").join("makelab-cle.json")
}

fn choix() -> Vec<String> {
    std::fs::read_to_string(choix_f()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn pieces() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(file_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    v.sort();
    v
}

fn ok(c: &mut Command) -> bool {
    c.status().map(|s| s.success()).unwrap_or(false)
}

pub fn reseau(ssid: Option<&str>) -> i32 {
    if cfg!(windows) {
        println!("  ◌ xb makelab reseau : sur le Pi (Linux, NetworkManager)");
        return 1;
    }
    let ssid = ssid.unwrap_or("xion-makelab").to_string();
    let Ok(mdp) = rpassword::prompt_password(format!("  le mot de passe du Wi-Fi « {ssid} » (8 caractères au moins) : ")) else { return 1 };
    if mdp.len() < 8 {
        println!("  ✗ 8 caractères au moins (WPA2)");
        return 1;
    }
    // le point d'accès sur wlan0 ; l'Ethernet (RJ45) reste la sortie vers internet
    let bon = ok(Command::new("sudo").args(["nmcli", "device", "wifi", "hotspot", "ifname", "wlan0", "con-name", "xion-makelab", "ssid", &ssid, "password", &mdp]));
    if !bon {
        println!("  ✗ nmcli n'a pas levé le point d'accès (NetworkManager est-il actif ? sudo systemctl status NetworkManager)");
        return 1;
    }
    let _ = ok(Command::new("sudo").args(["nmcli", "connection", "modify", "xion-makelab", "connection.autoconnect", "yes"]));
    let mut k = conf::lire();
    k.insert("reseau".into(), serde_json::json!({ "ssid": ssid, "mdp": mdp }));
    let _ = conf::ecrire(&k);
    println!("  {} le Wi-Fi « {ssid} » est levé, et revient au démarrage ; les imprimantes le rejoignent par la clé (xb makelab veille)", term::vert("✓"));
    0
}

pub fn file(args: &[String]) -> i32 {
    let _ = std::fs::create_dir_all(file_dir());
    match args.first().map(|s| s.as_str()) {
        Some("ajouter" | "add") => {
            let mut n = 0;
            for a in &args[1..] {
                let p = PathBuf::from(a);
                if let Some(nom) = p.file_name() {
                    if std::fs::copy(&p, file_dir().join(nom)).is_ok() {
                        n += 1;
                    }
                }
            }
            println!("  {} {n} pièce(s) dans la file", term::vert("✓"));
            0
        }
        Some("choisir") => {
            let ps = pieces();
            let mut c = choix();
            for a in &args[1..] {
                if let Some(p) = a.parse::<usize>().ok().and_then(|i| ps.get(i.wrapping_sub(1))) {
                    let nom = p.file_name().unwrap().to_string_lossy().to_string();
                    if !c.contains(&nom) {
                        c.push(nom);
                    }
                }
            }
            let _ = std::fs::write(choix_f(), serde_json::to_string(&c).unwrap_or_default());
            println!("  {} pour la prochaine clé : {}", term::vert("✓"), if c.is_empty() { "rien (seulement le Wi-Fi)".into() } else { c.join(", ") });
            0
        }
        Some("vider") => {
            let _ = std::fs::remove_file(choix_f());
            println!("  ✓ plus rien de choisi (la clé ne recevra que le Wi-Fi)");
            0
        }
        _ => {
            let c = choix();
            let ps = pieces();
            if ps.is_empty() {
                println!("  ◌ la file est vide : xb makelab file ajouter <pièce.gcode>");
            }
            for (i, p) in ps.iter().enumerate() {
                let nom = p.file_name().unwrap().to_string_lossy().to_string();
                let t = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                println!("  {} {:>2}  {nom}  {}", if c.contains(&nom) { term::vert("✓") } else { " ".into() }, i + 1, term::pale(&format!("{:.1} Mo", t as f64 / 1e6)));
            }
            println!("    {}", term::pale("xb makelab file choisir <n…> : sur la prochaine clé branchée au Pi · vider"));
            0
        }
    }
}

/// Les partitions de clés USB branchées (Linux) : (périphérique, point de montage s'il y en a un).
fn partitions_usb() -> Vec<(String, Option<String>)> {
    let Ok(o) = Command::new("lsblk").args(["-J", "-o", "NAME,TRAN,RM,TYPE,MOUNTPOINT,FSTYPE"]).output() else { return vec![] };
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_default();
    let mut r = vec![];
    for d in v["blockdevices"].as_array().into_iter().flatten() {
        if d["tran"] != "usb" {
            continue;
        }
        for p in d["children"].as_array().into_iter().flatten() {
            if p["type"] == "part" && p["fstype"].as_str().map(|f| matches!(f, "vfat" | "exfat" | "ntfs")).unwrap_or(false) {
                r.push((format!("/dev/{}", p["name"].as_str().unwrap_or("")), p["mountpoint"].as_str().map(String::from)));
            }
        }
    }
    r
}

fn led(on: bool) {
    // la LED verte (ACT) du Pi : un clignotement = la clé est prête ; « mmc0 » = l'usage normal (l'activité de la carte)
    let t = if on { "timer" } else { "mmc0" };
    let _ = Command::new("sh").arg("-c").arg(format!("echo {t} | sudo tee /sys/class/leds/ACT/trigger >/dev/null 2>&1")).status();
}

fn preparer(racine: &Path) -> Result<usize, String> {
    let k = conf::lire();
    let (ssid, mdp) = k.get("reseau").and_then(|r| Some((r["ssid"].as_str()?.to_string(), r["mdp"].as_str()?.to_string()))).ok_or("pas de Wi-Fi posé : xb makelab reseau")?;
    let ini = format!("[wifi]\nssid={ssid}\nkey_mgmt=WPA\npsk={mdp}\n\n[lan]\ntype=DHCP\n");
    std::fs::write(racine.join("prusa_printer_settings.ini"), ini).map_err(|e| e.to_string())?;
    let mut n = 0;
    for nom in choix() {
        let src = file_dir().join(&nom);
        if src.is_file() && std::fs::copy(&src, racine.join(&nom)).is_ok() {
            n += 1;
        }
    }
    Ok(n)
}

pub fn veille(installer: bool) -> i32 {
    if cfg!(windows) {
        println!("  ◌ la veille des clés : sur le Pi");
        return 1;
    }
    if installer {
        let xb = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "xb".into());
        let Some(h) = std::env::var_os("HOME").map(PathBuf::from) else { return 1 };
        let d = h.join(".config/systemd/user");
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("xb-makelab.service"), format!("[Unit]\nDescription=xb makelab veille (les clés USB des imprimantes)\n\n[Service]\nExecStart={xb} makelab veille\nRestart=always\nRestartSec=5\n\n[Install]\nWantedBy=default.target\n"));
        let bon = ok(Command::new("systemctl").args(["--user", "enable", "--now", "xb-makelab.service"]));
        let _ = ok(Command::new("sudo").args(["loginctl", "enable-linger", &std::env::var("USER").unwrap_or_default()]));
        println!("  {} la veille des clés {}", if bon { term::vert("✓") } else { term::jaune("◇") }, if bon { "tourne, et démarre avec le Pi" } else { "posée ; systemctl --user enable --now xb-makelab" });
        return 0;
    }
    println!("  {} la veille des clés USB : branche une clé ; la LED verte clignote quand elle est prête", term::cyan("◈"));
    let mut faites: Vec<String> = vec![];
    loop {
        let parts = partitions_usb();
        // une clé retirée : on l'oublie (la prochaine fois, elle sera reprise), et la LED revient à la normale
        let avant = faites.len();
        faites.retain(|d| parts.iter().any(|(p, _)| p == d));
        if faites.len() < avant && faites.is_empty() {
            led(false);
        }
        for (dev, monte) in parts {
            if faites.contains(&dev) {
                continue;
            }
            faites.push(dev.clone());
            let (racine, a_demonter) = match monte {
                Some(m) => (PathBuf::from(m), false),
                None => {
                    let m = PathBuf::from("/mnt").join(format!("xb-{}", dev.rsplit('/').next().unwrap_or("cle")));
                    let uid = Command::new("id").arg("-u").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
                    if !(ok(Command::new("sudo").args(["mkdir", "-p"]).arg(&m)) && ok(Command::new("sudo").args(["mount", "-o", &format!("uid={uid}")]).arg(&dev).arg(&m))) {
                        println!("  ✗ {dev} ne se monte pas");
                        continue;
                    }
                    (m, true)
                }
            };
            match preparer(&racine) {
                Ok(n) => {
                    let _ = ok(&mut Command::new("sync"));
                    if a_demonter {
                        let _ = ok(Command::new("sudo").arg("umount").arg(&racine));
                    }
                    println!("  {} {dev} : le Wi-Fi du xion-makelab + {n} pièce(s) ; retire-la, et mets-la dans l'imprimante (Réglages › Réseau › charger depuis l'USB)", term::vert("✓"));
                    crate::historique::ajouter("makelab", &format!("clé {dev} préparée, {n} pièce(s)"));
                    led(true);
                }
                Err(e) => {
                    if a_demonter {
                        let _ = ok(Command::new("sudo").arg("umount").arg(&racine));
                    }
                    println!("  ✗ {dev} : {e}");
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

// (08.12, RS-7 : « j'ai branché le Raspberry Pi en USB-C à l'ordinateur ; je veux que l'ordinateur discute avec le Pi en port série
// directement ; pas besoin d'internet ; plus sécurisé ; on n'a pas besoin d'y accéder depuis partout ») : le Pi 4 se présente au PC comme
// un port série USB (le mode gadget : dwc2 + g_serial), /dev/ttyGS0 chez lui, un COMx chez le PC. Une ligne = une commande xb, la réponse
// finit par la ligne FIN. Seules quelques commandes passent (la liste ci-dessous) : le port série n'est pas un shell.

const FIN: &str = "·fin xb·";
const PERMISES: &[&str] = &["imprimante", "makelab", "version", "papier"];

/// xb makelab gadget : le mode série USB du Pi (config.txt et cmdline.txt, sauvegardés avant), puis un redémarrage.
pub fn gadget() -> i32 {
    if cfg!(windows) {
        println!("  ◌ xb makelab gadget : sur le Pi");
        return 1;
    }
    let boot = if Path::new("/boot/firmware/config.txt").is_file() { PathBuf::from("/boot/firmware") } else { PathBuf::from("/boot") };
    let (cfg, cmd) = (boot.join("config.txt"), boot.join("cmdline.txt"));
    let (Ok(c1), Ok(c2)) = (std::fs::read_to_string(&cfg), std::fs::read_to_string(&cmd)) else {
        println!("  ✗ pas de {} : est-ce bien un Raspberry Pi ?", cfg.display());
        return 1;
    };
    let mut faits = vec![];
    if !c1.lines().any(|l| l.trim().starts_with("dtoverlay=dwc2")) {
        let _ = ok(Command::new("sudo").arg("cp").arg(&cfg).arg(boot.join("config.txt.avant-xb")));
        let n = format!("{}\n[all]\n# xb makelab gadget : le port USB-C du Pi est un port série pour le PC\ndtoverlay=dwc2,dr_mode=peripheral\n", c1.trim_end());
        if ok(Command::new("sudo").args(["sh", "-c"]).arg(format!("cat > {} <<'XB'\n{n}XB", cfg.display()))) {
            faits.push("config.txt (dtoverlay=dwc2)");
        }
    }
    if !c2.contains("g_serial") {
        let _ = ok(Command::new("sudo").arg("cp").arg(&cmd).arg(boot.join("cmdline.txt.avant-xb")));
        let n = c2.trim_end().replace("rootwait", "rootwait modules-load=dwc2,g_serial");
        if n.contains("g_serial") && ok(Command::new("sudo").args(["sh", "-c"]).arg(format!("printf '%s\\n' '{n}' > {}", cmd.display()))) {
            faits.push("cmdline.txt (modules-load=dwc2,g_serial)");
        }
    }
    if faits.is_empty() {
        println!("  ✓ le mode série USB est déjà posé");
    } else {
        println!("  {} posé : {} (les originaux : *.avant-xb)", term::vert("✓"), faits.join(", "));
        println!("    {}", term::pale("redémarre le Pi (sudo reboot), puis : xb makelab serie --installer"));
    }
    println!("    {}", term::pale("alimenté par le PC en USB-C : un Pi 4 tire jusqu'à 3 A ; sans gros périphérique ça passe, sinon un éclair jaune (sous-tension) : un câble court, ou un hub alimenté"));
    0
}

/// Sur le Pi : écouter /dev/ttyGS0, exécuter les commandes permises, rendre la sortie puis FIN.
pub fn serie(installer: bool) -> i32 {
    if installer {
        let xb = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "xb".into());
        let Some(h) = std::env::var_os("HOME").map(PathBuf::from) else { return 1 };
        let d = h.join(".config/systemd/user");
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("xb-makelab-serie.service"), format!("[Unit]\nDescription=xb makelab serie (le PC parle au Pi par l'USB-C)\n\n[Service]\nExecStart={xb} makelab serie\nRestart=always\nRestartSec=3\n\n[Install]\nWantedBy=default.target\n"));
        let bon = ok(Command::new("systemctl").args(["--user", "enable", "--now", "xb-makelab-serie.service"]));
        println!("  {} le port série {}", if bon { term::vert("✓") } else { term::jaune("◇") }, if bon { "écoute, et démarre avec le Pi" } else { "posé ; systemctl --user enable --now xb-makelab-serie" });
        return 0;
    }
    use std::io::{BufRead, Write};
    let port = "/dev/ttyGS0";
    loop {
        let _ = Command::new("stty").args(["-F", port, "115200", "raw", "-echo"]).status();
        let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(port) else {
            std::thread::sleep(std::time::Duration::from_secs(3));
            continue;
        };
        let Ok(mut w) = f.try_clone() else { continue };
        for l in std::io::BufReader::new(f).lines() {
            let Ok(l) = l else { break };
            let mots: Vec<String> = l.split_whitespace().map(String::from).collect();
            let rep = match mots.first() {
                None => continue,
                Some(m) if PERMISES.contains(&m.as_str()) && !(m == "makelab" && mots.get(1).map(|x| x != "file").unwrap_or(true)) => {
                    let exe = std::env::current_exe().unwrap_or_else(|_| "xb".into());
                    match Command::new(exe).args(&mots).env("NO_COLOR", "1").output() {
                        Ok(o) => format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
                        Err(e) => format!("✗ {e}\n"),
                    }
                }
                Some(m) => format!("✗ « {m} » ne passe pas par le port série (permis : {}, makelab file)\n", PERMISES.join(", ")),
            };
            let _ = w.write_all(format!("{rep}{FIN}\n").as_bytes());
            let _ = w.flush();
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// Sur le PC : une commande au Pi par le port série, sa réponse.
pub fn envoyer(port: Option<&str>, args: &[String]) -> i32 {
    let Some(port) = port else {
        println!("  ✗ xb makelab envoyer --port COM5 imprimante   (le port : xb cartes, ou le Gestionnaire de périphériques)");
        return 1;
    };
    if args.is_empty() {
        println!("  ✗ la commande : imprimante, makelab file, version");
        return 1;
    }
    let ligne = args.join(" ");
    let mut tout = String::new();
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(60);
    #[cfg(not(target_os = "linux"))]
    {
        use std::io::{Read, Write};
        let Ok(mut p) = serialport::new(port, 115200).timeout(std::time::Duration::from_millis(200)).open() else {
            println!("  ✗ {port} ne s'ouvre pas (le Pi est-il branché en USB-C, xb makelab gadget fait, redémarré ?)");
            return 1;
        };
        let _ = p.write_all(format!("{ligne}\n").as_bytes());
        let mut b = [0u8; 4096];
        while std::time::Instant::now() < fin && !tout.contains(FIN) {
            if let Ok(n) = p.read(&mut b) {
                tout.push_str(&String::from_utf8_lossy(&b[..n]));
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::io::{Read, Write};
        let _ = Command::new("stty").args(["-F", port, "115200", "raw", "-echo"]).status();
        let Ok(mut f) = std::fs::OpenOptions::new().read(true).write(true).open(port) else {
            println!("  ✗ {port} ne s'ouvre pas");
            return 1;
        };
        let _ = f.write_all(format!("{ligne}\n").as_bytes());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n) = f.read(&mut b) {
                if n == 0 || tx.send(String::from_utf8_lossy(&b[..n]).to_string()).is_err() {
                    break;
                }
            }
        });
        while std::time::Instant::now() < fin && !tout.contains(FIN) {
            if let Ok(t) = rx.recv_timeout(std::time::Duration::from_millis(100)) {
                tout.push_str(&t);
            }
        }
    }
    if !tout.contains(FIN) {
        print!("{tout}");
        println!("  ✗ pas de réponse complète du Pi en 60 s (xb makelab serie tourne-t-il dessus ?)");
        return 1;
    }
    print!("{}", tout.split(FIN).next().unwrap_or(""));
    0
}

/// xb devenir xeroction makelab (08.12, RS-7 : « il faut avoir xb devenir xeroction makelab ») : le palier du MakeLab, pour un PC partagé
/// ou le Pi : connecté, xb à jour, une machine « nexus » (elle ne voit pas les consoles des autres), la veille, xb labo, le parc des
/// imprimantes. AUCUN dépôt : les dépôts privés (le core) ne vont pas sur une machine partagée ; xb build et la forge restent aux xeroctions.
pub fn devenir() -> i32 {
    let exe = std::env::current_exe().unwrap_or_else(|_| "xb".into());
    let xb = |args: &[&str]| Command::new(&exe).args(args).status().map(|s| s.success()).unwrap_or(false);
    println!();
    println!("  {} xb devenir xeroction makelab  (le palier du MakeLab : sans dépôt, sans forge)", term::cyan("◇"));
    let mut etapes: Vec<(&str, bool)> = vec![];
    if !conf::connecte(&conf::lire()) {
        println!("  ▶ 1. connecter cette machine (le compte du MakeLab) …");
        etapes.push(("connectée", xb(&["login"])));
    } else {
        println!("  {} 1. connectée", term::vert("✓"));
        etapes.push(("connectée", true));
    }
    println!("  ▶ 2. xb et xb labo à jour …");
    etapes.push(("à jour", xb(&["maj"])));
    println!("  ▶ 3. une machine nexus (partagée : elle ne voit pas les consoles des autres) …");
    etapes.push(("nexus", xb(&["xion", "confiance", "nexus"])));
    println!("  ▶ 4. la veille (elle s'annonce, on la voit dans le xion) …");
    etapes.push(("veille", xb(&["xion", "veille", "--installer"])));
    println!("  ▶ 5. le VPN du xion (WireGuard : la machine joignable de partout) …");
    etapes.push(("vpn", crate::vpn::entrer(false) == 0));
    println!("  ▶ 6. le parc des imprimantes du MakeLab …");
    etapes.push(("parc", xb(&["imprimante", "parc", "makelab"])));
    if !cfg!(windows) && Path::new("/sys/class/leds/ACT").exists() {
        println!("  ▶ 7. un Raspberry Pi : la veille des clés USB des imprimantes …");
        etapes.push(("clés usb", xb(&["makelab", "veille", "--installer"])));
    }
    println!();
    let rates: Vec<&str> = etapes.iter().filter(|e| !e.1).map(|e| e.0).collect();
    if rates.is_empty() {
        println!("  {} le palier du MakeLab est posé : xb labo (la face ploxions › les imprimantes), xb imprimante", term::vert("✓"));
        0
    } else {
        println!("  {} posé, sauf : {} (relance xb devenir xeroction makelab : ce qui est fait est refait sans risque)", term::jaune("◇"), rates.join(", "));
        1
    }
}
