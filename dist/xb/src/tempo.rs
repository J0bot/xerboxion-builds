//! Le mode xeroction temporaire, par la clé USB (07.12.2026). RS-7, sur l'ordi du MakeLab : « il faut le mode xeroction temporaire : je mets
//! juste la clé USB sur un appareil avec xb ; je n'ai pas envie de pouvoir me connecter sur xb sans être sûr que je peux me déconnecter
//! facilement ».
//!
//!   xb usb xeroction poser [--cle E:\]   (sur TON ordi, connecté) : un jeton propre à la clé (« ⊟ clé USB », révocable dans /px/jetons),
//!                                        chiffré pour ta clé GPG, posé sur la clé : <clé>/xerboxion/xeroction.gpg. Jamais en clair.
//!   xb xeroction temporaire              (sur un autre appareil) : la clé branchée, gpg déchiffre avec la clé privée de la clé USB
//!                                        (<clé>/gnupg) ; c'est gpg qui demande ta phrase de passe, xb ne la voit jamais.
//!   xb xeroction sortir                  te déconnecter tout de suite (le jeton quitte cet appareil ; celui d'avant revient)
//!
//! Et sans rien faire : la clé retirée, la prochaine commande xb te déconnecte ; au bout de 12 h aussi.

use crate::{conf, term};
use serde_json::Value;
use std::path::PathBuf;

const DUREE_MAX: i64 = 12 * 3600;

fn maintenant() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn fichier_sur(cle: &std::path::Path) -> PathBuf {
    cle.join("xerboxion").join("xeroction.gpg")
}

fn trouver_cle(cle: Option<&str>) -> Option<PathBuf> {
    match cle {
        Some(c) => Some(PathBuf::from(c)),
        None => crate::usb::cles().into_iter().next(),
    }
}

/// xb usb xeroction poser : sur ton ordi, connecté, avec ta clé GPG posée (xb xion cle).
pub fn poser(cle: Option<&str>) -> i32 {
    let k = conf::lire();
    let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else {
        println!("  ✗ cet appareil n'est pas connecté (xb login) : c'est lui qui fabrique le jeton de la clé");
        return 1;
    };
    if conf::chaine(&k, "temporaire_cle").is_some() {
        println!("  ✗ tu es ici en mode temporaire : pose la clé depuis ton ordi à toi");
        return 1;
    }
    let Some(fpr) = conf::chaine(&k, "xion_gpg").map(String::from) else {
        println!("  ✗ pas de clé GPG posée : xb xion cle <ta-clé-publique.asc> (la publique, exportée de ta clé USB)");
        return 1;
    };
    let Some(c) = trouver_cle(cle) else {
        println!("  ✗ pas de clé USB xerboxion branchée (une clé avec un dossier « xerboxion » à sa racine ; ou --cle E:\\)");
        return 1;
    };
    if !c.join("gnupg").is_dir() {
        println!("  {} {} n'a pas de dossier gnupg : la clé privée doit y être pour déchiffrer ailleurs (gpg --homedir {}\\gnupg …)", term::jaune("◇"), c.display(), c.display());
    }
    let r = crate::connexion::agent_jeton(15)
        .post(&format!("{}/xb/appareil/jeton-enfant", url.trim_end_matches('/')))
        .set("X-Xer-Jeton", &jeton)
        .set("Accept", "application/json")
        .set("Content-Type", "application/json")
        .send_string(&serde_json::json!({ "nom": "clé USB" }).to_string());
    let j: Value = match r.ok().and_then(|r| r.into_string().ok()).and_then(|t| serde_json::from_str(&t).ok()) {
        Some(j) => j,
        None => {
            println!("  ✗ le labo n'a pas donné de jeton pour la clé");
            return 1;
        }
    };
    let Some(nouveau) = j["jeton"].as_str() else {
        println!("  ✗ le labo n'a pas donné de jeton : {}", j["erreur"].as_str().unwrap_or("?"));
        return 1;
    };
    let contenu = serde_json::json!({ "url": url, "jeton": nouveau, "id": j["id"], "pose": maintenant() }).to_string();
    let sortie = fichier_sur(&c);
    let _ = std::fs::create_dir_all(sortie.parent().unwrap());
    // chiffré pour ta clé (la publique suffit) ; le jeton passe par l'entrée de gpg, jamais par un fichier en clair
    let enfant = crate::gpg::cmd()
        .args(["--batch", "--yes", "--quiet", "--trust-model", "always", "--encrypt", "--recipient", &fpr, "--output"])
        .arg(&sortie)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let ok = match enfant {
        Ok(mut e) => {
            if let Some(mut i) = e.stdin.take() {
                use std::io::Write;
                let _ = i.write_all(contenu.as_bytes());
            }
            e.wait().map(|s| s.success()).unwrap_or(false)
        }
        Err(_) => false,
    };
    if !ok {
        let _ = std::fs::remove_file(&sortie);
        println!("  ✗ gpg n'a pas chiffré (xb gpg ; ta clé publique est-elle posée ?)");
        return 1;
    }
    println!("  {} la clé {} porte ton mode xeroction : {}", term::vert("✓"), c.display(), sortie.display());
    println!("    {}", term::pale("sur un autre appareil : la clé branchée, xb xeroction temporaire ; retirer la clé te déconnecte ; le jeton « ⊟ clé USB » se révoque dans /px/jetons"));
    0
}

