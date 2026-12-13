//! ⌂ xb homeassistant (12.12.2026). RS-7 : « xb wled, xb home assistant » ; « on va prendre contrôle de notre home assistant, et avoir
//! xb homeassistant » ; son adresse : http://homeassistant.local:8123/. Aussi : xb home assistant, xb ha.
//!   xb ha                         la première fois : relier (une approbation dans le navigateur) ; ensuite : tout ce qu'il pilote
//!   xb ha connecter [url]         relier : Home Assistant s'ouvre, tu te connectes, c'est tout (son flux OAuth pour les programmes de
//!                                 cette machine : client http://127.0.0.1:<port>/) ; --jeton <jeton longue durée> sans navigateur
//!   xb ha [lumieres|prises|medias|scenes|capteurs|tout]
//!   xb ha allumer|eteindre|basculer <nom>       par son nom (« télé », « salon ») ou son entity_id
//!   xb ha lum <0 à 100> <nom> · xb ha couleur <rose|#ff00aa> <nom> · xb ha scene <nom> · xb ha script <nom> · xb ha etat <nom>
//!   xb ha deconnecter             oublier (et révoquer) la clé
//! La clé (un jeton de rafraîchissement) reste dans la conf de xb, jamais affichée ; tout passe par le réseau local.
use crate::{conf, term};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

pub const URL_PAR_DEFAUT: &str = "http://homeassistant.local:8123";

/// ce qui est gardé dans la conf : l'adresse, la clé de rafraîchissement et le client qui l'a eue (ou un jeton longue durée)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lien { pub url: String, pub client: String, pub rafraichir: Option<String>, pub longue: Option<String> }

fn lire_lien() -> Option<Lien> {
    let k = conf::lire();
    let h = k.get("home_assistant")?;
    Some(Lien { url: h["url"].as_str()?.to_string(), client: h["client"].as_str().unwrap_or("").to_string(), rafraichir: h["rafraichir"].as_str().map(String::from), longue: h["longue"].as_str().map(String::from) })
        .filter(|l| l.rafraichir.is_some() || l.longue.is_some())
}

fn garder_lien(l: Option<&Lien>) -> Result<(), String> {
    let mut k = conf::lire();
    match l {
        Some(l) => { k.insert("home_assistant".into(), json!({ "url": l.url, "client": l.client, "rafraichir": l.rafraichir, "longue": l.longue, "depuis": conf::maintenant() })); }
        None => { k.remove("home_assistant"); }
    }
    conf::ecrire(&k).map_err(|e| e.to_string())
}

fn agent() -> ureq::Agent { ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(4)).timeout(Duration::from_secs(20)).build() }

/// une valeur pour une URL ou un formulaire (application/x-www-form-urlencoded)
pub fn encoder(s: &str) -> String {
    s.bytes().map(|b| match b { b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(), _ => format!("%{b:02X}") }).collect()
}

fn decoder(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() { if let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(x); i += 3; continue; } }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// la page où l'on approuve (le flux d'autorisation de Home Assistant)
pub fn lien_d_autorisation(url: &str, client: &str, etat: &str) -> String {
    format!("{url}/auth/authorize?response_type=code&client_id={}&redirect_uri={}&state={}", encoder(client), encoder(&format!("{client}cb")), encoder(etat))
}

/// le retour du navigateur : « GET /cb?code=…&state=… » → (code, état)
pub fn lire_retour(ligne: &str) -> Option<(String, String)> {
    let chemin = ligne.split_whitespace().nth(1)?;
    let q = chemin.strip_prefix("/cb?")?;
    let p = |k: &str| q.split('&').find_map(|x| x.strip_prefix(&format!("{k}="))).map(decoder);
    Some((p("code")?, p("state").unwrap_or_default()))
}

fn jetons(url: &str, formulaire: &str) -> Result<Value, String> {
    let r = agent().post(&format!("{url}/auth/token")).set("Content-Type", "application/x-www-form-urlencoded").send_string(formulaire);
    match r {
        Ok(r) => serde_json::from_str(&r.into_string().map_err(|e| e.to_string())?).map_err(|e| e.to_string()),
        Err(ureq::Error::Status(c, _)) => Err(format!("Home Assistant refuse ({c}) : xb ha connecter")),
        Err(e) => Err(format!("Home Assistant ne répond pas ({url}) : {e}")),
    }
}

