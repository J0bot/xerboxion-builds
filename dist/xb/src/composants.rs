//! xb installer <composant> (07.12.2026). RS-7 : « soit juste installer xb, soit chaque truc individuellement ; mais le but c'est
//! d'installer xb et d'installer le reste depuis xb directement ».
//!
//! La source unique : le manifeste du labo, /downloads/xb-rust/manifeste.json (le même que lit le catalogue du ploxion installer) :
//!   { "v": 1, "composants": { "<nom>": { "titre", "binaire", "plateformes": { "<os-arch>": { "fichier", "sha256", "taille", "build" } } } } }
//! Chaque binaire est vérifié (sha256) puis posé dans <xerboxion>/natif/bin/ (là où xb labo, xb natif et xb xer les cherchent).

use crate::{conf, term};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;

pub fn plateforme() -> String {
    let os = match std::env::consts::OS { "macos" => "macos", o => o };
    format!("{os}-{}", std::env::consts::ARCH)
}

fn lire(url: &str, max: u64) -> Result<Vec<u8>, String> {
    // Sécu (n1, 07.12) : un binaire ne vient jamais d'une adresse http distante (MITM → code exécuté).
    if !crate::conf::url_sure(url) {
        return Err(format!("{url} : refusé (https obligatoire pour un téléchargement)"));
    }
    // (12.12, docs/RESEAU-QUI-SE-REPARE.md, pas 1) : plus de 600 s d'un bloc ; 8 s pour se connecter, 60 s au plus sans rien recevoir (un
    // gros binaire passe tant que les octets arrivent). Le DNS n'est pas compté par ureq 2 : le manifeste est lu dans un fil borné (plus bas).
    let d = std::time::Duration::from_secs;
    let agent = ureq::AgentBuilder::new().timeout_connect(d(8)).timeout_read(d(60)).timeout_write(d(60)).build();
    let r = agent.get(url).call().map_err(|e| format!("{url} : {e}"))?;
    let mut v = vec![];
    r.into_reader().take(max).read_to_end(&mut v).map_err(|e| e.to_string())?;
    Ok(v)
}

fn fichier_sur(f: &str) -> bool {
    f.starts_with("/downloads/") && !f.contains("..") && !f.contains("//") && !f.contains('@') && !f.contains('\\')
        && f.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
}

fn nom_simple(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn manifeste() -> Result<(String, Value), String> {
    manifeste_de(&conf::url(&conf::lire()))
}

/// (12.12, pas 1) Le manifeste du labo `base`, lu dans un fil attendu 10 s au plus : hors ligne ou sur un partage sans données, le DNS
/// peut ne jamais répondre, et ureq 2 ne le borne pas. Le fil oublié finit seul ; personne ne l'attend.
fn manifeste_de(base: &str) -> Result<(String, Value), String> {
    let base = base.trim_end_matches('/').to_string();
    let url = format!("{base}/downloads/xb-rust/manifeste.json");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(lire(&url, 1 << 20));
    });
    let b = match rx.recv_timeout(std::time::Duration::from_secs(10)) {
        Ok(r) => r?,
        Err(_) => return Err(format!("{} ne répond pas (10 s) : hors ligne ?", base.trim_start_matches("https://"))),
    };
    let v: Value = serde_json::from_slice(&b).map_err(|e| format!("manifeste illisible : {e}"))?;
    Ok((base, v))
}

pub fn liste() -> i32 {
    let (_, m) = match manifeste() {
        Ok(x) => x,
        Err(e) => crate::sortie::stop(&e),
    };
    let p = plateforme();
    println!("  {} ce que xb sait installer ici ({p}) :", term::cyan("⇩"));
    if let Some(Value::Object(c)) = m.get("composants") {
        for (nom, x) in c {
            let ici = x["plateformes"].get(&p).is_some();
            let bin = conf::home().join("natif").join("bin").join(format!("{}{}", x["binaire"].as_str().unwrap_or(nom), std::env::consts::EXE_SUFFIX));
            let etat = if bin.is_file() { term::vert("✓ installé") } else if ici { term::pale("◌ xb installer ") + nom } else { term::pale("— pas encore pour cette machine") };
            println!("    {:<8} {:<34} {}", nom, x["titre"].as_str().unwrap_or(""), etat);
        }
    }
    0
}

pub fn installer(quoi: &str) -> i32 {
    match installer_avec(&conf::url(&conf::lire()), quoi, &mut |l| println!("{l}")) {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(e) => crate::sortie::stop(&e),
    }
}

/// (12.12, docs/RESEAU-QUI-SE-REPARE.md, pas 1) La même chose qu'`installer`, sans jamais fermer le processus : xb labo l'appelait dans
/// un catch_unwind, mais sortie::stop fait un exit, qui ne s'attrape pas ; hors ligne, xb s'arrêtait avant d'ouvrir la fenêtre.
/// Ok : les lignes dites ; Err : pourquoi (le labo injoignable, ou un composant pas posé).
pub fn installer_res(quoi: &str) -> Result<Vec<String>, String> {
    installer_depuis(&conf::url(&conf::lire()), quoi)
}

fn installer_depuis(base: &str, quoi: &str) -> Result<Vec<String>, String> {
    let mut l = vec![];
    match installer_avec(base, quoi, &mut |x| l.push(x)) {
        Ok(true) => Ok(l),
        Ok(false) => Err(l.iter().map(|x| x.trim()).collect::<Vec<_>>().join(" · ")),
        Err(e) => Err(e),
    }
}

