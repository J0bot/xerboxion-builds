//! xb repliquer (07.12.2026) : la réplication complète du compte, en Rust. RS-7 : « le but là c'est de faire la réplication complète
//! avec xb et que ça marche, parce que c'est le plus important actuellement : faire en sorte qu'aucune donnée ne soit perdue et que tout
//! soit réplicable ; à commencer par les tests sur le Raspberry Pi Zero 2 W et sur Windows 11 ».
//!
//! L'API du labo faite pour ça (MiroirController, jeton au droit « miroir », celui de xb init) :
//!   GET /px/miroir/manifest          → {schema: xerboxion/miroir/1, compte, totaux, fichiers: [{c, classe, octets, sha1, mtime}]}
//!   GET /px/miroir/fichier?c=<c>     → les octets (+ X-Sha1 : l'empreinte de ce qui est servi)
//! Les classes : compte (les données des ploxions, l'index du silo, l'atelier), fichiers (le dossier fs, le silo boxion), reference
//! (les astres, px-replicated, les papiers du wiki). Ce qui vit en BASE (calendrier, coord…) n'est pas encore dans le manifeste.
//!
//! Où : <xerboxion>/boxions/<nexus>/storage/<c> (le même arbre que storage/app du labo) ; l'état (le sha1 tiré de chaque fichier) :
//! <xerboxion>/boxions/<nexus>/miroir.json. Les garanties (les mêmes que « xb local tirer » du JS) :
//!   · l'empreinte vérifiée : ce qui arrive doit être le sha1 du manifeste ou celui qui a été servi (un fichier vivant) ; sinon rien ;
//!   · jamais écraser une modification locale : un fichier changé ici depuis le dernier tirage → la version du labo va à côté (.du-nexus) ;
//!   · jamais rien effacer ici (un fichier disparu du labo reste) ;
//!   · .part puis renommage (une coupure ne laisse jamais un fichier à moitié écrit) ; 429 → on attend et on reprend ;
//!   · reprise : ce qui est déjà là avec le bon sha1 n'est pas retéléchargé.

use crate::{conf, term};
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Opts {
    /// --boucle N : recommencer toutes les N secondes, pour toujours (le service du boxion)
    pub boucle: Option<u64>,
    pub classe: Option<String>,
    pub max: Option<u64>,
    pub json: bool,
}

fn sha1_fichier(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha1::new();
    let mut b = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut b).ok()?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Some(format!("{:x}", h.finalize()))
}

fn taille(o: u64) -> String {
    if o >= 1 << 30 { format!("{:.1} Go", o as f64 / 1073741824.0) } else if o >= 1 << 20 { format!("{:.1} Mo", o as f64 / 1048576.0) } else { format!("{} Ko", o / 1024) }
}

/// Un chemin du manifeste → un chemin local sûr (pas de .., pas de chemin absolu, segments non vides).
/// Sécu (n1, 07.12) : aussi sous Windows : « C: » faisait sortir de la racine (PathBuf::push d'un préfixe
/// de lecteur), « a:b » ouvrait un flux NTFS, CON/NUL… sont des périphériques. Le serveur ne choisit
/// jamais où l'on écrit hors de `racine`.
fn local(racine: &Path, c: &str) -> Option<PathBuf> {
    let mut p = racine.to_path_buf();
    for seg in c.split('/') {
        if !segment_sur(seg) {
            return None;
        }
        p.push(seg);
    }
    Some(p)
}

fn segment_sur(seg: &str) -> bool {
    if seg.is_empty() || seg == "." || seg == ".." || seg.len() > 255 {
        return false;
    }
    if seg.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')) {
        return false;
    }
    // Windows retire un point ou une espace finale : « a. » = « a »
    if seg.ends_with('.') || seg.ends_with(' ') {
        return false;
    }
    let tete = seg.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserve = matches!(tete.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (tete.len() == 4 && (tete.starts_with("COM") || tete.starts_with("LPT")) && tete.as_bytes()[3].is_ascii_digit());
    if reserve {
        return false;
    }
    let mut comps = Path::new(seg).components();
    matches!((comps.next(), comps.next()), (Some(std::path::Component::Normal(_)), None))
}

fn privatiser(d: &Path) {
    let _ = std::fs::create_dir_all(d);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
    }
}

pub fn lancer(o: Opts) -> i32 {
    if let Some(n) = o.boucle {
        loop {
            let code = std::panic::catch_unwind(|| un_passage(&Opts { boucle: None, classe: o.classe.clone(), max: o.max, json: o.json })).unwrap_or(1);
            if !o.json {
                println!("  {} prochain passage dans {} min (code {code})", term::pale("◌"), n / 60);
            }
            std::thread::sleep(Duration::from_secs(n.max(60)));
        }
    }
    un_passage(&o)
}

