//! L'historique du xion, chiffré (07.12.2026). RS-7 : « il faut garder l'historique de xion, le répliquer en crypté, et que je sois le seul,
//! en mode xeroction, à pouvoir y accéder ; mon bion gpg, c'est ma clé USB, on va l'utiliser pour ça ».
//!
//! Chaque chose que fait le xion (ce qui part dans les consoles tmux, le core lancé ou arrêté) devient une entrée chiffrée pour SA clé
//! PUBLIQUE GPG : <xerboxion>/xion/historique/<instant>.gpg. Rien n'est jamais écrit en clair ; xb n'a jamais besoin de la clé privée (elle
//! reste sur la clé USB) : il ne peut qu'écrire, jamais relire. Ces fichiers se copient partout (une autre machine, un boxion, la clé) sans
//! rien révéler. Sans clé posée, rien n'est gardé (et xb le dit).
//!
//!   xb xion cle <clé-publique.asc>      pose la clé (importée dans gpg ; l'empreinte va dans la config de xb)
//!   xb xion historique                  combien d'entrées, où, pour quelle clé
//!   xb xion historique lire             les déchiffre (gpg demande la clé privée : ta clé USB branchée)
//!   xb xion historique copier <dossier> les copie (chiffrées) ailleurs : la clé USB, un autre disque

use crate::{conf, term};
use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;

fn dossier() -> PathBuf {
    conf::home().join("xion").join("historique")
}

fn empreinte() -> Option<String> {
    conf::chaine(&conf::lire(), "xion_gpg").map(String::from)
}

/// Ajoute une entrée (chiffrée). Silencieux si tout va bien ; dit une fois pourquoi rien n'est gardé.
pub fn ajouter(quoi: &str, texte: &str) {
    let Some(fpr) = empreinte() else {
        // le rappel : une fois par jour, pas à chaque envoi
        let f = conf::home().join("etat").join("rappel-cle");
        let vieux = std::fs::metadata(&f).and_then(|m| m.modified()).map(|t| t.elapsed().map(|d| d.as_secs() > 86400).unwrap_or(true)).unwrap_or(true);
        if vieux {
            eprintln!("  {}", term::pale("◌ historique du xion non gardé : pose ta clé publique (xb xion cle <fichier.asc>) ; rappel une fois par jour"));
            let _ = std::fs::create_dir_all(f.parent().unwrap());
            let _ = std::fs::write(&f, "");
        }
        return;
    };
    let d = dossier();
    if std::fs::create_dir_all(&d).is_err() {
        return;
    }
    let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|x| x.as_nanos()).unwrap_or(0);
    let entree = serde_json::json!({"t": conf::maintenant(), "machine": machine(), "quoi": quoi, "texte": texte}).to_string();
    let sortie = d.join(format!("{maintenant}.gpg"));
    let enfant = crate::gpg::cmd().args(["--batch", "--yes", "--quiet", "--trust-model", "always", "--encrypt", "--recipient", &fpr, "--output"]).arg(&sortie).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let ok = match enfant {
        Ok(mut e) => {
            if let Some(mut i) = e.stdin.take() {
                let _ = i.write_all(entree.as_bytes());
            }
            e.wait().map(|s| s.success()).unwrap_or(false)
        }
        Err(_) => false,
    };
    if !ok {
        let _ = std::fs::remove_file(&sortie);
        eprintln!("  {}", term::jaune("◇ historique du xion : gpg n'a pas chiffré (gpg installé ? la clé posée ?) ; rien n'est gardé en clair"));
    }
}

fn machine() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_default()
}

