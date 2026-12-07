//! xbench (07.12.2026) : le cœur de « xb benchmark », partagé par xb (le terminal) et xbxr (xb xer, le xer natif). RS-7 : « je veux voir à
//! quel point on peut être de plus en plus rapides avec mon système » ; puis : « le xb benchmark je veux que tu l'ajoutes en ploxion sur le
//! xb natif, pck maintenant le xb natif c'est xb xer ».
//!
//! Mesure toujours de la même manière : les pages du labo (premier contact, puis à chaud : premier octet, total, poids), le serveur
//! (/px/bench/serveur.json : PHP, base, cache, disque ; le réseau = le reste), la machine d'ici (un cœur, le disque). Chaque passage
//! s'ajoute à <xerboxion>/etat/benchmark.jsonl et se compare au précédent sur la même cible. `lignes()` le met en texte sans couleur
//! (pour une fenêtre egui) ; xb garde son affichage coloré du terminal.

use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");


/// `$XERBOXION_HOME`, sinon `~/xerboxion` (le même dossier que xb, xb.mjs et le cœur).
pub fn home() -> PathBuf {
    match std::env::var_os("XERBOXION_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => {
            let h = if cfg!(windows) { std::env::var_os("USERPROFILE") } else { std::env::var_os("HOME") };
            h.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join("xerboxion")
        }
    }
}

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

pub const PAGES: [&str; 4] = ["/home", "/px/registry.json", "/q/casse-le", "/px/public/wiki.json"];
const SERVEUR: &str = "/px/bench/serveur.json";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .user_agent(&format!("xb-benchmark/{}", VERSION))
        .build()
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 100000.0).round() / 100.0
}

pub fn mediane(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

/// Un appel : (statut, premier octet, total, octets lus). Un 4xx/5xx se mesure aussi (on lit son corps).
fn appel(a: &ureq::Agent, url: &str) -> Result<(u16, Duration, Duration, u64), String> {
    let t0 = Instant::now();
    let r = match a.get(url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => return Err(e.to_string()),
    };
    let premier = t0.elapsed();
    let statut = r.status();
    let mut lu = 0u64;
    let mut buf = [0u8; 65536];
    let mut rd = r.into_reader();
    loop {
        match rd.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => lu += n as u64,
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok((statut, premier, t0.elapsed(), lu))
}

fn mesurer_page(base: &str, chemin: &str, fois: usize) -> Value {
    let url = format!("{base}{chemin}");
    // le premier contact : un agent neuf (DNS + TCP + TLS compris)
    let froid = match appel(&agent(), &url) {
        Ok((_, p, _, _)) => ms(p),
        Err(e) => return json!({ "erreur": e }),
    };
    let a = agent();
    let _ = appel(&a, &url); // ouvre la connexion gardée
    let (mut pr, mut to) = (vec![], vec![]);
    let (mut statut, mut octets) = (0u16, 0u64);
    for _ in 0..fois {
        match appel(&a, &url) {
            Ok((s, p, t, n)) => {
                statut = s;
                octets = n;
                pr.push(ms(p));
                to.push(ms(t));
            }
            Err(e) => return json!({ "erreur": e }),
        }
    }
    json!({ "statut": statut, "froid_ms": froid, "premier_octet_ms": mediane(&mut pr), "total_ms": mediane(&mut to), "octets": octets })
}

fn mesurer_serveur(base: &str, fois: usize) -> Value {
    let a = agent();
    let url = format!("{base}{SERVEUR}");
    let mut champs: Map<String, Value> = Map::new();
    let mut series: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
    let mut attente = vec![];
    for _ in 0..fois {
        let t0 = Instant::now();
        let r = match a.get(&url).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(c, _)) => return json!({ "erreur": format!("HTTP {c} (le labo n'a pas encore /px/bench/serveur.json ?)") }),
            Err(e) => return json!({ "erreur": e.to_string() }),
        };
        let premier = ms(t0.elapsed());
        let v: Value = match r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()) {
            Some(v) => v,
            None => return json!({ "erreur": "réponse illisible (pas du JSON : la route n'existe pas encore ici ?)" }),
        };
        if let Value::Object(m) = v {
            for (k, x) in &m {
                if let Some(f) = x.as_f64().filter(|_| k.ends_with("_ms")) {
                    series.entry(k.clone()).or_default().push(f);
                } else if !k.ends_with("_ms") {
                    champs.insert(k.clone(), x.clone());
                }
            }
            if let Some(t) = m.get("total_serveur_ms").and_then(|x| x.as_f64()) {
                attente.push((premier - t).max(0.0));
            }
        }
    }
    for (k, mut v) in series {
        champs.insert(k, json!(mediane(&mut v)));
    }
    champs.insert("reseau_et_proxy_ms".into(), json!(mediane(&mut attente)));
    Value::Object(champs)
}

