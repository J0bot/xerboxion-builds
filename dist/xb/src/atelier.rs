//! ◇ xb atelier : statut, liste, infos, file, prendre (12.12.2026), en Rust. Le portage de cmdStatut, cmdListe, cmdInfos, cmdFile et
//! cmdPrendre du xb JS (avec lireInfos, fichierDe, ATELIER, idOk), sans Node : les mêmes routes du labo (/atelier/registre,
//! /atelier/queue, /atelier/source/<id>, l'en-tête X-Xer-Jeton), les mêmes clés de etat/xb.json (url, jeton, miroir, local, bion,
//! niveau, mode, tsoins), le même dossier <xerboxion>/atelier/<id>/app.blade.php.
//!   xb statut [--json]          la version, le mode, connecté ou pas, le dossier de l'atelier (sans réseau)
//!   xb liste [--json]           les ploxions que ton compte voit, tes brouillons, ceux de <xerboxion>/atelier
//!   xb infos                    ce que l'appareil dit de lui au labo (une ligne JSON, le panneau ⬢ xeroction)
//!   xb file [--json]            ta file de tsoins dans l'atelier ; un tsoin de xb proposer appliqué : ton clone du labo remis à jour
//!   xb prendre <id> [--repo]    le source d'un ploxion (ton brouillon d'abord ; --repo : celui du registre)
//! Le jeton ne s'affiche jamais. Une version locale différente est gardée à côté (<fichier>.avant-<date>), jamais effacée.
//! Pas porté : l'espace VS Code de l'atelier (.vscode, ses tâches lancent node et xb.mjs), le DNS de secours du xb JS.
use crate::{conf, connexion, modes, term, VERSION};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

// ---------------------------------------------------------------- les aides (ATELIER, fichierDe, idOk du JS)

/// ATELIER du JS : <xerboxion>/atelier
fn atelier() -> PathBuf {
    conf::home().join("atelier")
}

/// fichierDe du JS : <xerboxion>/atelier/<id>/app.blade.php
fn fichier_de(id: &str) -> PathBuf {
    atelier().join(id).join("app.blade.php")
}

