//! xb chaoxion repliquer (07.12.2026). RS-7 : « répliquer le chaoxion en natif ». Le chaoxion entier (ou un dossier) copié ici, dans
//! <xerboxion>/chaoxion, en Rust : 6 fils en parallèle, et seulement ce qui a changé (la taille et la date du labo, gardées dans
//! etat/chaoxion-miroir.json). Une fusion, jamais un effacement : un fichier retiré du labo reste ici.
//!   xb chaoxion repliquer [dossier] [--vers <d>]
//! Le jeton : celui du chaoxion (xb chaoxion jeton, une fois par machine).

use crate::{conf, term};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn jeton() -> Option<(String, String)> {
    // le jeton du chaoxion garde l'adresse du labo qui l'a approuvé : c'est elle qu'on appelle
    let k = conf::lire();
    let c = k.get("chaoxion")?;
    let j = c["jeton"].as_str()?.to_string();
    let u = c["url"].as_str().unwrap_or("").trim_end_matches('/').to_string();
    (!u.is_empty() && !j.is_empty()).then_some((u, j))
}

/// Le labo limite le chaoxion à 60 demandes par minute (xb-chaoxion) : sur un 429, on attend ce qu'il dit (Retry-After) et on recommence.
fn appeler(agent: &ureq::Agent, url: &str, j: &str) -> Option<ureq::Response> {
    for _ in 0..30 {
        match agent.get(url).set("X-Xer-Jeton", j).set("Accept", "application/json").call() {
            Ok(r) => return Some(r),
            Err(ureq::Error::Status(429, r)) => {
                let s = r.header("Retry-After").and_then(|x| x.parse::<u64>().ok()).unwrap_or(10).clamp(1, 70);
                std::thread::sleep(std::time::Duration::from_secs(s));
            }
            Err(_) => return None,
        }
    }
    None
}

