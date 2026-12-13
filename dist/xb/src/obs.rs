//! ◎ xb obs (10.12.2026). RS-7 : « pour avoir toutes les caméras sur le même xer, en fait c'est OBS » ; « 3 caméras en même temps : l'ordi du
//! babyfoot, la GoPro connectée à RINCAX, la webcam intégrée » (coord #5178). xb parle à OBS par son websocket (obs-websocket v5, dans OBS
//! depuis la 28 : Outils › Paramètres du serveur WebSocket) : la scène « xion » avec toutes les caméras en grille (les locales, et celles que
//! les autres machines servent : xb camera servir), les scènes, le live.
//!
//!   xb obs ouvrir                  (OBS fermé) active son serveur WebSocket (port 4455, un mot de passe né ici et gardé), puis lance OBS
//!   xb obs [etat]                  OBS répond-il ? la scène, le live
//!   xb obs mdp [--hote 127.0.0.1:4455]   le mot de passe du websocket (gardé ici seulement, jamais affiché)
//!   xb obs cameras                 la scène « xion » : chaque caméra branchée + chaque caméra servie du xion, en grille
//!   xb obs ajouter <url|fichier> [nom]   une source vidéo en boucle dans la scène (le logo de Rosa, un flux)
//!   xb obs xer <ploxion|/chemin|url|labo> [nom]   (11.12, RS-7 « partager des xers : des ploxions, des xers du labo, des éléments de xer ») :
//!                                  un ploxion (sa page du labo), une page ou un élément du labo (/coord, /px/…), une adresse, ou « labo » :
//!                                  la fenêtre de xb labo elle-même ; dans la scène « xion », 1280 × 720
//!   xb obs sauver [nom]            (11.12, RS-7 « garde les settings dans le tsoin ») : tout l'état d'OBS (les scènes, chaque source et ses
//!                                  réglages, la place et la taille de chaque source dans sa scène, la scène à l'antenne) dans un tsoin :
//!                                  <xerboxion>/chaoxion/tsoins/obs-<nom|heure>.json, envoyé aussi au chaoxion du labo (xerax/tsoins)
//!   xb obs restaurer <fichier>     le remet : les scènes et les sources qui manquent, leurs réglages, leurs places
//!   xb obs scene <nom>             la scène à l'antenne
//!   xb obs live start|stop         le live (les clés de stream restent dans OBS)
use crate::{conf, term};
use serde_json::{json, Value};
use std::net::TcpStream;
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

type Ws = WebSocket<MaybeTlsStream<TcpStream>>;
const SCENE: &str = "xion";

fn hote() -> String { conf::chaine(&conf::lire(), "obs_hote").unwrap_or("127.0.0.1:4455").to_string() }

fn lire(ws: &mut Ws) -> Option<Value> {
    loop { match ws.read().ok()? { Message::Text(t) => return serde_json::from_str(&t).ok(), Message::Close(_) => return None, _ => {} } }
}

/// la connexion, l'authentification (sha256 : base64(sha256(base64(sha256(mdp + sel)) + défi)))
fn connecter() -> Result<Ws, String> {
    use base64::Engine;
    use sha2::{Digest, Sha256};
    let h = hote();
    let tcp = TcpStream::connect(&h).map_err(|e| format!("OBS ne répond pas sur {h} ({e})\n    → xb obs ouvrir : active le serveur WebSocket d'OBS, garde son mot de passe, et lance OBS (OBS fermé avant)"))?;
    let _ = tcp.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let (mut ws, _) = tungstenite::client(format!("ws://{h}"), MaybeTlsStream::Plain(tcp)).map_err(|e| format!("le websocket d'OBS : {e}"))?;
    let hello = lire(&mut ws).ok_or("OBS n'a pas dit bonjour")?;
    let mut ident = json!({ "op": 1, "d": { "rpcVersion": 1, "eventSubscriptions": 0 } });
    if let Some(a) = hello["d"].get("authentication") {
        let mdp = conf::chaine(&conf::lire(), "obs_mdp").map(String::from).ok_or("OBS demande un mot de passe : xb obs mdp")?;
        let b64 = base64::engine::general_purpose::STANDARD;
        let secret = b64.encode(Sha256::digest(format!("{mdp}{}", a["salt"].as_str().unwrap_or(""))));
        ident["d"]["authentication"] = json!(b64.encode(Sha256::digest(format!("{secret}{}", a["challenge"].as_str().unwrap_or("")))));
    }
    ws.send(Message::Text(ident.to_string().into())).map_err(|e| e.to_string())?;
    let r = lire(&mut ws).ok_or("OBS a refusé la connexion (le mot de passe ? xb obs mdp)")?;
    if r["op"] != 2 { return Err("OBS a refusé la connexion (le mot de passe ? xb obs mdp)".into()); }
    Ok(ws)
}

