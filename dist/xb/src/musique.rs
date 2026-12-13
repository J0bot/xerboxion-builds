//! xb musique tout · xb musique xerkion (07.12.2026). RS-7 : « il faut déjà télécharger tous les sons et toutes les playlists, comme ça je peux
//! tout avoir sur RINCAX04, et après le xerkion son : je peux juste tout transférer sur le xerkion son, c'est exactement ça le concept ».
//!
//!   xb musique tout                       tous tes sons (une fois), puis chaque playlist et sa liste .m3u, dans <Musique>/xerboxion
//!   xb musique xerkion [--vers F:\]        tout ça copié sur le xerkion son (le lecteur Aiandcc M6 branché en USB : un disque) ; seulement
//!                                          ce qui manque ou a changé ; le disque est retenu pour la prochaine fois
//! Le téléchargement lui-même est encore le xb JS (xb musique telecharger) ; xb l'enchaîne.

use crate::{conf, term};
use std::io::Read;
use std::path::{Path, PathBuf};

fn dossier() -> PathBuf {
    let h = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    h.join(if cfg!(windows) { "Music" } else { "Musique" }).join("xerboxion")
}

pub fn tout() -> i32 {
    let k = conf::lire();
    let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else {
        println!("  ✗ cet appareil n'est pas connecté (xb login)");
        return 1;
    };
    let r = crate::connexion::agent_jeton(20).get(&format!("{}/musique/playlists", url.trim_end_matches('/'))).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").call();
    let j: serde_json::Value = r.ok().and_then(|r| r.into_string().ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let listes: Vec<String> = j["playlists"]
        .as_array()
        .or(j.as_array())
        .map(|v| v.iter().filter_map(|p| p["nom"].as_str().or(p["name"].as_str()).map(String::from)).collect())
        .unwrap_or_default();
    println!("  {} tous tes sons, puis {} playlist(s)", term::cyan("♫"), listes.len());
    let mut code = crate::passer_ou_dire(&["musique".into(), "telecharger".into(), "tout".into()]);
    for (i, l) in listes.iter().enumerate() {
        println!("  {} {}/{} · {l}", term::cyan("▸"), i + 1, listes.len());
        // les sons sont déjà là : chaque playlist n'écrit que sa liste .m3u
        if crate::passer_ou_dire(&["musique".into(), "telecharger".into(), l.clone()]) != 0 {
            code = 1;
        }
    }
    // (07.12, RS-7 : « que les playlists, albums, artistes et images du son soient dans le xerkion son ») : chaque son reçoit ses tags
    // (titre, artiste, album, la pochette) ; le lecteur les affiche ; les playlists, ce sont les .m3u
    let ids: Vec<(String, i64)> = j["playlists"]
        .as_array()
        .or(j.as_array())
        .map(|v| v.iter().filter_map(|p| Some((p["nom"].as_str().or(p["name"].as_str())?.to_string(), p["id"].as_i64()?))).collect())
        .unwrap_or_default();
    let n = etiqueter_tout(&url, &jeton, &ids);
    println!("  {} dans {} · {n} sons étiquetés (titre, artiste, album, pochette) · sur le xerkion son : xb musique xerkion", term::vert("✓"), dossier().display());
    code
}

/// Comme le xb JS (normMus, motsMus) : les mots d'un titre, sans accents ni ponctuation, sans les mots vides.
fn norm(x: &str) -> String {
    let sans: String = x
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    sans.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn mots(x: &str) -> Vec<String> {
    const VIDES: &[&str] = &["the", "feat", "ft", "original", "mix", "remix", "edit", "version", "remastered", "official", "audio", "video", "de", "la", "le", "les", "et", "and"];
    norm(x).split(' ').filter(|w| w.len() > 1 && !VIDES.contains(w)).map(String::from).collect()
}

fn fichier_pour(titre: &str, artistes: &[String], fichiers: &[(PathBuf, String)]) -> Option<PathBuf> {
    let mt = mots(titre);
    if mt.is_empty() {
        return None;
    }
    let art: Vec<String> = artistes.iter().flat_map(|a| mots(a)).collect();
    let mut best: Option<(usize, &PathBuf)> = None;
    for (p, n) in fichiers {
        if !mt.iter().all(|w| n.contains(&format!(" {w} "))) {
            continue;
        }
        let sc = 10 + art.iter().filter(|w| n.contains(&format!(" {w} "))).count();
        if best.map(|b| sc > b.0).unwrap_or(true) {
            best = Some((sc, p));
        }
    }
    best.map(|b| b.1.clone())
}

fn etiqueter(f: &Path, titre: &str, artiste: &str, album: &str, pochette: Option<Vec<u8>>) -> Result<(), String> {
    use lofty::prelude::*;
    let mut tf = lofty::read_from_path(f).map_err(|e| e.to_string())?;
    let tt = tf.primary_tag_type();
    if tf.primary_tag_mut().is_none() {
        tf.insert_tag(lofty::tag::Tag::new(tt));
    }
    let tag = tf.primary_tag_mut().ok_or("pas de tag")?;
    tag.set_title(titre.to_string());
    if !artiste.is_empty() {
        tag.set_artist(artiste.to_string());
    }
    if !album.is_empty() {
        tag.set_album(album.to_string());
    }
    if let Some(p) = pochette {
        tag.remove_picture_type(lofty::picture::PictureType::CoverFront);
        tag.push_picture(lofty::picture::Picture::new_unchecked(lofty::picture::PictureType::CoverFront, Some(lofty::picture::MimeType::Jpeg), None, p));
    }
    tag.save_to_path(f, lofty::config::WriteOptions::default()).map_err(|e| e.to_string())
}

/// Les playlists du labo → les tags de chaque son trouvé ici. Un son déjà étiqueté (etat/musique-tags.json : nom et taille) est sauté.
fn etiqueter_tout(url: &str, jeton: &str, listes: &[(String, i64)]) -> usize {
    let d = dossier();
    let ext = ["mp3", "m4a", "flac", "ogg", "opus", "wav", "aac"];
    let fichiers: Vec<(PathBuf, String)> = std::fs::read_dir(&d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()).map(|x| ext.contains(&x.to_lowercase().as_str())).unwrap_or(false))
        .map(|p| {
            let n = format!(" {} ", norm(&p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
            (p, n)
        })
        .collect();
    let etat = conf::home().join("etat").join("musique-tags.json");
    let mut faits: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(&etat).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut pochettes: std::collections::HashMap<String, Option<Vec<u8>>> = Default::default();
    let att = term::Attente::new("j'étiquette tes sons (titre, artiste, album, pochette)…");
    let mut n = 0;
    for (nom_liste, id) in listes {
        let r = crate::connexion::agent_jeton(30).get(&format!("{}/musique/playlist/{id}", url.trim_end_matches('/'))).set("X-Xer-Jeton", jeton).set("Accept", "application/json").call();
        let j: serde_json::Value = r.ok().and_then(|r| r.into_string().ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        for t in j["titres"].as_array().cloned().unwrap_or_default() {
            let titre = t["titre"].as_str().unwrap_or("");
            let artistes: Vec<String> = t["artistes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from).or_else(|| x["nom"].as_str().map(String::from))).collect()).unwrap_or_default();
            let Some(f) = fichier_pour(titre, &artistes, &fichiers) else { continue };
            let cle = f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            let taille = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
            if faits.get(&cle).and_then(|v| v.as_u64()) == Some(taille) {
                continue;
            }
            let album = t["album"].as_str().filter(|a| !a.is_empty()).unwrap_or(nom_liste);
            let pochette = match t["pochette"].as_str().filter(|u| u.starts_with("http")) {
                Some(u) => pochettes
                    .entry(u.to_string())
                    .or_insert_with(|| {
                        ureq::get(u).timeout(std::time::Duration::from_secs(10)).call().ok().and_then(|r| {
                            let mut b = vec![];
                            std::io::Read::read_to_end(&mut r.into_reader().take(2_000_000), &mut b).ok()?;
                            Some(b)
                        })
                    })
                    .clone(),
                None => None,
            };
            if etiqueter(&f, titre, &artistes.join(", "), album, pochette).is_ok() {
                n += 1;
                let taille = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
                faits.insert(cle, serde_json::Value::from(taille));
            }
        }
    }
    drop(att);
    let _ = std::fs::create_dir_all(etat.parent().unwrap());
    let _ = std::fs::write(&etat, serde_json::Value::Object(faits).to_string());
    n
}

fn copier_si_change(de: &Path, vers: &Path) -> std::io::Result<bool> {
    let ta = std::fs::metadata(de)?.len();
    if std::fs::metadata(vers).map(|m| m.len() == ta).unwrap_or(false) {
        return Ok(false);
    }
    let part = vers.with_extension("part");
    std::fs::copy(de, &part)?;
    std::fs::rename(&part, vers)?;
    Ok(true)
}

pub fn xerkion(vers: Option<&str>) -> i32 {
    let mut k = conf::lire();
    let Some(racine) = vers.map(String::from).or_else(|| conf::chaine(&k, "xerkion_son").map(String::from)) else {
        println!("  ✗ où est le xerkion son ? branche-le en USB, puis : xb musique xerkion --vers F:\\ (sa lettre ; retenue ensuite)");
        return 1;
    };
    let racine = PathBuf::from(&racine);
    if !racine.is_dir() {
        println!("  ✗ {} n'est pas là (le lecteur est-il branché, et en mode disque USB ?)", racine.display());
        return 1;
    }
    if vers.is_some() {
        k.insert("xerkion_son".into(), serde_json::Value::String(racine.display().to_string()));
        let _ = conf::ecrire(&k);
    }
    let src = dossier();
    // sur le lecteur : MUSIC/xerboxion, les sons ET les .m3u dans le même dossier (les noms des listes sont relatifs : un lecteur MP3 les lit)
    let dst = racine.join("MUSIC").join("xerboxion");
    if std::fs::create_dir_all(&dst).is_err() {
        println!("  ✗ {} ne s'écrit pas (le lecteur est-il en lecture seule ?)", dst.display());
        return 1;
    }
    let ext = ["mp3", "m4a", "flac", "ogg", "opus", "wav", "aac"];
    let sons: Vec<PathBuf> = std::fs::read_dir(&src).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|x| x.to_str()).map(|x| ext.contains(&x.to_lowercase().as_str())).unwrap_or(false)).collect();
    let listes: Vec<PathBuf> = std::fs::read_dir(src.join("playlists")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "m3u").unwrap_or(false)).collect();
    if sons.is_empty() {
        println!("  ✗ aucun son dans {} : d'abord xb musique tout", src.display());
        return 1;
    }
    let att = term::Attente::new(&format!("je copie {} sons sur le xerkion son…", sons.len()));
    let (mut copies, mut deja, mut rates) = (0, 0, 0);
    for s in &sons {
        match copier_si_change(s, &dst.join(s.file_name().unwrap_or_default())) {
            Ok(true) => copies += 1,
            Ok(false) => deja += 1,
            Err(_) => rates += 1,
        }
    }
    for l in &listes {
        let _ = copier_si_change(l, &dst.join(l.file_name().unwrap_or_default()));
    }
    drop(att);
    println!("  {} le xerkion son ({}) : {copies} copiés, {deja} déjà là{}, {} playlist(s)", term::vert("✓"), dst.display(), if rates > 0 { format!(", {rates} ratés (plus de place ?)") } else { String::new() }, listes.len());
    crate::historique::ajouter("musique xerkion", &format!("{copies} sons vers {}", dst.display()));
    if rates > 0 { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn mots_et_fichier() {
        assert_eq!(super::mots("Time (Original Mix) - Hans Zimmer"), vec!["time", "hans", "zimmer"]);
        let f = vec![(std::path::PathBuf::from("a.mp3"), " hans zimmer time ".to_string()), (std::path::PathBuf::from("b.mp3"), " no time for caution ".to_string())];
        assert_eq!(super::fichier_pour("Time", &["Hans Zimmer".into()], &f), Some(std::path::PathBuf::from("a.mp3")));
    }

    #[test]
    fn etiqueter_un_wav() {
        let d = std::env::temp_dir().join(format!("xb-tag-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let f = d.join("son.wav");
        // un WAV minimal : 8 kHz, mono, 16 bits, 800 échantillons de silence
        let n: u32 = 800 * 2;
        let mut b = vec![];
        b.extend(b"RIFF");
        b.extend((36 + n).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(8000u32.to_le_bytes());
        b.extend(16000u32.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(n.to_le_bytes());
        b.extend(vec![0u8; n as usize]);
        std::fs::write(&f, b).unwrap();
        super::etiqueter(&f, "Time", "Hans Zimmer", "Timeless", None).unwrap();
        use lofty::prelude::*;
        let t = lofty::read_from_path(&f).unwrap();
        let tag = t.primary_tag().unwrap();
        assert_eq!(tag.title().as_deref(), Some("Time"));
        assert_eq!(tag.album().as_deref(), Some("Timeless"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// les sons de ce dossier : (le chemin, ses mots), comme etiqueter_tout
fn fichiers_ici() -> Vec<(PathBuf, String)> {
    let ext = ["mp3", "m4a", "flac", "ogg", "opus", "wav", "aac"];
    std::fs::read_dir(dossier()).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()).map(|x| ext.contains(&x.to_lowercase().as_str())).unwrap_or(false))
        .map(|p| { let n = format!(" {} ", norm(&p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default())); (p, n) })
        .collect()
}

/// (11.12.2026, RS-7 « j'ai pas toute ma musique dans xb labo : des playlists où il manque des sons, et je dois pouvoir changer le lien
/// du son ») : xb musique manque [--json] : chaque son de tes playlists du labo qui n'a pas de fichier ici (son id, son titre, ses
/// artistes, sa playlist, son lien YouTube actuel)
pub fn manque(json_out: bool) -> i32 {
    let k = conf::lire();
    let (Some(url), Some(jeton)) = (conf::chaine(&k, "url").map(String::from), conf::chaine(&k, "jeton").map(String::from)) else { println!("  ✗ cet appareil n'est pas connecté (xb login)"); return 1; };
    let url = url.trim_end_matches('/').to_string();
    let get = |chemin: &str| -> serde_json::Value { crate::connexion::agent_jeton(30).get(&format!("{url}{chemin}")).set("X-Xer-Jeton", &jeton).set("Accept", "application/json").call().ok().and_then(|r| r.into_string().ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() };
    let j = get("/musique/playlists");
    let listes: Vec<(String, i64)> = j["playlists"].as_array().or(j.as_array()).map(|v| v.iter().filter_map(|p| Some((p["nom"].as_str().or(p["name"].as_str())?.to_string(), p["id"].as_i64()?))).collect()).unwrap_or_default();
    let ici = fichiers_ici();
    let mut manquent = vec![];
    let mut total = 0;
    for (nom, id) in &listes {
        let p = get(&format!("/musique/playlist/{id}"));
        for t in p["titres"].as_array().cloned().unwrap_or_default() {
            total += 1;
            let titre = t["titre"].as_str().unwrap_or("").to_string();
            let artistes: Vec<String> = t["artistes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            if fichier_pour(&titre, &artistes, &ici).is_none() {
                let yt = t["sources"].as_array().and_then(|s| s.iter().find(|x| x["service"] == "ytmusic")).and_then(|x| x["id"].as_str()).map(|i| format!("https://youtu.be/{i}"));
                manquent.push(serde_json::json!({ "id": t["id"], "titre": titre, "artistes": artistes, "playlist": nom, "lien": yt }));
            }
        }
    }
    if json_out { println!("{}", serde_json::json!({ "total": total, "manquent": manquent })); return 0; }
    println!("  {} {} sons dans {} playlist(s) ; {} sans fichier ici", term::cyan("♫"), total, listes.len(), manquent.len());
    for m in &manquent { println!("    {:>7}  {} · {}  {}", m["id"], m["titre"].as_str().unwrap_or(""), m["playlist"].as_str().unwrap_or(""), term::pale(m["lien"].as_str().unwrap_or("(pas de lien)"))); }
    if !manquent.is_empty() { println!("    {}", term::pale("un lien faux ou absent : xb musique lien <id> <lien YouTube>")); }
    0
}

/// xb musique lien <id> <lien YouTube> : le nouveau lien du son au labo (le jeton du chaoxion), puis les sons manquants retéléchargés
pub fn lien(id: Option<&str>, lien: Option<&str>) -> i32 {
    let (Some(id), Some(lien)) = (id.and_then(|i| i.parse::<i64>().ok()), lien) else { println!("  xb musique lien <id> <lien YouTube> (les id : xb musique manque)"); return 1; };
    let k = conf::lire();
    let Some(c) = k.get("chaoxion") else { println!("  ✗ il faut le jeton du chaoxion, une fois : xb chaoxion jeton"); return 1; };
    let (u, j) = (c["url"].as_str().unwrap_or("").trim_end_matches('/').to_string(), c["jeton"].as_str().unwrap_or("").to_string());
    if u.is_empty() || j.is_empty() { println!("  ✗ il faut le jeton du chaoxion, une fois : xb chaoxion jeton"); return 1; }
    match crate::connexion::agent_jeton(20).post(&format!("{u}/musique/titre/{id}/source")).set("X-Xer-Jeton", &j).set("Accept", "application/json").send_form(&[("yt", lien)]) {
        Ok(_) => println!("  {} le son {id} a son nouveau lien ; je retélécharge les sons manquants…", term::vert("✓")),
        Err(ureq::Error::Status(c, r)) => { println!("  ✗ le labo refuse ({c}) : {}", r.into_string().unwrap_or_default().chars().take(200).collect::<String>()); return 1; }
        Err(e) => { println!("  ✗ {e}"); return 1; }
    }
    crate::passer_ou_dire(&["musique".into(), "telecharger".into(), "tout".into()])
}
