//! ⧉ xb ordion lien (12.12.2026). RS-7 : « quand je vais partir, il n'y aura plus de connexion : les trois ordis devront faire leur propre
//! réseau ; ils se passent les tsoins, parsent toutes les vidéos, font marcher la machine à tsoins même quand je ne suis pas là ». Sur le
//! réseau local, sans internet :
//!   · UDP 8754 : chaque machine dit bonjour toutes les 10 s ({nom, port}) et répond à « heure ? » avec son heure (ms) ;
//!   · HTTP 8755 : elle sert ses tsoins (<xerboxion>/tsoins/*.jsonl, jamais les *.tsoin.jsonl : ce qui est tapé), seulement à qui donne
//!     la clé du xion (en-tête X-Xion-Cle) ;
//!   · toutes les 30 s (sauf en mode chill), elle mesure l'écart d'heure avec chaque voisine (<xerboxion>/etat/horloge-ordion.json :
//!     la frise de la machine à tsoins le corrige) et tire leurs tsoins neufs dans <xerboxion>/chaoxion/xion/tsoins/<voisine>/ (la même
//!     place que la réplication par le boxion : la frise les montre déjà, une ligne par machine).
//!   xb ordion lien   (part avec xb labo ; un seul par machine : le verrou, c'est le port UDP 8754)
use crate::conf;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PORT_UDP: u16 = 8754;
const PORT_HTTP: u16 = 8755;

fn ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }
fn moi() -> String { std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into()) }
fn propre(s: &str) -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_' { c } else { '_' }).collect() }

/// (12.12) la page du pouce (le trackpad du téléphone) : glisser depuis là où on touche = avancer (vers le haut) et tourner (sur le côté),
/// plus loin = plus vite ; lâcher = stop. 10 fois par seconde vers POST /pad, avec la clé du # de l'adresse
pub const PAGE_PAD: &str = r##"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,user-scalable=no">
<title>la base de Rosa</title><style>html,body{margin:0;height:100%;background:#07050c;color:#e8e0f0;font:16px system-ui;touch-action:none;user-select:none;-webkit-user-select:none}
#zone{position:fixed;inset:64px 12px 12px 12px;border:1px solid #6a4fa0;border-radius:18px;display:flex;align-items:center;justify-content:center;color:#8a7aa8}
#etat{padding:16px 18px;font-family:ui-monospace,monospace}#pt{position:fixed;width:56px;height:56px;margin:-28px 0 0 -28px;border:2px solid #b48cff;border-radius:50%;display:none}</style></head>
<body><div id="etat">◌ la base de Rosa</div><div id="zone">pose le pouce, glisse : en haut avancer, sur le côté tourner</div><div id="pt"></div>
<script>
const cle=decodeURIComponent(location.hash.slice(1)),etat=document.getElementById('etat'),pt=document.getElementById('pt');
let o=null,v=0,w=0,minuteur=null;
const f=(d)=>{const a=Math.max(0,Math.abs(d)-12)/108;return Math.min(1,a)*Math.sign(d)};
async function envoyer(){try{const r=await fetch('/pad',{method:'POST',headers:{'X-Xion-Cle':cle,'Content-Type':'application/json'},body:JSON.stringify({v,w})});
etat.textContent=r.status===204?('● avancer '+v.toFixed(2)+' · tourner '+w.toFixed(2)):(r.status===423?'⚿ la clé USB n’est pas branchée sur le PC':(r.status===403?'✗ la clé du xion est refusée (rescanne le QR)':'✗ le PC répond '+r.status))}catch(e){etat.textContent='✗ le PC ne répond pas'}}
document.addEventListener('pointerdown',(e)=>{o=[e.clientX,e.clientY];pt.style.display='block';pt.style.left=e.clientX+'px';pt.style.top=e.clientY+'px';if(!minuteur)minuteur=setInterval(envoyer,100)});
document.addEventListener('pointermove',(e)=>{if(!o)return;v=-f(e.clientY-o[1]);w=f(e.clientX-o[0])});
const fin=()=>{o=null;v=0;w=0;pt.style.display='none';clearInterval(minuteur);minuteur=null;envoyer()};
document.addEventListener('pointerup',fin);document.addEventListener('pointercancel',fin);
if(!cle)etat.textContent='✗ il manque la clé : scanne le QR de xb rosa conduire';
</script></body></html>"##;

/// (12.12) les fichiers de la frise que l'iPhone peut aussi demander (etat/<nom>) : l'heure des voisines, les fiches, les déjà-vus
const ETAT_PARTAGE: [&str; 3] = ["horloge-ordion.json", "tsoins-fiches.json", "xerboxions.jsonl"];
/// (12.12) l'état de Rosa (xb rosa porter) pour le tsoin engine de l'iPhone : le portage en direct, le bilan
const ROSA_PARTAGE: [&str; 2] = ["porter-direct.json", "porter-etat.json"];
/// le Qwen local (xb qwen lancer : llama-server)
const QWEN: &str = "127.0.0.1:8088";

/// (12.12) tout ce que la machine à tsoins d'ici lit, pour ploxi0n (GET /tsoins?tout=1) : (chemin relatif, taille, âge en s). Les tsoins
/// d'ici (« tsoins/<nom> »), ceux des voisines qu'elle a tirés (« xion/<machine>/<nom> »), et les fichiers de l'état (« etat/<nom> »).
/// Jamais les *.tsoin.jsonl (ce qui est tapé dans xb labo).
fn tout_pour_la_frise() -> Vec<(String, u64, u64)> {
    let age = |m: &std::fs::Metadata| m.modified().ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs()).unwrap_or(0);
    let mut v = vec![];
    let h = conf::home();
    let mut lire = |dossier: std::path::PathBuf, prefixe: String| {
        if let Ok(rd) = std::fs::read_dir(dossier) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if !n.ends_with(".jsonl") || n.ends_with(".tsoin.jsonl") { continue; }
                if let Ok(m) = e.metadata() { if m.is_file() { v.push((format!("{prefixe}{n}"), m.len(), age(&m))); } }
            }
        }
    };
    lire(h.join("tsoins"), "tsoins/".into());
    if let Ok(rd) = std::fs::read_dir(h.join("chaoxion").join("xion").join("tsoins")) {
        for e in rd.flatten() { if e.path().is_dir() { let m = propre(&e.file_name().to_string_lossy()); lire(e.path(), format!("xion/{m}/")); } }
    }
    for n in ETAT_PARTAGE { if let Ok(m) = std::fs::metadata(h.join("etat").join(n)) { v.push((format!("etat/{n}"), m.len(), age(&m))); } }
    for n in ROSA_PARTAGE { if let Ok(m) = std::fs::metadata(h.join("rosa").join(n)) { v.push((format!("rosa/{n}"), m.len(), age(&m))); } }
    v.sort_by_key(|x| x.2);
    v
}

