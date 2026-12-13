//! ◇ xb wsl (12.12.2026). RS-7 : « ajouter une nouvelle VM, une instance Debian 13 ou un autre modèle plus barebones, pour que j'aie un
//! nouveau WSL, mais un WSL xb ». Un WSL à xb seul, à côté des autres :
//!   xb wsl                       les WSL de ce PC, et le WSL xb s'il est là
//!   xb wsl creer [--nom xb]      Debian nue (la plus récente que WSL propose : la 13), le minimum (certificats, curl, git, ssh), un
//!                                utilisateur xb, et le xb Linux vérifié (son empreinte) ; sans le PATH de Windows (les deux xb ne se
//!                                mélangent pas) ; son dossier xerboxion est le sien (~/xerboxion), celui de Windows reste à part
//!   xb wsl ouvrir [--nom xb]     y entrer (wsl -d xb)
//!   xb wsl supprimer --oui       l'effacer, avec tout ce qui est dedans
//! D'abord « wsl --install Debian --name xb » (WSL 2.4 et plus) ; sinon la même image Debian que WSL, importée (wsl --import).
use crate::{conf, term};
use std::process::Command;

const LISTE_WSL: &str = "https://raw.githubusercontent.com/microsoft/WSL/master/distributions/DistributionInfo.json";