/// Le cœur d'`installer` : Err si le manifeste n'est pas lu ; Ok(tout est posé ?) sinon ; chaque ligne passe par `dire`, au fur et à mesure.
fn installer_avec(base: &str, quoi: &str, dire: &mut dyn FnMut(String)) -> Result<bool, String> {
    let (base, m) = manifeste_de(base)?;
    let p = plateforme();
    let noms: Vec<String> = if quoi == "tout" {
        m["composants"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
    } else {
        vec![quoi.to_string()]
    };
    let mut tout_ok = true;
    for nom in noms {
        let Some(x) = m["composants"].get(&nom) else {
            dire(format!("  ✗ {nom} : inconnu (xb installer liste)"));
            tout_ok = false;
            continue;
        };
        let Some(f) = x["plateformes"].get(&p) else {
            dire(format!("  ◇ {nom} : pas encore construit pour {p}"));
            continue;
        };
        let fichier = f["fichier"].as_str().unwrap_or("");
        // Sécu (n1, 07.12) : le manifeste ne choisit ni un autre hôte (« @autre.hote/x ») ni où écrire
        // (« ../../.bashrc ») : fichier sous /downloads/, binaire = un nom simple.
        if !fichier_sur(fichier) {
            dire(format!("  ✗ {nom} : fichier « {fichier} » refusé (il doit être sous /downloads/)"));
            tout_ok = false;
            continue;
        }
        let binaire = x["binaire"].as_str().unwrap_or(&nom).to_string();
        if !nom_simple(&binaire) {
            dire(format!("  ✗ {nom} : nom de binaire « {binaire} » refusé"));
            tout_ok = false;
            continue;
        }
        let attendu = f["sha256"].as_str().unwrap_or("").to_lowercase();
        let bin = conf::home().join("natif").join("bin");
        let _ = std::fs::create_dir_all(&bin);
        let cible = bin.join(format!("{}{}", binaire, std::env::consts::EXE_SUFFIX));
        if std::fs::read(&cible).map(|b| format!("{:x}", Sha256::digest(&b)) == attendu).unwrap_or(false) {
            dire(format!("  ✓ {nom} : déjà à jour ({})", cible.display()));
            continue;
        }
        dire(format!("  ◌ {nom} : {} …", x["titre"].as_str().unwrap_or("")));
        let b = match lire(&format!("{base}{fichier}"), 512 << 20) {
            Ok(b) => b,
            Err(e) => {
                dire(format!("  ✗ {nom} : {e}"));
                tout_ok = false;
                continue;
            }
        };
        if format!("{:x}", Sha256::digest(&b)) != attendu {
            dire(format!("  ✗ {nom} : empreinte fausse, rien n'est posé"));
            tout_ok = false;
            continue;
        }
        if let Err(e) = poser(&cible, &b) {
            dire(format!("  ✗ {nom} : {} : {e}", cible.display()));
            tout_ok = false;
            continue;
        }
        dire(format!("  ✓ {nom} : {} ({}, build {})", cible.display(), &attendu[..16.min(attendu.len())], f["build"].as_str().unwrap_or("?")));
    }
    Ok(tout_ok)
}

/// (12.12, pas 1) Poser un binaire même quand il tourne (xb labo s'ouvre d'abord, sa mise à jour passe ensuite, en fond) : écrit à côté
/// (.neuf), puis mis à la place. Linux : un renommage remplace un exécutable en marche (l'ancien vit jusqu'à sa fin) ; Windows : celui en
/// marche est d'abord renommé en .ancien (c'est permis), un nom libre s'il en reste un d'avant encore ouvert. Pris au prochain lancement.
fn poser(cible: &std::path::Path, b: &[u8]) -> Result<(), String> {
    let neuf = cible.with_extension("neuf");
    std::fs::write(&neuf, b).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&neuf, std::fs::Permissions::from_mode(0o755));
    }
    if cfg!(windows) && cible.is_file() {
        let mut a = cible.with_extension("ancien");
        let _ = std::fs::remove_file(&a);
        let mut n = 1;
        while a.exists() && n < 50 {
            a = cible.with_extension(format!("ancien-{n}"));
            let _ = std::fs::remove_file(&a);
            n += 1;
        }
        let _ = std::fs::rename(cible, &a);
    }
    std::fs::rename(&neuf, cible).map_err(|e| {
        let _ = std::fs::remove_file(&neuf);
        e.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (12.12, pas 1) un labo injoignable (192.0.2.1, une adresse de documentation jamais routée) rend une erreur en moins de 12 s, sans
    /// fermer le processus (sinon le test ne reviendrait pas)
    #[test]
    fn composants_labo_injoignable_rend_une_erreur_sans_exit() {
        let t = std::time::Instant::now();
        let r = installer_depuis("https://192.0.2.1", "labo");
        assert!(r.is_err(), "{r:?}");
        assert!(t.elapsed() < std::time::Duration::from_secs(12), "{:?}", t.elapsed());
    }

    #[test]
    fn composants_poser_remplace_par_a_cote() {
        let d = std::env::temp_dir().join(format!("xb-poser-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let f = d.join("essai");
        std::fs::write(&f, b"avant").unwrap();
        poser(&f, b"apres").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"apres");
        assert!(!f.with_extension("neuf").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