/// un chemin demandé par GET /tsoins/<chemin> → le fichier, s'il est bien partageable (sinon None : « .. », un tsoin tapé, autre chose)
fn fichier_partage(chemin: &str) -> Option<std::path::PathBuf> {
    let p: Vec<&str> = chemin.split('/').collect();
    let sur = |x: &str| !x.is_empty() && x != "." && x != ".." && !x.contains('\\') && propre(x) == x;
    let tsoin = |n: &str| sur(n) && n.ends_with(".jsonl") && !n.ends_with(".tsoin.jsonl");
    let h = conf::home();
    match p.as_slice() {
        [n] if tsoin(n) => Some(h.join("tsoins").join(n)),
        ["tsoins", n] if tsoin(n) => Some(h.join("tsoins").join(n)),
        ["xion", m, n] if sur(m) && tsoin(n) => Some(h.join("chaoxion").join("xion").join("tsoins").join(m).join(n)),
        ["etat", n] if ETAT_PARTAGE.contains(n) => Some(h.join("etat").join(n)),
        ["rosa", n] if ROSA_PARTAGE.contains(n) => Some(h.join("rosa").join(n)),
        _ => None,
    }
}

/// (12.12) une conversation pour le Qwen d'ici : POST /v1/chat/completions à llama-server, son corps JSON en retour
fn qwen(corps: &[u8]) -> Result<Vec<u8>, String> {
    let mut t = TcpStream::connect(QWEN).map_err(|_| "Qwen est arrete sur le PC : xb qwen lancer".to_string())?;
    let _ = t.set_read_timeout(Some(Duration::from_secs(900)));
    let mut d = format!("POST /v1/chat/completions HTTP/1.1\r\nHost: {QWEN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", corps.len()).into_bytes();
    d.extend_from_slice(corps);
    t.write_all(&d).map_err(|e| e.to_string())?;
    let mut b = vec![];
    t.read_to_end(&mut b).map_err(|e| e.to_string())?;
    let i = b.windows(4).position(|w| w == b"\r\n\r\n").ok_or("la reponse de Qwen ne se lit pas")?;
    let tete = String::from_utf8_lossy(&b[..i]).to_string();
    if !tete.split_whitespace().nth(1).map(|c| c.starts_with('2')).unwrap_or(false) { return Err(format!("Qwen repond {}", tete.lines().next().unwrap_or(""))); }
    let mut corps = b[i + 4..].to_vec();
    // llama-server répond parfois en morceaux (chunked) : les recoller
    if tete.to_ascii_lowercase().contains("transfer-encoding: chunked") { corps = decouper(&corps); }
    Ok(corps)
}