/// ID_OK du JS : ^[a-z0-9][a-z0-9-]{1,39}$
fn id_valide(id: &str) -> bool {
    let b = id.as_bytes();
    (2..=40).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// idOk du JS : l'id en minuscules, kebab-case strict
fn id_ok(brut: Option<&String>) -> Result<String, String> {
    let Some(b) = brut.filter(|s| !s.trim().is_empty()) else {
        return Err("il manque l'id du ploxion (kebab-case : minuscules, chiffres, tirets)".into());
    };
    let id = b.trim().to_lowercase();
    if !id_valide(&id) {
        return Err(format!("id « {id} » : kebab-case strict, [a-z0-9-], 2 à 40 caractères"));
    }
    Ok(id)
}

/// la vérité d'une valeur, comme en JS (!!x)
fn vrai(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|x| x != 0.0).unwrap_or(true),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// une valeur en texte : la chaîne telle quelle, un nombre tel quel, rien pour null
fn txt(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

fn ko(n: usize) -> String {
    if n < 1024 { format!("{n} o") } else { format!("{:.1} Ko", n as f64 / 1024.0) }
}

fn ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// la page de dépannage d'une erreur connue (les mêmes ids que le xb JS : resources/data/depannage.json)
fn depannage(msg: &str) -> Option<String> {
    let t = msg.to_lowercase();
    let id = if t.contains(" 429") || t.contains("too many requests") {
        "trop-de-demandes"
    } else if t.contains("jeton refusé") || t.contains("le labo refuse ce jeton") || t.contains(" 401") || t.contains("unauthenticated") {
        "jeton-refuse"
    } else if t.contains("eai_again") || t.contains("enetunreach") || t.contains("dns failed") || t.contains("name resolution") {
        "reseau-ipv6"
    } else {
        return None;
    };
    Some(format!("{}/depannage#{id}", conf::url(&conf::lire())))
}

/// stop du JS, sans quitter : ✗ sur stderr (ou une ligne JSON { ok: false, erreur }), et le code 1
fn stop(msg: &str, json_out: bool) -> i32 {
    let aide = depannage(msg);
    if json_out {
        let mut v = json!({ "ok": false, "erreur": msg });
        if let Some(a) = &aide {
            v["depannage"] = json!(a);
        }
        println!("{v}");
    } else {
        eprintln!("{} {msg}", term::rouge(term::sym("✗", "x")));
        if let Some(a) = aide {
            eprintln!("{}", term::pale(&format!("  → {a}")));
        }
    }
    1
}

/// conf() du JS : le compte (url + jeton). Sans compte, dans un terminal : le QR tout de suite (xb init) ; sinon une ligne.
fn compte(json_out: bool) -> Result<Map<String, Value>, i32> {
    let k = conf::lire();
    if conf::connecte(&k) {
        return Ok(k);
    }
    let qui = conf::nom_bion(&k).map(|n| format!(" (tu es le bion « {n} »)")).unwrap_or_default();
    if json_out || !term::interactif() {
        return Err(stop(&format!("ça demande ton compte{qui} : xb init (un QR à scanner avec ton téléphone)"), json_out));
    }
    println!("{} ça demande ton compte{qui} : {}{}", term::jaune("◇"), term::cyan("xb init"), term::pale(" (un QR à scanner avec ton téléphone)"));
    if !connexion::oui_non("  le QR maintenant ?", true) {
        return Err(1);
    }
    if let Err(e) = connexion::init(connexion::Init { url: None, nom: None, jeton: None }) {
        return Err(stop(&e, json_out));
    }
    let k2 = conf::lire();
    if !conf::connecte(&k2) {
        return Err(stop("pas connecté", json_out));
    }
    Ok(k2)
}

/// api() du JS, en GET : (le code HTTP, le corps JSON ou Null). Le jeton part dans l'en-tête, jamais ailleurs.
fn api(k: &Map<String, Value>, chemin: &str) -> Result<(u16, Value), String> {
    let url = conf::url(k);
    if !conf::url_sure(&url) {
        return Err(format!("{url} : le jeton passerait en clair (https://…, ou http:// vers cette machine seulement)"));
    }
    let jeton = conf::chaine(k, "jeton").unwrap_or("");
    connexion::requete(connexion::agent_jeton(20).get(&format!("{url}{chemin}")).set("X-Xer-Jeton", jeton), None)
        .map_err(|e| format!("réseau : {e} ({url})"))
}

// ---------------------------------------------------------------- xb statut

/// ce que l'extension VS Code affiche dans sa barre : connecté ? où ? la version
fn statut(json_out: bool) -> i32 {
    let k = conf::lire();
    let at = atelier();
    if json_out {
        let v = json!({
            "ok": true,
            "version": VERSION,
            "home": conf::home().display().to_string(),
            "atelier": at.display().to_string(),
            "connecte": conf::chaine(&k, "jeton").is_some(),
            "url": conf::chaine(&k, "url"),
            "miroir": vrai(k.get("miroir")),
            "local": k.get("local").filter(|v| vrai(Some(*v))).cloned().unwrap_or(Value::Null),
            "wsl": term::wsl(),
            "win": cfg!(windows),
            "niveau": modes::niveau_de(&k),
            "bion": conf::nom_bion(&k),
            "rust": true,
        });
        println!("{v}");
        return 0;
    }
    println!("xb {VERSION} · {} · {}", modes::ligne_niveau(&k), at.display());
    0
}

// ---------------------------------------------------------------- xb liste

/// les ploxions que ton compte voit + tes brouillons + ceux de <xerboxion>/atelier (l'extension VS Code : « prendre » dans une liste)
fn liste(json_out: bool) -> i32 {
    let k = match compte(json_out) {
        Ok(k) => k,
        Err(c) => return c,
    };
    let (code, j) = match api(&k, "/atelier/registre") {
        Ok(r) => r,
        Err(e) => return stop(&e, json_out),
    };
    if code != 200 || !vrai(Some(&j["ok"])) {
        return stop(&format!("le xerboxion répond {code} sur /atelier/registre{}", if code == 404 { " (labo pas encore à jour)" } else { "" }), json_out);
    }
    let at = atelier();
    let mut locaux: Vec<String> = std::fs::read_dir(&at)
        .map(|it| {
            it.filter_map(|e| e.ok())
                .filter_map(|e| e.file_name().to_str().map(String::from))
                .filter(|d| id_valide(d) && fichier_de(d).is_file())
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    locaux.sort();
    if json_out {
        println!("{}", json!({ "ok": true, "ploxions": j["ploxions"], "brouillons": j["brouillons"], "locaux": locaux }));
        return 0;
    }
    let n = |c: &str| j[c].as_array().map(|a| a.len()).unwrap_or(0);
    println!("{} {} ploxions · {} brouillon(s) · {} dans {}", term::cyan("◇"), n("ploxions"), n("brouillons"), locaux.len(), at.display());
    for id in &locaux {
        println!("  ◆ {id}");
    }
    0
}

// ---------------------------------------------------------------- xb infos (lireInfos du JS)

/// la première ligne non vide de la sortie d'une commande qui a réussi
fn ligne_de(prog: &str, args: &[&str]) -> Option<String> {
    texte_de(prog, args)?.lines().map(|l| l.trim()).find(|l| !l.is_empty()).map(String::from)
}

/// toute la sortie d'une commande qui a réussi
fn texte_de(prog: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(prog).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}

fn systeme() -> String {
    if let Ok(o) = std::fs::read_to_string("/etc/os-release") {
        return o.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|v| v.trim().trim_matches('"').to_string()).unwrap_or_default();
    }
    if cfg!(target_os = "macos") {
        if let Some(v) = ligne_de("sw_vers", &["-productVersion"]) {
            return format!("macOS {v}");
        }
    }
    if cfg!(windows) {
        if let Some(v) = ligne_de("cmd", &["/c", "ver"]) {
            return v;
        }
    }
    std::env::consts::OS.to_string()
}

/// os.arch() de Node : arm64, arm, x64, ia32 (la cible Rust de cet appareil, pour le xerbot en Rust)
fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "arm" => "arm",
        "x86_64" => "x64",
        "x86" => "ia32",
        a => a,
    }
}

fn modele() -> String {
    if let Ok(m) = std::fs::read_to_string("/proc/device-tree/model") {
        let m = m.replace('\0', "").trim().to_string();
        if !m.is_empty() {
            return m;
        }
    }
    if let Ok(c) = std::fs::read_to_string("/proc/cpuinfo") {
        let m = c.lines().find(|l| l.starts_with("model name") || l.starts_with("Hardware")).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string());
        if let Some(m) = m.filter(|s| !s.is_empty()) {
            return m;
        }
    }
    if cfg!(target_os = "macos") {
        if let Some(m) = ligne_de("sysctl", &["-n", "machdep.cpu.brand_string"]) {
            return m;
        }
    }
    if let Ok(p) = std::env::var("PROCESSOR_IDENTIFIER") {
        if !p.is_empty() {
            return p;
        }
    }
    arch().to_string()
}

