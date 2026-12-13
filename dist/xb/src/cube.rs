//! ◈ xb cube (11.12.2026). RS-7 : « le nouveau cube fait comme des runes, un gyroscope dedans : je vais contrôler la base roulante avec ça,
//! ça va être une dinguerie ; et les bras robotiques ». Le cube = une ESP flashée avec le xion (xb xerbot flasher) et un GY-521 (MPU-6050)
//! sur son I2C : il diffuse son inclinaison 20 fois par seconde (UDP 8733). xb l'écoute et en fait des ordres pour Rosa.
//!   xb cube                         les cubes qui parlent (10 s)
//!   xb cube piloter [--rosa xerbot1.xb] [--code 123456] [--cube <nom>] [--inverser]
//!       pencher en avant / en arrière : la base avance / recule ; pencher à gauche / à droite : elle tourne. 8° sans effet (le repos),
//!       pleine vitesse à 35°. Des tranches de 200 ms, toutes les 150 ms : le cube se tait (posé, éteint, hors du Wi-Fi), Rosa s'arrête seule.
use crate::term;
use std::time::{Duration, Instant};

fn arg(a: &[String], k: &str) -> Option<String> { a.iter().position(|x| x == k).and_then(|i| a.get(i + 1).cloned()) }

fn ecoute() -> Option<std::net::UdpSocket> {
    // (11.12) partagé (SO_REUSEADDR) : xb labo (le ploxion ⬡ mon cubion) écoute le même port
    use socket2::{Domain, Protocol, Socket, Type};
    let so = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
    let _ = so.set_reuse_address(true);
    #[cfg(unix)] { let _ = so.set_reuse_port(true); }
    let _ = so.set_broadcast(true);
    if let Err(e) = so.bind(&std::net::SocketAddr::from(([0, 0, 0, 0], 8733)).into()) { println!("  ✗ le port 8733 : {e}"); return None; }
    let s: std::net::UdpSocket = so.into();
    let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
    Some(s)
}

fn paquet(s: &std::net::UdpSocket, b: &mut [u8]) -> Option<(String, [f32; 3])> {
    let (n, _) = s.recv_from(b).ok()?;
    let j: serde_json::Value = serde_json::from_slice(&b[..n]).ok()?;
    let i = j["imu"].as_array()?;
    let f = |k: usize| i.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    Some((j["nom"].as_str().unwrap_or("?").to_string(), [f(0), f(1), f(2)]))
}

/// l'inclinaison → la vitesse : rien sous 8°, tout à 35°, de -100 à 100
fn vitesse(deg: f32) -> f32 { let a = deg.abs(); if a < 8.0 { 0.0 } else { (((a - 8.0) / 27.0).min(1.0) * 100.0).copysign(deg) } }

pub fn lancer(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("piloter") | Some("conduire") => piloter(args),
        _ => {
            let Some(s) = ecoute() else { return 1 };
            println!("  ◌ j'écoute les cubes (10 s)…");
            let mut b = [0u8; 1024]; let t0 = Instant::now(); let mut vus: Vec<String> = vec![];
            while t0.elapsed() < Duration::from_secs(10) {
                if let Some((nom, i)) = paquet(&s, &mut b) { if !vus.contains(&nom) { println!("  ◈ {nom} : roulis {:+.0}°, tangage {:+.0}°, lacet {:+.0}°", i[0], i[1], i[2]); vus.push(nom); } }
            }
            if vus.is_empty() { println!("  ◌ aucun cube : son ESP flashée (xb xerbot flasher), un GY-521 sur SDA/SCL, le même Wi-Fi"); }
            0
        }
    }
}

fn piloter(a: &[String]) -> i32 {
    let rosa = crate::presence::resoudre(&arg(a, "--rosa").unwrap_or_else(|| "xerbot1.xb".into()));
    let code = arg(a, "--code").or_else(|| std::env::var("ROSA_CODE").ok()).unwrap_or_default();
    if code.len() != 6 { println!("  ✗ --code : les 6 chiffres de Rosa (sur xerbot1 : cat ~/.config/rosa/code)"); return 2; }
    let filtre = arg(a, "--cube");
    let signe = if a.iter().any(|x| x == "--inverser") { -1.0 } else { 1.0 };
    let base = if rosa.contains(':') { format!("http://{rosa}") } else { format!("http://{rosa}:8766") };
    let Some(s) = ecoute() else { return 1 };
    println!("  {} le cube pilote Rosa ({base}) : penche-le ; posé à plat, elle s'arrête (Ctrl+C pour finir)", term::vert("◈"));
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_millis(400)).build();
    let mut b = [0u8; 1024]; let mut dernier_envoi = Instant::now() - Duration::from_secs(1); let mut dernier_cube = Instant::now() - Duration::from_secs(10);
    let mut cmd = (0.0f32, 0.0f32);
    loop {
        if let Some((nom, i)) = paquet(&s, &mut b) {
            if filtre.as_ref().map(|f| nom.contains(f.as_str())).unwrap_or(true) {
                dernier_cube = Instant::now();
                let (v, w) = (vitesse(i[1]) * signe, vitesse(i[0]) * signe);
                cmd = ((v + w).clamp(-100.0, 100.0), (v - w).clamp(-100.0, 100.0));
                print!("\r  {nom} : tangage {:+4.0}° roulis {:+4.0}° → gauche {:+4.0} droite {:+4.0}   ", i[1], i[0], cmd.0, cmd.1); let _ = std::io::Write::flush(&mut std::io::stdout());
            }
        }
        if dernier_cube.elapsed() < Duration::from_millis(500) && dernier_envoi.elapsed() >= Duration::from_millis(150) && (cmd.0 != 0.0 || cmd.1 != 0.0) {
            dernier_envoi = Instant::now();
            let r = agent.post(&format!("{base}/roule?g={:.0}&d={:.0}&ms=200", cmd.0, cmd.1)).set("X-Rosa-Code", &code).call();
            if let Err(e) = r { print!("\r  ✗ Rosa : {e}                    "); }
        }
    }
}
