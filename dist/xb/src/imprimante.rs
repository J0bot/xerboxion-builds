//! xb imprimante : le ploxion makelab, en natif (07.12.2026). RS-7 : « piloter les Prusa et les Bambu Lab ; préparer le hello ; pouvoir
//! envoyer un son ; noter l'ordre ; avoir le visuel de la pièce qui se crée selon le G-code et les infos qu'envoie l'imprimante : flemme
//! des caméras, nous on recalcule juste ».
//!
//!   xb imprimante                                   les imprimantes connues, et leur état (le hello de chacune)
//!   xb imprimante add <nom> prusa <ip> --cle K      une Prusa (Core One, MK4, XL…) : PrusaLink, la clé API de Réglages › Réseau
//!   xb imprimante add <nom> bambu <ip> --cle CODE --serie S   une Bambu Lab : le code d'accès LAN et le numéro de série (Réglages › Réseau)
//!   xb imprimante hello <nom>                       ce qu'elle dit : l'état, les températures, la tâche, l'avancement
//!   xb imprimante envoyer <nom> <fichier.gcode> [--lancer]   le G-code posé (et lancé)
//!   xb imprimante son <nom> [melodie]               un son : un petit G-code de M300 (bip, xerboxion, fin)
//!   xb imprimante voir <fichier.gcode> [--a 42] [--nom N]   la pièce recalculée à 42 % (sans caméra) : un SVG, les couches posées ;
//!                                                   --nom N prend l'avancement que l'imprimante annonce
//!   xb imprimante journal                           chaque ordre noté (qui, quand, quoi, la réponse)
//! Les clés restent ICI (etat/imprimantes.json), jamais dans coord ni dans un dépôt.
//! Bambu : le hello vérifie le MQTT (8883) et le FTPS (990) ; les rapports MQTT et l'envoi suivent dès qu'une Bambu du MakeLab répond.

use crate::{conf, term};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

fn fichier() -> PathBuf {
    conf::home().join("etat").join("imprimantes.json")
}

fn lire() -> serde_json::Map<String, Value> {
    std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn ecrire(m: &serde_json::Map<String, Value>) {
    let _ = std::fs::create_dir_all(fichier().parent().unwrap());
    let _ = std::fs::write(fichier(), serde_json::to_string_pretty(m).unwrap_or_default());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(fichier(), std::fs::Permissions::from_mode(0o600));
    }
}

fn noter(nom: &str, quoi: &str, reponse: &str) {
    let f = conf::home().join("etat").join("imprimantes-journal.jsonl");
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        use std::io::Write;
        let _ = writeln!(o, "{}", json!({ "quand": conf::maintenant(), "machine": crate::presence::nom_machine(), "imprimante": nom, "ordre": quoi, "reponse": reponse }));
    }
}

/// La MAC d'une adresse IP du réseau local (après un contact : le voisinage du système).
fn mac_de(ip: &str) -> Option<String> {
    let o = if cfg!(windows) {
        std::process::Command::new("arp").args(["-a", ip]).output().ok()?
    } else {
        std::process::Command::new("ip").args(["neigh", "show", ip]).output().ok()?
    };
    let t = String::from_utf8_lossy(&o.stdout).to_string();
    t.split_whitespace().map(|w| w.replace('-', ":").to_lowercase()).find(|w| w.len() == 17 && w.matches(':').count() == 5)
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).build()
}

fn port_ouvert(ip: &str, port: u16) -> bool {
    use std::net::ToSocketAddrs;
    format!("{ip}:{port}").to_socket_addrs().ok().and_then(|mut a| a.next()).map(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok()).unwrap_or(false)
}