/// xb xeroction temporaire : te connecter ici le temps que la clé est branchée.
pub fn entrer(cle: Option<&str>) -> i32 {
    let Some(c) = trouver_cle(cle) else {
        println!("  ✗ pas de clé USB xerboxion branchée");
        return 1;
    };
    let f = fichier_sur(&c);
    if !f.is_file() {
        println!("  ✗ {} ne porte pas de mode xeroction : sur ton ordi, xb usb xeroction poser", c.display());
        return 1;
    }
    let mut args: Vec<std::ffi::OsString> = vec![];
    if c.join("gnupg").is_dir() {
        args.push("--homedir".into());
        args.push(c.join("gnupg").into_os_string());
    }
    // pas --batch : gpg doit pouvoir demander ta phrase de passe (pinentry) ; xb ne la voit jamais
    args.extend(["--quiet".into(), "--decrypt".into(), f.clone().into_os_string()]);
    let refs: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
    println!("  ◌ gpg déchiffre avec la clé privée de {} (il peut demander ta phrase de passe)…", c.display());
    let Some((true, o)) = crate::gpg::sortie(&refs) else {
        println!("  ✗ gpg n'a pas déchiffré (la phrase de passe ? la clé privée dans {}\\gnupg ?)", c.display());
        return 1;
    };
    let j: Value = serde_json::from_slice(&o).unwrap_or(Value::Null);
    let (Some(url), Some(jeton)) = (j["url"].as_str(), j["jeton"].as_str()) else {
        println!("  ✗ le fichier de la clé est illisible");
        return 1;
    };
    let mut k = conf::lire();
    if conf::chaine(&k, "temporaire_cle").is_none() {
        // ce qui était là avant (un autre compte, rien) revient à la sortie
        k.insert("temporaire_avant".into(), serde_json::json!({ "url": k.get("url").cloned().unwrap_or(Value::Null), "jeton": k.get("jeton").cloned().unwrap_or(Value::Null) }));
    }
    k.insert("url".into(), Value::String(url.to_string()));
    k.insert("jeton".into(), Value::String(jeton.to_string()));
    k.insert("temporaire_cle".into(), Value::String(f.display().to_string()));
    k.insert("temporaire_depuis".into(), Value::from(maintenant()));
    if conf::ecrire(&k).is_err() {
        println!("  ✗ la config de xb ne s'écrit pas");
        return 1;
    }
    println!("  {} xeroction ici, le temps que la clé est branchée (12 h au plus)", term::vert("◈"));
    println!("    {}", term::pale("retirer la clé, ou xb xeroction sortir : déconnecté, le jeton quitte cet appareil"));
    0
}