/// (Mo libres, Mo en tout)
#[cfg(windows)]
fn memoire() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut m) != 0).then(|| (m.ullAvailPhys / 1_048_576, m.ullTotalPhys / 1_048_576))
    }
}

/// (Mo libres, Mo en tout)
#[cfg(not(windows))]
fn memoire() -> Option<(u64, u64)> {
    if let Ok(t) = std::fs::read_to_string("/proc/meminfo") {
        let val = |c: &str| t.lines().find(|l| l.starts_with(c)).and_then(|l| l.split_whitespace().nth(1)).and_then(|x| x.parse::<u64>().ok());
        let tout = val("MemTotal:")?;
        let libre = val("MemAvailable:").or_else(|| val("MemFree:"))?;
        return Some((libre / 1024, tout / 1024));
    }
    // macOS : la mémoire en tout (sysctl), la libre (vm_stat : les pages libres et inactives)
    let tout = ligne_de("sysctl", &["-n", "hw.memsize"])?.parse::<u64>().ok()? / 1_048_576;
    let vm = texte_de("vm_stat", &[]).unwrap_or_default();
    let page = vm.lines().next().and_then(|l| l.split("page size of ").nth(1)).and_then(|r| r.split_whitespace().next()).and_then(|x| x.parse::<u64>().ok()).unwrap_or(4096);
    let pages = |c: &str| vm.lines().find(|l| l.starts_with(c)).and_then(|l| l.split(':').nth(1)).and_then(|x| x.trim().trim_end_matches('.').parse::<u64>().ok()).unwrap_or(0);
    let libre = (pages("Pages free") + pages("Pages inactive")) * page / 1_048_576;
    Some((libre, tout))
}

