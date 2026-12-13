//! ◇ Se connecter : le flux d'appareil du labo (MiroirController : POST /px/miroir/enroler, la page /px/miroir/ok, le relevé
//! GET /px/miroir/enroler/<id>?secret=…), le même que xb init de xb.mjs. xb demande un code court ; la personne le scanne (le QR)
//! ou ouvre le lien, connectée à son compte, vérifie le code et approuve ; xb reçoit SON jeton une seule fois.
//! Les droits demandés : « atelier » et « miroir », ceux que xb.mjs demande déjà (pas plus). Le secret du relevé ne quitte que
//! cette machine vers le labo ; ni le secret ni le jeton ne sont jamais affichés.
//!
//! Le premier lancement (RS-7 05.12 : « quand je tape xb et que je ne suis pas encore connecté, ça demande le code QR, ou tu mets un
//! nom et tu es en mode bion ») : ⏎ = le QR ; un nom = le mode bion, sans compte, hors ligne.

use crate::{conf, dossier, modes, qr, sortie, term, VERSION};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

pub fn agent(secondes: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(secondes)).user_agent(&format!("xb/{VERSION}")).build()
}

/// Sécu (n1, 07.12) : l'agent des requêtes qui portent un jeton (X-Xer-Jeton). Aucune redirection :
/// ureq ne retire qu'Authorization et Cookie en redirigeant, X-Xer-Jeton serait parti vers l'autre hôte.
pub fn agent_jeton(secondes: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(secondes)).user_agent(&format!("xb/{VERSION}")).redirects(0).build()
}

/// Une réponse : le code HTTP et le corps JSON (Null s'il n'en est pas). Err : le réseau.
pub fn requete(r: ureq::Request, corps: Option<&Value>) -> Result<(u16, Value), String> {
    let r = r.set("Accept", "application/json");
    let res = match corps {
        Some(c) => r.set("Content-Type", "application/json").send_string(&c.to_string()),
        None => r.call(),
    };
    let rep = match res {
        Ok(rep) => rep,
        Err(ureq::Error::Status(_, rep)) => rep,
        Err(e) => return Err(e.to_string()),
    };
    let code = rep.status();
    let t = rep.into_string().unwrap_or_default();
    Ok((code, serde_json::from_str(&t).unwrap_or(Value::Null)))
}

pub fn question(q: &str) -> String {
    print!("{q}");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    // Ctrl+D / fin de l'entrée : une réponse vide
    let _ = std::io::stdin().lock().read_line(&mut s);
    s.trim().to_string()
}

pub fn oui_non(q: &str, defaut: bool) -> bool {
    let r = question(&format!("{q}{}", if defaut { " [O/n] " } else { " [o/N] " })).to_lowercase();
    if r.is_empty() { defaut } else { r.starts_with('o') || r.starts_with('y') }
}

pub fn nom_machine() -> String {
    let h = std::env::var("HOSTNAME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()))
        .or_else(|| std::process::Command::new("hostname").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "xb".into());
    let h = if term::wsl() { format!("{h} (WSL)") } else { h };
    h.chars().take(60).collect()
}

fn secret() -> String {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).expect("l'aléa du système");
    base64url(&b)
}

fn base64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

pub fn ouvrir_navigateur(lien: &str) {
    let r = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/c", "start", "", lien]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(lien).spawn()
    } else if term::wsl() {
        std::process::Command::new("cmd.exe").args(["/c", "start", "", lien]).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(lien).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()
    };
    let _ = r;
}

/// Le jeton approuvé (et ce qui vient avec : compte, nom_compte, scopes), ou l'erreur à dire.
pub fn approuver(url: &str, nom: &str, droits: &[&str]) -> Result<Value, String> { approuver_avec(url, nom, droits, false) }