pub fn cle(fichier: Option<&str>) -> i32 {
    let Some(f) = fichier else {
        match empreinte() {
            Some(e) => println!("  {} la clé de l'historique : {e}", term::vert("●")),
            None => println!("  ◌ pas de clé : xb xion cle <ta-clé-publique.asc> (exportée de ta clé USB : gpg --export --armor <toi>)"),
        }
        return 0;
    };
    if !std::path::Path::new(f).is_file() {
        println!("  ✗ {f} n'existe pas (exporte-la d'abord : gpg --homedir E:\\gnupg --export --armor RS-7 --output E:\\ma-cle.asc)");
        return 1;
    }
    // (07.12) PowerShell écrit « > » en UTF-16 : gpg ne le lit pas. On ramène le fichier en UTF-8 (une copie, à côté de la config).
    let brut = std::fs::read(f).unwrap_or_default();
    let utf8 = if brut.starts_with(&[0xFF, 0xFE]) || brut.starts_with(&[0xFE, 0xFF]) {
        let le = brut[0] == 0xFF;
        let u: Vec<u16> = brut[2..].chunks(2).map(|c| if le { u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)]) } else { u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]) }).collect();
        Some(String::from_utf16_lossy(&u).into_bytes())
    } else if brut.starts_with(&[0xEF, 0xBB, 0xBF]) {
        Some(brut[3..].to_vec())
    } else {
        None
    };
    let copie;
    let f: &str = match utf8 {
        Some(b) => {
            copie = conf::home().join("etat").join("cle-publique.asc");
            let _ = std::fs::create_dir_all(copie.parent().unwrap());
            if std::fs::write(&copie, b).is_err() {
                println!("  ✗ {} ne s'écrit pas", copie.display());
                return 1;
            }
            copie.to_str().unwrap_or(f)
        }
        None => f,
    };
    // l'empreinte de la clé du fichier, sans rien importer d'abord
    // (07.12) la sortie va dans un FICHIER, jamais dans un tuyau : au premier lancement, gpg démarre son agent (keyboxd, gpg-agent) qui
    // hérite du tuyau et ne le ferme jamais ; .output() attendait alors pour toujours (« ça crashe » sur Windows, juste après l'installation).
    let sortie = conf::home().join("etat").join("gpg-cle.txt");
    let _ = std::fs::create_dir_all(sortie.parent().unwrap());
    let attente = term::Attente::new("je lis ta clé (gpg)");
    let st = std::fs::File::create(&sortie).ok().and_then(|fic| crate::gpg::cmd().args(["--batch", "--with-colons", "--import-options", "show-only", "--import", f]).stdin(Stdio::null()).stdout(fic).stderr(Stdio::null()).status().ok());
    drop(attente);
    if st.is_none() {
        println!("  ✗ gpg n'est pas là : installe-le (xb gpg)");
        return 1;
    }
    let texte = std::fs::read_to_string(&sortie).unwrap_or_default();
    let _ = std::fs::remove_file(&sortie);
    if texte.lines().any(|l| l.starts_with("sec:")) {
        println!("  ✗ ce fichier contient une clé PRIVÉE : xb ne veut que la publique (gpg --export --armor), la privée reste sur ta clé USB");
        return 1;
    }
    let Some(fpr) = texte.lines().find(|l| l.starts_with("fpr:")).and_then(|l| l.split(':').nth(9)).map(String::from) else {
        println!("  ✗ aucune clé publique lisible dans {f}");
        return 1;
    };
    let ok = crate::gpg::cmd().args(["--batch", "--quiet", "--import", f]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        println!("  ✗ gpg n'a pas importé la clé");
        return 1;
    }
    let mut k = conf::lire();
    k.insert("xion_gpg".into(), Value::String(fpr.clone()));
    if conf::ecrire(&k).is_err() {
        println!("  ✗ la config de xb ne s'écrit pas");
        return 1;
    }
    println!("  {} l'historique du xion sera chiffré pour {fpr} : seule ta clé privée (ta clé USB) le relit", term::vert("✓"));
    0
}

fn entrees() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dossier()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "gpg").unwrap_or(false)).collect();
    v.sort();
    v
}

pub fn lancer(args: &[String]) -> i32 {
    match args.first().map(|s| s.as_str()) {
        None => {
            let v = entrees();
            println!("  ⧗ {} entrées chiffrées dans {}", v.len(), dossier().display());
            println!("    {}", match empreinte() { Some(e) => format!("pour la clé {e} (seule ta clé USB les relit : xb xion historique lire)"), None => "pas de clé posée : rien n'est gardé (xb xion cle <fichier.asc>)".into() });
            0
        }
        Some("lire") => {
            for p in entrees() {
                match crate::gpg::sortie(&["--batch".as_ref(), "--quiet".as_ref(), "--decrypt".as_ref(), p.as_os_str()]) {
                    Some((true, o)) => {
                        let j: Value = serde_json::from_slice(&o).unwrap_or(Value::Null);
                        println!("  {} {} · {} · {}", j["t"].as_str().unwrap_or(""), j["machine"].as_str().unwrap_or(""), j["quoi"].as_str().unwrap_or(""), j["texte"].as_str().unwrap_or(""));
                    }
                    _ => {
                        println!("  ✗ {} : illisible ici (ta clé USB est-elle branchée ?)", p.display());
                        return 1;
                    }
                }
            }
            0
        }
        Some("copier") => {
            let Some(dest) = args.get(1) else {
                println!("  ✗ xb xion historique copier <dossier>");
                return 1;
            };
            let d = PathBuf::from(dest).join("xion-historique");
            if std::fs::create_dir_all(&d).is_err() {
                println!("  ✗ {} ne s'écrit pas", d.display());
                return 1;
            }
            let mut n = 0;
            for p in entrees() {
                let cible = d.join(p.file_name().unwrap());
                if !cible.exists() && std::fs::copy(&p, &cible).is_ok() {
                    n += 1;
                }
            }
            println!("  {} {n} entrées copiées (chiffrées) dans {}", term::vert("✓"), d.display());
            0
        }
        Some(x) => {
            println!("  ✗ xb xion historique [lire | copier <dossier>] (pas « {x} »)");
            1
        }
    }
}