/// la sortie de wsl.exe : de l'UTF-16 (sauf avec WSL_UTF8=1) ; les deux se lisent
pub fn texte_wsl(b: &[u8]) -> String {
    let utf16 = b.len() >= 2 && b.iter().skip(1).step_by(2).filter(|x| **x == 0).count() * 2 >= b.len() / 2;
    let t = if utf16 { String::from_utf16_lossy(&b.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(b).to_string() };
    t.replace('\u{feff}', "").replace('\0', "")
}

fn wsl(args: &[&str]) -> Option<(bool, String)> {
    let o = Command::new("wsl.exe").env("WSL_UTF8", "1").args(args).output().ok()?;
    Some((o.status.success(), texte_wsl(&o.stdout) + &texte_wsl(&o.stderr)))
}

/// les noms des WSL installés
pub fn noms(sortie: &str) -> Vec<String> { sortie.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect() }

fn liste() -> Vec<String> { wsl(&["--list", "--quiet"]).map(|(_, t)| noms(&t)).unwrap_or_default() }

/// dans l'index de WSL (le même que wsl --install) : l'adresse de l'image Debian pour cette machine
pub fn image_debian(index: &serde_json::Value, arm: bool) -> Option<(String, String)> {
    let cle = if arm { "Arm64Url" } else { "Amd64Url" };
    let mut pile = vec![index];
    while let Some(v) = pile.pop() {
        match v {
            serde_json::Value::Object(m) => {
                if m.get("Name").and_then(|n| n.as_str()).map(|n| n.eq_ignore_ascii_case("debian")).unwrap_or(false) {
                    if let Some(u) = m.get(cle) { if let Some(url) = u["Url"].as_str() { return Some((url.to_string(), u["Sha256"].as_str().unwrap_or("").trim_start_matches("0x").to_lowercase())); } }
                }
                pile.extend(m.values());
            }
            serde_json::Value::Array(a) => pile.extend(a.iter()),
            _ => {}
        }
    }
    None
}

/// ce qui se fait dans le WSL neuf, en root : le minimum, l'utilisateur xb, wsl.conf, le xb Linux vérifié
pub fn installation(arch: &str) -> String {
    let url = format!("https://labo.j0bot.ch/downloads/xb-rust/xb-linux-{arch}");
    format!(r#"set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends ca-certificates curl git openssh-client >/dev/null
id xb >/dev/null 2>&1 || useradd -m -s /bin/bash xb
printf '[user]\ndefault=xb\n[network]\nhostname=xb\n[interop]\nappendWindowsPath=false\n' > /etc/wsl.conf
curl -fsSL {url} -o /tmp/xb && curl -fsSL {url}.sha256 -o /tmp/xb.sha256
echo "$(cut -d' ' -f1 /tmp/xb.sha256)  /tmp/xb" | sha256sum -c --quiet
install -m 0755 /tmp/xb /usr/local/bin/xb && rm -f /tmp/xb /tmp/xb.sha256
echo xb-pret
"#)
}

fn creer(nom: &str) -> i32 {
    if liste().iter().any(|n| n == nom) { println!("  {} le WSL « {nom} » est déjà là : xb wsl ouvrir", term::vert("✓")); return 0; }
    if wsl(&["--status"]).map(|x| !x.0).unwrap_or(true) {
        println!("  ✗ WSL n'est pas installé : dans un PowerShell administrateur, « wsl --install --no-distribution », redémarre, puis xb wsl creer");
        return 1;
    }
    let arm = std::env::var("PROCESSOR_ARCHITECTURE").map(|a| a.to_uppercase().contains("ARM")).unwrap_or(false);
    println!("  {} un WSL « {nom} » : Debian nue, rien d'autre…", term::cyan("◇"));
    // 1. le chemin de WSL lui-même (2.4 et plus : --name)
    let ok = Command::new("wsl.exe").args(["--install", "Debian", "--name", nom, "--no-launch"]).status().map(|s| s.success()).unwrap_or(false) && liste().iter().any(|n| n == nom);
    if !ok {
        // 2. la même image, importée sous ce nom
        println!("  ◌ ce WSL ne sait pas nommer une installation : j'importe l'image Debian de WSL");
        let index: serde_json::Value = match ureq::get(LISTE_WSL).call().ok().and_then(|r| r.into_string().ok()).and_then(|t| serde_json::from_str(&t).ok()) { Some(v) => v, None => { println!("  ✗ l'index des images de WSL ne répond pas (réseau ?)"); return 1; } };
        let Some((url, empreinte)) = image_debian(&index, arm) else { println!("  ✗ pas d'image Debian dans l'index de WSL"); return 1; };
        let dossier = conf::home().join("wsl").join(nom);
        let _ = std::fs::create_dir_all(&dossier);
        let fichier = conf::home().join("wsl").join("debian.wsl");
        let att = term::Attente::new("je télécharge Debian (≈ 100 Mo)…");
        let r = ureq::get(&url).call().map_err(|e| e.to_string()).and_then(|r| { let mut b = vec![]; std::io::Read::read_to_end(&mut r.into_reader(), &mut b).map_err(|e| e.to_string()).map(|_| b) });
        drop(att);
        let b = match r { Ok(b) => b, Err(e) => { println!("  ✗ le téléchargement : {e}"); return 1; } };
        if !empreinte.is_empty() {
            use sha2::Digest;
            let h: String = sha2::Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
            if h != empreinte { println!("  ✗ l'empreinte de l'image ne correspond pas : rien n'est installé"); return 1; }
        }
        if let Err(e) = std::fs::write(&fichier, &b) { println!("  ✗ {e}"); return 1; }
        let ok = Command::new("wsl.exe").args(["--import", nom]).arg(&dossier).arg(&fichier).args(["--version", "2"]).status().map(|s| s.success()).unwrap_or(false);
        let _ = std::fs::remove_file(&fichier);
        if !ok { println!("  ✗ wsl --import a échoué"); return 1; }
    }
    // 3. le minimum, l'utilisateur xb, le xb Linux
    println!("  ◌ dedans : le minimum, l'utilisateur xb, le xb Linux (son empreinte vérifiée)…");
    let script = installation(if arm { "aarch64" } else { "x86_64" });
    let r = Command::new("wsl.exe").args(["-d", nom, "-u", "root", "--", "sh", "-c", &script]).output();
    let sortie = r.as_ref().map(|o| String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)).unwrap_or_default();
    if !sortie.contains("xb-pret") {
        println!("  ✗ l'installation dedans n'a pas fini :\n{}", sortie.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
        return 1;
    }
    let _ = wsl(&["--terminate", nom]);   // wsl.conf (l'utilisateur, le nom) au prochain démarrage
    println!("  {} le WSL « {nom} » est prêt : xb wsl ouvrir (ou wsl -d {nom}), puis xb login", term::vert("✓"));
    0
}

pub fn lancer(mots: &[String], nom: Option<String>, oui: bool) -> i32 {
    if !cfg!(windows) { println!("  ◌ xb wsl est pour Windows (ici, tu es déjà sous Linux)"); return 1; }
    let nom = nom.unwrap_or_else(|| "xb".into());
    match mots.first().map(|s| s.as_str()).unwrap_or("") {
        "creer" | "créer" | "nouveau" | "installer" => creer(&nom),
        "ouvrir" | "entrer" => Command::new("wsl.exe").args(["-d", &nom]).status().map(|s| s.code().unwrap_or(0)).unwrap_or(1),
        "supprimer" | "effacer" => {
            if !oui { println!("  △ ça efface le WSL « {nom} » et tout ce qui est dedans : xb wsl supprimer --oui"); return 1; }
            match wsl(&["--unregister", &nom]) { Some((true, _)) => { println!("  {} « {nom} » effacé", term::vert("✓")); 0 } Some((_, t)) => { println!("  ✗ {}", t.trim()); 1 } None => 1 }
        }
        _ => {
            let l = liste();
            println!("  {} les WSL de ce PC", term::cyan("◇"));
            if l.is_empty() { println!("    ◌ aucun"); }
            for n in &l { println!("    {} {n}{}", if *n == nom { term::vert("◈") } else { "·".into() }, if *n == nom { "  (le WSL xb)" } else { "" }); }
            if !l.iter().any(|n| *n == nom) { println!("  {}", term::pale("xb wsl creer : un WSL à xb seul (Debian nue)")); }
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_sortie_de_wsl_en_utf16() {
        let t = "Ubuntu\r\nxb\r\n";
        let b: Vec<u8> = t.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(noms(&texte_wsl(&b)), vec!["Ubuntu", "xb"]);
        assert_eq!(noms(&texte_wsl(b"Debian\nxb\n")), vec!["Debian", "xb"]);
    }

    #[test]
    fn l_image_debian_dans_l_index() {
        let index: serde_json::Value = serde_json::from_str(r#"{"ModernDistributions":{"Debian":[{"Name":"Debian","FriendlyName":"Debian GNU/Linux","Default":true,
          "Amd64Url":{"Url":"https://exemple/debian-amd64.wsl","Sha256":"0xABCD"},"Arm64Url":{"Url":"https://exemple/debian-arm64.wsl","Sha256":"0x1234"}}],
          "Ubuntu":[{"Name":"Ubuntu","Amd64Url":{"Url":"https://exemple/ubuntu.wsl"}}]}}"#).unwrap();
        assert_eq!(image_debian(&index, false), Some(("https://exemple/debian-amd64.wsl".into(), "abcd".into())));
        assert_eq!(image_debian(&index, true).unwrap().0, "https://exemple/debian-arm64.wsl");
    }

    #[test]
    fn l_installation_dedans() {
        let s = installation("x86_64");
        assert!(s.contains("--no-install-recommends ca-certificates curl git openssh-client"));
        assert!(s.contains("appendWindowsPath=false") && s.contains("default=xb"));
        assert!(s.contains("downloads/xb-rust/xb-linux-x86_64.sha256") && s.contains("sha256sum -c"));
    }
}