fn encoder(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn repliquer(dir: Option<&str>, vers: Option<&str>) -> i32 {
    let Some((url, j)) = jeton() else {
        println!("  ✗ le chaoxion demande un jeton, une fois : xb chaoxion jeton");
        return 1;
    };
    let racine = vers.map(PathBuf::from).unwrap_or_else(|| conf::home().join("chaoxion"));
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(600)).redirects(0).build();
    // 1. la liste, dossier par dossier
    let att = term::Attente::new("je liste le chaoxion…");
    let mut files: Vec<(String, u64, i64)> = vec![];
    let mut pile = vec![dir.unwrap_or("").trim_matches('/').to_string()];
    while let Some(d) = pile.pop() {
        let r = appeler(&agent, &format!("{url}/xb/chaoxion/liste?dir={}", encoder(&d)), &j);
        let Some(r) = r else {
            drop(att);
            println!("  ✗ le labo refuse la liste de /{d} (le jeton du chaoxion est-il encore approuvé ? xb chaoxion jeton)");
            return 1;
        };
        let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        for e in v["entries"].as_array().into_iter().flatten() {
            let p = e["path"].as_str().unwrap_or("").trim_start_matches('/').to_string();
            if e["type"] == "dir" {
                pile.push(p);
            } else {
                files.push((p, e["size"].as_u64().unwrap_or(0), e["mtime"].as_i64().unwrap_or(0)));
            }
        }
    }
    drop(att);
    // 2. ce qui a changé
    let etat = conf::home().join("etat").join("chaoxion-miroir.json");
    let vu: HashMap<String, i64> = std::fs::read_to_string(&etat).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let a_prendre: Vec<(String, u64, i64)> = files
        .iter()
        .filter(|(p, taille, m)| {
            let f = racine.join(p);
            !(f.is_file() && std::fs::metadata(&f).map(|x| x.len()).unwrap_or(0) == *taille && vu.get(p) == Some(m))
        })
        .cloned()
        .collect();
    let total: u64 = a_prendre.iter().map(|x| x.1).sum();
    println!("  {} le chaoxion : {} fichiers, {} à prendre ({:.1} Mo) → {}", term::cyan("◈"), files.len(), a_prendre.len(), total as f64 / 1e6, racine.display());
    if a_prendre.len() > 50 {
        println!("    {}", term::pale(&format!("le labo sert 60 fichiers par minute : environ {} min la première fois, ensuite seulement ce qui change", a_prendre.len() / 55 + 1)));
    }
    // 3. six porteurs
    let file = Arc::new(Mutex::new(a_prendre));
    let fait = Arc::new(Mutex::new((vu, 0usize, 0usize)));
    let mut fils = vec![];
    for _ in 0..6 {
        let (file, fait, agent, url, j, racine) = (file.clone(), fait.clone(), agent.clone(), url.clone(), j.clone(), racine.clone());
        fils.push(std::thread::spawn(move || loop {
            let Some((p, _, m)) = file.lock().ok().and_then(|mut f| f.pop()) else { return };
            let f = racine.join(&p);
            let ok = (|| -> Option<()> {
                let r = appeler(&agent, &format!("{url}/xb/chaoxion/lire?path={}", encoder(&format!("/{p}"))), &j)?;
                std::fs::create_dir_all(f.parent()?).ok()?;
                let part = f.with_extension("chaoxion-part");
                let mut o = std::fs::File::create(&part).ok()?;
                std::io::copy(&mut r.into_reader(), &mut o).ok()?;
                std::fs::rename(&part, &f).ok()
            })()
            .is_some();
            if let Ok(mut g) = fait.lock() {
                if ok {
                    g.0.insert(p.clone(), m);
                    g.1 += 1;
                } else {
                    g.2 += 1;
                    println!("    ✗ {p}");
                }
                let n = g.1 + g.2;
                if n % 25 == 0 {
                    println!("    ◓ {n}…");
                }
            }
        }));
    }
    for f in fils {
        let _ = f.join();
    }
    let g = fait.lock().map(|g| (g.0.clone(), g.1, g.2)).unwrap_or_default();
    let _ = std::fs::create_dir_all(etat.parent().unwrap());
    let _ = std::fs::write(&etat, serde_json::to_string(&g.0).unwrap_or_default());
    println!("  {} {} pris, {} à jour déjà{}", term::vert("✓"), g.1, files.len() - g.1 - g.2, if g.2 > 0 { format!(", {} en échec (relance : seuls eux repartent)", g.2) } else { String::new() });
    if g.2 == 0 { 0 } else { 1 }
}

