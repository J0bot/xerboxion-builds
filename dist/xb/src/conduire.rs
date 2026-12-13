//! ◈ xb rosa conduire (12.12.2026) : le moyeu des entrées vers la base de Rosa (Käki). RS-7 : « je veux pouvoir utiliser le xerbot » ;
//! puis : « contrôler la base roulante avec le cube, avec le clavier ; avec la souris : moduler sa vitesse, manœuvrer avec le glissement de
//! la souris ; aussi le téléphone, son trackpad ; tous les moyens, comme xer input vers le xerbot, vers Rosa tout simplement : le premier
//! moyen pour augmenter notre input ».
//!   xb rosa conduire [--rosa xerbot1.xb] [--code 123456] [--bion] [--souris]
//! Toutes les entrées en même temps ; la plus récente conduit :
//!   · le clavier : ↑ ↓ ← → (ou Z Q S D) ; espace stop ; + / - la vitesse ; Échap pour finir
//!   · --bion : le bion (le cube) penché, comme xb bion manette (sa position de repos prise à la première seconde)
//!   · --souris (Windows) : le bouton gauche tenu, la souris glisse depuis là où tu as cliqué : en haut = avancer, sur le côté = tourner,
//!     plus loin = plus vite (150 px = à fond)
//!   · le téléphone : la page http://<ce PC>:8755/pad#<clé du xion> (servie par xb ordion lien, un QR au départ) : le pouce glisse
//!   · « xer input » : n'importe quel programme envoie {"source","v","w"} (de -1 à 1) en UDP sur 127.0.0.1:8759
//! Toutes les 100 ms, l'intention la plus récente part à Rosa (POST /roule, 300 ms de roues) ; plus personne : un stop.
use crate::{conf, term};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PORT_INPUT: u16 = 8759;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touche { Haut, Bas, Gauche, Droite, Stop, Plus, Moins, Fin, Autre }

/// une touche lue en octets (Linux : Échap [ A…, ou une lettre)
pub fn touche_unix(b: &[u8]) -> Touche {
    match b {
        [27, b'[', b'A', ..] => Touche::Haut, [27, b'[', b'B', ..] => Touche::Bas, [27, b'[', b'D', ..] => Touche::Gauche, [27, b'[', b'C', ..] => Touche::Droite,
        [27] => Touche::Fin, [3, ..] => Touche::Fin,
        [c, ..] => lettre(*c),
        _ => Touche::Autre,
    }
}

/// une touche de Windows (_getch : 0 ou 224 puis le code des flèches)
pub fn touche_windows(a: i32, b: Option<i32>) -> Touche {
    match (a, b) {
        (0 | 224, Some(72)) => Touche::Haut, (0 | 224, Some(80)) => Touche::Bas, (0 | 224, Some(75)) => Touche::Gauche, (0 | 224, Some(77)) => Touche::Droite,
        (27, _) | (3, _) => Touche::Fin,
        (c, _) if (0..256).contains(&c) => lettre(c as u8),
        _ => Touche::Autre,
    }
}

fn lettre(c: u8) -> Touche {
    match c.to_ascii_lowercase() {
        b'z' | b'w' => Touche::Haut, b's' => Touche::Bas, b'q' | b'a' => Touche::Gauche, b'd' => Touche::Droite,
        b' ' => Touche::Stop, b'+' | b'=' => Touche::Plus, b'-' => Touche::Moins, b'x' => Touche::Fin,
        _ => Touche::Autre,
    }
}

/// l'intention d'une touche : (v avancer, w tourner) de -1 à 1
pub fn intention_touche(t: Touche) -> Option<(f32, f32)> {
    match t { Touche::Haut => Some((1.0, 0.0)), Touche::Bas => Some((-1.0, 0.0)), Touche::Gauche => Some((0.0, -1.0)), Touche::Droite => Some((0.0, 1.0)), Touche::Stop => Some((0.0, 0.0)), _ => None }
}

/// (roue gauche, roue droite) de -100 à 100 : avancer v, tourner w (à droite : la roue gauche avance), à la vitesse (en %)
pub fn roues(v: f32, w: f32, vitesse: f32) -> (f32, f32) {
    let tour = w * 0.6;
    (((v + tour) * vitesse).clamp(-100.0, 100.0).round(), ((v - tour) * vitesse).clamp(-100.0, 100.0).round())
}

