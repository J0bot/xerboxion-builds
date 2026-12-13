//! xb reseau dns · xb reseau mdp (07.12.2026). RS-7, au réseau de la HEIG : « les appareils branchés sur le partage de mon PC doivent avoir
//! le DNS 10.193.64.16, c'est ce serveur DNS qui marche ; et le mot de passe du hotspot, je dois pouvoir le retrouver avec xb ».
//!   xb reseau dns heig | <ip> | auto    le DNS de la connexion active (heig = 10.193.64.16, puis 1.1.1.1 en secours) ; auto : celui du réseau
//!   xb reseau mdp                       le nom et le mot de passe du partage de connexion de cette machine (xb reseau le crée)
//! Le reste de xb reseau (lancer, arrêter le partage) : le xb JS.

use crate::{conf, term};
use std::process::Command;

pub fn mdp() -> i32 {
    let k = conf::lire();
    match k.get("reseau").and_then(|r| Some((r["ssid"].as_str()?.to_string(), r["mdp"].as_str()?.to_string()))) {
        Some((s, m)) => {
            println!("  {} le partage de connexion de cette machine : {}  mot de passe : {}", term::vert("◈"), term::gras(&s), term::gras(&m));
            if let Some(q) = crate::qr::faire(&format!("WIFI:T:WPA;S:{s};P:{m};;")) {
                for l in crate::qr::lignes(&q) {
                    println!("    {l}");
                }
                println!("    {}", term::pale("le QR : un téléphone le scanne et rejoint le réseau"));
            }
            0
        }
        None => {
            println!("  ◌ pas de partage de connexion créé par xb sur cette machine : xb reseau (il le crée et le retient)");
            1
        }
    }
}

pub fn dns(quoi: Option<&str>) -> i32 {
    let serveurs: Option<Vec<String>> = match quoi.unwrap_or("") {
        "" => {
            println!("  xb reseau dns heig | <ip> | auto   (heig = 10.193.64.16, le DNS qui marche sur le réseau de la HEIG)");
            return 1;
        }
        "auto" => None,
        "heig" => Some(vec!["10.193.64.16".into(), "1.1.1.1".into()]),
        ip => Some(vec![ip.to_string(), "1.1.1.1".into()]),
    };
    if cfg!(windows) {
        // l'interface Wi-Fi (le nom varie : Wi-Fi, WLAN) ; netsh demande PowerShell en administrateur
        let ps = match &serveurs {
            Some(s) => format!("Get-NetAdapter -Physical | Where-Object {{ $_.Status -eq 'Up' }} | ForEach-Object {{ Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ServerAddresses ('{}') }}", s.join("','")),
            None => "Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ResetServerAddresses }".to_string(),
        };
        let ok = Command::new("powershell").args(["-NoProfile", "-Command", &ps]).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            println!("  {} DNS : {}", term::vert("✓"), serveurs.map(|s| s.join(", ")).unwrap_or_else(|| "celui du réseau".into()));
            0
        } else {
            println!("  ✗ Windows refuse : relance dans un PowerShell en administrateur");
            1
        }
    } else {
        // NetworkManager : la connexion active (Wi-Fi d'abord)
        let o = Command::new("nmcli").args(["-t", "-f", "NAME,TYPE", "connection", "show", "--active"]).output();
        let t = o.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        let nom = t.lines().find(|l| l.contains("wireless")).or_else(|| t.lines().find(|l| l.contains("ethernet"))).and_then(|l| l.rsplitn(2, ':').nth(1)).map(String::from);
        let Some(nom) = nom else {
            println!("  ✗ pas de connexion active (NetworkManager) : nmcli connection show --active");
            return 1;
        };
        let (dns, ignorer) = match &serveurs {
            Some(s) => (s.join(" "), "yes"),
            None => (String::new(), "no"),
        };
        let essai = |sudo: bool| {
            let mut c = if sudo { let mut c = Command::new("sudo"); c.arg("nmcli"); c } else { Command::new("nmcli") };
            c.args(["connection", "modify", &nom, "ipv4.dns", &dns, "ipv4.ignore-auto-dns", ignorer]).status().map(|s| s.success()).unwrap_or(false)
                && { let mut u = if sudo { let mut u = Command::new("sudo"); u.arg("nmcli"); u } else { Command::new("nmcli") }; u.args(["connection", "up", &nom]).status().map(|s| s.success()).unwrap_or(false) }
        };
        let ok = essai(false) || essai(true);
        if ok {
            println!("  {} DNS de « {nom} » : {}", term::vert("✓"), serveurs.map(|s| s.join(", ")).unwrap_or_else(|| "celui du réseau".into()));
            println!("    {}", term::pale("vérifier : getent hosts labo.j0bot.ch"));
            0
        } else {
            println!("  ✗ nmcli a refusé (les droits ?) : sudo nmcli connection modify \"{nom}\" ipv4.dns \"{dns}\" ipv4.ignore-auto-dns {ignorer}");
            1
        }
    }
}