/// la place libre (Go) sur le disque d'un dossier
fn place_libre(p: &Path) -> Option<f64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let w: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut libre = 0u64;
        let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut libre, std::ptr::null_mut(), std::ptr::null_mut()) };
        return (ok != 0).then(|| libre as f64 / 1e9);
    }
    #[cfg(not(windows))]
    {
        let o = Command::new("df").args(["-Pk"]).arg(p).stderr(Stdio::null()).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        let kb: f64 = t.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
        Some(kb * 1024.0 / 1e9)
    }
}

/// depuis combien de secondes la machine est allumée
fn allume_s() -> Option<u64> {
    #[cfg(windows)]
    {
        return Some(unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } / 1000);
    }
    #[cfg(not(windows))]
    {
        if let Some(s) = std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split_whitespace().next().and_then(|x| x.parse::<f64>().ok())) {
            return Some(s as u64);
        }
        // macOS, BSD : kern.boottime = « { sec = 1700000000, usec = 0 } … »
        let b = ligne_de("sysctl", &["-n", "kern.boottime"])?;
        let sec: u64 = b.split("sec = ").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        Some(now.saturating_sub(sec))
    }
}

/// l'adresse par laquelle partirait un paquet vers Internet (aucun paquet envoyé : un connect UDP ne fait que choisir la route)
fn ip_de_sortie() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:80").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}

/// les IPv4 de cette machine (hors boucle locale) : « eth0 192.168.1.5 · wlan0 10.0.0.3 »
fn adresses() -> String {
    let mut l: Vec<String> = vec![];
    if let Some(t) = texte_de("ip", &["-o", "-4", "addr", "show"]) {
        // « 2: eth0    inet 192.168.1.5/24 brd … »
        for ligne in t.lines() {
            let m: Vec<&str> = ligne.split_whitespace().collect();
            if let (Some(nom), Some(i)) = (m.get(1), m.iter().position(|x| *x == "inet")) {
                if let Some(ip) = m.get(i + 1).and_then(|x| x.split('/').next()) {
                    if !ip.starts_with("127.") {
                        l.push(format!("{} {ip}", nom.trim_end_matches(':')));
                    }
                }
            }
        }
    } else if let Some(t) = texte_de("ifconfig", &[]) {
        // macOS, BSD : « en0: flags=… » puis « inet 192.168.1.5 netmask … »
        let mut nom = String::new();
        for ligne in t.lines() {
            if !ligne.is_empty() && !ligne.starts_with(|c: char| c.is_whitespace()) {
                nom = ligne.split(|c: char| c == ':' || c.is_whitespace()).next().unwrap_or("").to_string();
            }
            let m: Vec<&str> = ligne.split_whitespace().collect();
            if m.first() == Some(&"inet") {
                if let Some(ip) = m.get(1).map(|x| x.trim_start_matches("addr:")) {
                    if !ip.starts_with("127.") {
                        l.push(format!("{nom} {ip}"));
                    }
                }
            }
        }
    }
    if l.is_empty() {
        if let Some(ip) = ip_de_sortie() {
            l.push(format!("réseau {ip}"));
        }
    }
    l.join(" · ")
}

/// les champs d'une ligne de nmcli -t (les « : » d'une valeur y sont échappés en « \: »)
fn champs_nmcli(l: &str) -> Vec<String> {
    let mut v = vec![String::new()];
    let mut ch = l.chars();
    while let Some(c) = ch.next() {
        match c {
            '\\' => {
                if let Some(n) = ch.next() {
                    if let Some(d) = v.last_mut() {
                        d.push(n);
                    }
                }
            }
            ':' => v.push(String::new()),
            c => {
                if let Some(d) = v.last_mut() {
                    d.push(c);
                }
            }
        }
    }
    v
}