/// la souris : le déplacement depuis le clic (px, l'écran : y vers le bas) → (v, w) ; 150 px = à fond, 12 px sans effet
pub fn intention_souris(dx: i32, dy: i32) -> (f32, f32) {
    let f = |d: i32| { let a = (d.abs() as f32 - 12.0).max(0.0) / 138.0; a.min(1.0) * (d.signum() as f32) };
    (-f(dy), f(dx))
}

/// le bion penché depuis son repos → (v, w) : 8° sans effet, à fond à 35° (comme xb cube piloter)
pub fn intention_bion(d_roulis: f32, d_tangage: f32) -> (f32, f32) {
    let f = |d: f32| { let a = ((d.abs() - 8.0) / 27.0).clamp(0.0, 1.0); a * d.signum() };
    (f(d_tangage), f(d_roulis))
}

/// la dernière intention : (v, w, quand, valable combien, la source)
type Derniere = Arc<Mutex<Option<(f32, f32, Instant, Duration, String)>>>;
fn poser(d: &Derniere, v: f32, w: f32, valable: Duration, source: &str) { if let Ok(mut g) = d.lock() { *g = Some((v.clamp(-1.0, 1.0), w.clamp(-1.0, 1.0), Instant::now(), valable, source.to_string())); } }

#[cfg(windows)]
fn lire() -> Touche {
    extern "C" { fn _getch() -> i32; }
    let a = unsafe { _getch() };
    let b = if a == 0 || a == 224 { Some(unsafe { _getch() }) } else { None };
    touche_windows(a, b)
}
#[cfg(not(windows))]
fn lire() -> Touche {
    use std::io::Read;
    let mut b = [0u8; 8];
    let n = std::io::stdin().read(&mut b).unwrap_or(0);
    if n == 0 { return Touche::Fin; }
    touche_unix(&b[..n])
}
#[cfg(not(windows))]
fn brut(oui: bool) {
    if let Ok(t) = std::fs::File::open("/dev/tty") { let _ = std::process::Command::new("stty").args(if oui { &["raw", "-echo"][..] } else { &["-raw", "echo"][..] }).stdin(t).status(); }
}
#[cfg(windows)]
fn brut(_oui: bool) {}

#[cfg(windows)]
fn souris_etat() -> Option<(bool, i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT { x: 0, y: 0 };
    let ok = unsafe { GetCursorPos(&mut p) } != 0;
    let gauche = unsafe { GetAsyncKeyState(0x01) } as u16 & 0x8000 != 0;
    ok.then_some((gauche, p.x, p.y))
}
#[cfg(not(windows))]
fn souris_etat() -> Option<(bool, i32, i32)> { None }

fn code_de_rosa(code: Option<String>) -> Option<String> {
    if let Some(c) = code.or_else(|| std::env::var("ROSA_CODE").ok()).filter(|c| c.trim().len() == 6) { return Some(c.trim().to_string()); }
    let k = conf::lire();
    if let Some(c) = k.get("rosa").and_then(|r| r["code"].as_str()).filter(|c| c.len() == 6) { return Some(c.to_string()); }
    let c = rpassword::prompt_password("  le code de Rosa (6 chiffres ; sur xerbot1 : cat ~/.config/rosa/code) : ").ok()?.trim().to_string();
    if c.len() != 6 { return None; }
    let mut k = conf::lire();
    k.insert("rosa".into(), serde_json::json!({ "code": c }));
    let _ = conf::ecrire(&k);
    Some(c)
}

/// le QR de la page du téléphone (le trackpad), pour chaque réseau local de ce PC
fn montrer_pad() {
    let Some(cle) = crate::joindre::cle().filter(|c| !c.is_empty()) else { println!("  {}", term::pale("◇ le téléphone : pas de clé du xion ici (xb login), pas de page")); return };
    let ips: Vec<std::net::Ipv4Addr> = if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter_map(|i| match i.ip() { std::net::IpAddr::V4(a) if a.is_private() => Some(a), _ => None }).collect();
    let Some(ip) = ips.first() else { return };
    let lien = format!("http://{ip}:8755/pad#{cle}");
    println!("  {} le téléphone (même réseau ; xb ordion lien doit tourner) : scanne, puis le pouce glisse", term::cyan("◈"));
    if let Some(q) = crate::qr::faire(&lien) { for l in crate::qr::lignes(&q) { println!("{l}"); } }
}