fn mesurer_local() -> Value {
    // un cœur : le même calcul à chaque fois (un hachage maison, 50 millions de tours)
    let t0 = Instant::now();
    let mut h: u64 = 1469598103934665603;
    for i in 0..50_000_000u64 {
        h = (h ^ i).wrapping_mul(1099511628211);
    }
    std::hint::black_box(h);
    let cpu = ms(t0.elapsed());
    // le disque : 64 Mo écrits (avec fsync) puis relus, dans le dossier xerboxion
    let f = home().join("etat").join(".benchmark.tmp");
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let bloc = vec![0x5au8; 1 << 20];
    let (mut ecr, mut lec) = (None, None);
    let t0 = Instant::now();
    if let Ok(mut fh) = std::fs::File::create(&f) {
        let ok = (0..64).all(|_| fh.write_all(&bloc).is_ok()) && fh.sync_all().is_ok();
        if ok {
            ecr = Some(64.0 / t0.elapsed().as_secs_f64());
            let t1 = Instant::now();
            if let Ok(mut r) = std::fs::File::open(&f) {
                let mut b = vec![0u8; 1 << 20];
                while let Ok(n) = r.read(&mut b) {
                    if n == 0 {
                        break;
                    }
                }
                lec = Some(64.0 / t1.elapsed().as_secs_f64());
            }
        }
    }
    let _ = std::fs::remove_file(&f);
    let r1 = |x: Option<f64>| x.map(|v| (v * 10.0).round() / 10.0);
    json!({ "cpu_ms": cpu, "disque_ecriture_mo_s": r1(ecr), "disque_lecture_mo_s": r1(lec), "coeurs": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1), "os": std::env::consts::OS })
}

/// L'indice : la somme des temps à chaud jusqu'au premier octet, en ms (plus bas = plus rapide). Le chiffre à faire descendre.

pub fn indice(pages: &Map<String, Value>) -> f64 {
    let s: f64 = pages.values().filter_map(|p| p.get("premier_octet_ms").and_then(|x| x.as_f64())).sum();
    (s * 10.0).round() / 10.0
}

/// Un passage complet sur `base` ; `etape` dit où on en est (« /home », « le serveur »…) pour une barre de progression.
pub fn passage(base: &str, fois: usize, local: bool, outil: &str, etape: &dyn Fn(&str)) -> Value {
    let mut pages = Map::new();
    for p in PAGES {
        etape(p);
        pages.insert(p.to_string(), mesurer_page(base, p, fois));
    }
    etape("le serveur");
    let serveur = mesurer_serveur(base, fois);
    let loc = if local {
        etape("cette machine");
        mesurer_local()
    } else {
        Value::Null
    };
    let i = indice(&pages);
    json!({ "t": maintenant(), "xb": outil, "cible": base, "fois": fois, "indice_ms": i, "pages": pages, "serveur": serveur, "local": loc })
}

pub fn historique() -> std::path::PathBuf {
    home().join("etat").join("benchmark.jsonl")
}

pub fn precedent(base: &str) -> Option<Value> {
    let t = std::fs::read_to_string(historique()).ok()?;
    t.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|v| v.get("cible").and_then(|c| c.as_str()) == Some(base))
}

pub fn garder(v: &Value) {
    let f = historique();
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
        let _ = writeln!(fh, "{v}");
    }
}


pub fn poids(o: u64) -> String {
    if o >= 1 << 20 { format!("{:.1} Mo", o as f64 / 1048576.0) } else { format!("{} Ko", (o + 512) / 1024) }
}

pub fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.as_f64())
}