/// un jeton d'accès frais (30 min) depuis la clé gardée ; ou le jeton longue durée
fn acces(l: &Lien) -> Result<String, String> {
    if let Some(j) = &l.longue { return Ok(j.clone()); }
    let r = l.rafraichir.as_ref().ok_or("pas relié : xb ha connecter")?;
    let v = jetons(&l.url, &format!("grant_type=refresh_token&refresh_token={}&client_id={}", encoder(r), encoder(&l.client)))?;
    v["access_token"].as_str().map(String::from).ok_or_else(|| "Home Assistant n'a pas rendu de jeton".into())
}

fn appel(l: &Lien, jeton: &str, methode: &str, chemin: &str, corps: Option<&Value>) -> Result<Value, String> {
    let req = agent().request(methode, &format!("{}{chemin}", l.url)).set("Authorization", &format!("Bearer {jeton}")).set("Content-Type", "application/json");
    let r = match corps { Some(c) => req.send_string(&c.to_string()), None => req.call() };
    match r {
        Ok(r) => { let t = r.into_string().map_err(|e| e.to_string())?; Ok(serde_json::from_str(&t).unwrap_or(Value::Null)) }
        Err(ureq::Error::Status(401, _)) => Err("Home Assistant refuse la clé (révoquée ?) : xb ha connecter".into()),
        Err(ureq::Error::Status(c, r)) => Err(format!("Home Assistant répond {c} : {}", r.into_string().unwrap_or_default().chars().take(200).collect::<String>())),
        Err(e) => Err(format!("Home Assistant ne répond pas ({}) : {e}", l.url)),
    }
}