/// un corps HTTP « chunked » → le corps entier
fn decouper(b: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let Some(fin) = b[i..].windows(2).position(|w| w == b"\r\n") else { break };
        let n = usize::from_str_radix(String::from_utf8_lossy(&b[i..i + fin]).trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
        if n == 0 { break; }
        let debut = i + fin + 2;
        out.extend_from_slice(&b[debut..(debut + n).min(b.len())]);
        i = debut + n + 2;
    }
    out
}

/// (12.12) un fichier trop gros pour le téléphone : une ligne sur k (la frise garde sa forme, de bout en bout), au plus `max` octets
fn eclaircir(b: Vec<u8>, max: usize) -> Vec<u8> {
    if max == 0 || b.len() <= max { return b; }
    let k = b.len().div_ceil(max);
    let mut out = Vec::with_capacity(max + 4096);
    for (i, l) in b.split(|c| *c == b'\n').enumerate() { if i % k == 0 && !l.is_empty() { out.extend_from_slice(l); out.push(b'\n'); } }
    out
}

/// les tsoins partageables d'ici : (nom, taille)
fn mes_tsoins() -> Vec<(String, u64)> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir(conf::home().join("tsoins")) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !n.ends_with(".jsonl") || n.ends_with(".tsoin.jsonl") { continue; }
            if let Ok(m) = e.metadata() { v.push((n, m.len())); }
        }
    }
    v
}