/// Le hello : (en ligne, une ligne lisible, l'avancement en %)
fn hello(nom: &str, i: &Value) -> (bool, String, Option<f64>) {
    let ip = i["ip"].as_str().unwrap_or("");
    match i["sorte"].as_str().unwrap_or("") {
        "prusa" => {
            let cle = i["cle"].as_str().unwrap_or("");
            match agent().get(&format!("http://{ip}/api/v1/status")).set(if cle.is_empty() { "X-Xb-Sans-Cle" } else { "X-Api-Key" }, cle).call() {
                Ok(r) => {
                    let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                    let p = &v["printer"];
                    let job = &v["job"];
                    let av = job["progress"].as_f64();
                    let l = format!(
                        "{} · buse {:.0}/{:.0} °C · plateau {:.0}/{:.0} °C{}",
                        p["state"].as_str().unwrap_or("?"),
                        p["temp_nozzle"].as_f64().unwrap_or(0.0),
                        p["target_nozzle"].as_f64().unwrap_or(0.0),
                        p["temp_bed"].as_f64().unwrap_or(0.0),
                        p["target_bed"].as_f64().unwrap_or(0.0),
                        av.map(|a| format!(" · tâche {a:.0} %, encore {} min", job["time_remaining"].as_i64().unwrap_or(0) / 60)).unwrap_or_default()
                    );
                    (true, l, av)
                }
                Err(ureq::Error::Status(401, _)) => (false, if cle.is_empty() { format!("PrusaLink demande une clé : xb imprimante cle {nom} <la clé API de Réglages › Réseau › PrusaLink>") } else { "répond, mais refuse la clé (Réglages › Réseau › PrusaLink : la clé API)".into() }, None),
                Err(e) => (false, format!("ne répond pas ({e})"), None),
            }
        }
        "bambu" => {
            let (m, f) = (port_ouvert(ip, 8883), port_ouvert(ip, 990));
            let l = format!("MQTT 8883 {} · FTPS 990 {}{}", if m { "✓" } else { "✗" }, if f { "✓" } else { "✗" }, if m { " (le mode LAN répond ; les rapports arrivent avec la suite)" } else { " (le mode LAN est-il activé ? Réglages › Réseau › LAN Only)" });
            (m, l, None)
        }
        s => (false, format!("sorte inconnue « {s} »"), None),
    }
}

/// L'état complet d'une imprimante, pour le tableau de xb labo (08.12, RS-7 : « voir chaque imprimante, les impressions en cours ou
/// idle, la température, tout, quand je checke dans le xb xer »).
fn etat(nom: &str, i: &Value) -> Value {
    let ip = i["ip"].as_str().unwrap_or("");
    let sorte = i["sorte"].as_str().unwrap_or("");
    let mut e = json!({ "nom": nom, "sorte": sorte, "ip": ip, "en_ligne": false });
    if sorte != "prusa" {
        let (ok, l, _) = hello(nom, i);
        e["en_ligne"] = ok.into();
        e["ligne"] = l.into();
        return e;
    }
    let cle = i["cle"].as_str().unwrap_or("");
    let a = agent();
    match a.get(&format!("http://{ip}/api/v1/status")).set(if cle.is_empty() { "X-Xb-Sans-Cle" } else { "X-Api-Key" }, cle).call() {
        Ok(r) => {
            let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let p = &v["printer"];
            e["en_ligne"] = true.into();
            e["etat"] = p["state"].clone();
            e["buse"] = p["temp_nozzle"].clone();
            e["buse_cible"] = p["target_nozzle"].clone();
            e["plateau"] = p["temp_bed"].clone();
            e["plateau_cible"] = p["target_bed"].clone();
            e["avancement"] = v["job"]["progress"].clone();
            e["reste_s"] = v["job"]["time_remaining"].clone();
            if v["job"].is_object() {
                if let Ok(r) = a.get(&format!("http://{ip}/api/v1/job")).set(if cle.is_empty() { "X-Xb-Sans-Cle" } else { "X-Api-Key" }, cle).call() {
                    let j: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                    e["piece"] = j["file"]["display_name"].as_str().or(j["file"]["name"].as_str()).unwrap_or("").into();
                }
            }
        }
        Err(ureq::Error::Status(401, _)) => e["etat"] = (if cle.is_empty() { "demande une clé" } else { "clé refusée" }).into(),
        Err(_) => e["etat"] = "hors ligne".into(),
    }
    e
}

