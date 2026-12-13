//! π du CubionLink (07.12.2026). RS-7 : « en 2000 on n'avait pas de chiffres de π ; en 2027, on en a 27 ; en 9077, on en aura 7 077 » ;
//! « ils vont tous se synchroniser le 1er janvier 2027 : un chiffre de π de plus, exactement au même instant » ; « le nombre de chiffres de
//! π, c'est le meilleur moyen de dater un truc » ; « il faut toujours un écran qui montre à combien de chiffres de π on est ».
//!   xb xion pi        la profondeur d'ici (l'année − 2000, à Zurich), ses chiffres, et le prochain +1

const PI: &str = include_str!("../../clp/pi.txt");

/// L'heure de Zurich en hiver (UTC+1) suffit : le saut est à minuit le 1er janvier, en plein hiver.
fn annee_zurich(unix: i64) -> i64 {
    let jours = (unix + 3600).div_euclid(86400);
    let z = jours + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    yoe + era * 400 + if m <= 2 { 1 } else { 0 }
}

/// Le 1er janvier de l'année a, à minuit à Zurich (en secondes Unix).
fn nouvel_an(a: i64) -> i64 {
    let y = a - 1;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = 306; // le 1er janvier, dans le calendrier qui commence en mars
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe - 719468) * 86400 - 3600
}

pub fn profondeur(unix: i64) -> i64 {
    annee_zurich(unix) - 2000
}

pub fn lancer() -> i32 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let d = profondeur(now);
    let a = annee_zurich(now);
    let reste = nouvel_an(a + 1) - now;
    println!();
    println!("  π {d}   ({a})");
    println!("  {}.{}", &PI[..1], &PI[1..(d as usize).min(PI.len())]);
    println!("  +1 → {} dans {} j {} h {} min (le 1er janvier {} à minuit, heure de Zurich, le même instant pour tous)", d + 1, reste / 86400, reste % 86400 / 3600, reste % 3600 / 60, a + 1);
    println!("  {} chiffres de π gardés : assez jusqu'en {}", PI.len(), 2000 + PI.len() - 1);
    println!();
    0
}

/// xb xion pi check (07.12, RS-7 : « un check de π pour tout le xion entier, et sur coord aussi ») : chaque appareil du compte dit à
/// combien de chiffres il en est (son battement, CubionLink) ; tous doivent dire la même chose qu'ici. --coord pose le bilan dans coord.
pub fn check(coord: bool) -> i32 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let d = profondeur(now);
    let chiffres = format!("{}.{}", &PI[..1], &PI[1..(d as usize).min(PI.len())]);
    let (mut bons, mut faux, mut muets) = (vec![], vec![], vec![]);
    for a in crate::presence::appareils() {
        let nom = a["nom"].as_str().unwrap_or("?").to_string();
        let vivant = a["vivant"].as_bool().unwrap_or(false);
        let p = a["infos"]["pi"].as_str().and_then(|x| x.trim_matches('"').parse::<i64>().ok()).or_else(|| a["infos"]["pi"].as_i64());
        match p {
            Some(x) if x == d => bons.push(format!("{nom}{}", if vivant { "" } else { " (endormi)" })),
            Some(x) => faux.push(format!("{nom} : π {x}")),
            None => muets.push(nom),
        }
    }
    // un même appareil peut avoir plusieurs fiches (anciennes clés) : une fois chacun ; un nom à π d ne compte plus comme muet
    let base = |x: &String| x.split(" (").next().unwrap_or(x).split(" : ").next().unwrap_or(x).to_string();
    bons.sort();
    bons.dedup_by(|a, b| base(a) == base(b));
    let vus: Vec<String> = bons.iter().chain(faux.iter()).map(base).collect();
    muets.retain(|m| !vus.contains(m));
    muets.sort();
    muets.dedup();
    faux.sort();
    faux.dedup();
    println!();
    println!("  π {d} ici : {chiffres}");
    println!("  {} {} appareil(s) à π {d} : {}", crate::term::vert("✓"), bons.len(), bons.join(", "));
    if !faux.is_empty() {
        println!("  ✗ {} pas d'accord : {}", faux.len(), faux.join(", "));
    }
    if !muets.is_empty() {
        println!("  ◌ {} sans π (un xb d'avant CubionLink, ou un ESP : xb maj, ou reflasher) : {}", muets.len(), muets.join(", "));
    }
    println!();
    if coord {
        let msg = format!(
            "◈ check π du xion : π {d} = {chiffres} ({d} chiffres, {} au 1er janvier). ✓ {} à π {d} : {}{}{}",
            d + 1,
            bons.len(),
            bons.join(", "),
            if faux.is_empty() { String::new() } else { format!(" · ✗ pas d'accord : {}", faux.join(", ")) },
            if muets.is_empty() { String::new() } else { format!(" · ◌ sans π : {}", muets.join(", ")) }
        );
        return crate::passer_ou_dire(&["coord".into(), msg]);
    }
    if faux.is_empty() { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn le_saut() {
        let na = nouvel_an(2027); // 2026-12-31T23:00:00Z
        assert_eq!(na, 1798758000);
        assert_eq!(profondeur(na - 1), 26);
        assert_eq!(profondeur(na), 27);
        assert!(PI.starts_with("3141592653589793238") && PI.len() >= 9077);
    }
}