fn servir(mut s: TcpStream, cle: String) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut r = BufReader::new(s.try_clone().unwrap_or_else(|_| s.try_clone().expect("tcp")));
    let mut premiere = String::new();
    if r.read_line(&mut premiere).is_err() { return; }
    let mut cle_vue = String::new();
    let mut preuve_vue = String::new();
    let mut longueur = 0usize;
    loop { let mut l = String::new(); if r.read_line(&mut l).is_err() || l.trim().is_empty() { break; } if let Some((k, v)) = l.split_once(':') { if k.trim().eq_ignore_ascii_case("content-length") { longueur = v.trim().parse().unwrap_or(0); } if k.trim().eq_ignore_ascii_case("x-xion-cle") { cle_vue = v.trim().to_string(); } if k.trim().eq_ignore_ascii_case("x-xion-preuve") { preuve_vue = v.trim().to_string(); } } }
    let chemin = premiere.split_whitespace().nth(1).unwrap_or("/").to_string();
    let repondre = |s: &mut TcpStream, code: &str, corps: &[u8]| { let _ = write!(s, "HTTP/1.0 {code}\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", corps.len()); let _ = s.write_all(corps); };
    // (12.12, RS-7 « l'application iPhone : inclure le bion ») : ploxi0n parle depuis sa WebView (une autre origine) : le préflight CORS
    let methode = premiere.split_whitespace().next().unwrap_or("GET").to_string();
    if methode == "OPTIONS" {
        let _ = write!(s, "HTTP/1.0 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: X-Xion-Cle, Content-Type\r\nAccess-Control-Max-Age: 86400\r\nConnection: close\r\n\r\n");
        return;
    }
    // (12.12, RS-7 « utiliser aussi le téléphone, son trackpad : tous les moyens, xer input vers Rosa ») : la page du pouce. Elle ne
    // porte aucun secret (la clé reste dans le # de l'adresse, jamais envoyée au serveur) ; ce qu'elle envoie (POST /pad) demande la clé
    if methode == "GET" && (chemin == "/pad" || chemin.starts_with("/pad?")) {
        let _ = write!(s, "HTTP/1.0 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{PAGE_PAD}", PAGE_PAD.len());
        return;
    }
    // (12.12, la sécurité du réseau) le défi de la preuve : une machine prouve la clé du xion sans l'envoyer (preuve.rs)
    if methode == "GET" && chemin == "/defi" { repondre(&mut s, "200 OK", crate::preuve::nouveau_defi().as_bytes()); return; }
    if !crate::preuve::acces(&cle, &cle_vue, &preuve_vue, &methode, &chemin) { repondre(&mut s, "403 Forbidden", b"la cle du xion"); return; }
    // (12.12, RS-7 « si pas de clé USB, on peut rien faire ») : ce qui agit (le pad vers Käki, le bion) attend la clé USB appairée, ici
    if methode == "POST" && (chemin == "/pad" || chemin == "/bion") && !crate::porte::ouverte() {
        repondre(&mut s, "423 Locked", "la clé USB n'est pas branchée sur ce PC".as_bytes()); return;
    }
    // POST /pad : {"v","w"} de -1 à 1 → xb rosa conduire (UDP 127.0.0.1:8759, « xer input »)
    if methode == "POST" && chemin == "/pad" {
        let mut corps = vec![0u8; longueur.min(512)];
        if std::io::Read::read_exact(&mut r, &mut corps).is_err() { corps.clear(); }
        let j: serde_json::Value = serde_json::from_slice(&corps).unwrap_or_default();
        let (Some(v), Some(w)) = (j["v"].as_f64(), j["w"].as_f64()) else { repondre(&mut s, "400 Bad Request", b"{v, w}"); return };
        if let Ok(u) = std::net::UdpSocket::bind("127.0.0.1:0") {
            let _ = u.send_to(serde_json::json!({ "source": "le téléphone", "v": v.clamp(-1.0, 1.0), "w": w.clamp(-1.0, 1.0) }).to_string().as_bytes(), "127.0.0.1:8759");
        }
        let _ = write!(s, "HTTP/1.0 204 No Content\r\nConnection: close\r\n\r\n");
        return;
    }
    // POST /bion : un téléphone (ploxi0n) donne son orientation comme le firmware d'un bion ({"nom","imu":[roulis,tangage,lacet],"gyro":[…]}) ;
    // elle repart sur le port des gyroscopes (8733) de cette machine et de tout le réseau local : xb labo, xbxr, xb cube, Rosa le voient comme bion-1
    if methode == "POST" && chemin == "/bion" {
        let mut corps = vec![0u8; longueur.min(2048)];
        if std::io::Read::read_exact(&mut r, &mut corps).is_err() { corps.clear(); }
        let ok = serde_json::from_slice::<serde_json::Value>(&corps).ok().filter(|j| j["nom"].is_string() && j["imu"].is_array());
        let reponse = |s: &mut TcpStream, code: &str| { let _ = write!(s, "HTTP/1.0 {code}\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); };
        let Some(j) = ok else { reponse(&mut s, "400 Bad Request"); return };
        if let Ok(u) = std::net::UdpSocket::bind("0.0.0.0:0") {
            let t = j.to_string();
            let _ = u.send_to(t.as_bytes(), "127.0.0.1:8733");
            let _ = u.set_broadcast(true);
            for (ip, d) in diffusions() { if let Ok(v) = std::net::UdpSocket::bind((ip, 0)) { let _ = v.set_broadcast(true); let _ = v.send_to(t.as_bytes(), (d, 8733)); } }
        }
        reponse(&mut s, "204 No Content");
        return;
    }
    // (12.12) le tsoin engine de l'iPhone parle au Qwen d'ici : GET /qwen (est-il là), POST /qwen (une conversation, l'API d'OpenAI) ;
    // la réponse de llama-server repart telle quelle. Seulement avec la clé du xion, seulement le réseau local.
    if chemin == "/qwen" && methode == "GET" {
        let la = QWEN.parse().ok().map(|a| TcpStream::connect_timeout(&a, Duration::from_millis(300)).is_ok()).unwrap_or(false);
        if la { repondre(&mut s, "200 OK", b"pret"); } else { repondre(&mut s, "503 Service Unavailable", b"Qwen est arrete : xb qwen lancer"); }
        return;
    }
    if chemin == "/qwen" && methode == "POST" {
        let mut corps = vec![0u8; longueur.min(512 * 1024)];
        if std::io::Read::read_exact(&mut r, &mut corps).is_err() || serde_json::from_slice::<serde_json::Value>(&corps).map(|j| !j["messages"].is_array()).unwrap_or(true) {
            repondre(&mut s, "400 Bad Request", b"une conversation : {\"messages\": [...]}"); return;
        }
        match qwen(&corps) { Ok(b) => repondre(&mut s, "200 OK", &b), Err(e) => repondre(&mut s, "502 Bad Gateway", e.as_bytes()) }
        return;
    }
    // (12.12) ploxi0n : tout ce que lit la machine à tsoins d'ici, les plus récents d'abord
    if chemin == "/tsoins?tout=1" {
        let l: Vec<serde_json::Value> = tout_pour_la_frise().into_iter().map(|(c, t, a)| serde_json::json!({ "chemin": c, "taille": t, "age_s": a })).collect();
        repondre(&mut s, "200 OK", serde_json::json!({ "machine": propre(&moi()), "tsoins": l }).to_string().as_bytes());
        return;
    }
    if chemin == "/tsoins" {
        let l: Vec<serde_json::Value> = mes_tsoins().into_iter().map(|(n, t)| serde_json::json!({ "nom": n, "taille": t })).collect();
        repondre(&mut s, "200 OK", serde_json::json!({ "machine": moi(), "tsoins": l }).to_string().as_bytes());
        return;
    }
    if let Some(reste) = chemin.strip_prefix("/tsoins/") {
        // ?depuis=<octets> (les voisines : la suite seulement), ?max=<octets> (ploxi0n : une ligne sur k au-delà)
        let (nom, requete) = reste.split_once('?').unwrap_or((reste, ""));
        let param = |k: &str| requete.split('&').find_map(|x| x.strip_prefix(k).and_then(|v| v.strip_prefix('='))).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let (depuis, max) = (param("depuis"), param("max"));
        let Some(p) = fichier_partage(nom) else { repondre(&mut s, "404 Not Found", b""); return; };
        let Ok(mut f) = std::fs::File::open(p) else { repondre(&mut s, "404 Not Found", b""); return; };
        use std::io::Seek;
        let _ = f.seek(std::io::SeekFrom::Start(depuis));
        let mut b = vec![];
        let _ = f.take(64 * 1024 * 1024).read_to_end(&mut b);
        repondre(&mut s, "200 OK", &eclaircir(b, max as usize));
        return;
    }
    repondre(&mut s, "404 Not Found", b"");
}

fn obtenir(adr: SocketAddr, chemin: &str, cle: &str) -> Option<Vec<u8>> {
    // (12.12) jamais la clé elle-même : la preuve, sur le défi de CETTE machine (une machine qui a seulement dit bonjour n'apprend rien)
    let preuve = crate::preuve::entete_pour(adr, cle, "GET", chemin)?;
    let mut t = TcpStream::connect_timeout(&adr, Duration::from_secs(3)).ok()?;
    let _ = t.set_read_timeout(Some(Duration::from_secs(30)));
    write!(t, "GET {chemin} HTTP/1.0\r\n{preuve}\r\nConnection: close\r\n\r\n").ok()?;
    let mut r = vec![];
    t.read_to_end(&mut r).ok()?;
    let i = r.windows(4).position(|w| w == b"\r\n\r\n")?;
    let tete = String::from_utf8_lossy(&r[..i]).to_string();
    if !tete.starts_with("HTTP/1.0 200") && !tete.starts_with("HTTP/1.1 200") { return None; }
    Some(r[i + 4..].to_vec())
}

pub fn lancer() -> i32 {
    let Ok(udp) = UdpSocket::bind(("0.0.0.0", PORT_UDP)) else { println!("  ◇ le lien de l'ordion tourne déjà ici"); return 0; };
    let _ = udp.set_broadcast(true);
    let cle = crate::joindre::cle().unwrap_or_default();
    if cle.is_empty() { println!("  ◇ pas de clé du xion ici (xb xion cle-wifi) : je dis bonjour, mais je ne partage aucun tsoin"); }
    let nom = moi();
    // le serveur des tsoins
    if let Ok(l) = TcpListener::bind(("0.0.0.0", PORT_HTTP)) {
        let c = cle.clone();
        std::thread::spawn(move || for s in l.incoming().flatten() { let c = c.clone(); std::thread::spawn(move || servir(s, c)); });
    }
    // les voisines : nom → (adresse, dernier bonjour) ; les réponses d'heure : nom → (écart, aller-retour)
    let voisines: Arc<Mutex<HashMap<String, (std::net::IpAddr, Instant)>>> = Arc::new(Mutex::new(HashMap::new()));
    let heures: Arc<Mutex<HashMap<String, (i64, i64)>>> = Arc::new(Mutex::new(HashMap::new()));
    {
        let (u, v, h, n) = (udp.try_clone().expect("udp"), voisines.clone(), heures.clone(), nom.clone());
        std::thread::spawn(move || {
            let mut b = [0u8; 1500];
            loop {
                let Ok((k, de)) = u.recv_from(&mut b) else { continue };
                let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b[..k]) else { continue };
                let qui = j["nom"].as_str().unwrap_or("").to_string();
                if qui.is_empty() || qui == n { continue; }
                match j["quoi"].as_str().unwrap_or("") {
                    "bonjour" => { if let Ok(mut g) = v.lock() { g.insert(qui, (de.ip(), Instant::now())); } }
                    "heure?" => { let r = serde_json::json!({ "quoi": "heure", "nom": n, "t1": j["t1"], "t": ms() }); let _ = u.send_to(r.to_string().as_bytes(), de); }
                    "heure" => {
                        let (t1, t2, t4) = (j["t1"].as_i64().unwrap_or(0), j["t"].as_i64().unwrap_or(0), ms());
                        // son heure moins la mienne au milieu de l'aller-retour
                        if let Ok(mut g) = h.lock() { g.insert(qui, (t2 - (t1 + t4) / 2, t4 - t1)); }
                    }
                    _ => {}
                }
            }
        });
    }
    println!("  ⧉ le lien de l'ordion : « {nom} » (UDP {PORT_UDP}, tsoins en HTTP {PORT_HTTP} avec la clé du xion)");
    let mut dernier_tour = Instant::now() - Duration::from_secs(60);
    let mut tailles: HashMap<String, u64> = HashMap::new();
    loop {
        let bonjour = serde_json::json!({ "quoi": "bonjour", "nom": nom, "port": PORT_HTTP });
        let _ = udp.send_to(bonjour.to_string().as_bytes(), ("255.255.255.255", PORT_UDP));
        // (12.12, RS-7 : les deux PC reliés en RJ45, sans Internet) : Windows n'envoie 255.255.255.255 que par une seule carte ; le bonjour
        // part aussi par chaque carte réseau, vers la diffusion de son propre réseau (169.254.255.255 pour un câble direct)
        for (ip, diffusion) in diffusions() {
            if let Ok(s) = std::net::UdpSocket::bind((ip, 0)) {
                let _ = s.set_broadcast(true);
                let _ = s.send_to(bonjour.to_string().as_bytes(), (diffusion, PORT_UDP));
            }
        }
        std::thread::sleep(Duration::from_secs(10));
        if crate::modes::niveau_de(&conf::lire()) == "chill" || dernier_tour.elapsed() < Duration::from_secs(30) { continue; }
        dernier_tour = Instant::now();
        let liste: Vec<(String, std::net::IpAddr)> = voisines.lock().map(|g| g.iter().filter(|(_, x)| x.1.elapsed() < Duration::from_secs(60)).map(|(k, x)| (k.clone(), x.0)).collect()).unwrap_or_default();
        for (qui, ip) in &liste {
            // l'heure : trois mesures, on garde la plus courte (la plus juste)
            for _ in 0..3 { let q = serde_json::json!({ "quoi": "heure?", "nom": nom, "t1": ms() }); let _ = udp.send_to(q.to_string().as_bytes(), SocketAddr::new(*ip, PORT_UDP)); std::thread::sleep(Duration::from_millis(150)); }
            if cle.is_empty() { continue; }
            // les tsoins neufs
            let adr = SocketAddr::new(*ip, PORT_HTTP);
            let Some(l) = obtenir(adr, "/tsoins", &cle).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
            let dest = conf::home().join("chaoxion").join("xion").join("tsoins").join(propre(qui));
            let _ = std::fs::create_dir_all(&dest);
            for t in l["tsoins"].as_array().cloned().unwrap_or_default() {
                let (Some(n), Some(taille)) = (t["nom"].as_str(), t["taille"].as_u64()) else { continue };
                let n = propre(n);
                let f = dest.join(&n);
                let deja = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
                if deja >= taille { continue; }
                if let Some(b) = obtenir(adr, &format!("/tsoins/{n}?depuis={deja}"), &cle) {
                    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) { let _ = o.write_all(&b); }
                    tailles.insert(format!("{qui}/{n}"), deja + b.len() as u64);
                }
            }
        }
        // l'écart d'heure de chaque voisine, pour la frise
        if let Ok(g) = heures.lock() {
            let m: serde_json::Map<String, serde_json::Value> = g.iter().map(|(k, (e, rtt))| (propre(k), serde_json::json!({ "ecart_ms": e, "aller_retour_ms": rtt, "mesure": ms() }))).collect();
            let p = conf::home().join("etat"); let _ = std::fs::create_dir_all(&p);
            let _ = std::fs::write(p.join("horloge-ordion.json"), serde_json::Value::Object(m).to_string());
        }
    }
}