pub fn pistes(r: &Value) -> Vec<String> {
    let mut v = vec![];
    if let Some(Value::Object(pages)) = r.get("pages") {
        let mut lourdes: Vec<(&String, u64)> = pages.iter().filter_map(|(p, x)| x["octets"].as_u64().filter(|o| *o > 1 << 20).map(|o| (p, o))).collect();
        lourdes.sort_by(|a, b| b.1.cmp(&a.1));
        for (p, o) in lourdes {
            v.push(format!("{p} pèse {} : sur un téléphone en 4G c'est plusieurs secondes ; à alléger ou découper (le plus gros gain)", poids(o)));
        }
    }
    let s = &r["serveur"];
    if s["route_cache"] == json!(false) {
        v.push("Laravel relit toutes ses routes à chaque requête : php artisan route:cache au démarrage".into());
    }
    if s["opcache"] == json!(false) {
        v.push("opcache coupé : PHP recompile chaque fichier à chaque requête".into());
    }
    if let Some(b) = f(s, "boot_ms").filter(|b| *b > 25.0) {
        v.push(format!("PHP met {b:.0} ms à démarrer à chaque requête : php-fpm avec opcache préchargé (ou un serveur qui garde l'app chargée) au lieu de php artisan serve"));
    }
    if let (Some(n), Some(t)) = (f(s, "reseau_et_proxy_ms"), f(s, "total_serveur_ms")) {
        if n > 2.0 * t && n > 40.0 {
            v.push(format!("le trajet ({n:.0} ms) pèse plus que le serveur ({t:.0} ms) : la distance, TLS, le proxy (Traefik de Coolify) ; un boxion plus proche ou un proxy de moins"));
        }
    }
    v
}

/// Le ton d'une ligne de texte (pour la colorer dans une fenêtre) : neutre, pâle, mieux (plus rapide), moins bien, titre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ton { Neutre, Pale, Mieux, Pire, Titre }

/// « ▼ 12 % » (plus rapide) ou « ▲ 8 % » (plus lent), avec son ton ; vide sans passage d'avant. plus_haut_mieux pour les débits.
pub fn ecart(avant: Option<f64>, maintenant: f64, plus_haut_mieux: bool) -> (String, Ton) {
    let Some(a) = avant.filter(|a| *a > 0.0) else { return (String::new(), Ton::Neutre) };
    let p = (maintenant - a) / a * 100.0;
    if p.abs() < 3.0 {
        return ("  =".into(), Ton::Pale);
    }
    let mieux = if plus_haut_mieux { p > 0.0 } else { p < 0.0 };
    (format!("  {} {:.0} %", if p < 0.0 { "▼" } else { "▲" }, p.abs()), if mieux { Ton::Mieux } else { Ton::Pire })
}