/// (12.12, RS-7 « si je fais xb login, vu que je suis un xeroction, j'ai accès direct à tout ; pas besoin de faire un jeton ou une
/// confirmation de plus ») : `tout` demande tous les droits en une seule approbation (un compte admin seulement côté labo)
pub fn approuver_avec(url: &str, nom: &str, droits: &[&str], tout: bool) -> Result<Value, String> {
    let s = secret();
    let a = agent(20);
    let (code, d) = requete(a.post(&format!("{url}/px/miroir/enroler")), Some(&json!({ "nom": nom, "secret": s, "droits": droits, "tout": tout })))
        .map_err(|e| format!("réseau : {e} ({url})"))?;
    if code != 201 {
        let err = d.get("error").and_then(|v| v.as_str()).unwrap_or("");
        return Err(format!("le xerboxion répond {code} {err}"));
    }
    let (id, cc) = (d["id"].as_str().unwrap_or(""), d["code"].as_str().unwrap_or(""));
    if id.len() != 16 || !id.chars().all(|c| c.is_ascii_hexdigit()) || cc.is_empty() {
        return Err("réponse inattendue du xerboxion".into());
    }
    // l'adresse que TU as donnée (pas APP_URL du nexus)
    let lien = format!("{url}/px/miroir/ok?code={cc}");
    println!();
    println!("{} scanne ce QR avec ton téléphone (connecté au labo), ou ouvre le lien ; vérifie le code et approuve :", term::cyan(term::sym("◇", "<>")));
    if let Some(q) = qr::faire(&lien) {
        for l in qr::lignes(&q) {
            println!("  {l}");
        }
    }
    println!("    {}", term::cyan(&lien));
    println!("    code  {}{}", term::cyan(cc), term::pale("   (j'attends ici, 10 min ; Ctrl+C pour abandonner)"));
    if term::ecran() && std::env::var_os("XB_SANS_NAVIGATEUR").is_none() {
        ouvrir_navigateur(&lien);
    }
    let fin = Instant::now() + Duration::from_secs(600);
    let a = agent(15);
    while Instant::now() < fin {
        std::thread::sleep(Duration::from_secs(2));
        let Ok((code, j)) = requete(a.get(&format!("{url}/px/miroir/enroler/{id}")).query("secret", &s), None) else { continue };
        if j["statut"] == "approuve" && j["jeton"].is_string() {
            return Ok(j);
        }
        if j["statut"] == "refuse" {
            return Err("refusé sur le xerboxion".into());
        }
        if code == 410 || code == 404 {
            return Err("la demande a expiré ; relance la commande".into());
        }
    }
    Err("10 minutes sans approbation ; relance la commande".into())
}

