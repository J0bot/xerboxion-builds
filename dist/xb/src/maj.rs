//! xb maj, en Rust (07.12.2026). RS-7 : « le but c'est pas qu'on ait 15 mille binaires différents à télécharger : on a juste xb et
//! c'est tout, avec cette commande on fait déjà tout ».
//!
//! Le xb de cette machine se met à jour lui-même : le binaire du labo pour ce système (/downloads/xb-rust/xb-<os>-<arch>), son empreinte
//! vérifiée (.sha256 publié à côté), puis remplacé en place (Windows : l'exécutable en marche est d'abord renommé en .ancien, c'est
//! permis ; il disparaît au lancement suivant). Puis la partie JS, tant qu'elle existe : « xb maj » du xb JS (les commandes pas encore
//! portées). Un seul geste, un seul binaire à garder.

use sha2::{Digest, Sha256};
use std::io::Read;

fn nom_binaire() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "xb-windows-x86_64.exe",
        ("linux", "x86_64") => "xb-linux-x86_64",
        ("linux", "aarch64") => "xb-linux-aarch64",
        _ => return None,
    })
}

fn lire(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let r = ureq::get(url).timeout(std::time::Duration::from_secs(120)).call().map_err(|e| format!("{url} : {e}"))?;
    let mut v = vec![];
    r.into_reader().take(max).read_to_end(&mut v).map_err(|e| e.to_string())?;
    Ok(v)
}

/// Nettoie l'ancien binaire laissé par une mise à jour sous Windows (appelé au lancement).
pub fn nettoyer() {
    if let Ok(moi) = std::env::current_exe() {
        let _ = std::fs::remove_file(moi.with_extension("ancien"));
    }
}

pub fn lancer(brut: &[String]) -> i32 {
    let k = crate::conf::lire();
    let base = crate::conf::url(&k);
    let Some(nom) = nom_binaire() else {
        println!("  ◌ pas encore de xb Rust publié pour {} {} : la partie JS seulement", std::env::consts::OS, std::env::consts::ARCH);
        return crate::js::passer(brut, false).unwrap_or(1);
    };
    let attendu = match lire(&format!("{base}/downloads/xb-rust/{nom}.sha256"), 256) {
        Ok(b) => String::from_utf8_lossy(&b).split_whitespace().next().unwrap_or("").to_lowercase(),
        Err(e) => crate::sortie::stop(&e),
    };
    let moi = std::env::current_exe().unwrap_or_else(|_| crate::sortie::stop("je ne trouve pas mon propre exécutable"));
    let actuel = std::fs::read(&moi).map(|b| format!("{:x}", Sha256::digest(&b))).unwrap_or_default();
    if actuel == attendu {
        println!("  ✓ xb (Rust) est à jour ({})", &attendu[..16.min(attendu.len())]);
    } else {
        println!("  ◌ le nouveau xb (Rust) : {nom}…");
        let b = lire(&format!("{base}/downloads/xb-rust/{nom}"), 64 << 20).unwrap_or_else(|e| crate::sortie::stop(&e));
        let vu = format!("{:x}", Sha256::digest(&b));
        if vu != attendu {
            crate::sortie::stop(&format!("empreinte fausse ({} au lieu de {}) : rien n'est remplacé", &vu[..16], &attendu[..16.min(attendu.len())]));
        }
        let neuf = moi.with_extension("neuf");
        if let Err(e) = std::fs::write(&neuf, &b) {
            crate::sortie::stop(&format!("{} : {e}", neuf.display()));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&neuf, std::fs::Permissions::from_mode(0o755));
        }
        // Windows : on ne peut pas écraser un .exe en marche, mais on peut le renommer
        if cfg!(windows) {
            let _ = std::fs::remove_file(moi.with_extension("ancien"));
            if let Err(e) = std::fs::rename(&moi, moi.with_extension("ancien")) {
                crate::sortie::stop(&format!("renommer l'ancien xb : {e}"));
            }
        }
        if let Err(e) = std::fs::rename(&neuf, &moi) {
            crate::sortie::stop(&format!("poser le nouveau xb : {e}"));
        }
        println!("  ✓ xb (Rust) mis à jour ({})", &vu[..16]);
    }
    // la partie JS, tant qu'elle existe (les commandes pas encore portées)
    if crate::js::chemin_mjs().is_some() {
        println!("  ◌ la partie JS (les commandes pas encore en Rust)…");
        return crate::js::passer(brut, false).unwrap_or(0);
    }
    0
}