/// Le passage en lignes de texte sans couleur (le ploxion ⧗ benchmark du xer natif) : (texte, ton de la ligne, écart à part).
pub fn lignes(r: &Value, avant: Option<&Value>) -> Vec<(String, Ton, String, Ton)> {
    let mut v: Vec<(String, Ton, String, Ton)> = vec![];
    let mut dire = |t: String, ton: Ton, e: (String, Ton)| v.push((t, ton, e.0, e.1));
    let rien = || (String::new(), Ton::Neutre);
    dire(format!("⧗ {}  ({} passages à chaud)", r["cible"].as_str().unwrap_or(""), r["fois"]), Ton::Titre, rien());
    dire(
        match avant { Some(a) => format!("comparé au passage du {}", a["t"].as_str().unwrap_or("?").replace('T', " ").chars().take(16).collect::<String>()), None => "premier passage sur cette cible".into() },
        Ton::Pale,
        rien(),
    );
    if let Some(Value::Object(pages)) = r.get("pages") {
        for (p, x) in pages {
            if let Some(e) = x.get("erreur").and_then(|e| e.as_str()) {
                dire(format!("{p}  ✗ {e}"), Ton::Pire, rien());
                continue;
            }
            let po = f(x, "premier_octet_ms").unwrap_or(0.0);
            let av = avant.and_then(|a| a["pages"].get(p)).and_then(|a| f(a, "premier_octet_ms"));
            dire(format!("{:<22} {:>6.0} ms  {:>9}", p, po, poids(x["octets"].as_u64().unwrap_or(0))), Ton::Neutre, ecart(av, po, false));
        }
    }
    let s = &r["serveur"];
    if let Some(e) = s.get("erreur").and_then(|e| e.as_str()) {
        dire(format!("le serveur : {e}"), Ton::Pale, rien());
    } else {
        let sa = avant.map(|a| &a["serveur"]);
        for (nom, k) in [("PHP démarre", "boot_ms"), ("tout le serveur", "total_serveur_ms"), ("réseau, TLS, proxy", "reseau_et_proxy_ms")] {
            if let Some(x) = f(s, k) {
                dire(format!("{:<22} {:>6.1} ms", nom, x), Ton::Neutre, ecart(sa.and_then(|a| f(a, k)), x, false));
            }
        }
    }
    let l = &r["local"];
    if l.is_object() {
        let la = avant.map(|a| &a["local"]);
        if let Some(x) = f(l, "cpu_ms") {
            dire(format!("{:<22} {:>6.0} ms", "un cœur (50 M tours)", x), Ton::Neutre, ecart(la.and_then(|a| f(a, "cpu_ms")), x, false));
        }
        for (nom, k) in [("disque, écriture", "disque_ecriture_mo_s"), ("disque, lecture", "disque_lecture_mo_s")] {
            if let Some(x) = f(l, k) {
                dire(format!("{:<22} {:>6.0} Mo/s", nom, x), Ton::Neutre, ecart(la.and_then(|a| f(a, k)), x, true));
            }
        }
    }
    let i = f(r, "indice_ms").unwrap_or(0.0);
    dire(format!("⧗ indice {:.0} ms  (à faire descendre)", i), Ton::Titre, ecart(avant.and_then(|a| f(a, "indice_ms")), i, false));
    for p in pistes(r) {
        dire(format!("→ {p}"), Ton::Pale, rien());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mediane_paire_impaire() {
        assert_eq!(mediane(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(mediane(&mut [4.0, 1.0, 2.0, 3.0]), 2.5);
        assert_eq!(mediane(&mut []), 0.0);
    }

    #[test]
    fn pistes_lisent_la_mesure() {
        let r = json!({ "pages": { "/home": { "octets": 5_000_000u64 } }, "serveur": { "config_cache": false, "route_cache": false, "opcache": true, "boot_ms": 45.0, "total_serveur_ms": 50.0, "reseau_et_proxy_ms": 60.0 } });
        let p = pistes(&r);
        assert!(p[0].contains("/home pèse 4.8 Mo"));
        assert!(p.iter().any(|x| x.contains("route:cache")));
        assert!(p.iter().any(|x| x.contains("45 ms")));
        let r2 = json!({ "serveur": { "config_cache": false, "route_cache": true } });
        assert!(pistes(&r2).is_empty());
    }

    #[test]
    fn indice_somme_les_premiers_octets() {
        let mut m = Map::new();
        m.insert("/a".into(), json!({ "premier_octet_ms": 10.0 }));
        m.insert("/b".into(), json!({ "premier_octet_ms": 32.5 }));
        m.insert("/c".into(), json!({ "erreur": "x" }));
        assert_eq!(indice(&m), 42.5);
    }

    #[test]
    fn lignes_et_ecarts() {
        let r = json!({ "cible": "https://x", "fois": 3, "indice_ms": 90.0, "pages": { "/home": { "premier_octet_ms": 90.0, "octets": 2048u64 } }, "serveur": { "erreur": "HTTP 404" }, "local": null });
        let a = json!({ "t": "2026-12-07T01:00:00.000Z", "indice_ms": 100.0, "pages": { "/home": { "premier_octet_ms": 100.0 } } });
        let l = lignes(&r, Some(&a));
        assert!(l.iter().any(|x| x.0.contains("/home") && x.2.contains("▼ 10 %") && x.3 == Ton::Mieux));
        assert!(l.last().map(|x| x.0.contains("indice 90")).unwrap_or(false) || l.iter().any(|x| x.0.contains("indice 90")));
        assert_eq!(ecart(Some(100.0), 101.0, false).1, Ton::Pale);
    }
}
