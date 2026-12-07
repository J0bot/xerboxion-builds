//! xb redondance (07.12.2026) : le DNS suit la santé des machines. RS-7 : « la redondance, et surtout le load balancing, c'est le plus
//! important ; la moitié xerboxion pour moi et l'autre moitié pour le nexus » ; « c'est catastrophique si ça rearrive et qu'on a des
//! utilisateurs ». Plan : my_website2 docs/ops/REDONDANCE.md (étape 2).
//!
//! Un nom (ex. secours.j0bot.ch) a un enregistrement A par machine (le labo, n1…). À chaque passage :
//!   · chaque machine est sondée (une réponse HTTP sur le port 80 avec le bon Host, en 5 s : n'importe quel code = vivante) ;
//!   · une machine morte dont l'adresse est dans le DNS → l'adresse est retirée, SAUF si c'est la dernière vivante du nom
//!     (on ne vide jamais un nom : mieux vaut une adresse morte que pas d'adresse du tout) ;
//!   · une machine revenue dont l'adresse manque → elle est remise.
//! Par défaut : à blanc (dit ce qu'il ferait). `--appliquer` : le fait, par l'API d'Infomaniak (v2 /zones/<zone>/records), avec le jeton de
//! ~/.config/infomaniak/jeton (jamais affiché). Prévu pour tourner chaque minute sur chaque machine (un minuteur), chacune voyant l'autre.

use serde_json::{json, Value};
use std::time::Duration;

const API: &str = "https://api.infomaniak.com/2/zones";

pub struct Opts {
    pub nom: String,
    pub machines: Vec<(String, String)>,
    pub appliquer: bool,
    pub ttl: u32,
    pub json: bool,
}

fn jeton() -> Result<String, String> {
    let f = crate::conf::dossier_perso().join(".config/infomaniak/jeton");
    let t = std::fs::read_to_string(&f).map_err(|_| format!("{} : jeton Infomaniak absent", f.display()))?;
    let t = t.trim().to_string();
    if t.is_empty() {
        return Err("jeton Infomaniak vide".into());
    }
    Ok(t)
}

/// zone et sous-nom : « secours.j0bot.ch » → (« j0bot.ch », « secours ») ; « j0bot.ch » → (« j0bot.ch », « . »)
fn decouper(nom: &str) -> (String, String) {
    let parts: Vec<&str> = nom.trim_end_matches('.').split('.').collect();
    if parts.len() <= 2 {
        return (parts.join("."), ".".into());
    }
    let zone = parts[parts.len() - 2..].join(".");
    (zone, parts[..parts.len() - 2].join("."))
}

/// Vivante = une réponse HTTP sur ip:80 avec Host: nom, en 5 s (un 301 vers HTTPS compte : le serveur répond).
fn vivante(ip: &str, nom: &str) -> bool {
    let a = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).redirects(0).build();
    match a.get(&format!("http://{ip}/")).set("Host", nom).call() {
        Ok(_) => true,
        // Sécu (n1, 07.12) : un 502/503 (proxy vivant, service mort) ne garde pas une IP dans le DNS.
        Err(ureq::Error::Status(code, _)) => code < 500,
        Err(_) => false,
    }
}