pub fn lancer(rosa: Option<String>, code: Option<String>, bion: bool, souris: bool) -> i32 {
    let rosa = crate::presence::resoudre(&rosa.unwrap_or_else(|| "xerbot1.xb".into()));
    let base = if rosa.contains(':') { format!("http://{rosa}") } else { format!("http://{rosa}:8766") };
    let Some(code) = code_de_rosa(code) else { println!("  ✗ le code de Rosa : 6 chiffres (--code)"); return 2 };
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_millis(700)).build();
    if let Err(e) = agent.get(&format!("{base}/etat")).call() {
        println!("  ✗ Rosa ne répond pas ({base}) : {e}\n    même réseau, ou le VPN du xion (xb ordion) ? sur xerbot1 : xb rosa serveur");
        return 1;
    }
    montrer_pad();
    println!("  {} tu conduis Käki ({base}) : le clavier ↑ ↓ ← → / Z Q S D · espace stop · + / - la vitesse · Échap pour finir{}{}", term::vert("◈"),
        if bion { " · le bion penché" } else { "" }, if souris { " · la souris (bouton gauche tenu, glisser)" } else { "" });
    let derniere: Derniere = Arc::new(Mutex::new(None));
    let fin = Arc::new(AtomicBool::new(false));
    let vitesse = Arc::new(AtomicU32::new(50));

    // xer input : UDP 127.0.0.1:8759 (le téléphone, par xb ordion lien ; n'importe quel programme)
    if let Ok(s) = std::net::UdpSocket::bind(("127.0.0.1", PORT_INPUT)) {
        let (d, f) = (derniere.clone(), fin.clone());
        let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
        std::thread::spawn(move || { let mut b = [0u8; 1024]; while !f.load(Ordering::Relaxed) {
            let Ok((n, _)) = s.recv_from(&mut b) else { continue };
            let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b[..n]) else { continue };
            if let (Some(v), Some(w)) = (j["v"].as_f64(), j["w"].as_f64()) { poser(&d, v as f32, w as f32, Duration::from_millis(400), j["source"].as_str().unwrap_or("xer input")); }
        } });
    } else { println!("  {}", term::pale("◇ le port 8759 est pris (un autre xb rosa conduire ?) : sans le téléphone ni xer input")); }

    // le bion penché
    if bion {
        if let Some(s) = crate::pilote::ecoute_bion() {
            let (d, f) = (derniere.clone(), fin.clone());
            std::thread::spawn(move || { let mut b = [0u8; 2048]; let mut repos: Option<[f32; 2]> = None; let mut ech: Vec<[f32; 2]> = vec![];
                while !f.load(Ordering::Relaxed) {
                    let Ok((n, de)) = s.recv_from(&mut b) else { continue };
                    if !crate::pilote::du_reseau_local(de.ip()) { continue; }
                    let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b[..n]) else { continue };
                    let imu: Vec<f32> = j["imu"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
                    if imu.len() < 2 { continue; }
                    let Some(r) = repos else { ech.push([imu[0], imu[1]]); if ech.len() >= 15 { let k = ech.len() as f32; repos = Some([ech.iter().map(|x| x[0]).sum::<f32>() / k, ech.iter().map(|x| x[1]).sum::<f32>() / k]); } continue };
                    let (v, w) = intention_bion(((imu[0] - r[0] + 540.0).rem_euclid(360.0)) - 180.0, imu[1] - r[1]);
                    if v != 0.0 || w != 0.0 { poser(&d, v, w, Duration::from_millis(400), "le bion"); }
                } });
        }
    }

    // la souris : le bouton gauche tenu, le glissement depuis le clic
    if souris {
        if souris_etat().is_none() { println!("  {}", term::pale("◇ la souris : seulement sous Windows")); }
        let (d, f) = (derniere.clone(), fin.clone());
        std::thread::spawn(move || { let mut origine: Option<(i32, i32)> = None;
            while !f.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(30));
                let Some((appuye, x, y)) = souris_etat() else { continue };
                match (appuye, origine) {
                    (true, None) => origine = Some((x, y)),
                    (true, Some((ox, oy))) => { let (v, w) = intention_souris(x - ox, y - oy); poser(&d, v, w, Duration::from_millis(150), "la souris"); }
                    (false, Some(_)) => { origine = None; poser(&d, 0.0, 0.0, Duration::from_millis(150), "la souris"); }
                    (false, None) => {}
                }
            } });
    }

    // le clavier
    {
        let (d, f, vit) = (derniere.clone(), fin.clone(), vitesse.clone());
        std::thread::spawn(move || { brut(true); while !f.load(Ordering::Relaxed) {
            let t = lire();
            match t {
                Touche::Fin => { f.store(true, Ordering::Relaxed); break; }
                Touche::Plus => { let v = vit.load(Ordering::Relaxed); vit.store((v + 10).min(100), Ordering::Relaxed); }
                Touche::Moins => { let v = vit.load(Ordering::Relaxed); vit.store(v.saturating_sub(10).max(20), Ordering::Relaxed); }
                _ => {}
            }
            if let Some((v, w)) = intention_touche(t) { poser(&d, v, w, Duration::from_millis(500), "le clavier"); }
        } brut(false); });
    }

    // toutes les 100 ms : l'intention la plus récente part à Rosa
    let mut roulait = false;
    // (12.12, RS-7 « si pas de clé USB, on peut rien faire ») : sans la clé USB appairée branchée ici, rien ne part aux roues
    let mut porte = crate::porte::Suivi::new();
    while !fin.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(100));
        let (ouverte, change) = porte.regarder();
        if let Some(o) = change { crate::porte::dire(o, "Käki (clavier, bion, souris, téléphone)"); }
        let actuelle = if ouverte { derniere.lock().ok().and_then(|g| g.clone()).filter(|x| x.2.elapsed() < x.3) } else { None };
        let vit = vitesse.load(Ordering::Relaxed) as f32;
        match actuelle {
            Some((v, w, _, _, source)) if v != 0.0 || w != 0.0 => {
                let (g, dd) = roues(v, w, vit);
                let r = agent.post(&format!("{base}/roule?g={g:.0}&d={dd:.0}&ms=300")).set("X-Rosa-Code", &code).call();
                roulait = true;
                let etat = match r { Ok(_) => format!("{source} · gauche {g:+4.0} droite {dd:+4.0} · vitesse {vit:.0} %"), Err(ureq::Error::Status(401 | 403, _)) => "✗ le code est refusé (xb rosa conduire --code …)".into(), Err(e) => format!("✗ {e}") };
                print!("\r  {etat:<70}");
            }
            _ if roulait => {
                let _ = agent.post(&format!("{base}/roule?g=0&d=0&ms=0")).set("X-Rosa-Code", &code).call();
                roulait = false;
                print!("\r  {:<70}", format!("◌ à l'arrêt · vitesse {vit:.0} %"));
            }
            _ => {}
        }
        let _ = std::io::Write::flush(&mut std::io::stdout());
    }
    let _ = agent.post(&format!("{base}/roule?g=0&d=0&ms=0")).set("X-Rosa-Code", &code).call();
    brut(false);
    println!("\r\n  {} Käki s'arrête", term::vert("✓"));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_touches() {
        assert_eq!(touche_unix(&[27, b'[', b'A']), Touche::Haut);
        assert_eq!(touche_unix(b"Q"), Touche::Gauche);
        assert_eq!(touche_unix(&[3]), Touche::Fin, "Ctrl+C en mode brut");
        assert_eq!(touche_windows(224, Some(77)), Touche::Droite);
        assert_eq!(intention_touche(Touche::Droite), Some((0.0, 1.0)));
    }

    #[test]
    fn les_roues() {
        assert_eq!(roues(1.0, 0.0, 50.0), (50.0, 50.0));
        assert_eq!(roues(0.0, 1.0, 50.0), (30.0, -30.0), "à droite : la roue gauche avance");
        assert_eq!(roues(1.0, 1.0, 100.0), (100.0, 40.0), "avancer en tournant, borné à 100");
    }

    #[test]
    fn la_souris_et_le_bion() {
        assert_eq!(intention_souris(0, -150), (1.0, 0.0), "150 px vers le haut : à fond en avant");
        assert_eq!(intention_souris(5, 5), (0.0, 0.0), "un tremblement : rien");
        let (v, w) = intention_souris(81, 0);
        assert!(v == 0.0 && (w - 0.5).abs() < 0.01, "à mi-chemin sur le côté : tourner à moitié ({w})");
        assert_eq!(intention_bion(0.0, 35.0), (1.0, 0.0));
        assert_eq!(intention_bion(-5.0, 4.0), (0.0, 0.0), "sous 8°, rien");
    }
}