/// une requête : (réussie, code, la réponse)
fn req(ws: &mut Ws, quoi: &str, donnees: Value) -> (bool, i64, Value) {
    let id = format!("xb-{quoi}-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    if ws.send(Message::Text(json!({ "op": 6, "d": { "requestType": quoi, "requestId": id, "requestData": donnees } }).to_string().into())).is_err() { return (false, 0, Value::Null); }
    while let Some(m) = lire(ws) {
        if m["op"] == 7 && m["d"]["requestId"] == id.as_str() {
            let s = &m["d"]["requestStatus"];
            return (s["result"].as_bool().unwrap_or(false), s["code"].as_i64().unwrap_or(0), m["d"]["responseData"].clone());
        }
    }
    (false, 0, Value::Null)
}

pub fn lancer(args: &[String], hote_opt: Option<String>) -> i32 {
    let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    if let ["mdp", ..] = a.as_slice() {
        let mut k = conf::lire();
        if let Some(h) = hote_opt { k.insert("obs_hote".into(), json!(h)); }
        let m = rpassword::prompt_password("  le mot de passe du websocket d'OBS (Outils › Paramètres du serveur WebSocket) : ").unwrap_or_default();
        if !m.is_empty() { k.insert("obs_mdp".into(), json!(m)); }
        let _ = conf::ecrire(&k);
        println!("  {} gardé ici (jamais affiché) ; OBS sur {}", term::vert("✓"), hote());
        return 0;
    }
    if let ["ouvrir" | "lancer", ..] = a.as_slice() { return ouvrir(); }
    let mut ws = match connecter() { Ok(w) => w, Err(e) => { println!("  ✗ {e}"); return 1; } };
    match a.as_slice() {
        [] | ["etat"] => {
            let (_, _, v) = req(&mut ws, "GetVersion", json!({}));
            let (_, _, s) = req(&mut ws, "GetCurrentProgramScene", json!({}));
            let (_, _, l) = req(&mut ws, "GetStreamStatus", json!({}));
            println!("  {} OBS {} · la scène : {} · le live : {}", term::vert("◎"), v["obsVersion"].as_str().unwrap_or("?"), s["currentProgramSceneName"].as_str().unwrap_or("?"),
                if l["outputActive"].as_bool().unwrap_or(false) { format!("en direct ({})", l["outputTimecode"].as_str().unwrap_or("")) } else { "coupé".into() });
            0
        }
        ["cameras" | "caméras"] => cameras(&mut ws),
        ["ajouter", quoi, rest @ ..] => {
            let nom = rest.first().map(|s| s.to_string()).unwrap_or_else(|| format!("xion · {}", quoi.rsplit('/').next().unwrap_or(quoi)));
            let local = !quoi.contains("://");
            let reglages = json!({ "is_local_file": local, "local_file": if local { std::fs::canonicalize(quoi).map(|p| p.to_string_lossy().to_string()).unwrap_or(quoi.to_string()) } else { String::new() },
                "input": if local { "" } else { quoi }, "looping": true, "restart_on_activate": true, "reconnect_delay_sec": 2 });
            let _ = req(&mut ws, "CreateScene", json!({ "sceneName": SCENE }));
            let (ok, code, _) = req(&mut ws, "CreateInput", json!({ "sceneName": SCENE, "inputName": nom, "inputKind": "ffmpeg_source", "inputSettings": reglages }));
            println!("  {} « {nom} » dans la scène « {SCENE} »{}", if ok || code == 601 { term::vert("✓") } else { "✗".into() }, if code == 601 { " (déjà là)" } else { "" });
            if ok || code == 601 { 0 } else { 1 }
        }
        ["xer", quoi, rest @ ..] => {
            let _ = req(&mut ws, "CreateScene", json!({ "sceneName": SCENE }));
            let (genre, reglages, defaut) = if *quoi == "labo" || *quoi == "xb-labo" {
                // la fenêtre de xb labo (xer-natif.exe), capturée par Windows (WGC) ; trouvée par son exécutable
                if cfg!(windows) { ("window_capture", json!({ "window": "xb labo:eframe:xer-natif.exe", "priority": 2, "method": 2, "cursor": true }), "xer · xb labo".to_string()) }
                else { ("xcomposite_input", json!({ "capture_window": "xer-natif" }), "xer · xb labo".to_string()) }
            } else {
                let base = crate::conf::url(&crate::conf::lire());
                let url = if quoi.contains("://") { quoi.to_string() } else if quoi.starts_with('/') { format!("{base}{quoi}") } else { format!("{base}/px/{quoi}") };
                ("browser_source", json!({ "url": url, "width": 1280, "height": 720, "fps": 60, "reroute_audio": true, "shutdown": false }), format!("xer · {}", quoi.trim_start_matches('/')))
            };
            let nom = rest.first().map(|s| s.to_string()).unwrap_or(defaut);
            let (ok, code, _) = req(&mut ws, "CreateInput", json!({ "sceneName": SCENE, "inputName": nom, "inputKind": genre, "inputSettings": reglages }));
            println!("  {} « {nom} » dans la scène « {SCENE} »{}", if ok || code == 601 { term::vert("✓") } else { "✗".into() }, if code == 601 { " (déjà là)" } else { "" });
            if ok && genre == "browser_source" { println!("    {}", term::pale("une page du labo qui demande ta connexion : clic droit sur la source › Interagir, et connecte-toi une fois")); }
            if ok || code == 601 { 0 } else { 1 }
        }
        ["sauver" | "garder", rest @ ..] => sauver(&mut ws, rest.first().copied()),
        ["restaurer", f] => restaurer(&mut ws, f),
        ["scene", nom @ ..] if !nom.is_empty() => {
            let n = nom.join(" "); let (ok, _, _) = req(&mut ws, "SetCurrentProgramScene", json!({ "sceneName": n }));
            println!("  {} à l'antenne : {n}", if ok { term::vert("✓") } else { "✗".into() }); if ok { 0 } else { 1 }
        }
        ["live", q] if *q == "start" || *q == "stop" => {
            let (ok, _, _) = req(&mut ws, if *q == "start" { "StartStream" } else { "StopStream" }, json!({}));
            println!("  {} le live {}", if ok { term::vert("✓") } else { "✗".into() }, if *q == "start" { "part (les clés de stream : celles réglées dans OBS)" } else { "est coupé" }); if ok { 0 } else { 1 }
        }
        _ => { println!("  xb obs [etat] · ouvrir · mdp · cameras · ajouter <url|fichier> [nom] · xer <ploxion|/chemin|url|labo> [nom] · sauver [nom] · restaurer <fichier> · scene <nom> · live start|stop"); 2 }
    }
}

/// la scène « xion » : les caméras de cette machine + celles servies dans le xion, en grille
fn cameras(ws: &mut Ws) -> i32 {
    let _ = req(ws, "CreateScene", json!({ "sceneName": SCENE }));
    let (genre, propriete, cle) = if cfg!(windows) { ("dshow_input", "video_device_id", "video_device_id") } else if cfg!(target_os = "macos") { ("av_capture_input_v2", "device", "device") } else { ("v4l2_input", "device_id", "device_id") };
    // les caméras branchées : une source sonde, la liste de ses appareils, puis une source par caméra
    let sonde = "xion · sonde";
    let _ = req(ws, "CreateInput", json!({ "sceneName": SCENE, "inputName": sonde, "inputKind": genre, "sceneItemEnabled": false }));
    let (_, _, l) = req(ws, "GetInputPropertiesListPropertyItems", json!({ "inputName": sonde, "propertyName": propriete }));
    let _ = req(ws, "RemoveInput", json!({ "inputName": sonde }));
    let mut n = 0;
    for it in l["propertyItems"].as_array().cloned().unwrap_or_default() {
        let (Some(nom), Some(v)) = (it["itemName"].as_str(), it["itemValue"].as_str()) else { continue };
        if v.is_empty() || nom.to_lowercase().contains("obs virtual") { continue; }
        let (ok, code, _) = req(ws, "CreateInput", json!({ "sceneName": SCENE, "inputName": format!("xion · {nom}"), "inputKind": genre, "inputSettings": { cle: v } }));
        if ok || code == 601 { println!("  ◉ {nom} (ici)"); n += 1; }
    }
    // les caméras servies ailleurs (xb camera servir) : annoncées au nexus
    let moi = crate::presence::nom_machine();
    for a in crate::presence::appareils() {
        let (Some(url), Some(nom)) = (a["infos"]["camera"].as_str(), a["nom"].as_str()) else { continue };
        if url.is_empty() || nom == moi { continue; }
        let url = crate::presence::url_sure(&a, url);
        // (12.12, la sécurité du réseau) : la caméra demande la clé du xion ; OBS ne sait pas poser d'en-tête : ?cle= (gardée dans ta scène,
        // sur ton PC)
        let url = match crate::joindre::cle() { Some(k) if !url.contains("cle=") => format!("{url}{}cle={k}", if url.contains('?') { '&' } else { '?' }), _ => url };
        let url = url.as_str();
        let (ok, code, _) = req(ws, "CreateInput", json!({ "sceneName": SCENE, "inputName": format!("xion · {nom}"), "inputKind": "ffmpeg_source",
            "inputSettings": { "is_local_file": false, "input": url, "restart_on_activate": true, "reconnect_delay_sec": 2, "input_format": "mjpeg" } }));
        if ok || code == 601 { println!("  ◉ {nom} ({})", url.split("cle=").next().unwrap_or(url).trim_end_matches(['?', '&'])); n += 1; }
    }
    // la grille : toutes les sources visibles de la scène, rangées dans la toile
    let (_, _, v) = req(ws, "GetVideoSettings", json!({}));
    let (w, h) = (v["baseWidth"].as_f64().unwrap_or(1920.0), v["baseHeight"].as_f64().unwrap_or(1080.0));
    let (_, _, items) = req(ws, "GetSceneItemList", json!({ "sceneName": SCENE }));
    let ids: Vec<i64> = items["sceneItems"].as_array().cloned().unwrap_or_default().iter().filter(|i| i["sceneItemEnabled"].as_bool().unwrap_or(true)).filter_map(|i| i["sceneItemId"].as_i64()).collect();
    let k = ids.len().max(1); let cols = (k as f64).sqrt().ceil() as usize; let lignes = k.div_ceil(cols);
    let (cw, ch) = (w / cols as f64, h / lignes as f64);
    for (i, id) in ids.iter().enumerate() {
        let _ = req(ws, "SetSceneItemTransform", json!({ "sceneName": SCENE, "sceneItemId": id, "sceneItemTransform": {
            "positionX": (i % cols) as f64 * cw, "positionY": (i / cols) as f64 * ch, "alignment": 5, "boundsType": "OBS_BOUNDS_SCALE_INNER", "boundsAlignment": 0, "boundsWidth": cw, "boundsHeight": ch } }));
    }
    let _ = req(ws, "SetCurrentProgramScene", json!({ "sceneName": SCENE }));
    println!("  {} la scène « {SCENE} » : {n} caméra(s), {k} source(s) en grille {cols} × {lignes}", term::vert("◎"));
    if n == 0 { println!("    {}", term::pale("aucune caméra : branchée ici ? servie ailleurs (xb camera servir sur cette machine-là) ?")); }
    0
}

/// xb obs ouvrir : le serveur WebSocket d'OBS activé dans sa configuration (plugin_config/obs-websocket/config.json), son mot de passe né ici
/// (gardé dans la config de xb, jamais affiché), puis OBS lancé. OBS doit être fermé : il réécrit sa configuration en quittant.
fn ouvrir() -> i32 {
    let base = if cfg!(windows) { std::env::var("APPDATA").map(std::path::PathBuf::from).ok() } else if cfg!(target_os = "macos") { std::env::var("HOME").ok().map(|h| std::path::PathBuf::from(h).join("Library/Application Support")) } else { std::env::var("HOME").ok().map(|h| std::path::PathBuf::from(h).join(".config")) };
    let Some(base) = base else { println!("  ✗ je ne trouve pas le dossier de configuration d'OBS"); return 1 };
    let d = base.join("obs-studio").join("plugin_config").join("obs-websocket");
    let mut k = conf::lire();
    let mdp = conf::chaine(&k, "obs_mdp").map(String::from).unwrap_or_else(|| {
        let mut o = [0u8; 18]; let _ = getrandom::getrandom(&mut o);
        o.iter().map(|b| b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789"[*b as usize % 56] as char).collect()
    });
    k.insert("obs_mdp".into(), json!(mdp)); k.insert("obs_hote".into(), json!("127.0.0.1:4455")); let _ = conf::ecrire(&k);
    let _ = std::fs::create_dir_all(&d);
    let f = d.join("config.json");
    let mut c: Value = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    c["server_enabled"] = json!(true); c["server_port"] = json!(4455); c["auth_required"] = json!(true); c["server_password"] = json!(mdp);
    c["alerts_enabled"] = json!(false); c["first_load"] = json!(false);
    if std::fs::write(&f, serde_json::to_string_pretty(&c).unwrap_or_default()).is_err() { println!("  ✗ je n'ai pas pu écrire {}", f.display()); return 1; }
    println!("  {} le serveur WebSocket d'OBS est activé (port 4455 ; son mot de passe gardé ici)", term::vert("✓"));
    // OBS : là où il s'installe d'habitude ; il démarre depuis son dossier (il y cherche ses fichiers)
    let candidats: Vec<std::path::PathBuf> = if cfg!(windows) {
        ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|v| std::env::var(v).ok()).map(|p| std::path::PathBuf::from(p).join("obs-studio").join("bin").join("64bit").join("obs64.exe")).collect()
    } else { vec![std::path::PathBuf::from("/usr/bin/obs"), std::path::PathBuf::from("/Applications/OBS.app/Contents/MacOS/OBS")] };
    match candidats.into_iter().find(|p| p.exists()) {
        Some(p) => {
            let ok = std::process::Command::new(&p).current_dir(p.parent().unwrap_or(std::path::Path::new("."))).spawn().is_ok();
            println!("  {} OBS {} ; dans 5 s : xb obs cameras", if ok { term::vert("✓") } else { "✗".into() }, if ok { "est lancé" } else { "ne s'est pas lancé" });
            if ok { 0 } else { 1 }
        }
        None => { println!("  ◌ OBS n'est pas installé ici : https://obsproject.com (puis xb obs ouvrir, une fois)"); 1 }
    }
}

/// tout l'état d'OBS, en un JSON (le tsoin des réglages)
fn etat_complet(ws: &mut Ws) -> Value {
    let (_, _, scenes) = req(ws, "GetSceneList", json!({}));
    let (_, _, entrees) = req(ws, "GetInputList", json!({}));
    let mut sources = vec![];
    for e in entrees["inputs"].as_array().cloned().unwrap_or_default() {
        let nom = e["inputName"].as_str().unwrap_or("").to_string();
        let (_, _, r) = req(ws, "GetInputSettings", json!({ "inputName": nom }));
        sources.push(json!({ "nom": nom, "genre": e["inputKind"], "reglages": r["inputSettings"] }));
    }
    let mut sc = vec![];
    for s in scenes["scenes"].as_array().cloned().unwrap_or_default() {
        let n = s["sceneName"].as_str().unwrap_or("").to_string();
        let (_, _, items) = req(ws, "GetSceneItemList", json!({ "sceneName": n }));
        let elements: Vec<Value> = items["sceneItems"].as_array().cloned().unwrap_or_default().iter().map(|it| json!({
            "source": it["sourceName"], "visible": it["sceneItemEnabled"], "verrou": it["sceneItemLocked"], "ordre": it["sceneItemIndex"], "place": it["sceneItemTransform"] })).collect();
        sc.push(json!({ "nom": n, "elements": elements }));
    }
    let (_, _, v) = req(ws, "GetVideoSettings", json!({}));
    json!({ "format": "xb-obs/1", "quand": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "antenne": scenes["currentProgramSceneName"], "video": v, "scenes": sc, "sources": sources })
}

fn sauver(ws: &mut Ws, nom: Option<&str>) -> i32 {
    let j = etat_complet(ws);
    let d = conf::home().join("chaoxion").join("tsoins");
    let _ = std::fs::create_dir_all(&d);
    let n = nom.map(|s| s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect::<String>())
        .unwrap_or_else(|| format!("{}", j["quand"].as_u64().unwrap_or(0)));
    let f = d.join(format!("obs-{n}.json"));
    if let Err(e) = std::fs::write(&f, serde_json::to_string_pretty(&j).unwrap_or_default()) { println!("  ✗ {e}"); return 1; }
    println!("  {} l'état d'OBS : {} scène(s), {} source(s) → {}", term::vert("✓"), j["scenes"].as_array().map(|a| a.len()).unwrap_or(0), j["sources"].as_array().map(|a| a.len()).unwrap_or(0), f.display());
    let _ = crate::chaoxion::deposer(&[f.display().to_string()], Some("xerax/tsoins"));
    0
}

fn restaurer(ws: &mut Ws, f: &str) -> i32 {
    let Some(j) = std::fs::read_to_string(f).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { println!("  ✗ {f} : illisible"); return 1 };
    let (_, _, existantes) = req(ws, "GetInputList", json!({}));
    let deja: Vec<String> = existantes["inputs"].as_array().cloned().unwrap_or_default().iter().filter_map(|e| e["inputName"].as_str().map(String::from)).collect();
    let sources = j["sources"].as_array().cloned().unwrap_or_default();
    let (mut crees, mut regles) = (0, 0);
    for s in j["scenes"].as_array().cloned().unwrap_or_default() {
        let n = s["nom"].as_str().unwrap_or("");
        let _ = req(ws, "CreateScene", json!({ "sceneName": n }));
        for el in s["elements"].as_array().cloned().unwrap_or_default() {
            let src = el["source"].as_str().unwrap_or("");
            if !deja.iter().any(|d| d == src) {
                if let Some(def) = sources.iter().find(|x| x["nom"] == src) {
                    let (ok, _, _) = req(ws, "CreateInput", json!({ "sceneName": n, "inputName": src, "inputKind": def["genre"], "inputSettings": def["reglages"] }));
                    if ok { crees += 1; }
                }
            }
            let (_, _, id) = req(ws, "GetSceneItemId", json!({ "sceneName": n, "sourceName": src }));
            if let Some(i) = id["sceneItemId"].as_i64() {
                let mut p = el["place"].clone();
                if let Some(o) = p.as_object_mut() { o.remove("sourceWidth"); o.remove("sourceHeight"); o.remove("width"); o.remove("height"); }
                let (ok, _, _) = req(ws, "SetSceneItemTransform", json!({ "sceneName": n, "sceneItemId": i, "sceneItemTransform": p }));
                let _ = req(ws, "SetSceneItemEnabled", json!({ "sceneName": n, "sceneItemId": i, "sceneItemEnabled": el["visible"].as_bool().unwrap_or(true) }));
                if ok { regles += 1; }
            }
        }
    }
    for s in &sources { if deja.iter().any(|d| d == s["nom"].as_str().unwrap_or("")) { let _ = req(ws, "SetInputSettings", json!({ "inputName": s["nom"], "inputSettings": s["reglages"], "overlay": true })); } }
    if let Some(a) = j["antenne"].as_str() { let _ = req(ws, "SetCurrentProgramScene", json!({ "sceneName": a })); }
    println!("  {} OBS remis : {crees} source(s) recréée(s), {regles} placée(s)", term::vert("✓"));
    0
}
