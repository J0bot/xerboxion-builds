//! ◉ xb camera (10.12.2026). RS-7 (coord #5176, #5178) : « toutes les caméras de l'ordion en même temps : une sur l'ordi du babyfoot, la GoPro
//! connectée à RINCAX, la webcam intégrée ; avec xb direct, une crate Rust ». La composition et le live, c'est OBS (xb obs) ; xb camera fait
//! voyager une caméra d'une machine à l'autre : elle la sert en MJPEG sur le réseau (la webcam donne déjà du JPEG : rien n'est réencodé), et
//! l'adresse est annoncée au nexus (le battement) : xb obs cameras, sur l'ordion, la pose dans la scène.
//!
//!   xb camera [liste]                         les caméras de cette machine
//!   xb camera servir [--port 8740] [--video /dev/video0] [--service]   la servir : http://<ip>:8740/ (--service : au démarrage)
//! Linux (V4L2, la crate v4l). Sous Windows, OBS voit les caméras branchées lui-même (xb obs cameras).
use crate::{conf, term};

fn fichier_annonce() -> std::path::PathBuf { conf::home().join("etat").join("camera-url") }

/// l'adresse annoncée au nexus, si un serveur de caméra tourne ici (le fichier est rafraîchi toutes les 10 s)
pub fn annonce() -> Option<String> {
    let f = fichier_annonce();
    let m = std::fs::metadata(&f).ok()?.modified().ok()?;
    if m.elapsed().map(|d| d.as_secs() > 60).unwrap_or(true) { return None; }
    std::fs::read_to_string(f).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn lancer(args: &[String], port: Option<u16>, video: Option<String>, service: bool) -> i32 {
    match args.first().map(|s| s.as_str()) {
        None | Some("liste") | Some("list") => liste(),
        Some("servir") | Some("serve") => if service { installer(port, video) } else { servir(port.unwrap_or(8740), video) },
        Some(x) => { println!("  ✗ xb camera {x} : liste · servir [--port 8740] [--video /dev/video0] [--service]"); 2 }
    }
}

#[cfg(target_os = "linux")]
fn liste() -> i32 {
    let mut n = 0;
    for i in 0..16 {
        let p = format!("/dev/video{i}");
        if !std::path::Path::new(&p).exists() { continue; }
        let Ok(d) = v4l::Device::with_path(&p) else { continue };
        let Ok(c) = d.query_caps() else { continue };
        if !c.capabilities.contains(v4l::capability::Flags::VIDEO_CAPTURE) { continue; }
        let mjpeg = v4l::video::Capture::enum_formats(&d).map(|f| f.iter().any(|x| &x.fourcc.repr == b"MJPG")).unwrap_or(false);
        println!("  ◉ {p:<12} {}{}", c.card, if mjpeg { "  (MJPEG)" } else { "  (pas de MJPEG : xb camera servir ne la prend pas encore)" });
        n += 1;
    }
    if n == 0 { println!("  ◌ aucune caméra ici"); }
    else { println!("    {}", term::pale("la servir sur le réseau : xb camera servir [--video /dev/videoN] ; dans OBS : xb obs cameras (sur l'ordion)")); }
    0
}
#[cfg(not(target_os = "linux"))]
fn liste() -> i32 {
    println!("  ◌ ici, OBS voit les caméras branchées lui-même : xb obs cameras (la scène « xion », toutes en grille)");
    0
}

#[cfg(target_os = "linux")]
fn servir(port: u16, video: Option<String>) -> i32 {
    use std::io::Write;
    use std::sync::{Arc, Condvar, Mutex};
    use v4l::io::traits::CaptureStream;
    use v4l::video::Capture;
    let chemin = video.unwrap_or_else(|| "/dev/video0".into());
    let dev = match v4l::Device::with_path(&chemin) { Ok(d) => d, Err(e) => { println!("  ✗ {chemin} : {e}"); return 1; } };
    let mut fmt = match dev.format() { Ok(f) => f, Err(e) => { println!("  ✗ {chemin} : {e}"); return 1; } };
    fmt.width = 1280; fmt.height = 720; fmt.fourcc = v4l::FourCC::new(b"MJPG");
    let fmt = match dev.set_format(&fmt) { Ok(f) => f, Err(e) => { println!("  ✗ {chemin} : {e}"); return 1; } };
    if &fmt.fourcc.repr != b"MJPG" { println!("  ✗ {chemin} ne donne pas de MJPEG ({}) : pas encore pris en charge", fmt.fourcc); return 1; }
    // (10.12, coord #5180 : « le port 8740 : Address already in use ») : le premier port libre à partir de celui demandé (10 essais)
    let Some((ecoute, port)) = (port..port.saturating_add(10)).find_map(|p| std::net::TcpListener::bind(("0.0.0.0", p)).ok().map(|l| (l, p))) else { println!("  ✗ aucun port libre de {port} à {} (--port …)", port + 9); return 1; };
    let image: Arc<(Mutex<(u64, Vec<u8>)>, Condvar)> = Arc::new((Mutex::new((0, vec![])), Condvar::new()));
    // la capture, dans son fil : la dernière image JPEG, et un compteur pour réveiller les spectateurs
    let im = image.clone();
    std::thread::spawn(move || {
        let Ok(mut flux) = v4l::io::mmap::Stream::with_buffers(&dev, v4l::buffer::Type::VideoCapture, 4) else { return };
        while let Ok((b, m)) = flux.next() {
            let n = (m.bytesused as usize).min(b.len());
            let (l, c) = &*im; if let Ok(mut g) = l.lock() { g.0 += 1; g.1 = b[..n].to_vec(); } c.notify_all();
        }
    });
    // (10.12) l'adresse du VPN du xion d'abord (joignable de partout), sinon celle du réseau local
    let ip = crate::presence::ip_vpn().or_else(crate::presence::ip_locale).unwrap_or_else(|| "127.0.0.1".into());
    let url = format!("http://{ip}:{port}/");
    let _ = std::fs::create_dir_all(conf::home().join("etat"));
    // l'annonce, rafraîchie toutes les 10 s (le battement la porte au nexus : xb obs cameras la trouve)
    let u2 = url.clone();
    // (10.12) et annoncée au nexus par la caméra elle-même, toutes les minutes (sans attendre la veille) : xb mains la trouve d'où qu'il soit
    std::thread::spawn(move || { let mut n = 0u32; loop { let _ = std::fs::write(fichier_annonce(), &u2); if n % 6 == 0 { crate::presence::annoncer(); } n += 1; std::thread::sleep(std::time::Duration::from_secs(10)); } });
    // (12.12, la sécurité du réseau) : la caméra ne se montre qu'avec la clé du xion (la preuve, la clé, ou ?cle= pour OBS) ; avant, toute
    // machine du Wi-Fi ou du VPN pouvait la regarder
    let cle = crate::joindre::cle().unwrap_or_default();
    if cle.is_empty() { println!("  {} pas de clé du xion ici (xb xion cle-wifi) : personne ne pourra la regarder", term::rouge("⚿")); }
    println!("  {} {chemin} ({}×{}) servie : {url} (avec la clé du xion)", term::vert("◉"), fmt.width, fmt.height);
    println!("    {}", term::pale("dans OBS : xb obs cameras (sur l'ordion) · dans un navigateur : l'adresse telle quelle"));
    for c in ecoute.incoming().flatten() {
        let im = image.clone();
        let cle = cle.clone();
        std::thread::spawn(move || {
            let mut c = c;
            let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut tete = vec![]; let mut b = [0u8; 1024];
            while tete.len() < 8192 && !tete.windows(4).any(|w| w == b"\r\n\r\n") { match std::io::Read::read(&mut c, &mut b) { Ok(0) | Err(_) => break, Ok(n) => tete.extend_from_slice(&b[..n]) } }
            let (methode, chemin, cle_vue, preuve_vue) = tete_http(&String::from_utf8_lossy(&tete));
            if methode == "GET" && chemin == "/defi" { let d = crate::preuve::nouveau_defi(); let _ = write!(c, "HTTP/1.0 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{d}", d.len()); return; }
            if !crate::preuve::acces(&cle, &cle_vue, &preuve_vue, &methode, &chemin) { let _ = c.write_all(b"HTTP/1.0 403 Forbidden\r\nContent-Length: 15\r\nConnection: close\r\n\r\nla cle du xion\n"); return; }
            if c.write_all(b"HTTP/1.0 200 OK\r\nCache-Control: no-cache\r\nContent-Type: multipart/x-mixed-replace; boundary=xion\r\n\r\n").is_err() { return; }
            let mut vu = 0u64;
            loop {
                let (l, cv) = &*im;
                let Ok(g) = l.lock() else { return };
                let Ok(g) = cv.wait_while(g, |x| x.0 == vu) else { return };
                vu = g.0; let jpeg = g.1.clone(); drop(g);
                if write!(c, "--xion\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n", jpeg.len()).is_err() || c.write_all(&jpeg).is_err() || c.write_all(b"\r\n").is_err() { return; }
            }
        });
    }
    0
}
/// (méthode, chemin, la clé vue (en-tête X-Xion-Cle ou ?cle=), la preuve vue (X-Xion-Preuve)) ; la preuve porte sur le chemin complet
pub fn tete_http(t: &str) -> (String, String, String, String) {
    let premiere = t.lines().next().unwrap_or("");
    let mut m = premiere.split_whitespace();
    let methode = m.next().unwrap_or("GET").to_string();
    let chemin = m.next().unwrap_or("/").to_string();
    let mut cle = chemin.split_once('?').and_then(|(_, q)| q.split('&').find_map(|x| x.strip_prefix("cle="))).unwrap_or("").to_string();
    let mut preuve = String::new();
    for l in t.lines().skip(1) {
        if let Some((k, v)) = l.split_once(':') {
            if k.trim().eq_ignore_ascii_case("x-xion-cle") { cle = v.trim().to_string(); }
            if k.trim().eq_ignore_ascii_case("x-xion-preuve") { preuve = v.trim().to_string(); }
        }
    }
    (methode, chemin, cle, preuve)
}

#[cfg(not(target_os = "linux"))]
fn servir(_port: u16, _video: Option<String>) -> i32 {
    println!("  ◌ xb camera servir : sous Linux (le PC du babyfoot, un Pi) ; ici, OBS prend les caméras branchées : xb obs cameras");
    1
}

/// --service : un service systemd utilisateur (au démarrage, linger)
fn installer(port: Option<u16>, video: Option<String>) -> i32 {
    if !cfg!(target_os = "linux") { return servir(0, None); }
    let moi = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| "xb".into());
    let mut cmd = format!("{moi} camera servir");
    if let Some(p) = port { cmd += &format!(" --port {p}"); }
    if let Some(v) = &video { cmd += &format!(" --video {v}"); }
    let sd = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config/systemd/user");
    let _ = std::fs::create_dir_all(&sd);
    let unite = format!("[Unit]\nDescription=xb camera : la caméra servie sur le réseau\nAfter=network-online.target\n\n[Service]\nExecStart={cmd}\nRestart=always\nRestartSec=5\n\n[Install]\nWantedBy=default.target\n");
    if std::fs::write(sd.join("xb-camera.service"), unite).is_err() { println!("  ✗ je n'ai pas pu écrire le service"); return 1; }
    let s = |a: &[&str]| std::process::Command::new("systemctl").arg("--user").args(a).status().map(|x| x.success()).unwrap_or(false);
    let ok = s(&["daemon-reload"]) && s(&["enable", "--now", "xb-camera.service"]);
    let user = std::env::var("USER").unwrap_or_default();
    let _ = std::process::Command::new("loginctl").args(["enable-linger", &user]).status();
    println!("  {} la caméra est servie au démarrage (xb-camera.service){}", if ok { term::vert("✓") } else { "✗".into() }, if ok { "" } else { " : systemctl --user status xb-camera" });
    if ok { 0 } else { 1 }
}

#[cfg(test)]
mod tests_cle {
    #[test]
    fn la_tete_http() {
        let (m, c, k, p) = super::tete_http("GET /?cle=abc HTTP/1.1\r\nHost: x\r\n\r\n");
        assert_eq!((m.as_str(), c.as_str(), k.as_str(), p.as_str()), ("GET", "/?cle=abc", "abc", ""));
        let (_, c, k, p) = super::tete_http("GET / HTTP/1.0\r\nx-xion-preuve: d.p\r\nX-Xion-Cle: k\r\n\r\n");
        assert_eq!((c.as_str(), k.as_str(), p.as_str()), ("/", "k", "d.p"));
    }
}
