//! Le dossier xerboxion et l'état de xb : <xerboxion>/etat/xb.json, LE MÊME fichier que xb.mjs.
//! On lit un objet JSON et on le réécrit en gardant tous ses champs (ceux que le Rust ne connaît pas encore aussi).
//! Droits 0600 hors Windows (il y a le jeton dedans).

use serde_json::{Map, Value};
use std::path::PathBuf;

pub fn dossier_perso() -> PathBuf {
    let v = if cfg!(windows) { std::env::var_os("USERPROFILE") } else { std::env::var_os("HOME") };
    v.map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// `$XERBOXION_HOME`, sinon `~/xerboxion` (le même que xb.mjs et le cœur).
pub fn home() -> PathBuf {
    match std::env::var_os("XERBOXION_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => dossier_perso().join("xerboxion"),
    }
}

pub fn fichier() -> PathBuf {
    home().join("etat").join("xb.json")
}

pub fn lire() -> Map<String, Value> {
    std::fs::read_to_string(fichier())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| if let Value::Object(m) = v { Some(m) } else { None })
        .unwrap_or_default()
}

pub fn ecrire(k: &Map<String, Value>) -> std::io::Result<()> {
    let f = fichier();
    std::fs::create_dir_all(f.parent().unwrap())?;
    let t = serde_json::to_string_pretty(&Value::Object(k.clone())).unwrap_or_default() + "\n";
    let neuf = f.with_extension("json.neuf");
    {
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut o = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&neuf)?;
            o.write_all(t.as_bytes())?;
        }
        #[cfg(not(unix))]
        std::fs::write(&neuf, t.as_bytes())?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&neuf, std::fs::Permissions::from_mode(0o600));
    }
    // Windows : rename ne remplace pas toujours un fichier existant
    if cfg!(windows) {
        let _ = std::fs::remove_file(&f);
    }
    std::fs::rename(&neuf, &f)
}

pub fn chaine<'a>(k: &'a Map<String, Value>, cle: &str) -> Option<&'a str> {
    k.get(cle).and_then(|v| v.as_str()).filter(|s| !s.is_empty())
}

pub fn connecte(k: &Map<String, Value>) -> bool {
    chaine(k, "url").is_some() && chaine(k, "jeton").is_some()
}

pub fn nom_bion(k: &Map<String, Value>) -> Option<String> {
    k.get("bion").and_then(|b| b.get("nom")).and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty())
}

/// Sécu (n1, 07.12) : une adresse de nexus acceptable pour un jeton ou un binaire : https, ou
/// http seulement vers cette machine (localhost, 127.0.0.1, [::1], *.localhost).
pub fn url_sure(u: &str) -> bool {
    if u.starts_with("https://") {
        return true;
    }
    let Some(reste) = u.strip_prefix("http://") else { return false };
    let hote = reste.split(['/', '?', '#']).next().unwrap_or("");
    let hote = hote.rsplit('@').next().unwrap_or("");
    let nom = if let Some(r) = hote.strip_prefix('[') { r.split(']').next().unwrap_or("") } else { hote.split(':').next().unwrap_or("") };
    let nom = nom.to_ascii_lowercase();
    nom == "localhost" || nom == "127.0.0.1" || nom == "::1" || nom.ends_with(".localhost")
}

pub fn url(k: &Map<String, Value>) -> String {
    chaine(k, "url").unwrap_or("https://labo.j0bot.ch").trim_end_matches('/').to_string()
}

/// Un nom de bion : sans caractères de contrôle ni < >, 40 caractères au plus (comme xb.mjs).
pub fn propre_nom(s: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_control() && *c != '<' && *c != '>').collect();
    t.trim().chars().take(40).collect()
}

/// L'heure ISO 8601 (UTC), sans dépendance.
pub fn maintenant() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    iso(s)
}

pub fn iso(s: u64) -> String {
    let (j, r) = ((s / 86400) as i64, s % 86400);
    // jours → date civile (Howard Hinnant)
    let z = j + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z", y, m, d, r / 3600, (r % 3600) / 60, r % 60)
}

/// Le nom court d'un nexus d'après son adresse : labo.j0bot.ch → j0bot, labo.januscraft.com → januscraft (comme nomNexus de xb.mjs).
pub fn nom_nexus(url: &str) -> String {
    let sans = url.split("://").nth(1).unwrap_or(url);
    let hote = sans.split(['/', ':', '?', '#']).next().unwrap_or("").to_lowercase();
    let hote = hote.strip_prefix("labo.").or_else(|| hote.strip_prefix("www.")).unwrap_or(&hote).to_string();
    let n = hote.split('.').next().unwrap_or("").to_string();
    if n.is_empty() { "nexus".into() } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_connu() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1796545617), "2026-12-06T08:26:57.000Z");
    }

    #[test]
    fn noms_de_nexus() {
        assert_eq!(nom_nexus("https://labo.j0bot.ch"), "j0bot");
        assert_eq!(nom_nexus("https://labo.januscraft.com/"), "januscraft");
        assert_eq!(nom_nexus("http://127.0.0.1:8000"), "127");
        assert_eq!(nom_nexus("https://xerboxion.org"), "xerboxion");
    }

    #[test]
    fn nom_propre() {
        assert_eq!(propre_nom("  Mysonied\u{7}<b> "), "Mysoniedb");
        assert_eq!(propre_nom(&"x".repeat(60)).len(), 40);
    }
}