/// Une image de la caméra de l'imprimante (PrusaLink : /api/v1/cameras/snap), gardée dans etat/cam/<nom>.jpg.
fn photo(nom: &str, i: &Value) -> Result<PathBuf, String> {
    let ip = i["ip"].as_str().unwrap_or("");
    let cle = i["cle"].as_str().unwrap_or("");
    let r = agent().get(&format!("http://{ip}/api/v1/cameras/snap")).set(if cle.is_empty() { "X-Xb-Sans-Cle" } else { "X-Api-Key" }, cle).call().map_err(|e| match e {
        ureq::Error::Status(404, _) | ureq::Error::Status(204, _) => "pas de caméra en local (elle n'envoie peut-être qu'à Prusa Connect)".to_string(),
        ureq::Error::Status(401, _) => "clé refusée".to_string(),
        e => e.to_string(),
    })?;
    let d = conf::home().join("etat").join("cam");
    let _ = std::fs::create_dir_all(&d);
    let ext = if r.content_type().contains("png") { "png" } else { "jpg" };
    let f = d.join(format!("{nom}.{ext}"));
    let mut b = vec![];
    use std::io::Read;
    r.into_reader().take(20 << 20).read_to_end(&mut b).map_err(|e| e.to_string())?;
    std::fs::write(&f, b).map_err(|e| e.to_string())?;
    Ok(f)
}

/// Le G-code lu : les segments extrudés, rangés par couche (z), en coordonnées absolues.
struct Piece {
    segments: Vec<([f32; 3], [f32; 3])>,
}

fn lire_gcode(t: &str) -> Piece {
    let (mut x, mut y, mut z, mut e) = (0f32, 0f32, 0f32, 0f32);
    let (mut relatif_e, mut relatif) = (false, false);
    let mut segments = vec![];
    for l in t.lines() {
        let l = l.split(';').next().unwrap_or("").trim();
        let mut mots = l.split_whitespace();
        let Some(c) = mots.next() else { continue };
        match c {
            "M83" => relatif_e = true,
            "M82" => relatif_e = false,
            "G91" => relatif = true,
            "G90" => relatif = false,
            "G92" => {
                for m in mots {
                    if let Some(v) = m.strip_prefix('E').and_then(|v| v.parse().ok()) {
                        e = v;
                    }
                }
            }
            "G0" | "G1" => {
                let (mut nx, mut ny, mut nz, mut ne) = (x, y, z, e);
                let mut de = 0f32;
                for m in mots {
                    let (k, v) = m.split_at(1);
                    let Ok(v) = v.parse::<f32>() else { continue };
                    match k {
                        "X" => nx = if relatif { x + v } else { v },
                        "Y" => ny = if relatif { y + v } else { v },
                        "Z" => nz = if relatif { z + v } else { v },
                        "E" => {
                            de = if relatif_e { v } else { v - e };
                            ne = if relatif_e { e + v } else { v };
                        }
                        _ => {}
                    }
                }
                if de > 0.0 && (nx != x || ny != y) {
                    segments.push(([x, y, z], [nx, ny, nz]));
                }
                (x, y, z, e) = (nx, ny, nz, ne);
            }
            _ => {}
        }
    }
    Piece { segments }
}

/// La pièce à `pourcent` % des segments, en vue isométrique : un SVG (ce qui est posé en clair, la couche en cours en couleur).
fn svg(p: &Piece, pourcent: f64) -> String {
    let n = ((p.segments.len() as f64) * pourcent.clamp(0.0, 100.0) / 100.0) as usize;
    let iso = |q: [f32; 3]| ((q[0] - q[1]) * 0.866, (q[0] + q[1]) * 0.5 - q[2]);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (a, b) in &p.segments {
        for q in [a, b] {
            let (u, v) = iso(*q);
            x0 = x0.min(u);
            y0 = y0.min(v);
            x1 = x1.max(u);
            y1 = y1.max(v);
        }
    }
    if p.segments.is_empty() {
        return String::new();
    }
    let z_en_cours = p.segments.get(n.saturating_sub(1)).map(|s| s.1[2]).unwrap_or(0.0);
    let mut d_pose = String::new();
    let mut d_couche = String::new();
    let mut d_reste = String::new();
    for (i, (a, b)) in p.segments.iter().enumerate() {
        let (u0, v0) = iso(*a);
        let (u1, v1) = iso(*b);
        let s = format!("M{:.1} {:.1}L{:.1} {:.1}", u0 - x0, v0 - y0, u1 - x0, v1 - y0);
        if i < n {
            if (b[2] - z_en_cours).abs() < 0.01 { d_couche.push_str(&s) } else { d_pose.push_str(&s) }
        } else {
            d_reste.push_str(&s);
        }
    }
    let (w, h) = (x1 - x0, y1 - y0);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-4 -4 {:.1} {:.1}\" style=\"background:#0b0710\">\
<path d=\"{d_reste}\" stroke=\"#3a2a4a\" stroke-width=\"0.15\" fill=\"none\" opacity=\"0.35\"/>\
<path d=\"{d_pose}\" stroke=\"#c9b8ff\" stroke-width=\"0.3\" fill=\"none\"/>\
<path d=\"{d_couche}\" stroke=\"#ff7ad9\" stroke-width=\"0.45\" fill=\"none\"/>\
<text x=\"0\" y=\"{:.1}\" fill=\"#c9b8ff\" font-family=\"monospace\" font-size=\"4\">{pourcent:.0} % · z {z_en_cours:.2} mm</text></svg>",
        w + 8.0,
        h + 16.0,
        h + 8.0
    )
}