/// relier : le navigateur s'ouvre sur Home Assistant ; il revient sur 127.0.0.1 avec un code, échangé contre la clé
pub fn connecter(url: Option<&str>, jeton_longue: Option<String>) -> i32 {
    let url = url.unwrap_or(URL_PAR_DEFAUT).trim_end_matches('/').to_string();
    if let Some(j) = jeton_longue.or_else(|| std::env::var("XB_HA_JETON").ok().filter(|s| !s.is_empty())) {
        let l = Lien { url: url.clone(), client: String::new(), rafraichir: None, longue: Some(j) };
        return match appel(&l, l.longue.as_deref().unwrap_or(""), "GET", "/api/", None) {
            Ok(_) => { if let Err(e) = garder_lien(Some(&l)) { println!("  ✗ la conf : {e}"); return 1; } println!("  {} Home Assistant relié ({url}), par un jeton longue durée", term::vert("✓")); 0 }
            Err(e) => { println!("  ✗ {e}"); 1 }
        };
    }
    let Ok(ecoute) = std::net::TcpListener::bind("127.0.0.1:0") else { println!("  ✗ pas de port local libre"); return 1 };
    let port = ecoute.local_addr().map(|a| a.port()).unwrap_or(0);
    let client = format!("http://127.0.0.1:{port}/");
    let mut alea = [0u8; 12];
    let _ = getrandom::getrandom(&mut alea);
    let etat: String = alea.iter().map(|b| format!("{b:02x}")).collect();
    let lien = lien_d_autorisation(&url, &client, &etat);
    println!("  {} Home Assistant s'ouvre dans ton navigateur : connecte-toi, c'est tout", term::cyan("⌂"));
    println!("  {}", term::pale(&format!("(sinon, ouvre ce lien SUR CETTE MACHINE : {lien})")));
    crate::connexion::ouvrir_navigateur(&lien);
    let _ = ecoute.set_nonblocking(false);
    let fin = std::time::Instant::now() + Duration::from_secs(300);
    let code = loop {
        if std::time::Instant::now() > fin { println!("  ✗ 5 minutes sans retour de Home Assistant (xb ha connecter pour recommencer)"); return 1; }
        let Ok((mut s, _)) = ecoute.accept() else { continue };
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let mut premiere = String::new();
        let _ = BufReader::new(s.try_clone().expect("tcp")).read_line(&mut premiere);
        let page = |s: &mut std::net::TcpStream, t: &str| { let c = format!("<!doctype html><meta charset=utf-8><body style=\"font:18px system-ui;background:#07050c;color:#e8e0f0;padding:40px\">{t}</body>"); let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{c}", c.len()); };
        match lire_retour(&premiere) {
            Some((code, e)) if e == etat => { page(&mut s, "◈ Home Assistant est relié à xb. Tu peux fermer cet onglet."); break code; }
            Some(_) => { page(&mut s, "✗ ce retour ne vient pas de cette demande."); }
            None => { page(&mut s, "◌ j'attends Home Assistant…"); }
        }
    };
    match jetons(&url, &format!("grant_type=authorization_code&code={}&client_id={}", encoder(&code), encoder(&client))) {
        Ok(v) => match v["refresh_token"].as_str() {
            Some(r) => {
                let l = Lien { url: url.clone(), client, rafraichir: Some(r.to_string()), longue: None };
                if let Err(e) = garder_lien(Some(&l)) { println!("  ✗ la conf : {e}"); return 1; }
                println!("  {} Home Assistant relié ({url}) · xb ha : tout ce qu'il pilote · xb ha deconnecter pour l'oublier", term::vert("✓"));
                0
            }
            None => { println!("  ✗ Home Assistant n'a pas donné de clé"); 1 }
        },
        Err(e) => { println!("  ✗ {e}"); 1 }
    }
}

/// les familles qu'on montre, dans cet ordre : (domaine, titre)
const FAMILLES: [(&str, &str); 9] = [("light", "lumières"), ("switch", "prises"), ("fan", "ventilateurs"), ("cover", "stores"), ("climate", "chauffage"),
    ("media_player", "médias"), ("scene", "scènes"), ("script", "scripts"), ("sensor", "capteurs")];

fn nom(e: &Value) -> String { e["attributes"]["friendly_name"].as_str().or(e["entity_id"].as_str()).unwrap_or("?").to_string() }

/// une entité par son nom (exact, puis le début, puis contenu) ou son entity_id, parmi les domaines voulus
pub fn trouver<'a>(etats: &'a [Value], qui: &str, domaines: &[&str]) -> Result<&'a Value, String> {
    let q = qui.trim().to_lowercase();
    let ok = |e: &&Value| domaines.is_empty() || e["entity_id"].as_str().and_then(|i| i.split('.').next()).map(|d| domaines.contains(&d)).unwrap_or(false);
    let l: Vec<&Value> = etats.iter().filter(ok).collect();
    if let Some(e) = l.iter().find(|e| e["entity_id"].as_str() == Some(qui.trim())) { return Ok(e); }
    for test in [|n: &str, q: &str| n == q, |n: &str, q: &str| n.starts_with(q), |n: &str, q: &str| n.contains(q)] {
        let t: Vec<&&Value> = l.iter().filter(|e| test(&nom(e).to_lowercase(), &q)).collect();
        if t.len() == 1 { return Ok(t[0]); }
        if t.len() > 1 { return Err(format!("« {qui} » : plusieurs ({}) ; précise", t.iter().take(6).map(|e| nom(e)).collect::<Vec<_>>().join(", "))); }
    }
    Err(format!("rien ne s'appelle « {qui} » (xb ha tout : la liste)"))
}