fn enregistrements(j: &str, zone: &str, source: &str) -> Result<Vec<(u64, String)>, String> {
    let r = ureq::get(&format!("{API}/{zone}/records"))
        .set("Authorization", &format!("Bearer {j}"))
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|e| format!("API Infomaniak : {e}"))?;
    let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or("API Infomaniak : réponse illisible")?;
    if v["result"] != json!("success") {
        return Err(format!("API Infomaniak : {}", v["error"]));
    }
    let src = |r: &Value| r["source"].as_str().map(|s| if s.is_empty() { "." } else { s }).unwrap_or(".").to_string();
    Ok(v["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|r| r["type"] == json!("A") && src(r) == source)
                .filter_map(|r| Some((r["id"].as_u64()?, r["target"].as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default())
}

fn ajouter(j: &str, zone: &str, source: &str, ip: &str, ttl: u32) -> Result<(), String> {
    let r = ureq::post(&format!("{API}/{zone}/records"))
        .set("Authorization", &format!("Bearer {j}"))
        .timeout(Duration::from_secs(20))
        .set("Content-Type", "application/json")
        .send_string(&json!({ "source": source, "type": "A", "target": ip, "ttl": ttl }).to_string())
        .map_err(|e| format!("ajout {ip} : {e}"))?;
    let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    if v["result"] == json!("success") { Ok(()) } else { Err(format!("ajout {ip} : {}", v["error"])) }
}

fn retirer(j: &str, zone: &str, id: u64) -> Result<(), String> {
    let r = ureq::delete(&format!("{API}/{zone}/records/{id}"))
        .set("Authorization", &format!("Bearer {j}"))
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|e| format!("retrait {id} : {e}"))?;
    let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    if v["result"] == json!("success") { Ok(()) } else { Err(format!("retrait {id} : {}", v["error"])) }
}

/// Ce qu'il faut faire, sans réseau (testable) : (à ajouter : ip), (à retirer : id, ip). Jamais vider le nom.
pub fn decider(machines: &[(String, String, bool)], dns: &[(u64, String)]) -> (Vec<String>, Vec<(u64, String)>) {
    let vivantes: Vec<&String> = machines.iter().filter(|m| m.2).map(|m| &m.1).collect();
    let ajouts: Vec<String> = vivantes.iter().filter(|ip| !dns.iter().any(|d| d.1.as_str() == ip.as_str())).map(|s| s.to_string()).collect();
    let mut retraits: Vec<(u64, String)> = dns
        .iter()
        .filter(|d| machines.iter().any(|m| m.1 == d.1 && !m.2))
        .cloned()
        .collect();
    // après le passage, il doit rester au moins une adresse : sinon on garde les mortes (le nom ne doit jamais être vide)
    let restants = dns.len() - retraits.len() + ajouts.len();
    if restants == 0 {
        retraits.clear();
    }
    (ajouts, retraits)
}

pub fn lancer(o: Opts) -> i32 {
    let (zone, source) = decouper(&o.nom);
    let j = match jeton() {
        Ok(j) => j,
        Err(e) => crate::sortie::stop(&e),
    };
    let sondes: Vec<(String, String, bool)> = o.machines.iter().map(|(n, ip)| (n.clone(), ip.clone(), vivante(ip, &o.nom))).collect();
    let dns = match enregistrements(&j, &zone, &source) {
        Ok(d) => d,
        Err(e) => crate::sortie::stop(&e),
    };
    let (ajouts, retraits) = decider(&sondes, &dns);
    let mut erreurs = vec![];
    if o.appliquer {
        for ip in &ajouts {
            if let Err(e) = ajouter(&j, &zone, &source, ip, o.ttl) {
                erreurs.push(e);
            }
        }
        for (id, _) in &retraits {
            if let Err(e) = retirer(&j, &zone, *id) {
                erreurs.push(e);
            }
        }
    }
    if o.json {
        println!(
            "{}",
            json!({ "nom": o.nom, "machines": sondes.iter().map(|m| json!({ "nom": m.0, "ip": m.1, "vivante": m.2 })).collect::<Vec<_>>(),
                    "dns": dns.iter().map(|d| d.1.clone()).collect::<Vec<_>>(), "ajouts": ajouts, "retraits": retraits.iter().map(|r| r.1.clone()).collect::<Vec<_>>(),
                    "applique": o.appliquer, "erreurs": erreurs })
        );
        return if erreurs.is_empty() { 0 } else { 1 };
    }
    use crate::term;
    println!("  {} {}", term::cyan("⇄ redondance"), o.nom);
    for (n, ip, v) in &sondes {
        let dans = dns.iter().any(|d| &d.1 == ip);
        println!("    {} {:<10} {:<16} {}", if *v { term::vert("✓") } else { term::rouge("✗") }, n, ip, term::pale(if dans { "dans le DNS" } else { "hors du DNS" }));
    }
    let verbe = if o.appliquer { "" } else { "(à blanc) " };
    for ip in &ajouts {
        println!("    {} {verbe}remettre {ip}", term::vert("+"));
    }
    for (_, ip) in &retraits {
        println!("    {} {verbe}retirer {ip}", term::jaune("−"));
    }
    if ajouts.is_empty() && retraits.is_empty() {
        println!("    {}", term::pale("rien à changer"));
    }
    for e in &erreurs {
        println!("    {} {e}", term::rouge("✗"));
    }
    if !o.appliquer && !(ajouts.is_empty() && retraits.is_empty()) {
        println!("    {}", term::pale("--appliquer pour le faire"));
    }
    if erreurs.is_empty() { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(n: &str, ip: &str, v: bool) -> (String, String, bool) {
        (n.into(), ip.into(), v)
    }

    #[test]
    fn decoupe_les_noms() {
        assert_eq!(decouper("secours.j0bot.ch"), ("j0bot.ch".into(), "secours".into()));
        assert_eq!(decouper("a.b.j0bot.ch"), ("j0bot.ch".into(), "a.b".into()));
        assert_eq!(decouper("j0bot.ch"), ("j0bot.ch".into(), ".".into()));
    }

    #[test]
    fn retire_la_morte_remet_la_revenue() {
        let dns = vec![(1, "1.1.1.1".to_string()), (2, "2.2.2.2".to_string())];
        let (a, r) = decider(&[m("labo", "1.1.1.1", true), m("n1", "2.2.2.2", false)], &dns);
        assert!(a.is_empty());
        assert_eq!(r, vec![(2, "2.2.2.2".to_string())]);
        let (a, r) = decider(&[m("labo", "1.1.1.1", true), m("n1", "2.2.2.2", true)], &dns[..1]);
        assert_eq!(a, vec!["2.2.2.2".to_string()]);
        assert!(r.is_empty());
    }

    #[test]
    fn ne_vide_jamais_le_nom() {
        let dns = vec![(1, "1.1.1.1".to_string()), (2, "2.2.2.2".to_string())];
        let (a, r) = decider(&[m("labo", "1.1.1.1", false), m("n1", "2.2.2.2", false)], &dns);
        assert!(a.is_empty() && r.is_empty());
    }
}
