//! xb changelog (07.12.2026). RS-7 : « xb changelog, pour avoir le ploxion changelog dans xb en mode xeroction ».
//! Le même historique que le ploxion changelog du labo (`/px/changelog.json`, distillé des commits) : jour par jour, chaque tsoin
//! avec sa signature (rs-1, rs-4, rs-7…), ce qu'il a touché (+/−) et ses ploxions. À partir du mode xeroction (le compte).
//!
//!   xb changelog [--jours N] [--ploxion <id>] [--tag <fix|bion|idee…>] [--qui <rs-1>] [--max N]

use crate::{conf, modes, term};
use serde_json::Value;

pub fn lancer(jours: Option<String>, ploxion: Option<String>, tag: Option<String>, qui: Option<String>, max: Option<String>) -> i32 {
    let k = conf::lire();
    let niveau = modes::niveau_de(&k);
    if matches!(niveau, "bion" | "xion") {
        println!("  ◌ le changelog est au mode xeroction (le compte) : xb login, puis xb changelog (tu es en mode {niveau})");
        return 1;
    }
    let base = conf::chaine(&k, "url").unwrap_or("https://labo.j0bot.ch").trim_end_matches('/').to_string();
    let att = term::Attente::new("je lis le changelog…");
    let r = crate::connexion::agent(15).get(&format!("{base}/px/changelog.json")).call();
    drop(att);
    let j: Value = match r.ok().and_then(|r| r.into_string().ok()).and_then(|t| serde_json::from_str(&t).ok()) {
        Some(j) => j,
        None => {
            println!("  ✗ le changelog ne répond pas ({base}/px/changelog.json)");
            return 1;
        }
    };
    let n_jours: usize = jours.and_then(|x| x.parse().ok()).unwrap_or(1);
    let n_max: usize = max.and_then(|x| x.parse().ok()).unwrap_or(60);
    println!();
    println!(
        "  {} le changelog · {} tsoins du {} au {} · tête {}",
        term::vert("⧗"),
        j["count"],
        j["period"]["from"].as_str().unwrap_or("?"),
        j["period"]["to"].as_str().unwrap_or("?"),
        j["head"].as_str().unwrap_or("")
    );
    let mut montres = 0;
    for d in j["days"].as_array().cloned().unwrap_or_default().iter().take(n_jours) {
        let commits: Vec<&Value> = d["commits"]
            .as_array()
            .map(|v| {
                v.iter()
                    .filter(|c| ploxion.as_ref().map(|p| c["ploxions"].as_array().map(|a| a.iter().any(|x| x.as_str() == Some(p))).unwrap_or(false)).unwrap_or(true))
                    .filter(|c| tag.as_ref().map(|t| c["tags"].as_array().map(|a| a.iter().any(|x| x.as_str() == Some(t))).unwrap_or(false)).unwrap_or(true))
                    .filter(|c| qui.as_ref().map(|q| c["sujet"].as_str().unwrap_or("").starts_with(&format!("{q} "))).unwrap_or(true))
                    .collect()
            })
            .unwrap_or_default();
        if commits.is_empty() {
            continue;
        }
        println!();
        println!("  {} {}  {}", term::cyan("▸"), d["date"].as_str().unwrap_or(""), term::pale(&format!("{} tsoins", commits.len())));
        for c in commits {
            if montres >= n_max {
                break;
            }
            montres += 1;
            let sujet = c["sujet"].as_str().unwrap_or("");
            let (sig, reste) = sujet.split_once(' ').unwrap_or(("", sujet));
            let heure = c["date"].as_str().map(heure_zurich).unwrap_or_default();
            let plus = c["stats"]["+"].as_u64().unwrap_or(0);
            let moins = c["stats"]["-"].as_u64().unwrap_or(0);
            let px: Vec<&str> = c["ploxions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
            println!(
                "    {} {:<6} {}  {}{}",
                term::pale(&heure),
                term::jaune(sig),
                reste,
                term::pale(&format!("+{plus} −{moins}")),
                if px.is_empty() { String::new() } else { term::pale(&format!(" · {}", px.join(", "))) }
            );
        }
    }
    if montres == 0 {
        println!("    ◌ rien pour ce filtre");
    }
    println!();
    println!("  {}", term::pale("xb changelog --jours 7 · --ploxion musique · --tag fix · --qui rs-1 · le ploxion : /px/changelog"));
    0
}

/// « 2026-12-07T14:05:55+00:00 » → « 15:05 » : l'heure de Zurich (la règle : l'heure du téléphone de RS-7). L'heure d'été du dernier
/// dimanche de mars au dernier dimanche d'octobre, à 01:00 UTC.
fn heure_zurich(iso: &str) -> String {
    let n = |a: usize, b: usize| iso.get(a..b).and_then(|x| x.parse::<i64>().ok());
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi)) = (n(0, 4), n(5, 7), n(8, 10), n(11, 13), n(14, 16)) else { return iso.get(11..16).unwrap_or("").to_string() };
    // le jour de la semaine (0 = dimanche), Sakamoto
    let jsem = |y: i64, m: i64, d: i64| {
        let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = if m < 3 { y - 1 } else { y };
        (y + y / 4 - y / 100 + y / 400 + t[(m - 1) as usize] + d) % 7
    };
    let dernier_dimanche = |m: i64| 31 - jsem(y, m, 31);
    let ete = match mo {
        4..=9 => true,
        3 => (d, h) >= (dernier_dimanche(3), 1),
        10 => (d, h) < (dernier_dimanche(10), 1),
        _ => false,
    };
    let hz = (h + if ete { 2 } else { 1 }) % 24;
    format!("{hz:02}:{mi:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn heures() {
        assert_eq!(super::heure_zurich("2026-12-07T14:05:55+00:00"), "15:05");
        assert_eq!(super::heure_zurich("2026-07-01T23:30:00+00:00"), "01:30");
        assert_eq!(super::heure_zurich("2026-03-29T00:30:00+00:00"), "01:30");
        assert_eq!(super::heure_zurich("2026-03-29T01:30:00+00:00"), "03:30");
    }
}