/// le Wi-Fi actif : « nom (72 %) » (NetworkManager), « nom » (Windows)
fn wifi() -> String {
    if cfg!(windows) {
        // « SSID : nom » (pas « BSSID »)
        for l in texte_de("netsh", &["wlan", "show", "interfaces"]).unwrap_or_default().lines() {
            let t = l.trim_start();
            if t.len() < l.len() {
                if let Some((cle, v)) = t.split_once(':') {
                    if cle.trim() == "SSID" && !v.trim().is_empty() {
                        return v.trim().to_string();
                    }
                }
            }
        }
        return String::new();
    }
    if cfg!(target_os = "macos") {
        return String::new();
    }
    for l in texte_de("nmcli", &["-t", "-f", "ACTIVE,SSID,SIGNAL", "dev", "wifi"]).unwrap_or_default().lines() {
        let p = champs_nmcli(l);
        if p.len() >= 3 && (p[0] == "yes" || p[0] == "oui") {
            return format!("{} ({} %)", p[1], p[2]);
        }
    }
    String::new()
}

/// les voisins du maillage (xb proche), s'il a parlé depuis moins d'une minute
fn proche() -> Option<String> {
    let t = std::fs::read_to_string(conf::dossier_perso().join(".xb").join("proche.json")).ok()?;
    let pe: Value = serde_json::from_str(&t).ok()?;
    let maj = pe["maj"].as_u64().or_else(|| pe["maj"].as_f64().map(|x| x as u64))?;
    if ms().saturating_sub(maj) >= 60_000 {
        return None;
    }
    let pairs = pe["pairs"].as_array().map(|a| a.len()).unwrap_or(0);
    Some(format!("{} voisin(s) · {} relayés · {pairs} pair(s)", txt(&pe["voisins"]), txt(&pe["relayes"])))
}

/// un processus vit-il encore ?
fn pid_vivant(pid: u64) -> bool {
    if cfg!(target_os = "linux") {
        return Path::new(&format!("/proc/{pid}")).exists();
    }
    let p = pid.to_string();
    if cfg!(windows) {
        let filtre = format!("PID eq {pid}");
        return texte_de("tasklist", &["/FI", filtre.as_str(), "/NH"]).map(|t| t.split_whitespace().any(|w| w == p)).unwrap_or(true);
    }
    Command::new("kill").args(["-0", p.as_str()]).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(true)
}

/// qwenLeger du JS : le tsoin engine local (xb qwen), en valeurs simples (le labo ne garde que les scalaires d'« infos »)
fn qwen(i: &mut Map<String, Value>) {
    let d = conf::home().join("qwen");
    let lire = |n: &str| -> Value { std::fs::read_to_string(d.join(n)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null) };
    let (ins, s, e) = (lire("installe.json"), lire("serveur.json"), lire("etat.json"));
    let actif = ins["actif"].as_str().unwrap_or("").to_string();
    let m = &ins["modeles"][actif.as_str()];
    let modele = if m.is_object() { format!("{} {}", txt(&m["nom"]), txt(&m["quant"])) } else { String::new() };
    let port = s["port"].as_u64().filter(|p| *p > 0).unwrap_or(8088);
    let a = ureq::AgentBuilder::new().timeout(Duration::from_millis(800)).build();
    let serveur = match a.get(&format!("http://127.0.0.1:{port}/health")).call() {
        Ok(r) if r.status() == 200 => "oui",
        Err(ureq::Error::Status(503, _)) => "charge",
        _ => "non",
    };
    let pid = e["pid"].as_u64().unwrap_or(0);
    let battement = e["battement"].as_u64().or_else(|| e["battement"].as_f64().map(|x| x as u64)).unwrap_or(0);
    let vivant = pid > 0 && ms().saturating_sub(battement) < 20 * 60_000 && pid_vivant(pid);
    i.insert("qwen_serveur".into(), json!(serveur));
    i.insert("qwen_moteur".into(), json!(if vivant { "oui" } else { "non" }));
    i.insert("qwen_modele".into(), json!(modele));
}

