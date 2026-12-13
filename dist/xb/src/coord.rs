//! ✉ xb coord (12.12.2026), en Rust. RS-7 (#5330) : « xb coord jeton : node ne se lance pas… le but c'est d'en finir avec tout le mjs ce
//! soir ; que toutes les commandes marchent direct sans devoir tout installer ». Le même que le xb JS (les mêmes clés de conf « coord »,
//! les mêmes routes du labo), sans Node :
//!   xb coord jeton                  le QR / le lien à approuver (coord.moteur, coord.envoyer, appareils.lire), gardé dans la conf
//!   xb coord [lire] [--topic x] [--n 30]   les derniers messages
//!   xb coord dire "texte" [fichiers…] [--topic x]   écrire (avec des pièces)
//! Les jetons ne s'affichent jamais.
use crate::{conf, term};
use serde_json::{json, Value};

const DROITS: [&str; 3] = ["coord.moteur", "coord.envoyer", "appareils.lire"];

fn machine() -> String { std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "machine".into()) }

/// (url, jeton de lecture, jeton d'envoi), comme coordJetons du xb JS
fn jetons() -> (String, Option<String>, Option<String>) {
    let k = conf::lire();
    let url = conf::chaine(&k, "url").unwrap_or("https://labo.j0bot.ch").trim_end_matches('/').to_string();
    let ici = |m: Option<&Value>| m.filter(|m| m["url"].as_str().map(|u| u.trim_end_matches('/') == url).unwrap_or(false)).cloned();
    let x = ici(k.get("coord")).unwrap_or_default();
    let lire = x["jeton"].as_str().map(String::from).or_else(|| ici(k.get("moteur")).and_then(|m| m["jeton"].as_str().map(String::from)));
    let droits: Vec<String> = x["droits"].as_array().map(|a| a.iter().filter_map(|d| d.as_str().map(String::from)).collect()).unwrap_or_default();
    let envoi = x["envoi"].as_str().map(String::from).or_else(|| droits.iter().any(|d| d == "coord.envoyer").then(|| x["jeton"].as_str().map(String::from)).flatten());
    (url, lire, envoi)
}

fn jeton() -> i32 {
    let (url, _, _) = jetons();
    let nom: String = format!("coord · {}", machine()).chars().take(60).collect();
    let j = match crate::connexion::approuver(&url, &nom, &DROITS) { Ok(j) => j, Err(e) => { println!("  ✗ {e}"); return 1; } };
    let droits: Vec<String> = j["scopes"].as_array().map(|a| a.iter().filter_map(|d| d.as_str().map(String::from)).collect()).unwrap_or_default();
    if !droits.iter().any(|d| d == "coord.moteur") { println!("  ✗ le labo n'a pas donné le droit de lire coord (un compte admin seulement)"); return 1; }
    let mut k = conf::lire();
    let mut x = k.get("coord").cloned().filter(|c| c["url"].as_str().map(|u| u.trim_end_matches('/') == url).unwrap_or(false)).unwrap_or_else(|| json!({}));
    x["url"] = json!(url); x["jeton"] = j["jeton"].clone(); x["droits"] = json!(droits); x["compte"] = j["compte"].clone(); x["nom_compte"] = j["nom_compte"].clone(); x["depuis"] = json!(conf::maintenant());
    k.insert("coord".into(), x);
    if let Err(e) = conf::ecrire(&k) { println!("  ✗ la conf : {e}"); return 1; }
    println!("  {} coord se lit d'ici{} · révocable : Réglages › Données › jetons", term::vert("✓"), if droits.iter().any(|d| d == "coord.envoyer") { ", le texte et les pièces partent" } else { "" });
    0
}

fn lire(topic: Option<&str>, n: i64, json_out: bool) -> i32 {
    let (url, lire, _) = jetons();
    let Some(j) = lire else { println!("  ✗ pas de jeton pour lire coord : xb login --tout (une approbation, tous les droits) ou xb coord jeton"); return 1; };
    let agent = crate::connexion::agent_jeton(20);
    let get = |chemin: &str| -> Result<Value, String> {
        match agent.get(&format!("{url}{chemin}")).set("X-Xer-Jeton", &j).set("Accept", "application/json").call() {
            Ok(r) => r.into_string().map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())),
            Err(ureq::Error::Status(c, _)) => Err(if [401, 403, 404].contains(&c) { format!("le labo refuse ce jeton ({c}) : xb coord jeton") } else { format!("coord répond {c}") }),
            Err(e) => Err(e.to_string()),
        }
    };
    let max = match get("/coord/moteur") { Ok(v) => v["max"].as_i64().unwrap_or(0), Err(e) => { println!("  ✗ {e}"); return 1; } };
    let v = match get(&format!("/coord/moteur?depuis={}", (max - n).max(1))) { Ok(v) => v, Err(e) => { println!("  ✗ {e}"); return 1; } };
    let l: Vec<Value> = v["messages"].as_array().cloned().unwrap_or_default().into_iter().filter(|m| topic.map(|t| m["topic"].as_str().map(|x| x.eq_ignore_ascii_case(t.trim_start_matches('#'))).unwrap_or(false)).unwrap_or(true)).collect();
    if json_out { println!("{}", json!({ "ok": true, "messages": l, "max": max })); return 0; }
    for m in &l {
        let quand = m["created_at"].as_str().unwrap_or("").replace('T', " ").chars().take(16).collect::<String>();
        println!("{} {}{}", term::pale(&format!("#{} · {quand} ·", m["id"])), m["agent"].as_str().unwrap_or("?"), m["topic"].as_str().map(|t| term::pale(&format!(" · #{t}"))).unwrap_or_default());
        let t = m["content"].as_str().unwrap_or("").trim();
        if t.is_empty() { println!("  {}", term::pale("◫ les pièces : sur /coord")); } else { for ligne in t.lines() { println!("  {ligne}"); } }
    }
    0
}