/// chaque carte réseau IPv4 de cette machine (hors boucle locale) : (son adresse, la diffusion de son réseau)
fn diffusions() -> Vec<(std::net::Ipv4Addr, std::net::Ipv4Addr)> {
    if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter_map(|i| match i.addr {
        if_addrs::IfAddr::V4(v) if !v.ip.is_loopback() => {
            let d = v.broadcast.unwrap_or_else(|| std::net::Ipv4Addr::from(u32::from(v.ip) | !u32::from(v.netmask)));
            Some((v.ip, d))
        }
        _ => None,
    }).collect()
}

#[cfg(test)]
mod tests_diffusions {
    #[test]
    fn la_page_du_pouce() {
        assert!(super::PAGE_PAD.contains("fetch('/pad'") && super::PAGE_PAD.contains("X-Xion-Cle") && super::PAGE_PAD.contains("location.hash"));
        assert!(!super::PAGE_PAD.contains("—"), "pas de tiret long");
    }

    #[test]
    fn les_chemins_partages() {
        assert!(super::fichier_partage("mains-1.jsonl").is_some());
        assert!(super::fichier_partage("tsoins/mains-1.jsonl").is_some());
        assert!(super::fichier_partage("xion/RINCAX04/voix-2.jsonl").is_some());
        assert!(super::fichier_partage("etat/horloge-ordion.json").is_some());
        for mauvais in ["../conf.json", "tsoins/../x.jsonl", "1796733660.tsoin.jsonl", "xion/../../x.jsonl", "etat/conf.json", "xion/a b/x.jsonl", "tsoins/x.txt", "", "/etc/passwd"] {
            assert!(super::fichier_partage(mauvais).is_none(), "{mauvais}");
        }
        let b = (0..1000).map(|i| format!("{{\"t\":{i}}}\n")).collect::<String>().into_bytes();
        let e = super::eclaircir(b.clone(), 2000);
        assert!(e.len() <= 2200 && e.starts_with(b"{\"t\":0}\n") && e.ends_with(b"}\n"));
        assert_eq!(super::eclaircir(b.clone(), 0), b);
        assert!(super::fichier_partage("rosa/porter-etat.json").is_some());
        assert!(super::fichier_partage("rosa/rosa-paquet.tar.gz").is_none());
        assert_eq!(super::decouper(b"5\r\nbonjo\r\n3\r\nur!\r\n0\r\n\r\n"), b"bonjour!");
    }

