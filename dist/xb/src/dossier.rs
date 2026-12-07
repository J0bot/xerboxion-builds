//! ▣ Le dossier xerboxion (RS-7 05.12 : « le xerboxion, ce sera toujours, dans ton dossier, user/xerboxion ; il n'y a pas d'autre
//! endroit » ; « tu as ton dossier ploxions, avec tes ploxions ; tu as le dossier nexus, avec les labos du nexus »).
//!
//! xb prépare, sans rien déplacer ni effacer :
//!   ploxions/                 tes ploxions (le cœur y charge déjà ses .wasm)
//!   nexus/<labo>/labo.json    un labo du nexus où tu es relié (son nom, son adresse ; JAMAIS un jeton), un par profil de xb
//!
//! Les miroirs que le cœur tire des autres boxions restent dans boxions/<nom>/ : le cœur (crates/xerboxion-host/src/home.rs) les
//! sert en LECTURE SEULE (?racine=boxions) et refuse un lien qui sort de cette racine ; nexus/ y est « ce qui est partagé », en
//! écriture. Les déplacer dans nexus/ (ou y mettre un lien) les rendrait modifiables, ou cesserait de les servir. Donc nexus/<nom>/
//! les NOMME : labo.json dit « miroir : boxions/<nom> », et xb dossier les montre à leur place de labo du nexus. Rien n'est déplacé ;
//! revenir en arrière = effacer les labo.json que xb a écrits (il n'écrit jamais par-dessus un fichier existant).

use crate::{conf, term};
use serde_json::{json, Map, Value};
use std::path::Path;

pub fn nom_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 64 && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(c))
}

/// Les labos du nexus de cet appareil : (nom, adresse), d'après les profils de xb (et l'adresse du compte).
pub fn labos(k: &Map<String, Value>) -> Vec<(String, String)> {
    let mut l: Vec<(String, String)> = vec![];
    let mut ajout = |u: &str| {
        let u = u.trim_end_matches('/').to_string();
        if !(u.starts_with("https://") || u.starts_with("http://")) || u.chars().any(|c| c.is_whitespace()) {
            return;
        }
        let n = conf::nom_nexus(&u);
        if nom_ok(&n) && !l.iter().any(|(a, _)| *a == n) {
            l.push((n, u));
        }
    };
    if let Some(u) = conf::chaine(k, "url") {
        ajout(u);
    }
    if let Some(p) = k.get("profils").and_then(|v| v.as_object()) {
        for v in p.values() {
            if let Some(u) = v.get("url").and_then(|x| x.as_str()) {
                ajout(u);
            }
        }
    }
    l
}

/// Les miroirs du cœur : boxions/<nom>/ (des dossiers, pas des liens).
pub fn miroirs() -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(conf::home().join("boxions"))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| nom_ok(n))
                .collect()
        })
        .unwrap_or_default();
    l.sort();
    l
}

fn ecrire_si_absent(f: &Path, v: &Value) -> std::io::Result<bool> {
    if f.exists() {
        return Ok(false);
    }
    std::fs::create_dir_all(f.parent().unwrap())?;
    std::fs::write(f, serde_json::to_string_pretty(v).unwrap_or_default() + "\n")?;
    Ok(true)
}

/// Prépare le dossier (idempotent, sans rien déplacer ni écraser). Rend ce qui a été créé.
pub fn preparer(k: &Map<String, Value>, dire: bool) -> Vec<String> {
    let h = conf::home();
    let mut faits = vec![];
    for d in ["ploxions", "nexus"] {
        let p = h.join(d);
        if !p.exists() && std::fs::create_dir_all(&p).is_ok() {
            faits.push(format!("{d}/"));
        }
    }
    let quand = conf::maintenant();
    for (n, u) in labos(k) {
        let v = json!({ "nom": n, "url": u, "depuis": quand, "note": "un labo du nexus où cet appareil est relié (xb dossier). Jamais un jeton ici : ils restent dans etat/." });
        if let Ok(true) = ecrire_si_absent(&h.join("nexus").join(&n).join("labo.json"), &v) {
            faits.push(format!("nexus/{n}/labo.json"));
        }
    }
    for n in miroirs() {
        let v = json!({ "nom": n, "miroir": format!("boxions/{n}"), "depuis": quand, "note": "le miroir de ce boxion reste dans boxions/ (le cœur le sert en lecture seule) ; ici, il est nommé comme un labo du nexus." });
        if let Ok(true) = ecrire_si_absent(&h.join("nexus").join(&n).join("labo.json"), &v) {
            faits.push(format!("nexus/{n}/labo.json"));
        }
    }
    if dire {
        for f in &faits {
            println!("  {} {f}", term::vert(term::sym("✓", "+")));
        }
    }
    faits
}