/// lireInfos du JS : ce que l'appareil dit de lui au labo (chaque minute) ; le panneau ⬢ xeroction le montre sans rien relancer
pub fn lire_infos() -> Value {
    let k = conf::lire();
    let mut i = Map::new();
    i.insert("systeme".into(), json!(systeme()));
    i.insert("modele".into(), json!(modele()));
    i.insert("arch".into(), json!(arch()));
    i.insert("memoire".into(), json!(memoire().map(|(libre, tout)| format!("{libre} / {tout} Mo libres")).unwrap_or_default()));
    i.insert("disque".into(), json!(place_libre(&conf::dossier_perso()).map(|g| format!("{g:.1} Go libres")).unwrap_or_default()));
    i.insert("allume_depuis".into(), json!(allume_s().map(|s| format!("{} h", (s as f64 / 3600.0).round() as u64)).unwrap_or_default()));
    i.insert("adresses".into(), json!(adresses()));
    if let Some(p) = proche() {
        i.insert("proche".into(), json!(p));
    }
    let temperature = std::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp").ok().and_then(|t| t.trim().parse::<f64>().ok()).map(|t| format!("{:.1} °C", t / 1000.0));
    i.insert("temperature".into(), json!(temperature.unwrap_or_default()));
    i.insert("wifi".into(), json!(wifi()));
    i.insert("mode".into(), json!(conf::chaine(&k, "mode").unwrap_or("capteur")));
    // le JS disait sa version de Node ; ici, celle de xb
    i.insert("xb".into(), json!(format!("{VERSION} (Rust)")));
    qwen(&mut i);
    Value::Object(i)
}

fn infos() -> i32 {
    println!("{}", json!({ "infos": lire_infos() }));
    0
}

// ---------------------------------------------------------------- xb file

/// labobAJour du JS : le clone du labo remis sur la version actuelle (après un tsoin accepté) : les modifs non commitées mises de
/// côté (git stash), la branche principale, git pull --ff-only, puis les modifs reviennent (git stash pop). Rien n'est effacé.
fn labo_a_jour(dossier: &Path) {
    /// (réussi, stdout, stderr) d'une commande git dans le clone
    fn git(dossier: &Path, a: &[&str]) -> (bool, String, String) {
        match Command::new("git").args(a).current_dir(dossier).stdin(Stdio::null()).output() {
            Ok(o) => (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string()),
            Err(e) => (false, String::new(), e.to_string()),
        }
    }
    let sale = !git(dossier, &["status", "--porcelain", "--untracked-files=no"]).1.trim().is_empty();
    if sale {
        git(dossier, &["stash", "push", "-m", "xb : avant la mise à jour du labo"]);
    }
    let p0 = git(dossier, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).1;
    let principal = {
        let p = p0.trim().trim_start_matches("origin/");
        if p.is_empty() { "main".to_string() } else { p.to_string() }
    };
    git(dossier, &["checkout", principal.as_str()]);
    let (ok, o, e) = git(dossier, &["pull", "--ff-only"]);
    if sale {
        git(dossier, &["stash", "pop"]);
    }
    if ok {
        println!("{} ton labo est à jour ({principal}){}", term::vert("✓"), if sale { term::pale(" ; tes modifs non commitées sont revenues") } else { String::new() });
    } else {
        let m = if e.trim().is_empty() { o } else { e };
        println!("{} git pull n'a pas pu : {}", term::jaune("△"), m.trim().lines().last().unwrap_or(""));
    }
}

/// (1.31 du JS) un de tes tsoins (xb proposer) vient d'être appliqué : ton labo se remet à jour, une fois
fn appliques(items: &[Value]) {
    let mut k = conf::lire();
    let Some(tsoins) = k.get("tsoins").and_then(|v| v.as_array()).cloned() else { return };
    let applique = |id: &str| items.iter().any(|x| x["id"].as_str() == Some(id) && x["status"] == "applique");
    let (faits, restent): (Vec<Value>, Vec<Value>) = tsoins.into_iter().partition(|t| t["id"].as_str().map(|id| applique(id)).unwrap_or(false));
    if faits.is_empty() {
        return;
    }
    for t in &faits {
        println!("{} ton tsoin {} est appliqué", term::vert("✓"), t["id"].as_str().unwrap_or("?"));
        if let Some(d) = t["dossier"].as_str().filter(|d| !d.is_empty() && Path::new(d).exists()) {
            labo_a_jour(Path::new(d));
        }
    }
    k.insert("tsoins".into(), Value::Array(restent));
    if let Err(e) = conf::ecrire(&k) {
        println!("{} la conf : {e}", term::jaune("△"));
    }
}