/// une pièce multipart : (nom du champ, nom de fichier, octets)
fn multipart(champs: &[(&str, String)], fichiers: &[(String, Vec<u8>)]) -> (String, Vec<u8>) {
    let b = format!("xb{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let mut o = vec![];
    for (k, v) in champs { o.extend_from_slice(format!("--{b}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes()); }
    for (nom, octets) in fichiers {
        let n = nom.replace(['"', '\r', '\n'], "_");
        o.extend_from_slice(format!("--{b}\r\nContent-Disposition: form-data; name=\"fichiers[]\"; filename=\"{n}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
        o.extend_from_slice(octets); o.extend_from_slice(b"\r\n");
    }
    o.extend_from_slice(format!("--{b}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={b}"), o)
}

fn dire(args: &[String], topic: Option<&str>) -> i32 {
    let (url, _, envoi) = jetons();
    let Some(j) = envoi else { println!("  ✗ écrire dans coord demande le droit coord.envoyer : xb coord jeton"); return 1; };
    let mut texte = vec![]; let mut fichiers = vec![];
    for a in args { let p = std::path::Path::new(a); if p.is_file() { match std::fs::read(p) { Ok(b) => fichiers.push((p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), b)), Err(e) => { println!("  ✗ {a} : {e}"); return 1; } } } else { texte.push(a.clone()); } }
    let t = texte.join(" ");
    if t.trim().is_empty() && fichiers.is_empty() { println!("  xb coord dire \"texte\" [fichiers…]"); return 1; }
    if t.chars().count() > 4000 { println!("  ✗ 4000 caractères au plus"); return 1; }
    let cid: String = format!("{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let mut champs = vec![("content", t.clone()), ("source", "xb".to_string()), ("cid", cid)];
    if let Some(tp) = topic { champs.push(("topic", tp.trim_start_matches('#').to_string())); }
    let (ct, corps) = multipart(&champs, &fichiers);
    let agent = crate::connexion::agent_jeton(if fichiers.is_empty() { 30 } else { 600 });
    match agent.post(&format!("{url}/coord/pieces")).set("X-Xer-Jeton", &j).set("Accept", "application/json").set("Content-Type", &ct).send_bytes(&corps) {
        Ok(r) => { let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(); println!("  {} #{}", term::vert("✓"), v["id"]); 0 }
        Err(ureq::Error::Status(c, r)) => { let m = r.into_string().unwrap_or_default(); println!("  ✗ rien n'est parti : coord répond {c}{}", if [401, 403].contains(&c) { " : xb coord jeton" } else { "" }); if !m.is_empty() && c != 401 && c != 403 { println!("    {}", m.chars().take(200).collect::<String>()); } 1 }
        Err(e) => { println!("  ✗ rien n'est parti : {e}"); 1 }
    }
}

pub fn lancer(args: &[String], json_out: bool) -> i32 {
    let v = |k: &str| args.iter().position(|x| x == k).and_then(|i| args.get(i + 1)).cloned();
    let topic = v("--topic");
    let n: i64 = v("--n").and_then(|x| x.parse().ok()).unwrap_or(30);
    let pos: Vec<String> = { let mut out = vec![]; let mut i = 0; while i < args.len() { if args[i] == "--topic" || args[i] == "--n" { i += 2; continue; } if !args[i].starts_with("--") { out.push(args[i].clone()); } i += 1; } out };
    match pos.first().map(|s| s.as_str()) {
        Some("jeton") | Some("token") => jeton(),
        Some("dire") | Some("say") | Some("ecrire") | Some("écrire") => dire(&pos[1..], topic.as_deref()),
        None | Some("lire") | Some("tail") => lire(topic.as_deref(), n, json_out),
        Some(x) => { println!("  xb coord {x} : jeton · lire [--topic x] [--n 30] · dire \"texte\" [fichiers…]"); 2 }
    }
}