fn jeton_ok(j: &str) -> bool {
    j.len() == 51 && j.starts_with("xj_") && j[3..].chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

pub struct Init {
    pub url: Option<String>,
    pub nom: Option<String>,
    pub jeton: Option<String>,
}

/// xb init : le QR (ou --jeton), puis la vérification du jeton, puis l'état gardé comme xb.mjs le garde.
pub fn init(o: Init) -> Result<(), String> {
    let avant = conf::lire();
    let url = o.url.clone().unwrap_or_else(|| conf::url(&avant)).trim_end_matches('/').to_string();
    if !conf::url_sure(&url) {
        return Err("adresse : https://… (http:// seulement vers cette machine : le jeton passerait en clair)".into());
    }
    println!("{} : ton dossier xerboxion : {}", term::cyan(&format!("{} xb {VERSION}", term::sym("◇", "<>"))), conf::home().display());
    let mut miroir: Option<Value> = avant.get("miroir").cloned();
    let mut tous_les_droits: Option<Value> = None;
    let jeton = match o.jeton.clone().or_else(|| std::env::var("XB_JETON").ok().filter(|s| !s.is_empty())) {
        Some(j) => j,
        None => {
            let nom: String = o.nom.clone().unwrap_or_else(nom_machine).chars().take(60).collect();
            // (12.12) en xeroction : une seule approbation, tous les droits (coord, le chaoxion, les appareils) ; xb coord, le chaoxion,
            // xb labo s'en servent sans rien redemander ; xb logout les retire tous
            let tout = crate::modes::niveau_de(&avant) == "xeroction" || std::env::var("XB_TOUT").map(|v| v == "1").unwrap_or(false);
            let droits: &[&str] = if tout { &["atelier", "miroir", "coord.moteur", "coord.envoyer", "chaoxion", "appareils.lire"] } else { &["atelier", "miroir"] };
            if tout { println!("  {} xeroction : une seule approbation, tous les droits", term::vert("◆")); }
            let j = approuver_avec(&url, &nom, droits, tout)?;
            let jeton = j["jeton"].as_str().unwrap_or("").to_string();
            let scopes: Vec<String> = j["scopes"].as_array().map(|a| a.iter().filter_map(|d| d.as_str().map(String::from)).collect()).unwrap_or_default();
            if scopes.iter().any(|d| d == "coord.moteur") {
                tous_les_droits = Some(json!({ "url": url, "jeton": jeton, "droits": scopes, "compte": j["compte"], "nom_compte": j["nom_compte"], "depuis": conf::maintenant() }));
            }
            if j["scopes"].as_array().map(|a| a.iter().any(|x| x == "miroir")).unwrap_or(false) {
                miroir = Some(json!({ "url": url, "jeton": jeton, "compte": j["compte"], "nom_compte": j["nom_compte"], "depuis": conf::maintenant() }));
            }
            jeton
        }
    };
    if !jeton_ok(&jeton) {
        return Err("ça ne ressemble pas à un jeton (xj_ + 48 caractères hexa)".into());
    }
    let (code, r) = requete(agent_jeton(20).get(&format!("{url}/atelier/queue")).set("X-Xer-Jeton", &jeton), None).map_err(|e| format!("réseau : {e} ({url})"))?;
    match code {
        200 => {}
        401 => return Err("jeton refusé (inconnu ou révoqué)".into()),
        403 => return Err("ce jeton n'a pas le droit « atelier »".into()),
        c => return Err(format!("le xerboxion répond {c} sur /atelier/queue")),
    }
    // (comme xb.mjs 1.61) chaque nexus où cet appareil est relié : profils
    let mut profils = avant.get("profils").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    if let (Some(au), Some(aj)) = (conf::chaine(&avant, "url"), conf::chaine(&avant, "jeton")) {
        if au.trim_end_matches('/') != url {
            let mut p = json!({ "url": au, "jeton": aj });
            if let Some(m) = avant.get("miroir") {
                p["miroir"] = m.clone();
            }
            profils.insert(conf::nom_nexus(au), p);
        }
    }
    let mut p = json!({ "url": url, "jeton": jeton });
    if let Some(m) = &miroir {
        p["miroir"] = m.clone();
    }
    profils.insert(conf::nom_nexus(&url), p);
    let mut k = avant.clone();
    k.insert("url".into(), json!(url));
    k.insert("jeton".into(), json!(jeton));
    if let Some(t) = &tous_les_droits {
        k.insert("coord".into(), t.clone());
        k.insert("chaoxion".into(), t.clone());
    }
    if let Some(m) = miroir {
        k.insert("miroir".into(), m);
    }
    k.insert("profils".into(), Value::Object(profils));
    k.insert("profil".into(), json!(conf::nom_nexus(&url)));
    if !k.contains_key("depuis") {
        k.insert("depuis".into(), json!(conf::maintenant()));
    }
    if conf::chaine(&k, "majDepuis") == Some(url.as_str()) {
        k.remove("majDepuis");
    }
    // (RS-7 05.12 : « dès que tu te connectes avec xb, même en mode bion, tu peux passer en mode xerboxion ») : un bion qui se
    // connecte passe en mode xerboxion ; un appareil déjà relié garde son mode (sans mode noté : xeroction, comme avant)
    let etait_bion = conf::chaine(&k, "niveau") == Some("bion") || (k.get("niveau").is_none() && conf::nom_bion(&avant).is_some() && !conf::connecte(&avant));
    if etait_bion {
        k.insert("niveau".into(), json!("xerboxion"));
    }
    conf::ecrire(&k).map_err(|e| format!("écrire {} : {e}", conf::fichier().display()))?;
    let n = r["items"].as_array().map(|a| a.len()).unwrap_or(0);
    println!("{} connecté à {url} · {n} tsoin(s) dans ta file", term::vert("✓"));
    if etait_bion {
        println!("{} {}", term::vert("✓"), modes::ligne_niveau(&k));
    }
    dossier::preparer(&k, false);
    Ok(())
}

/// Le premier lancement. Rend vrai si on continue (vers le xer terminal du xb JS).
pub fn accueil() -> bool {
    let k = conf::lire();
    if conf::connecte(&k) || conf::nom_bion(&k).is_some() {
        return true;
    }
    for l in modes::entete(&k) {
        println!("{l}");
    }
    println!();
    println!("{} pas encore connecté", term::cyan(term::sym("◇", "<>")));
    println!("  {} le QR : ton compte xerboxion, depuis ton téléphone{}", term::cyan(&format!("{:<8}", term::sym("⏎", "Entree"))), if term::ecran() { " (ou la page dans ton navigateur)" } else { "" });
    println!("  {} tu es un bion, sans compte (hors ligne) : l'atelier et ses ploxions", term::cyan(&format!("{:<8}", "un nom")));
    loop {
        let r = conf::propre_nom(&question(&term::cyan("  ton nom, ou ⏎ pour le QR : ")));
        if !r.is_empty() {
            let mut k = conf::lire();
            k.insert("bion".into(), json!({ "nom": r, "depuis": conf::maintenant() }));
            k.insert("niveau".into(), json!("bion"));
            if let Err(e) = conf::ecrire(&k) {
                sortie::stop(&format!("écrire {} : {e}", conf::fichier().display()));
            }
            println!("{} bion « {r} » : {}{}", term::vert("✓"), modes::NIVEAUX[0].ouvre, term::pale("  (le compte quand tu veux : xb init, le QR)"));
            dossier::preparer(&k, false);
            return true;
        }
        match init(Init { url: None, nom: None, jeton: None }) {
            Ok(()) => {
                // un premier lancement connecté : le mode xerboxion (le bion n'a pas existé)
                let mut k = conf::lire();
                if k.get("niveau").is_none() {
                    k.insert("niveau".into(), json!("xerboxion"));
                    let _ = conf::ecrire(&k);
                    println!("{} {}", term::vert("✓"), modes::ligne_niveau(&k));
                }
                return true;
            }
            Err(e) => {
                // hors ligne, refusé, expiré : on n'est pas bloqué, un nom suffit pour commencer
                eprintln!("{} {e}", term::rouge("✗"));
                println!("  {}", term::pale("un nom pour commencer en bion (hors ligne), ou ⏎ pour réessayer le QR ; Ctrl+C pour sortir"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64url_sans_remplissage() {
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(secret().len(), 43);
    }

    #[test]
    fn forme_du_jeton() {
        assert!(jeton_ok(&format!("xj_{}", "a1".repeat(24))));
        assert!(!jeton_ok("xj_court"));
        assert!(!jeton_ok(&format!("xj_{}", "Z1".repeat(24))));
    }
}