/// ta file de tsoins dans l'atelier (les 30 derniers)
fn file(json_out: bool) -> i32 {
    let k = match compte(json_out) {
        Ok(k) => k,
        Err(c) => return c,
    };
    let (code, j) = match api(&k, "/atelier/queue") {
        Ok(r) => r,
        Err(e) => return stop(&e, json_out),
    };
    if code != 200 {
        let pourquoi = match code {
            401 => " (jeton refusé : xb init)",
            403 => " (ce jeton n'a pas le droit « atelier »)",
            _ => "",
        };
        return stop(&format!("http {code} sur /atelier/queue{pourquoi}"), json_out);
    }
    let items: Vec<Value> = j["items"].as_array().cloned().unwrap_or_default();
    if json_out {
        println!("{}", json!({ "ok": true, "items": items }));
        return 0;
    }
    if items.is_empty() {
        println!("ta file est vide : {}", term::cyan("xb envoyer <id> \"pourquoi\""));
        return 0;
    }
    appliques(&items);
    for x in items.iter().take(30) {
        let g = match x["status"].as_str().unwrap_or("") {
            "envoye" => term::jaune("⧗ en file "),
            "applique" => term::vert("✓ appliqué"),
            "refuse" => term::rouge("✗ refusé  "),
            s => s.to_string(),
        };
        // le labo dit « date » ; « at » d'abord, comme le JS
        let quand = x["at"].as_str().or_else(|| x["date"].as_str()).unwrap_or("").chars().take(16).collect::<String>().replace('T', " ");
        let nouveau = if vrai(Some(&x["new"])) { "✦ " } else { "  " };
        println!("{g} {} {nouveau}{}{}", term::pale(&quand), x["ploxion"].as_str().unwrap_or("?"), term::pale(&format!(" : {}", x["note"].as_str().unwrap_or(""))));
    }
    0
}

// ---------------------------------------------------------------- xb prendre

/// <fichier><suffixe>, sans passer par du texte (un chemin non UTF-8 reste intact)
fn avec_suffixe(f: &Path, s: &str) -> PathBuf {
    let mut o = f.as_os_str().to_os_string();
    o.push(s);
    PathBuf::from(o)
}