/// xb chaoxion deposer <fichier>... [--dans <dossier>] (08.12.2026, RS-7 : « l'onglet chaoxion : drag and drop vers le chaoxion, un vrai
/// filesystem »). Envoie des fichiers neufs dans un dossier du chaoxion (le labo ne remplace jamais un fichier : un nom pris est refusé), et
/// les garde aussi dans le miroir local <xerboxion>/chaoxion/<dossier>. Un xeroction : sans limite de taille.
pub fn deposer(fichiers: &[String], dans: Option<&str>) -> i32 {
    let Some((url, j)) = jeton() else {
        println!("  ✗ le chaoxion demande un jeton, une fois : xb chaoxion jeton");
        return 1;
    };
    if fichiers.is_empty() {
        println!("  xb chaoxion deposer <fichier>... [--dans <dossier>]");
        return 1;
    }
    let dir = dans.unwrap_or("").trim_matches('/').to_string();
    // (12.12, docs/RESEAU-QUI-SE-REPARE.md §0.2 : « le pousseur peut rester bloqué jusqu'à une heure sur une connexion morte ») : plus de
    // délai global de 3600 s ; 8 s pour se connecter, puis 2 min sans pouvoir écrire ou 5 min sans réponse. Un gros fichier passe tant
    // que les octets avancent ; une connexion morte rend la main en minutes, et le pousseur réessaie au retour du réseau.
    let s = std::time::Duration::from_secs;
    let agent = ureq::AgentBuilder::new().timeout_connect(s(8)).timeout_write(s(120)).timeout_read(s(300)).redirects(0).build();
    let mut ok = 0;
    // un fichier par envoi : un gros fichier n'en bloque pas d'autres, et chacun dit son sort
    for f in fichiers {
        let p = PathBuf::from(f);
        let Ok(octets) = std::fs::read(&p) else { println!("  ✗ {f} : illisible"); continue };
        let nom = p.file_name().and_then(|s| s.to_str()).unwrap_or("fichier").replace(['"', '\r', '\n'], "_");
        let borne = format!("xbchaoxion{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        let mut corps: Vec<u8> = vec![];
        corps.extend(format!("--{borne}\r\nContent-Disposition: form-data; name=\"dir\"\r\n\r\n{dir}\r\n").as_bytes());
        corps.extend(format!("--{borne}\r\nContent-Disposition: form-data; name=\"fichiers[]\"; filename=\"{nom}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
        corps.extend(&octets);
        corps.extend(format!("\r\n--{borne}--\r\n").as_bytes());
        let taille = octets.len();
        let mut essai = 0;
        loop {
            let r = agent.post(&format!("{url}/xb/chaoxion/deposer")).set("X-Xer-Jeton", &j).set("Accept", "application/json")
                .set("Content-Type", &format!("multipart/form-data; boundary={borne}")).send_bytes(&corps);
            match r {
                Ok(_) => {
                    ok += 1;
                    println!("  {} {nom} ({}) → chaoxion/{dir}", term::vert("✓"), if taille >= 1 << 20 { format!("{:.1} Mo", taille as f64 / 1048576.0) } else { format!("{} Ko", taille / 1024) });
                    let local = conf::home().join("chaoxion").join(&dir);
                    let _ = std::fs::create_dir_all(&local);
                    let _ = std::fs::write(local.join(&nom), &octets);
                    break;
                }
                Err(ureq::Error::Status(429, rr)) if essai < 30 => {
                    essai += 1;
                    let s = rr.header("Retry-After").and_then(|x| x.parse::<u64>().ok()).unwrap_or(10).clamp(1, 70);
                    std::thread::sleep(std::time::Duration::from_secs(s));
                }
                Err(ureq::Error::Status(c, rr)) => {
                    let t = rr.into_string().unwrap_or_default();
                    let m = serde_json::from_str::<Value>(&t).ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_else(|| t.chars().take(160).collect());
                    println!("  ✗ {nom} : le labo répond {c} ({m})");
                    break;
                }
                Err(e) => { println!("  ✗ {nom} : {e}"); break; }
            }
        }
    }
    println!("  {ok} / {} déposé(s)", fichiers.len());
    if ok == fichiers.len() { 0 } else { 1 }
}

/// (12.12, RS-7 #5330 : « xb chaoxion jeton : node ne se lance pas ») : le jeton du chaoxion en Rust, comme le xb JS (le droit « chaoxion »,
/// la conf « chaoxion » : {url, jeton, compte, nom_compte, depuis}) ; il ne s'affiche jamais
pub fn jeton_approuver() -> i32 {
    let k = conf::lire();
    let url = conf::url(&k);
    let machine = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "machine".into());
    let nom: String = format!("chaoxion · {machine}").chars().take(60).collect();
    let j = match crate::connexion::approuver(&url, &nom, &["chaoxion"]) { Ok(j) => j, Err(e) => { println!("  ✗ {e}"); return 1; } };
    let mut k = conf::lire();
    k.insert("chaoxion".into(), serde_json::json!({ "url": url, "jeton": j["jeton"], "compte": j["compte"], "nom_compte": j["nom_compte"], "depuis": conf::maintenant() }));
    if let Err(e) = conf::ecrire(&k) { println!("  ✗ la conf : {e}"); return 1; }
    println!("  {} le chaoxion se lit et se remplit d'ici (xb chaoxion repliquer, xb musique lien, ✉ dans xb labo) · révocable : Réglages › Données › jetons", term::vert("✓"));
    0
}
