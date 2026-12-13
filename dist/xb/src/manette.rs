//! ◈ xb bion manette (12.12.2026). RS-7, devant Tank Trouble sur la télé, le cube dans la main : « contrôler le tank avec le bion ;
//! contrôler l'écran avec le bion ». Le bion (son orientation, UDP 8733) devient une manette de cet ordinateur (Windows, SendInput) :
//!   xb bion manette [--joueur 1|2] [--nom bion-1]   le tank : pencher en avant / en arrière = avancer / reculer, à gauche / à droite =
//!                                                    tourner, une torsion sèche du poignet (comme une clé) = tirer. Joueur 1 : les flèches et M ; joueur 2 :
//!                                                    E S D F et Q (les touches de Tank Trouble ; d'autres jeux font pareil)
//!   xb bion manette --souris                         l'écran : pencher = la souris glisse, une torsion sèche = le clic
//! La position de repos est prise à la première seconde (tiens-le comme tu veux) ; le bion se tait une demi-seconde : tout est relâché.
use crate::term;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sens { Avant, Arriere, Gauche, Droite }

/// les touches (codes virtuels de Windows) d'un joueur : avant, arrière, gauche, droite, tir ; vrai si ce sont des flèches (touches étendues)
pub fn touches(joueur: u8) -> ([u16; 5], bool) {
    if joueur == 2 { ([0x45, 0x44, 0x53, 0x46, 0x51], false) } else { ([0x26, 0x28, 0x25, 0x27, 0x4D], true) }
}

/// ce qui doit être appuyé, d'après l'inclinaison depuis le repos (degrés) ; une hystérésis : appuyé à 15°, relâché sous 10°
pub fn voulu(d_roulis: f32, d_tangage: f32, avant: &[Sens]) -> Vec<Sens> {
    let tient = |s: Sens, v: f32| v > if avant.contains(&s) { 10.0 } else { 15.0 };
    let mut l = vec![];
    if tient(Sens::Avant, d_tangage) { l.push(Sens::Avant); } else if tient(Sens::Arriere, -d_tangage) { l.push(Sens::Arriere); }
    if tient(Sens::Droite, d_roulis) { l.push(Sens::Droite); } else if tient(Sens::Gauche, -d_roulis) { l.push(Sens::Gauche); }
    l
}

/// la vitesse de torsion (°/s, autour de l'axe vertical : le lacet) : le gyroscope du paquet s'il y est, sinon la variation du lacet.
/// Pencher conduit, tordre tire : les deux gestes ne se mélangent pas
pub fn vitesse(gyro: Option<[f32; 3]>, avant: Option<([f32; 3], Instant)>, maintenant: ([f32; 3], Instant)) -> f32 {
    if let Some(g) = gyro { return g[2].abs(); }
    let Some((a, t)) = avant else { return 0.0 };
    let dt = maintenant.1.duration_since(t).as_secs_f32().max(0.01);
    ((maintenant.0[2] - a[2] + 540.0).rem_euclid(360.0) - 180.0).abs() / dt
}

#[cfg(windows)]
fn clavier(vk: u16, etendue: bool, haut: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let mut f = if haut { KEYEVENTF_KEYUP } else { 0 };
    if etendue { f |= KEYEVENTF_EXTENDEDKEY; }
    let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: f, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32); }
}
#[cfg(windows)]
fn souris(dx: i32, dy: i32, clic: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let m = |f: u32, dx: i32, dy: i32| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: f, time: 0, dwExtraInfo: 0 } } };
    if dx != 0 || dy != 0 { let i = m(MOUSEEVENTF_MOVE, dx, dy); unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32); } }
    if clic { let t = [m(MOUSEEVENTF_LEFTDOWN, 0, 0), m(MOUSEEVENTF_LEFTUP, 0, 0)]; unsafe { SendInput(2, t.as_ptr(), std::mem::size_of::<INPUT>() as i32); } }
}
#[cfg(not(windows))]
fn clavier(_vk: u16, _e: bool, _haut: bool) {}
#[cfg(not(windows))]
fn souris(_dx: i32, _dy: i32, _clic: bool) {}