/// le source d'un ploxion du registre (ou ton brouillon) dans <xerboxion>/atelier/<id>/app.blade.php, pour l'améliorer
fn prendre(args: &[String], json_out: bool) -> i32 {
    // --repo : le source du registre même si tu as un brouillon (main.rs garde les options à part : on les relit ici)
    let repo = args.iter().any(|a| a == "--repo") || std::env::args().any(|a| a == "--repo");
    let pos: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let id = match id_ok(pos.first().copied()) {
        Ok(i) => i,
        Err(e) => return stop(&e, json_out),
    };
    let k = match compte(json_out) {
        Ok(k) => k,
        Err(c) => return c,
    };
    let (code, j) = match api(&k, &format!("/atelier/source/{id}")) {
        Ok(r) => r,
        Err(e) => return stop(&e, json_out),
    };
    if code == 404 {
        return stop(&format!("« {id} » : ni au registre, ni un brouillon à toi : xb nouveau {id}"), json_out);
    }
    if code != 200 {
        return stop(&format!("le xerboxion répond {code}"), json_out);
    }
    let d = &j["draft"];
    let brouillon = !repo && d["source"].as_str().map(|s| !s.is_empty()).unwrap_or(false);
    let src = if brouillon { d["source"].as_str().unwrap_or("") } else { j["source"].as_str().unwrap_or("") }.to_string();
    if src.is_empty() {
        return stop("source vide", json_out);
    }
    let f = fichier_de(&id);
    let mut gardee: Option<PathBuf> = None;
    if f.is_file() {
        let avant = match std::fs::read(&f) {
            Ok(b) => b,
            Err(e) => return stop(&format!("lire {} : {e}", f.display()), json_out),
        };
        if avant == src.as_bytes() {
            if json_out {
                println!("{}", json!({ "ok": true, "id": id, "fichier": f.display().to_string(), "a_jour": true }));
            } else {
                println!("{} déjà à jour : {}", term::vert("✓"), f.display());
            }
            return 0;
        }
        // ta version locale, gardée à côté (2026-12-12T10-20-30), jamais écrasée
        let horo: String = conf::maintenant().replace([':', '.'], "-").chars().take(19).collect();
        let mut sauve = avec_suffixe(&f, &format!(".avant-{horo}"));
        let mut n = 2;
        while sauve.exists() {
            sauve = avec_suffixe(&f, &format!(".avant-{horo}-{n}"));
            n += 1;
        }
        if let Err(e) = std::fs::write(&sauve, &avant) {
            return stop(&format!("garder ta version locale ({}) : {e} ; rien n'est remplacé", sauve.display()), json_out);
        }
        if !json_out {
            println!("{} ta version locale est gardée : {}", term::jaune("△"), sauve.display());
        }
        gardee = Some(sauve);
    }
    if let Some(p) = f.parent() {
        if let Err(e) = std::fs::create_dir_all(p) {
            return stop(&format!("{} : {e}", p.display()), json_out);
        }
    }
    if let Err(e) = std::fs::write(&f, src.as_bytes()) {
        return stop(&format!("écrire {} : {e}", f.display()), json_out);
    }
    let quoi = if brouillon {
        format!("ton brouillon du {}", d["savedAt"].as_str().unwrap_or("").chars().take(16).collect::<String>().replace('T', " "))
    } else {
        j["rel"].as_str().unwrap_or("").to_string()
    };
    if json_out {
        println!(
            "{}",
            json!({ "ok": true, "id": id, "fichier": f.display().to_string(), "brouillon": brouillon, "depuis": quoi, "octets": src.len(), "gardee": gardee.map(|g| g.display().to_string()) })
        );
        return 0;
    }
    let icone = j["icon"].as_str().unwrap_or("");
    let nom = j["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(id.as_str());
    println!("{} {icone} {nom} → {}{}", term::vert("✓"), f.display(), term::pale(&format!(" ({quoi}, {})", ko(src.len()))));
    println!("  {}", term::cyan(&format!("xb dev {id}")));
    // espaceVscode du JS (les tâches .vscode lancent node et xb.mjs) : pas porté
    if !atelier().join(".vscode").is_dir() {
        println!("{}", term::pale("  ◌ l'espace VS Code de l'atelier (.vscode : les tâches, les extraits) : pas encore en Rust"));
    }
    0
}

// ---------------------------------------------------------------- l'entrée

/// « commande » = le premier mot (statut, liste, infos, file, prendre) ; « args » = les mots qui suivent ; rend le code de sortie
pub fn lancer(commande: &str, args: &[String], json_out: bool) -> i32 {
    let json_out = json_out || args.iter().any(|a| a == "--json");
    match commande {
        "statut" | "status" => statut(json_out),
        "liste" | "list" => liste(json_out),
        "infos" => infos(),
        "file" | "queue" => file(json_out),
        "prendre" | "take" => prendre(args, json_out),
        x => {
            println!("  xb {x} : pas une commande de l'atelier (statut, liste, infos, file, prendre)");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert!(id_valide("carte"));
        assert!(id_valide("a1"));
        assert!(id_valide("mon-ploxion-2"));
        assert!(!id_valide("a"));
        assert!(!id_valide("-carte"));
        assert!(!id_valide("Carte"));
        assert!(!id_valide("carte_1"));
        assert!(!id_valide(&"x".repeat(41)));
        assert_eq!(id_ok(Some(&" Carte ".to_string())), Ok("carte".to_string()));
        assert!(id_ok(None).is_err());
    }

    #[test]
    fn nmcli() {
        assert_eq!(champs_nmcli("yes:Mon\\:Wifi:72"), vec!["yes", "Mon:Wifi", "72"]);
    }

    #[test]
    fn tailles() {
        assert_eq!(ko(512), "512 o");
        assert_eq!(ko(2048), "2.0 Ko");
    }
}