fn un_passage(o: &Opts) -> i32 {
    let k = conf::lire();
    let (url, jeton) = match k.get("miroir").and_then(|m| Some((m.get("url")?.as_str()?.to_string(), m.get("jeton")?.as_str()?.to_string()))) {
        Some(x) => x,
        None => match (conf::chaine(&k, "url"), conf::chaine(&k, "jeton")) {
            (Some(u), Some(j)) => (u.trim_end_matches('/').to_string(), j.to_string()),
            _ => crate::sortie::stop("pas de jeton : xb init (le QR ; il donne le droit « miroir », copier ton compte)"),
        },
    };
    let nexus = conf::nom_nexus(&url);
    // Sécu (n1, 07.12) : les comptes répliqués ne sont lisibles que par toi (0700), pas par les
    // autres utilisateurs de la machine (un Pi partagé).
    privatiser(&conf::home().join("boxions"));
    let base = conf::home().join("boxions").join(&nexus);
    let racine = base.join("storage");
    let etat_f = base.join("miroir.json");
    let mut etat: Map<String, Value> = std::fs::read_to_string(&etat_f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(300)).redirects(0).build();

    let m: Value = match agent.get(&format!("{url}/px/miroir/manifest")).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").call() {
        Ok(r) => r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null),
        Err(ureq::Error::Status(401, _)) => crate::sortie::stop("le labo refuse ce jeton (révoqué ?) : xb init"),
        Err(ureq::Error::Status(403, _)) => crate::sortie::stop("ce jeton n'a pas le droit « miroir » : xb init (le QR demande « copier ton compte »)"),
        Err(e) => crate::sortie::stop(&format!("{url}/px/miroir/manifest : {e}")),
    };
    let mut fichiers: Vec<Value> = m["fichiers"].as_array().cloned().unwrap_or_default();
    if let Some(c) = &o.classe {
        fichiers.retain(|f| f["classe"].as_str() == Some(c.as_str()));
    }
    let total: u64 = fichiers.iter().filter_map(|f| f["octets"].as_u64()).sum();
    if !o.json {
        println!("  {} {} → {}  ({} fichiers, {})", term::cyan("⇣ réplication"), url, racine.display(), fichiers.len(), taille(total));
        if let Value::Object(t) = &m["totaux"] {
            let parts: Vec<String> = t.iter().map(|(k, v)| format!("{k} {}", taille(v.as_u64().unwrap_or(0)))).collect();
            println!("  {}", term::pale(&parts.join(" · ")));
        }
    }
    let (mut ajour, mut tires, mut vivants, mut preserves, mut octets_tires, mut utilise) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let mut erreurs: Vec<String> = vec![];
    let n = fichiers.len();
    for (i, f) in fichiers.iter().enumerate() {
        let c = f["c"].as_str().unwrap_or("");
        let sha = f["sha1"].as_str().unwrap_or("").to_string();
        let oct = f["octets"].as_u64().unwrap_or(0);
        let Some(dest) = local(&racine, c) else {
            erreurs.push(format!("{c} : chemin refusé"));
            continue;
        };
        let ici = sha1_fichier(&dest);
        if ici.as_deref() == Some(sha.as_str()) {
            ajour += 1;
            utilise += oct;
            etat.insert(c.into(), json!(sha));
            continue;
        }
        if let Some(max) = o.max {
            if utilise + oct > max {
                erreurs.push(format!("{c} : au-delà du quota ({})", taille(max)));
                continue;
            }
        }
        if !o.json && (i % 25 == 0 || oct > 8 << 20) {
            eprint!("{}", term::pale(&format!("\r  ◌ {}/{n} {} …                    ", i + 1, c.chars().take(60).collect::<String>())));
        }
        // le téléchargement, avec attente si le labo demande de ralentir (429) ou flanche (5xx)
        let mut corps: Option<(Vec<u8>, Option<String>)> = None;
        let mut derniere = String::new();
        for essai in 0..5u64 {
            match agent.get(&format!("{url}/px/miroir/fichier")).query("c", c).set("X-Xer-Jeton", &jeton).call() {
                Ok(r) => {
                    let servi = r.header("x-sha1").map(|s| s.to_string());
                    let mut b = Vec::with_capacity(oct as usize);
                    if r.into_reader().take(4 << 30).read_to_end(&mut b).is_ok() {
                        corps = Some((b, servi));
                        break;
                    }
                    derniere = "lecture coupée".into();
                }
                Err(ureq::Error::Status(code, r)) if code == 429 || code >= 500 => {
                    let att = r.header("retry-after").and_then(|v| v.parse::<u64>().ok()).unwrap_or(2 * (essai + 1)).min(60);
                    derniere = format!("{code}");
                    std::thread::sleep(Duration::from_secs(att));
                }
                Err(ureq::Error::Status(code, _)) => {
                    derniere = format!("{code}");
                    break;
                }
                Err(e) => {
                    derniere = e.to_string();
                    std::thread::sleep(Duration::from_secs(2 * (essai + 1)));
                }
            }
        }
        let Some((b, servi)) = corps else {
            erreurs.push(format!("{c} : {derniere}"));
            continue;
        };
        let recu = format!("{:x}", Sha1::digest(&b));
        if recu != sha && Some(recu.as_str()) != servi.as_deref() {
            erreurs.push(format!("{c} : empreinte différente (transfert abîmé), ignoré"));
            continue;
        }
        if recu != sha {
            vivants += 1; // un fichier vivant : changé entre le manifeste et l'envoi ; on garde ce qui a été servi
        }
        // fusion : modifié ici depuis le dernier tirage (ou jamais tiré et différent) → on ne l'écrase pas
        let deja_tire = etat.get(c).and_then(|v| v.as_str()).map(|s| s.to_string());
        let cible = if ici.is_some() && ici != deja_tire { PathBuf::from(format!("{}.du-nexus", dest.display())) } else { dest.clone() };
        if cible != dest {
            preserves += 1;
        }
        let part = PathBuf::from(format!("{}.part", cible.display()));
        let ok = std::fs::create_dir_all(cible.parent().unwrap()).and_then(|_| std::fs::write(&part, &b)).and_then(|_| std::fs::rename(&part, &cible));
        if let Err(e) = ok {
            erreurs.push(format!("{c} : {e}"));
            continue;
        }
        if cible == dest {
            etat.insert(c.into(), json!(recu));
        }
        tires += 1;
        octets_tires += b.len() as u64;
        utilise += b.len() as u64;
        // l'état est gardé au fil de l'eau (une coupure reprend là)
        if tires % 50 == 0 {
            let _ = std::fs::write(&etat_f, serde_json::to_string(&etat).unwrap_or_default());
        }
    }
    let _ = std::fs::create_dir_all(&base);
    let _ = std::fs::write(&etat_f, serde_json::to_string(&etat).unwrap_or_default());
    let rapport = json!({ "t": conf::maintenant(), "nexus": url, "fichiers": n, "ajour": ajour, "tires": tires, "octets_tires": octets_tires,
                          "vivants": vivants, "preserves": preserves, "erreurs": erreurs, "racine": racine.display().to_string() });
    let _ = std::fs::write(base.join("dernier-tirage.json"), serde_json::to_string_pretty(&rapport).unwrap_or_default());
    if o.json {
        println!("{rapport}");
    } else {
        eprint!("\r{}\r", " ".repeat(80));
        println!("  {} {ajour} déjà à jour · {tires} tirés ({}) · {vivants} vivants · {preserves} gardés à côté (.du-nexus) · {} erreurs", if erreurs.is_empty() { term::vert("✓") } else { term::jaune("◇") }, taille(octets_tires), erreurs.len());
        for e in erreurs.iter().take(12) {
            println!("    {} {e}", term::rouge("✗"));
        }
        if erreurs.len() > 12 {
            println!("    {}", term::pale(&format!("… et {} autres (dernier-tirage.json)", erreurs.len() - 12)));
        }
        println!("  {}", term::pale("rien n'est jamais effacé ici ; relance quand tu veux, seuls les changements passent"));
    }
    if erreurs.is_empty() { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chemins_surs_windows() {
        let r = Path::new("/x");
        for mauvais in ["C:/Windows/x.bat", "a.txt:flux", "CON", "nul.txt", "com1", "LPT9.log", "a.", "a ", "a|b", "x/?/y"] {
            assert_eq!(local(r, mauvais), None, "{mauvais}");
        }
        assert!(local(r, "fs/con-fiture/console.txt").is_some());
        assert!(local(r, "fs/u1/com10.txt").is_some());
    }

    #[test]
    fn urls_sures() {
        assert!(crate::conf::url_sure("https://labo.j0bot.ch"));
        assert!(crate::conf::url_sure("http://127.0.0.1:8730/x"));
        assert!(crate::conf::url_sure("http://xerboxion.localhost:8730"));
        assert!(!crate::conf::url_sure("http://labo.j0bot.ch"));
        assert!(!crate::conf::url_sure("http://localhost@evil.example/"));
        assert!(!crate::conf::url_sure("http://localhost.evil.example/"));
        assert!(!crate::conf::url_sure("ftp://x"));
    }

    #[test]
    fn chemins_surs() {
        let r = Path::new("/x");
        assert_eq!(local(r, "fs/u1/a.txt"), Some(PathBuf::from("/x/fs/u1/a.txt")));
        assert_eq!(local(r, "../etc/passwd"), None);
        assert_eq!(local(r, "fs//a"), None);
        assert_eq!(local(r, "/abs"), None);
    }
}