pub fn lancer(args: &[String], cle: Option<&str>, serie: Option<&str>, lancer_aussi: bool, a: Option<f64>, nom_av: Option<&str>) -> i32 {
    let mut m = lire();
    match args.first().map(|s| s.as_str()) {
        None | Some("liste") => {
            if m.is_empty() {
                println!("  ◌ aucune imprimante : xb imprimante add <nom> prusa <ip> --cle K · xb imprimante add <nom> bambu <ip> --cle CODE --serie S");
                return 0;
            }
            let fils: Vec<_> = m.clone().into_iter().map(|(n, i)| std::thread::spawn(move || (n.clone(), i["sorte"].as_str().unwrap_or("").to_string(), i["ip"].as_str().unwrap_or("").to_string(), hello(&n, &i)))).collect();
            for f in fils {
                if let Ok((n, s, ip, (ok, l, _))) = f.join() {
                    println!("  {} {:<14} {:<6} {:<16} {l}", if ok { term::vert("●") } else { "◌".into() }, n, s, ip);
                }
            }
            0
        }
        Some("add" | "ajouter") => {
            let (Some(n), Some(s), Some(ip)) = (args.get(1), args.get(2), args.get(3)) else {
                println!("  ✗ xb imprimante add <nom> prusa|bambu <ip> --cle K [--serie S]");
                return 1;
            };
            if s != "prusa" && s != "bambu" {
                println!("  ✗ prusa ou bambu");
                return 1;
            }
            m.insert(n.clone(), json!({ "sorte": s, "ip": ip, "cle": cle.unwrap_or(""), "serie": serie.unwrap_or("") }));
            ecrire(&m);
            let (ok, l, _) = hello(n, &m[n.as_str()]);
            println!("  {} {n} ({s}, {ip}) : {l}", if ok { term::vert("✓") } else { term::jaune("◇") });
            noter(n, "add", &l);
            0
        }
        // (07.12, RS-7 a photographié l'écran réseau de chaque Core One du MakeLab de la HEIG) : le parc, posé d'un coup ; les clés
        // PrusaLink restent à poser une par une (Réglages › Réseau › PrusaLink sur chaque imprimante : xb imprimante cle <nom> <clé>)
        Some("parc") if args.get(1).map(|x| x == "makelab" || x == "heig").unwrap_or(false) => {
            let parc = [
                ("alpha", "10.193.235.37", "40:91:51:6f:99:c3"),
                ("beta", "10.193.235.32", "78:ee:4c:86:7f:b8"),
                ("gamma", "10.193.235.11", "c4:d8:d5:31:ed:91"),
                ("delta", "10.193.235.20", "c4:d8:d5:31:f6:2c"),
                ("epsilon", "10.190.183.13", "c4:d8:d5:31:ed:77"),
                ("zeta", "10.193.235.39", "34:5f:45:71:41:52"),
                ("eta", "prusa-core-one-eta", ""),
            ];
            for (n, ip, mac) in parc {
                let cle_avant = m.get(n).and_then(|v| v["cle"].as_str()).unwrap_or("").to_string();
                m.insert(n.to_string(), json!({ "sorte": "prusa", "ip": ip, "mac": mac, "hote": format!("prusa-core-one-{n}"), "cle": cle_avant, "modele": "Core One", "lieu": "MakeLab HEIG-VD" }));
            }
            ecrire(&m);
            println!("  {} les 7 Core One du MakeLab : alpha beta gamma delta epsilon zeta eta (eta n'avait pas de Wi-Fi le 07.12)", term::vert("✓"));
            println!("    {}", term::pale("les clés : sur chaque imprimante, Réglages › Réseau › PrusaLink › la clé API ; puis xb imprimante cle alpha <clé> (elle reste sur cette machine)"));
            0
        }
        Some("etat") => {
            let fils: Vec<_> = m.clone().into_iter().map(|(n, i)| std::thread::spawn(move || etat(&n, &i))).collect();
            let v: Vec<Value> = fils.into_iter().filter_map(|f| f.join().ok()).collect();
            println!("{}", serde_json::to_string(&v).unwrap_or_default());
            0
        }
        Some("photo" | "camera") => {
            let noms: Vec<String> = match args.get(1) {
                Some(n) => vec![n.clone()],
                None => m.keys().cloned().collect(),
            };
            let mut code = 0;
            for n in noms {
                let Some(i) = m.get(&n) else { continue };
                match photo(&n, i) {
                    Ok(f) => println!("  {} {n} : {}", term::vert("◫"), f.display()),
                    Err(e) => {
                        println!("  ✗ {n} : {e}");
                        code = 1;
                    }
                }
            }
            code
        }
        Some("rm" | "retirer") => {
            let Some(n) = args.get(1) else {
                println!("  ✗ xb imprimante rm <nom>");
                return 1;
            };
            if m.remove(n.as_str()).is_some() {
                ecrire(&m);
                println!("  {} {n} retirée", term::vert("✓"));
                0
            } else {
                println!("  ✗ « {n} » inconnue");
                1
            }
        }
        Some("cle") => {
            let (Some(n), Some(k)) = (args.get(1), args.get(2)) else {
                println!("  ✗ xb imprimante cle <nom> <clé API PrusaLink | code LAN Bambu>");
                return 1;
            };
            let Some(i) = m.get_mut(n.as_str()) else {
                println!("  ✗ « {n} » inconnue");
                return 1;
            };
            i["cle"] = Value::String(k.clone());
            ecrire(&m);
            let (ok, l, _) = hello(n, &m[n.as_str()]);
            println!("  {} {n} : {l}", if ok { term::vert("✓") } else { term::jaune("◇") });
            0
        }
        Some("hello") => {
            let Some(n) = args.get(1) else { return lancer(&[], cle, serie, lancer_aussi, a, nom_av) };
            let Some(i) = m.get(n.as_str()) else {
                println!("  ✗ « {n} » : xb imprimante pour la liste");
                return 1;
            };
            let (ok, l, _) = hello(n, i);
            println!("  {} {n} : {l}", if ok { term::vert("●") } else { "◌".into() });
            noter(n, "hello", &l);
            if ok { 0 } else { 1 }
        }
        Some("envoyer" | "imprimer") => {
            let (Some(n), Some(f)) = (args.get(1), args.get(2)) else {
                println!("  ✗ xb imprimante envoyer <nom> <fichier.gcode|.bgcode> [--lancer]");
                return 1;
            };
            let Some(i) = m.get(n.as_str()) else {
                println!("  ✗ « {n} » inconnue");
                return 1;
            };
            envoyer(n, i, &PathBuf::from(f), lancer_aussi)
        }
        Some("son") => {
            let (Some(n), mel) = (args.get(1), args.get(2).map(|s| s.as_str()).unwrap_or("xerboxion")) else {
                println!("  ✗ xb imprimante son <nom> [bip|xerboxion|fin]");
                return 1;
            };
            let Some(i) = m.get(n.as_str()) else {
                println!("  ✗ « {n} » inconnue");
                return 1;
            };
            let notes: &[(u32, u32)] = match mel {
                "bip" => &[(2000, 150)],
                "fin" => &[(523, 150), (659, 150), (784, 150), (1047, 400)],
                _ => &[(440, 120), (554, 120), (659, 120), (880, 240), (659, 120), (880, 400)],
            };
            let g: String = notes.iter().map(|(f, d)| format!("M300 S{f} P{d}\n")).collect();
            let t = std::env::temp_dir().join(format!("xb-son-{mel}.gcode"));
            let _ = std::fs::write(&t, format!("; xb imprimante son {mel}\n{g}"));
            envoyer(n, i, &t, true)
        }
        Some("voir") => {
            let Some(f) = args.get(1) else {
                println!("  ✗ xb imprimante voir <fichier.gcode> [--a 42] [--nom <imprimante>]");
                return 1;
            };
            let Ok(t) = std::fs::read_to_string(f) else {
                println!("  ✗ {f} illisible (un .gcode texte ; le .bgcode binaire de Prusa : exporte-le en .gcode)");
                return 1;
            };
            let mut av = a.unwrap_or(100.0);
            if let Some(n) = nom_av {
                if let Some(i) = m.get(n) {
                    if let (true, _, Some(p)) = hello(n, i) {
                        av = p;
                    }
                }
            }
            let p = lire_gcode(&t);
            let couches: std::collections::BTreeSet<i64> = p.segments.iter().map(|s| (s.1[2] * 100.0).round() as i64).collect();
            let sortie = PathBuf::from(f).with_extension(format!("{:.0}pc.svg", av));
            let _ = std::fs::write(&sortie, svg(&p, av));
            println!("  {} {} segments, {} couches · à {av:.0} % → {}", term::vert("✓"), p.segments.len(), couches.len(), sortie.display());
            0
        }
        // (07.12, RS-7 : « suivre ce qu'on a déjà imprimé, étiqueter, noter les ratés et les paramètres optimaux pour chaque truc ») :
        // xb imprimante note <pièce> ok|rate [--nom imprimante] "matière, buse, remplissage…" ; xb imprimante historique [pièce]
        Some("note") => {
            let (Some(piece), Some(v)) = (args.get(1), args.get(2)) else {
                println!("  ✗ xb imprimante note <pièce> ok|rate [\"PETG 0.4 buse, 20 %, 240 °C…\"] [--nom gamma]");
                return 1;
            };
            if v != "ok" && v != "rate" && v != "raté" {
                println!("  ✗ ok ou rate");
                return 1;
            }
            let f = conf::home().join("etat").join("impressions.jsonl");
            let _ = std::fs::create_dir_all(f.parent().unwrap());
            if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
                use std::io::Write;
                let _ = writeln!(o, "{}", json!({ "quand": conf::maintenant(), "piece": piece, "verdict": if v == "ok" { "ok" } else { "rate" }, "imprimante": nom_av.unwrap_or(""), "params": args.get(3..).map(|r| r.join(" ")).unwrap_or_default() }));
            }
            println!("  {} {piece} : {} noté", term::vert("✓"), if v == "ok" { "réussie" } else { "ratée" });
            0
        }
        Some("historique") => {
            let t = std::fs::read_to_string(conf::home().join("etat").join("impressions.jsonl")).unwrap_or_default();
            let q = args.get(1).map(|s| s.to_lowercase());
            let mut n = 0;
            for l in t.lines() {
                let v: Value = serde_json::from_str(l).unwrap_or_default();
                let p = v["piece"].as_str().unwrap_or("");
                if q.as_ref().map(|q| !p.to_lowercase().contains(q.as_str())).unwrap_or(false) {
                    continue;
                }
                n += 1;
                let ok = v["verdict"] == "ok";
                println!("  {} {}  {:<24} {:<8} {}", if ok { term::vert("✓") } else { "✗".into() }, v["quand"].as_str().unwrap_or("").get(..16).unwrap_or(""), p, v["imprimante"].as_str().unwrap_or(""), term::pale(v["params"].as_str().unwrap_or("")));
            }
            if n == 0 {
                println!("  ◌ rien de noté (xb imprimante note <pièce> ok|rate \"les paramètres\")");
            } else {
                println!("    {}", term::pale("les paramètres des réussites d'une pièce : ses réglages optimaux"));
            }
            0
        }
        // (08.12, RS-7 : « mettre un payload sur l'USB pour que l'imprimante se connecte au Raspberry Pi que je pose ; c'est plus stylé
        // de l'automatiser ») : les Prusa (Core One, MK4, XL) lisent leurs réglages réseau sur une clé USB (prusa_printer_settings.ini,
        // Réglages › Réseau › charger depuis l'USB). xb écrit ce fichier : le Wi-Fi du xion-makelab (ou celui donné), et rien d'autre.
        // Une clé pour toutes : chaque imprimante garde son nom d'hôte. Puis, sur le Pi : xb imprimante decouvrir.
        Some("usb") => {
            let Some(lecteur) = args.get(1) else {
                println!("  ✗ xb imprimante usb <la clé : E:\\ ou /media/…> [--ssid <wifi du Pi>]  (le mot de passe est demandé, jamais gardé)");
                return 1;
            };
            let k = conf::lire();
            let (ssid, mdp) = match serie {
                // --serie sert ici de --ssid (un seul champ de plus évité) : xb imprimante usb E:\ --ssid xion-makelab
                Some(s) => {
                    let Ok(m) = rpassword::prompt_password(format!("  le mot de passe du Wi-Fi « {s} » : ")) else { return 1 };
                    (s.to_string(), m)
                }
                None => match k.get("reseau").and_then(|r| Some((r["ssid"].as_str()?.to_string(), r["mdp"].as_str()?.to_string()))) {
                    Some(x) => x,
                    None => {
                        println!("  ✗ pas de Wi-Fi connu ici : --ssid <le Wi-Fi du Pi>");
                        return 1;
                    }
                },
            };
            let f = PathBuf::from(lecteur).join("prusa_printer_settings.ini");
            let ini = format!("[wifi]\nssid={ssid}\nkey_mgmt=WPA\npsk={mdp}\n\n[lan]\ntype=DHCP\n");
            match std::fs::write(&f, ini) {
                Ok(()) => {
                    println!("  {} {} : le Wi-Fi « {ssid} »", term::vert("✓"), f.display());
                    println!("    {}", term::pale("sur chaque imprimante : la clé dans le port USB, Réglages › Réseau › Wi-Fi › charger les réglages depuis l'USB ; puis sur le Pi : xb imprimante decouvrir"));
                    println!("    {}", term::pale("le fichier contient le mot de passe du Wi-Fi : efface-le de la clé après (ou garde la clé dans le xion)"));
                    noter("usb", "usb", &format!("ini écrit, wifi {ssid}"));
                    0
                }
                Err(e) => {
                    println!("  ✗ {} : {e}", f.display());
                    1
                }
            }
        }
        // Les imprimantes du réseau d'ici : chaque adresse du /24 essayée sur le port 80 en parallèle ; une PrusaLink se reconnaît à
        // son en-tête (Server: PrusaLink) ou à sa réponse sur /api/version ; les nouvelles sont ajoutées (prusa-<n>).
        Some("decouvrir" | "scan") => {
            let base = args.get(1).cloned().or_else(|| crate::presence::ip_locale().map(|ip| ip.rsplit_once('.').map(|x| x.0.to_string()).unwrap_or(ip)));
            let Some(base) = base else {
                println!("  ✗ xb imprimante decouvrir <192.168.137> (les trois premiers nombres du réseau)");
                return 1;
            };
            println!("  ◓ je cherche les imprimantes sur {base}.1 à {base}.254…");
            let fils: Vec<_> = (1..255)
                .map(|n| {
                    let ip = format!("{base}.{n}");
                    std::thread::spawn(move || {
                        if !port_ouvert(&ip, 80) {
                            return None;
                        }
                        let r = ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).build().get(&format!("http://{ip}/api/version")).call();
                        let (serveur, corps) = match r {
                            Ok(x) => (x.header("Server").unwrap_or("").to_string(), x.into_string().unwrap_or_default()),
                            Err(ureq::Error::Status(_, x)) => (x.header("Server").unwrap_or("").to_string(), String::new()),
                            Err(_) => return None,
                        };
                        let prusa = serveur.to_lowercase().contains("prusa") || corps.contains("PrusaLink") || corps.contains("\"hostname\"");
                        prusa.then_some((ip, serveur))
                    })
                })
                .collect();
            let mut trouvees = 0;
            for f in fils {
                if let Ok(Some((ip, serveur))) = f.join() {
                    trouvees += 1;
                    // (08.12) la MAC (le voisinage IP du système) : une imprimante du parc qui a changé de réseau est reconnue et suit
                    let mac = mac_de(&ip);
                    let par_mac = mac.as_ref().and_then(|mc| m.iter().find(|(_, v)| v["mac"].as_str().map(|x| x.eq_ignore_ascii_case(mc)).unwrap_or(false)).map(|(n, _)| n.clone()));
                    if let Some(n) = par_mac {
                        let avant = m[n.as_str()]["ip"].as_str().unwrap_or("").to_string();
                        if avant != ip {
                            m[n.as_str()]["ip"] = Value::String(ip.clone());
                            println!("  {} {ip:<16} {n} (reconnue à sa MAC ; avant : {avant})", term::vert("↻"));
                        } else {
                            println!("  ● {ip:<16} {n} (déjà connue)");
                        }
                        continue;
                    }
                    let connue = m.iter().find(|(_, v)| v["ip"].as_str() == Some(ip.as_str())).map(|(n, _)| n.clone());
                    match connue {
                        Some(n) => println!("  ● {ip:<16} {n} (déjà connue)"),
                        None => {
                            let n = format!("prusa-{}", ip.rsplit('.').next().unwrap_or("x"));
                            m.insert(n.clone(), json!({ "sorte": "prusa", "ip": ip, "cle": "", "mac": mac.clone().unwrap_or_default() }));
                            println!("  {} {ip:<16} ajoutée : {n}  {}", term::vert("+"), term::pale(&serveur));
                        }
                    }
                }
            }
            ecrire(&m);
            println!("  {} {trouvees} imprimante(s) ; les clés : xb imprimante cle <nom> <clé PrusaLink>", term::vert("◈"));
            0
        }
        Some("journal") => {
            let t = std::fs::read_to_string(conf::home().join("etat").join("imprimantes-journal.jsonl")).unwrap_or_default();
            for l in t.lines().rev().take(30).collect::<Vec<_>>().into_iter().rev() {
                let v: Value = serde_json::from_str(l).unwrap_or_default();
                println!("  ▸ {}  {:<12} {:<10} {}", v["quand"].as_str().unwrap_or(""), v["imprimante"].as_str().unwrap_or(""), v["ordre"].as_str().unwrap_or(""), term::pale(v["reponse"].as_str().unwrap_or("")));
            }
            0
        }
        Some(x) => {
            println!("  ✗ xb imprimante {x} : liste, add, hello, envoyer, son, voir, journal");
            1
        }
    }
}

