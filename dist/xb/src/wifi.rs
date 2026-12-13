//! xb wifi (10.12.2026). RS-7 : « dehors, le xion sera connecté au partage de connexion de mon téléphone xion-1 : xb wifi add "xion-1" "mdp" ».
//! Un réseau Wi-Fi gardé sur cet appareil, qui s'y connecte seul dès qu'il le voit. Le mot de passe n'est jamais affiché ni écrit par xb ;
//! sans lui sur la ligne, xb le demande (sans écho : il ne reste pas dans l'historique du terminal).
//!   xb wifi                         les réseaux gardés, et ceux qu'on voit
//!   xb wifi add <ssid> [mdp] [--priorite 5]
//!   xb wifi rm <ssid>
use std::process::Command;

fn nmcli(args: &[&str]) -> Option<String> {
    let o = Command::new("nmcli").args(args).output().ok()?;
    if o.status.success() { return Some(String::from_utf8_lossy(&o.stdout).to_string()); }
    let o = Command::new("sudo").arg("nmcli").args(args).output().ok()?;   // à distance (ssh), NetworkManager demande souvent les droits
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}

fn ajouter(ssid: &str, mdp: &str, prio: i32) -> bool {
    if cfg!(windows) {
        let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        let xml = format!(r#"<?xml version="1.0"?><WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>{0}</name><SSIDConfig><SSID><name>{0}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>WPA2PSK</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{1}</keyMaterial></sharedKey></security></MSM></WLANProfile>"#, x(ssid), x(mdp));
        let f = std::env::temp_dir().join(format!("xb-wifi-{}.xml", std::process::id()));
        if std::fs::write(&f, xml).is_err() { return false; }
        let ok = Command::new("netsh").args(["wlan", "add", "profile", &format!("filename={}", f.display()), "user=current"]).output().map(|o| o.status.success()).unwrap_or(false);
        let _ = std::fs::remove_file(&f);   // le mot de passe ne reste pas sur le disque
        return ok;
    }
    let p = prio.to_string();
    let existe = nmcli(&["-t", "-f", "NAME", "connection", "show"]).map(|t| t.lines().any(|l| l == ssid)).unwrap_or(false);
    if existe {
        nmcli(&["connection", "modify", ssid, "802-11-wireless.ssid", ssid, "wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.psk", mdp, "connection.autoconnect", "yes", "connection.autoconnect-priority", &p]).is_some()
    } else {
        nmcli(&["connection", "add", "type", "wifi", "con-name", ssid, "ifname", "*", "ssid", ssid, "wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.psk", mdp, "connection.autoconnect", "yes", "connection.autoconnect-priority", &p]).is_some()
    }
}

pub fn lancer(args: &[String], prio: Option<i32>) -> i32 {
    match args.first().map(|s| s.as_str()) {
        Some("add" | "ajouter") => {
            let Some(ssid) = args.get(1) else { println!("  xb wifi add <ssid> [mdp]"); return 2 };
            let mdp = match args.get(2) { Some(m) => m.clone(), None => rpassword::prompt_password(format!("  le mot de passe de « {ssid} » : ")).unwrap_or_default() };
            if mdp.len() < 8 { println!("  ✗ un mot de passe WPA a au moins 8 caractères"); return 2; }
            if ajouter(ssid, &mdp, prio.unwrap_or(5)) { println!("  ✓ « {ssid} » gardé : cet appareil s'y connecte seul dès qu'il le voit (priorité {})", prio.unwrap_or(5)); 0 }
            else { println!("  ✗ « {ssid} » n'a pas pu être gardé (NetworkManager actif ? sudo ?)"); 1 }
        }
        Some("rm" | "retirer") => {
            let Some(ssid) = args.get(1) else { println!("  xb wifi rm <ssid>"); return 2 };
            let ok = if cfg!(windows) { Command::new("netsh").args(["wlan", "delete", "profile", &format!("name={ssid}")]).status().map(|s| s.success()).unwrap_or(false) } else { nmcli(&["connection", "delete", ssid]).is_some() };
            println!("  {} « {ssid} »", if ok { "✓ oublié :" } else { "✗ pas trouvé :" }); if ok { 0 } else { 1 }
        }
        // (10.12, RS-7 « il faut broadcast le mot de passe de mon wifi xion-1 ») : un réseau déjà gardé ICI est publié à tes appareils (le
        // maillage du labo : chaque agent Linux l'ajoute, priorité basse). Le mot de passe est lu dans NetworkManager et part par le jeton de
        // l'appareil : il n'est ni tapé, ni affiché, ni écrit ailleurs. (◇ un appareil publie un réseau à la fois : le sien est remplacé.)
        Some("partager" | "share" | "broadcast") => {
            let Some(ssid) = args.get(1) else { println!("  xb wifi partager <ssid>   (un réseau déjà gardé ici)"); return 2 };
            if cfg!(windows) { println!("  ◌ sous Windows : depuis un Pi ou un Linux qui connaît « {ssid} »"); return 1; }
            let mdp = nmcli(&["-s", "-g", "802-11-wireless-security.psk", "connection", "show", ssid]).map(|s| s.trim().to_string()).unwrap_or_default();
            if mdp.len() < 8 { println!("  ✗ « {ssid} » n'est pas gardé ici avec un mot de passe (xb wifi liste)"); return 1; }
            let k = crate::conf::lire();
            let (Some(url), Some(jeton)) = (crate::conf::chaine(&k, "url").map(String::from), crate::conf::chaine(&k, "jeton").map(String::from)) else { println!("  ✗ cet appareil n'a pas de jeton (xb init)"); return 1 };
            let corps = serde_json::json!({ "ssid": ssid, "mdp": mdp });
            match crate::connexion::agent_jeton(10).post(&format!("{}/xb/appareil/reseau", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").set("Content-Type", "application/json").send_string(&corps.to_string()) {
                Ok(_) => { println!("  ✓ « {ssid} » publié : tes appareils (leurs agents) le gardent et s'y connectent dès qu'il est à portée"); 0 }
                Err(e) => { println!("  ✗ le labo a refusé : {e}"); 1 }
            }
        }
        None | Some("liste") => {
            if cfg!(windows) { let _ = Command::new("netsh").args(["wlan", "show", "profiles"]).status(); return 0; }
            println!("  ◇ gardés");
            for l in nmcli(&["-t", "-f", "NAME,TYPE,AUTOCONNECT-PRIORITY,ACTIVE", "connection", "show"]).unwrap_or_default().lines() {
                let c: Vec<&str> = l.split(':').collect();
                if c.len() >= 4 && c[1].contains("wireless") { println!("    {} {:<24} priorité {}", if c[3] == "yes" { "●" } else { "◌" }, c[0], c[2]); }
            }
            println!("  ◇ visibles");
            for l in nmcli(&["-t", "-f", "SSID,SIGNAL", "device", "wifi", "list"]).unwrap_or_default().lines().take(12) {
                if let Some((s, q)) = l.rsplit_once(':') { if !s.is_empty() { println!("    {s:<24} {q} %"); } }
            }
            0
        }
        _ => { println!("  xb wifi · xb wifi add <ssid> [mdp] · xb wifi rm <ssid>"); 2 }
    }
}