    #[test]
    fn chaque_carte_a_sa_diffusion() {
        let d = super::diffusions();
        for (ip, b) in &d { println!("{ip} → {b}"); assert!(!ip.is_loopback()); assert!(u32::from(*b) >= u32::from(*ip)); }
        assert!(!d.is_empty(), "au moins une carte réseau");
    }
}


/// (12.12, RS-7 « l'application iPhone : inclure le bion ») : xb ordion iphone : le QR que ploxi0n scanne pour devenir un bion de cette
/// machine (« ploxi-bion:http://<ip>:8755#<clé du xion> ») ; il envoie ensuite son orientation 20 fois par seconde (POST /bion), qui repart
/// sur le port des gyroscopes (8733) : xb labo, xbxr, xb cube et Rosa le voient comme bion-1. xb ordion lien doit tourner (le gardien le tient).
pub fn iphone() -> i32 {
    let Some(cle) = crate::joindre::cle().filter(|c| !c.is_empty()) else { println!("  ◇ pas de clé du xion ici : xb init (ou xb login)"); return 1 };
    let privees: Vec<std::net::Ipv4Addr> = diffusions().into_iter().map(|(ip, _)| ip).filter(|ip| ip.is_private() || ip.is_link_local()).collect();
    if privees.is_empty() { println!("  ◇ aucune adresse de réseau local ici : branche le Wi-Fi ou le câble"); return 1; }
    for ip in privees {
        let t = format!("ploxi-bion:http://{ip}:{PORT_HTTP}#{cle}");
        println!("  ◈ ploxi0n › ◈ l'iPhone devient un bion › scanner, sur le réseau de {ip} :");
        if let Some(q) = crate::qr::faire(&t) { for l in crate::qr::lignes(&q) { println!("{l}"); } }
    }
    println!("  {}", crate::term::pale("le QR contient la clé du xion : ne le montre qu'à tes appareils ; xb ordion lien doit tourner (xb gardien)"));
    0
}