/// xb xeroction sortir : le jeton de la clé quitte cet appareil ; ce qui était là avant revient.
pub fn sortir(pourquoi: &str) -> i32 {
    let mut k = conf::lire();
    if conf::chaine(&k, "temporaire_cle").is_none() {
        println!("  ◌ pas de mode temporaire ici");
        return 0;
    }
    let avant = k.remove("temporaire_avant").unwrap_or(Value::Null);
    for c in ["url", "jeton"] {
        match avant.get(c).filter(|v| !v.is_null()) {
            Some(v) => {
                k.insert(c.into(), v.clone());
            }
            None => {
                k.remove(c);
            }
        }
    }
    k.remove("temporaire_cle");
    k.remove("temporaire_depuis");
    let _ = conf::ecrire(&k);
    println!("  {} {pourquoi} : mode xeroction temporaire fermé, le jeton a quitté cet appareil", term::jaune("◇"));
    0
}

/// À chaque commande : la clé est-elle toujours là ? (et pas plus de 12 h)
pub fn verifier() {
    let k = conf::lire();
    let Some(f) = conf::chaine(&k, "temporaire_cle").map(String::from) else { return };
    let depuis = k.get("temporaire_depuis").and_then(|v| v.as_i64()).unwrap_or(0);
    if f != "qr" && !std::path::Path::new(&f).is_file() {
        sortir("la clé USB est partie");
    } else if maintenant() - depuis > DUREE_MAX {
        sortir("12 h sont passées");
    }
}

/// (07.12, RS-7 : « xb login temp, avec le code QR xeroction ») : avant la connexion par QR, garder ce qui était là ;
/// après, marquer la session temporaire (12 h au plus, xb deco la ferme).
pub fn login_temp_avant() {
    let mut k = conf::lire();
    if conf::chaine(&k, "temporaire_cle").is_none() {
        k.insert("temporaire_avant".into(), serde_json::json!({ "url": k.get("url").cloned().unwrap_or(Value::Null), "jeton": k.get("jeton").cloned().unwrap_or(Value::Null) }));
        let _ = conf::ecrire(&k);
    }
}

pub fn login_temp_apres(ok: bool) {
    let mut k = conf::lire();
    if !ok {
        k.remove("temporaire_avant");
        let _ = conf::ecrire(&k);
        return;
    }
    k.insert("temporaire_cle".into(), Value::String("qr".into()));
    k.insert("temporaire_depuis".into(), Value::from(maintenant()));
    let _ = conf::ecrire(&k);
    println!("  {} session temporaire : 12 h au plus ; xb deco pour te déconnecter tout de suite (le jeton quitte cet appareil)", term::vert("◈"));
}

/// xb deco / xb logout (07.12, RS-7 sur l'ordi du MakeLab : « je dois pouvoir faire xb logout ou xb deco pour rejeter les jetons que j'ai
/// mis : je veux me déconnecter du mode xeroction sur cet ordi ») : le mode temporaire s'il y en a un ; sinon TOUS les jetons de cette
/// machine quittent la config (le compte, coord, le moteur), et xb labo, qui les garde en mémoire, est fermé.
pub fn deco() -> i32 {
    let k = conf::lire();
    if conf::chaine(&k, "temporaire_cle").is_some() {
        sortir("à ta demande");
    }
    let mut k = conf::lire();
    let mut partis = vec![];
    for c in ["jeton", "coord", "moteur", "chaoxion", "temporaire_avant", "temporaire_cle", "temporaire_depuis"] {
        if k.remove(c).is_some() && !c.starts_with("temporaire") {
            partis.push(c);
        }
    }
    if conf::ecrire(&k).is_err() {
        println!("  ✗ la config de xb ne s'écrit pas : {}", conf::fichier().display());
        return 1;
    }
    // xb labo garde ses jetons en mémoire : on le ferme
    let _ = if cfg!(windows) {
        std::process::Command::new("taskkill").args(["/IM", "xer-natif.exe", "/F"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status()
    } else {
        std::process::Command::new("pkill").args(["-x", "xer-natif"]).status()
    };
    if partis.is_empty() {
        println!("  ◌ aucun jeton sur cette machine : déjà déconnecté");
    } else {
        println!("  {} déconnecté : {} ont quitté cette machine ; xb labo est fermé", term::vert("✓"), partis.join(", "));
    }
    println!("    {}", term::pale("pour les rendre inutilisables aussi côté labo (si quelqu'un les a copiés) : /px/jetons, depuis ton téléphone, « révoquer »"));
    0
}