fn montrer(etats: &[Value], filtre: Option<&str>) {
    let voulu = |d: &str| match filtre { None => d != "sensor" && d != "script", Some("tout") => true, Some(f) => FAMILLES.iter().any(|x| x.0 == d && (x.1.starts_with(f) || f.starts_with(x.1) || d == f)) || (f.starts_with("lumi") && d == "light") || (f.starts_with("scen") && d == "scene") || (f.starts_with("medi") && d == "media_player") || (f.starts_with("capt") && d == "sensor") };
    for (d, titre) in FAMILLES {
        if !voulu(d) { continue; }
        let mut l: Vec<&Value> = etats.iter().filter(|e| e["entity_id"].as_str().map(|i| i.starts_with(&format!("{d}."))).unwrap_or(false)).collect();
        if d == "sensor" { l.retain(|e| e["attributes"]["unit_of_measurement"].as_str().map(|u| ["°C", "%", "W", "kWh", "lx", "ppm"].contains(&u)).unwrap_or(false)); }
        if l.is_empty() { continue; }
        l.sort_by_key(|e| nom(e).to_lowercase());
        println!("  {}", term::cyan(titre));
        for e in l {
            let st = e["state"].as_str().unwrap_or("?");
            let g = match st { "on" | "playing" | "open" | "heat" => term::vert("●"), "off" | "idle" | "paused" | "closed" | "standby" => term::pale("○"), "unavailable" => term::rouge("✗"), _ => term::pale("◇") };
            let detail = match d {
                "light" => e["attributes"]["brightness"].as_u64().map(|b| format!(" · {} %", b * 100 / 255)).unwrap_or_default(),
                "media_player" => e["attributes"]["media_title"].as_str().map(|t| format!(" · {t}")).unwrap_or_default(),
                "sensor" => format!(" {}", e["attributes"]["unit_of_measurement"].as_str().unwrap_or("")),
                "climate" => e["attributes"]["current_temperature"].as_f64().map(|t| format!(" · {t} °C")).unwrap_or_default(),
                _ => String::new(),
            };
            println!("    {g} {:<28} {}{detail}", nom(e), if d == "sensor" { st.to_string() } else { st.replace("on", "allumé").replace("off", "éteint") });
        }
    }
    println!("  {}", term::pale("xb ha allumer | eteindre | basculer <nom> · lum 40 <nom> · couleur rose <nom> · scene <nom>"));
}