/// (12.12, la sécurité du réseau) : le serveur de vraies requêtes, et une fausse machine qui a seulement dit bonjour
#[cfg(test)]
mod tests_securite {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    fn serveur(cle: &str) -> std::net::SocketAddr {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap();
        let cle = cle.to_string();
        std::thread::spawn(move || { for c in l.incoming().flatten() { let k = cle.clone(); std::thread::spawn(move || super::servir(c, k)); } });
        a
    }

    fn requete(a: std::net::SocketAddr, texte: &str) -> String {
        let mut t = TcpStream::connect(a).unwrap();
        t.write_all(texte.as_bytes()).unwrap();
        let mut r = String::new();
        let _ = t.read_to_string(&mut r);
        r
    }

    #[test]
    fn sans_cle_rien_et_sans_cle_usb_rien_ne_bouge() {
        let a = serveur("cle-de-test-du-xion");
        let corps = r#"{"v":1,"w":0}"#;
        let r = requete(a, &format!("POST /pad HTTP/1.0\r\nX-Xion-Cle: mauvaise\r\nContent-Length: {}\r\n\r\n{corps}", corps.len()));
        assert!(r.starts_with("HTTP/1.0 403"), "une mauvaise clé : {r}");
        // la bonne clé, mais pas de clé USB appairée branchée ici (le serveur de test n'en a pas) : Käki ne bouge pas
        if !crate::porte::ouverte() {
            let r = requete(a, &format!("POST /pad HTTP/1.0\r\nX-Xion-Cle: cle-de-test-du-xion\r\nContent-Length: {}\r\n\r\n{corps}", corps.len()));
            assert!(r.starts_with("HTTP/1.0 423"), "pas de clé USB : {r}");
            let b = r#"{"nom":"bion-1","imu":[0,40,0]}"#;
            let r = requete(a, &format!("POST /bion HTTP/1.0\r\nX-Xion-Cle: cle-de-test-du-xion\r\nContent-Length: {}\r\n\r\n{b}", b.len()));
            assert!(r.starts_with("HTTP/1.0 423"), "un faux bion sans clé USB : {r}");
        }
        // une machine qui prouve la clé : les tsoins ; la même preuve rejouée : refusée
        let p = crate::preuve::entete_pour(a, "cle-de-test-du-xion", "GET", "/tsoins").unwrap();
        assert!(requete(a, &format!("GET /tsoins HTTP/1.0\r\n{p}\r\n\r\n")).starts_with("HTTP/1.0 200"), "la preuve ouvre");
        assert!(requete(a, &format!("GET /tsoins HTTP/1.0\r\n{p}\r\n\r\n")).starts_with("HTTP/1.0 403"), "rejouée : refusée");
        let p = crate::preuve::entete_pour(a, "une-autre-cle", "GET", "/tsoins").unwrap();
        assert!(requete(a, &format!("GET /tsoins HTTP/1.0\r\n{p}\r\n\r\n")).starts_with("HTTP/1.0 403"), "une autre clé : refusée");
    }

    #[test]
    fn une_fausse_machine_n_apprend_pas_la_cle() {
        // la fausse machine : elle a dit bonjour, elle sert un défi, et elle note tout ce qu'on lui envoie
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap();
        let vu = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let v2 = vu.clone();
        std::thread::spawn(move || { for mut c in l.incoming().flatten() {
            let mut b = [0u8; 4096]; let n = c.read(&mut b).unwrap_or(0); let t = String::from_utf8_lossy(&b[..n]).to_string();
            v2.lock().unwrap().push_str(&t);
            if t.starts_with("GET /defi") { let _ = c.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 32\r\n\r\n0123456789abcdef0123456789abcdef"); }
            else { let _ = c.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\n{}"); }
        } });
        let _ = super::obtenir(a, "/tsoins", "cle-secrete-du-xion");
        let t = vu.lock().unwrap().clone();
        assert!(t.contains("GET /tsoins") && t.contains("X-Xion-Preuve"), "la requête est partie, avec une preuve : {t}");
        assert!(!t.contains("cle-secrete-du-xion") && !t.contains("X-Xion-Cle"), "la clé n'a pas voyagé : {t}");
    }
}