fn envoyer(n: &str, i: &Value, f: &std::path::Path, lancer: bool) -> i32 {
    let Ok(octets) = std::fs::read(f) else {
        println!("  ✗ {} illisible", f.display());
        return 1;
    };
    let nom = f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "xb.gcode".into());
    match i["sorte"].as_str().unwrap_or("") {
        "prusa" => {
            let ip = i["ip"].as_str().unwrap_or("");
            let url = format!("http://{ip}/api/v1/files/usb/{}", nom.replace(' ', "%20"));
            let r = ureq::AgentBuilder::new().timeout(Duration::from_secs(600)).build().put(&url)
                .set(if i["cle"].as_str().unwrap_or("").is_empty() { "X-Xb-Sans-Cle" } else { "X-Api-Key" }, i["cle"].as_str().unwrap_or(""))
                .set("Content-Type", "application/octet-stream")
                .set("Overwrite", "?1")
                .set("Print-After-Upload", if lancer { "?1" } else { "?0" })
                .send_bytes(&octets);
            let rep = match &r {
                Ok(x) => format!("{} : {} posé{}", x.status(), nom, if lancer { " et lancé" } else { "" }),
                Err(e) => format!("refusé : {e}"),
            };
            println!("  {} {n} : {rep}", if r.is_ok() { term::vert("✓") } else { "✗".into() });
            noter(n, &format!("envoyer {nom}{}", if lancer { " --lancer" } else { "" }), &rep);
            if r.is_ok() { 0 } else { 1 }
        }
        _ => {
            println!("  ◌ {n} (Bambu) : l'envoi (FTPS 990 puis l'ordre MQTT) arrive dès qu'une Bambu du MakeLab répond au hello");
            noter(n, &format!("envoyer {nom}"), "pas encore (bambu)");
            1
        }
    }
}