pub fn lancer(joueur: u8, nom: Option<String>, mode_souris: bool) -> i32 {
    if !cfg!(windows) { println!("  ◌ xb bion manette appuie sur les touches de Windows : ici, rien ne partira (je montre seulement)"); }
    let Some(s) = crate::pilote::ecoute_bion() else { return 1 };
    let (vk, etendue) = touches(joueur);
    println!("  {} le bion est {} · garde-le immobile une seconde (sa position de repos) · Ctrl+C pour finir", term::vert("◈"),
        if mode_souris { "ta souris : pencher = glisser, une torsion sèche = cliquer".to_string() } else { format!("la manette du joueur {joueur} : pencher = rouler, une torsion sèche (comme une clé) = tirer") });
    let mut repos: Option<[f32; 2]> = None;
    let mut echantillons: Vec<[f32; 2]> = vec![];
    let mut appuyes: Vec<Sens> = vec![];
    let mut precedent: Option<([f32; 3], Instant)> = None;
    let mut dernier_tir = Instant::now() - Duration::from_secs(1);
    let mut dernier_paquet = Instant::now();
    let mut b = [0u8; 2048];
    let code = |x: Sens| match x { Sens::Avant => vk[0], Sens::Arriere => vk[1], Sens::Gauche => vk[2], Sens::Droite => vk[3] };
    // (12.12, RS-7 « si pas de clé USB, on peut rien faire ») : le bion n'appuie sur rien sans la clé USB appairée branchée ici
    let mut porte = crate::porte::Suivi::new();
    loop {
        let Ok((n, de)) = s.recv_from(&mut b) else {
            if dernier_paquet.elapsed() > Duration::from_millis(500) && !appuyes.is_empty() {
                for x in appuyes.drain(..) { clavier(code(x), etendue, true); }
                println!("\r  ◌ le bion se tait : tout est relâché                    ");
            }
            continue;
        };
        if !crate::pilote::du_reseau_local(de.ip()) { continue; }
        let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b[..n]) else { continue };
        if let Some(want) = &nom { if j["nom"].as_str() != Some(want.as_str()) { continue; } }
        let (ouverte, change) = porte.regarder();
        if let Some(o) = change { crate::porte::dire(o, if mode_souris { "la souris du bion" } else { "la manette du bion" }); }
        if !ouverte { for x in appuyes.drain(..) { clavier(code(x), etendue, true); } continue; }
        let imu: Vec<f32> = j["imu"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
        if imu.len() < 3 { continue; }
        dernier_paquet = Instant::now();
        let ici = ([imu[0], imu[1], imu[2]], Instant::now());
        let gyro: Option<[f32; 3]> = j["gyro"].as_array().filter(|a| a.len() >= 3).map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32]);
        let v = vitesse(gyro, precedent, ici);
        precedent = Some(ici);
        // la position de repos : la moyenne des premiers paquets (une seconde)
        let Some(r) = repos else {
            echantillons.push([imu[0], imu[1]]);
            if echantillons.len() >= 15 {
                let k = echantillons.len() as f32;
                repos = Some([echantillons.iter().map(|x| x[0]).sum::<f32>() / k, echantillons.iter().map(|x| x[1]).sum::<f32>() / k]);
                println!("  {} repos pris : à toi", term::vert("✓"));
            }
            continue;
        };
        let (dr, dt) = (((imu[0] - r[0] + 540.0).rem_euclid(360.0)) - 180.0, imu[1] - r[1]);
        let tir = v > 250.0 && dernier_tir.elapsed() > Duration::from_millis(300);
        if tir { dernier_tir = Instant::now(); }
        if mode_souris {
            let f = |d: f32| if d.abs() < 5.0 { 0 } else { ((d.abs() - 5.0).powf(1.4) * 0.6 * d.signum()) as i32 };
            souris(f(dr), -f(dt), tir);
            continue;
        }
        let vouloir = voulu(dr, dt, &appuyes);
        for x in appuyes.clone() { if !vouloir.contains(&x) { clavier(code(x), etendue, true); appuyes.retain(|y| *y != x); } }
        for x in vouloir { if !appuyes.contains(&x) { clavier(code(x), etendue, false); appuyes.push(x); } }
        if tir { clavier(vk[4], false, false); clavier(vk[4], false, true); }
        print!("\r  roulis {dr:+5.0}° tangage {dt:+5.0}° · {:<24}{}", format!("{appuyes:?}"), if tir { " ✦ tir" } else { "      " });
        let _ = std::io::Write::flush(&mut std::io::stdout());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pencher_c_est_rouler() {
        assert_eq!(voulu(0.0, 20.0, &[]), vec![Sens::Avant]);
        assert_eq!(voulu(-20.0, -20.0, &[]), vec![Sens::Arriere, Sens::Gauche]);
        assert!(voulu(12.0, 12.0, &[]).is_empty(), "sous 15°, rien");
        assert_eq!(voulu(0.0, 12.0, &[Sens::Avant]), vec![Sens::Avant], "déjà appuyé : tenu jusqu'à 10°");
        assert!(voulu(0.0, 8.0, &[Sens::Avant]).is_empty());
    }

    #[test]
    fn les_touches_des_joueurs() {
        assert_eq!(touches(1), ([0x26, 0x28, 0x25, 0x27, 0x4D], true));
        assert_eq!(touches(2).0[4], 0x51, "le joueur 2 tire avec Q");
    }

    #[test]
    fn tordre_tire_pencher_non() {
        let t = Instant::now();
        assert!(vitesse(Some([0.0, 0.0, -300.0]), None, ([0.0; 3], t)) > 250.0, "la torsion du gyroscope");
        assert!(vitesse(Some([400.0, 400.0, 0.0]), None, ([0.0; 3], t)) < 1.0, "pencher vite ne tire pas");
        let v = vitesse(None, Some(([0.0, 0.0, 0.0], t)), ([0.0, 0.0, 20.0], t + Duration::from_millis(50)));
        assert!((v - 400.0).abs() < 1.0, "20° de lacet en 50 ms : 400 °/s ({v})");
        let v = vitesse(None, Some(([0.0, 0.0, 179.0], t)), ([30.0, 30.0, -179.0], t + Duration::from_millis(100)));
        assert!(v < 30.0, "passer par 180° n'est pas une torsion ({v})");
    }
}