pub fn lancer(mots: &[String], jeton_longue: Option<String>, json_out: bool) -> i32 {
    let verbe = mots.first().map(|s| s.as_str()).unwrap_or("");
    if matches!(verbe, "connecter" | "relier" | "login") { return connecter(mots.get(1).map(|s| s.as_str()), jeton_longue); }
    let Some(l) = lire_lien() else {
        if verbe == "deconnecter" { println!("  ◌ pas relié"); return 0; }
        // (12.12) xb labo (le ploxion ◈ lumières) demande xb ha --json toutes les 20 s : jamais de navigateur qui s'ouvre tout seul
        if json_out { println!("{{\"relie\":false}}"); return 1; }
        println!("  {} pas encore relié à ton Home Assistant : je le relie", term::cyan("⌂"));
        let r = connecter(None, jeton_longue);
        if r != 0 { return r; }
        return lancer(&[], None, json_out);
    };
    if matches!(verbe, "deconnecter" | "déconnecter" | "oublier" | "logout") {
        if let Some(r) = &l.rafraichir { let _ = agent().post(&format!("{}/auth/revoke", l.url)).set("Content-Type", "application/x-www-form-urlencoded").send_string(&format!("token={}", encoder(r))); }
        return match garder_lien(None) { Ok(()) => { println!("  {} Home Assistant oublié (la clé est révoquée)", term::vert("✓")); 0 } Err(e) => { println!("  ✗ {e}"); 1 } };
    }
    let jeton = match acces(&l) { Ok(j) => j, Err(e) => { println!("  ✗ {e}"); return 1; } };
    let etats: Vec<Value> = match appel(&l, &jeton, "GET", "/api/states", None) { Ok(v) => v.as_array().cloned().unwrap_or_default(), Err(e) => { println!("  ✗ {e}"); return 1; } };
    let qui = |i: usize| mots[i..].join(" ");
    let service = |domaine: &str, svc: &str, e: &Value, extra: Value| -> i32 {
        let mut c = json!({ "entity_id": e["entity_id"] });
        if let (Some(o), Some(x)) = (c.as_object_mut(), extra.as_object()) { for (k, v) in x { o.insert(k.clone(), v.clone()); } }
        match appel(&l, &jeton, "POST", &format!("/api/services/{domaine}/{svc}"), Some(&c)) {
            Ok(_) => { println!("  {} {} : {svc}", term::vert("✓"), nom(e)); 0 }
            Err(e) => { println!("  ✗ {e}"); 1 }
        }
    };
    let pilotables: &[&str] = &["light", "switch", "fan", "cover", "climate", "media_player", "input_boolean", "automation", "siren", "humidifier"];
    match verbe {
        "" | "liste" | "tout" | "lumieres" | "lumières" | "prises" | "medias" | "médias" | "scenes" | "scènes" | "capteurs" | "chauffage" | "stores" => {
            if json_out { println!("{}", Value::Array(etats)); return 0; }
            println!("  {} {}", term::cyan("⌂ ton Home Assistant"), term::pale(&l.url));
            montrer(&etats, if verbe.is_empty() || verbe == "liste" { None } else { Some(verbe) });
            0
        }
        "allumer" | "on" | "eteindre" | "éteindre" | "off" | "basculer" | "toggle" if mots.len() > 1 => match trouver(&etats, &qui(1), pilotables) {
            Ok(e) => service("homeassistant", match verbe { "allumer" | "on" => "turn_on", "basculer" | "toggle" => "toggle", _ => "turn_off" }, e, json!({})),
            Err(m) => { println!("  ✗ {m}"); 1 }
        },
        "lum" | "luminosite" | "luminosité" if mots.len() > 2 => match (mots[1].trim_end_matches('%').parse::<u8>().ok().filter(|p| *p <= 100), trouver(&etats, &qui(2), &["light"])) {
            (Some(p), Ok(e)) => service("light", "turn_on", e, json!({ "brightness_pct": p })),
            (None, _) => { println!("  ✗ xb ha lum <0 à 100> <nom>"); 1 }
            (_, Err(m)) => { println!("  ✗ {m}"); 1 }
        },
        "couleur" | "color" if mots.len() > 2 => match (crate::wled::couleur(&mots[1]), trouver(&etats, &qui(2), &["light"])) {
            (Some(c), Ok(e)) => service("light", "turn_on", e, json!({ "rgb_color": c })),
            (None, _) => { println!("  ✗ une couleur : rose, violet, orange, … ou #ff00aa"); 1 }
            (_, Err(m)) => { println!("  ✗ {m}"); 1 }
        },
        "scene" | "scène" if mots.len() > 1 => match trouver(&etats, &qui(1), &["scene"]) { Ok(e) => service("scene", "turn_on", e, json!({})), Err(m) => { println!("  ✗ {m}"); 1 } },
        "script" if mots.len() > 1 => match trouver(&etats, &qui(1), &["script"]) { Ok(e) => service("script", "turn_on", e, json!({})), Err(m) => { println!("  ✗ {m}"); 1 } },
        "etat" | "état" if mots.len() > 1 => match trouver(&etats, &qui(1), &[]) {
            Ok(e) => { println!("  {} {} : {}", term::cyan("◇"), nom(e), e["state"].as_str().unwrap_or("?")); if json_out { println!("{e}"); } 0 }
            Err(m) => { println!("  ✗ {m}"); 1 }
        },
        x => { println!("  ✗ xb ha {x} : allumer, eteindre, basculer <nom> · lum <0-100> <nom> · couleur <c> <nom> · scene <nom> · etat <nom> · connecter · deconnecter"); 2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn etats() -> Vec<Value> {
        serde_json::from_str(r#"[
          {"entity_id":"light.tele","state":"on","attributes":{"friendly_name":"Ruban télé","brightness":128}},
          {"entity_id":"light.salon","state":"off","attributes":{"friendly_name":"Salon"}},
          {"entity_id":"light.salon_lampe","state":"off","attributes":{"friendly_name":"Salon lampe"}},
          {"entity_id":"switch.ampli","state":"on","attributes":{"friendly_name":"Ampli"}},
          {"entity_id":"scene.soiree","state":"scening","attributes":{"friendly_name":"Soirée"}},
          {"entity_id":"sensor.temp","state":"21.5","attributes":{"friendly_name":"Température","unit_of_measurement":"°C"}}
        ]"#).unwrap()
    }

    #[test]
    fn trouver_par_le_nom() {
        let e = etats();
        assert_eq!(trouver(&e, "salon", &["light"]).unwrap()["entity_id"], "light.salon", "le nom exact passe avant « salon lampe »");
        assert_eq!(trouver(&e, "ruban", &["light"]).unwrap()["entity_id"], "light.tele");
        assert_eq!(trouver(&e, "light.salon_lampe", &[]).unwrap()["entity_id"], "light.salon_lampe");
        assert!(trouver(&e, "ampli", &["light"]).is_err(), "pas une lumière");
        assert!(trouver(&e, "sal", &["light"]).unwrap_err().contains("plusieurs"));
        assert!(trouver(&e, "cuisine", &[]).is_err());
    }

    #[test]
    fn le_lien_d_autorisation_et_le_retour() {
        let l = lien_d_autorisation("http://homeassistant.local:8123", "http://127.0.0.1:5123/", "abc");
        assert_eq!(l, "http://homeassistant.local:8123/auth/authorize?response_type=code&client_id=http%3A%2F%2F127.0.0.1%3A5123%2F&redirect_uri=http%3A%2F%2F127.0.0.1%3A5123%2Fcb&state=abc");
        assert_eq!(lire_retour("GET /cb?code=12%2Fab&state=abc HTTP/1.1\r\n"), Some(("12/ab".into(), "abc".into())));
        assert_eq!(lire_retour("GET /favicon.ico HTTP/1.1"), None);
    }

    #[test]
    fn un_faux_home_assistant() {
        // /auth/token (rafraîchir), /api/states, /api/services : la clé, la liste, l'ordre
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let recus = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let r2 = recus.clone();
        std::thread::spawn(move || {
            use std::io::Read;
            for s in l.incoming().take(3) {
                let mut s = s.unwrap();
                let mut d = vec![]; let mut b = [0u8; 8192];
                loop {
                    let n = s.read(&mut b).unwrap_or(0); if n == 0 { break; } d.extend_from_slice(&b[..n]);
                    let t = String::from_utf8_lossy(&d).to_string();
                    if let Some((h, c)) = t.split_once("\r\n\r\n") { let lg: usize = h.lines().find_map(|x| x.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0); if c.len() >= lg { break; } }
                }
                let t = String::from_utf8_lossy(&d).to_string();
                r2.lock().unwrap().push(t.clone());
                let corps = if t.starts_with("POST /auth/token") { r#"{"access_token":"acces-frais","expires_in":1800,"token_type":"Bearer"}"#.to_string() }
                    else if t.starts_with("GET /api/states") { etats().iter().map(|e| e.to_string()).collect::<Vec<_>>().join(",") }
                    else { "[]".to_string() };
                let corps = if t.starts_with("GET /api/states") { format!("[{corps}]") } else { corps };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}", corps.len());
            }
        });
        let lien = Lien { url: url.clone(), client: "http://127.0.0.1:5123/".into(), rafraichir: Some("cle-de-rafraichissement".into()), longue: None };
        let j = acces(&lien).unwrap();
        assert_eq!(j, "acces-frais");
        let v = appel(&lien, &j, "GET", "/api/states", None).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 6);
        appel(&lien, &j, "POST", "/api/services/light/turn_on", Some(&json!({ "entity_id": "light.tele", "brightness_pct": 40 }))).unwrap();
        let r = recus.lock().unwrap();
        assert!(r[0].contains("grant_type=refresh_token") && r[0].contains("client_id=http%3A%2F%2F127.0.0.1%3A5123%2F"), "{}", r[0]);
        assert!(r[1].contains("Authorization: Bearer acces-frais") || r[1].to_lowercase().contains("authorization: bearer acces-frais"));
        assert!(r[2].starts_with("POST /api/services/light/turn_on") && r[2].contains("\"brightness_pct\":40"), "{}", r[2]);
    }
}