fn compte(p: &Path) -> usize {
    std::fs::read_dir(p).map(|rd| rd.count()).unwrap_or(0)
}

pub fn montrer(json_out: bool) {
    let k = conf::lire();
    let faits = preparer(&k, false);
    let h = conf::home();
    let mut nexus: Vec<Value> = vec![];
    if let Ok(rd) = std::fs::read_dir(h.join("nexus")) {
        let mut l: Vec<_> = rd.flatten().filter(|e| e.path().join("labo.json").is_file()).collect();
        l.sort_by_key(|e| e.file_name());
        for e in l {
            let v: Value = std::fs::read_to_string(e.path().join("labo.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
            nexus.push(json!({ "nom": e.file_name().to_string_lossy(), "url": v["url"], "miroir": v["miroir"] }));
        }
    }
    if json_out {
        println!("{}", json!({ "ok": true, "home": h.display().to_string(), "crees": faits, "nexus": nexus }));
        return;
    }
    println!("{} {}", term::cyan(&format!("{} ton dossier xerboxion", term::sym("▣", "#"))), term::pale(&h.display().to_string()));
    let ligne = |nom: &str, quoi: &str| {
        let p = h.join(nom);
        let la = p.exists();
        let m = if la { term::vert(term::sym("▣", "#")) } else { term::pale(term::sym("◌", "o")) };
        let n = if la { format!("{} élément(s)", compte(&p)) } else { "pas encore".into() };
        println!("  {m} {:<10} {}{}", format!("{nom}/"), quoi, term::pale(&format!("  · {n}")));
    };
    ligne("ploxions", "tes ploxions");
    ligne("nexus", "les labos du nexus");
    for v in &nexus {
        let n = v["nom"].as_str().unwrap_or("");
        let quoi = match (v["url"].as_str(), v["miroir"].as_str()) {
            (Some(u), _) => u.to_string(),
            (_, Some(m)) => format!("le miroir dans {m}/ (lecture seule)"),
            _ => String::new(),
        };
        println!("      {} {n:<14} {}", term::cyan(term::sym("◇", "<>")), term::pale(&quoi));
    }
    ligne("atelier", "tes brouillons de ploxions (xb nouveau, xb dev)");
    ligne("natif", "le kit natif (le cœur, le xer)");
    ligne("jeu", "le jeu xbxr");
    ligne("musique", "tes sons");
    ligne("etat", "l'état de xb et du cœur (privé : les jetons, jamais dans un .xos)");
    if h.join("boxions").exists() {
        ligne("boxions", "les miroirs des autres boxions (le cœur, lecture seule)");
    }
    if !faits.is_empty() {
        println!("  {}", term::pale(&format!("créé maintenant : {}", faits.join(", "))));
    }
    println!("  {}", term::pale("tout le dossier en un fichier : xb xos"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms() {
        assert!(nom_ok("j0bot"));
        assert!(nom_ok("mysonied-2"));
        assert!(!nom_ok(".."));
        assert!(!nom_ok("a/b"));
        assert!(!nom_ok(""));
    }

    #[test]
    fn labos_des_profils_sans_doublon() {
        let k: Map<String, Value> = serde_json::from_value(json!({
            "url": "https://labo.j0bot.ch", "jeton": "xj_secret",
            "profils": { "j0bot": { "url": "https://labo.j0bot.ch", "jeton": "xj_secret" }, "januscraft": { "url": "https://labo.januscraft.com/", "jeton": "xj_autre" } }
        }))
        .unwrap();
        let l = labos(&k);
        assert_eq!(l, vec![("j0bot".into(), "https://labo.j0bot.ch".into()), ("januscraft".into(), "https://labo.januscraft.com".into())]);
    }
}