/// xb installer : ce binaire devient « xb » (<xerboxion>/bin/xb, ou xb.exe sous Windows), le xb JS reste à côté (xb.mjs) pour ce qui n'est
/// pas encore porté. Sous Linux, l'ancien lanceur (un petit script sh vers node + xb.mjs) est gardé en xb.sh. Un seul xb, ensuite « xb maj ».
pub fn installer() -> i32 {
    let moi = std::env::current_exe().unwrap_or_else(|_| crate::sortie::stop("je ne trouve pas mon propre exécutable"));
    let bin = crate::conf::home().join("bin");
    let _ = std::fs::create_dir_all(&bin);
    let cible = bin.join(if cfg!(windows) { "xb.exe" } else { "xb" });
    // (07.12, xion-2) déjà à sa place : on ne recopie pas, mais on continue (le PATH, les autres xb) ; avant, on s'arrêtait là
    let deja = std::fs::canonicalize(&moi).ok() == std::fs::canonicalize(&cible).ok();
    if deja {
        println!("  ✓ c'est déjà moi, le xb de {}", bin.display());
    } else {
    if cfg!(unix) {
        if let Ok(t) = std::fs::read(&cible) {
            if t.starts_with(b"#!") {
                let _ = std::fs::write(bin.join("xb.sh"), &t);
            }
        }
    }
    if cfg!(windows) && cible.is_file() {
        let _ = std::fs::remove_file(cible.with_extension("ancien"));
        let _ = std::fs::rename(&cible, cible.with_extension("ancien"));
    }
    let neuf = cible.with_extension("neuf");
    if let Err(e) = std::fs::copy(&moi, &neuf).and_then(|_| std::fs::rename(&neuf, &cible)) {
        crate::sortie::stop(&format!("{} : {e}", cible.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&cible, std::fs::Permissions::from_mode(0o755));
    }
    println!("  ✓ xb (Rust) installé : {}", cible.display());
    }
    if crate::js::chemin_mjs().is_some() {
        println!("  ✓ le xb JS reste derrière lui (les commandes pas encore portées)");
    }
    // (07.12, RS-7 : « il faut que ça remplace la commande xb actuelle dans tous les PATH ») : chaque xb du PATH (un lanceur du xb JS,
    // ou un ancien xb Rust) est remplacé par ce binaire ; l'ancien lanceur est gardé à côté (.js), jamais effacé
    let source = cible.clone();
    let mut remplaces = vec![];
    if let Some(p) = std::env::var_os("PATH") {
        let mut vus: Vec<std::path::PathBuf> = vec![];
        for d in std::env::split_paths(&p) {
            let canon = std::fs::canonicalize(&d).unwrap_or(d.clone());
            if d == bin || !d.is_dir() || vus.contains(&canon) || std::fs::canonicalize(&bin).ok().as_ref() == Some(&canon) {
                continue;
            }
            vus.push(canon);
            let noms: &[&str] = if cfg!(windows) { &["xb.cmd", "xb.ps1", "xb.bat", "xb.exe"] } else { &["xb"] };
            let trouves: Vec<std::path::PathBuf> = noms.iter().map(|n| d.join(n)).filter(|f| f.is_file()).collect();
            if trouves.is_empty() {
                continue;
            }
            let mut ok = true;
            for f in &trouves {
                let est_exe = f.extension().map(|e| e == "exe").unwrap_or(!cfg!(windows));
                // un lanceur = un PETIT fichier texte (script sh, .cmd, .ps1) ; jamais un exécutable (qui peut contenir « xb.mjs » dans ses chaînes)
                let texte = std::fs::read(f)
                    .map(|b| b.len() < 64 * 1024 && !b.starts_with(b"\x7fELF") && !b.starts_with(b"MZ") && (b.starts_with(b"#!") || b.starts_with(b"@") || b.windows(6).any(|w| w == b"xb.mjs")))
                    .unwrap_or(false);
                if texte {
                    // un lanceur du JS : gardé en .js à côté
                    let garde = f.with_file_name(format!("{}.js", f.file_name().unwrap().to_string_lossy()));
                    if std::fs::rename(f, &garde).is_err() {
                        ok = false;
                    }
                } else if est_exe && cfg!(windows) {
                    let _ = std::fs::rename(f, f.with_extension("ancien"));
                }
            }
            let dest = d.join(if cfg!(windows) { "xb.exe" } else { "xb" });
            if ok && std::fs::copy(&source, &dest).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
                }
                remplaces.push(dest.display().to_string());
            } else {
                println!("  ◌ {} : pas le droit d'y écrire (sudo ./xb installer, ou retire ce xb du PATH)", d.display());
            }
        }
    }
    for r in &remplaces {
        println!("  ✓ remplacé aussi : {r}");
    }
    let dans_path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d == bin)).unwrap_or(false);
    if !dans_path {
        // (07.12, xion-2 : « xb: command not found ») : sous Linux et macOS, le dossier est ajouté au PATH du shell (une ligne, une fois)
        #[cfg(unix)]
        {
            let ligne = format!("export PATH=\"{}:$PATH\"   # xb (xerboxion)", bin.display());
            let mut ajoute = vec![];
            for f in [".bashrc", ".profile", ".zshrc"] {
                let p = crate::conf::dossier_perso().join(f);
                if f == ".zshrc" && !p.is_file() {
                    continue;
                }
                let t = std::fs::read_to_string(&p).unwrap_or_default();
                if !t.contains(&bin.display().to_string()) {
                    use std::io::Write;
                    if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
                        let _ = writeln!(fh, "\n{ligne}");
                        ajoute.push(f);
                    }
                }
            }
            if !ajoute.is_empty() {
                println!("  ✓ {} ajouté au PATH ({}) : ouvre un nouveau terminal, ou tape : export PATH=\"{}:$PATH\"", bin.display(), ajoute.join(", "), bin.display());
            }
        }
        #[cfg(windows)]
        println!("  ◌ {} n'est pas dans ton PATH : Paramètres → Système → Informations → Paramètres avancés → Variables d'environnement → Path (utilisateur) → Nouveau", bin.display());
    }
    println!("  ensuite : xb maj (il se remplace lui-même)");
    0
}
