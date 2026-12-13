//! ✋ Les mains dans le jeu (10.12.2026). RS-7 : « le but, modéliser en 3D avec nos mains, directement » ; « on a déjà fait le jeu : c'est xbxr ».
//! xb-mains (les caméras, les 21 points, la pose) envoie l'état de la main, ~30 fois par seconde, en UDP sur 127.0.0.1:8745 : une ligne JSON
//! {"pose":"PINCE","u":0.53,"v":0.41,"prof":-0.2}. Ici, la main est une manette de plus :
//!   le curseur suit l'index, autour de l'endroit où la main est apparue (gauche-droite, haut-bas, et la profondeur par la taille de la main) ;
//!   PINCER pose un bion (pincer en bougeant : un bion à chaque case traversée, un pinceau en 3D) ; POING enlève (pareil, une gomme) ;
//!   DEUX DOIGTS la sorte suivante ; MAIN OUVERTE tourne la caméra ; POUCE LEVÉ exporte la scène pour SolidCraft (.sc).
use bevy::prelude::*;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct Etat { pub pose: String, pub u: f32, pub v: f32, pub prof: f32, pub points: Vec<[f32; 3]>,
    /// (10.12) le corps : 33 points en mètres (centrés sur les hanches, x à ta droite, y vers le bas, z vers la caméra négatif) et leur visibilité
    pub corps: Vec<[f32; 4]>, pub tete: Option<[f32; 2]>,
    /// (12.12, le mode portail) : la tête dans l'image : [u (0 à gauche, 1 à droite, en miroir), v (0 en haut), l'écart des oreilles / la largeur, hauteur / largeur]
    pub tete_img: Option<[f32; 4]> }

#[derive(Resource, Default)]
pub struct Mains {
    dernier: Arc<Mutex<Option<(Etat, Instant)>>>,
    ancre: Option<((i32, i32, i32), (f32, f32, f32))>,
    pose: String,
    depuis: u32,
    case: Option<(i32, i32, i32)>,
    avant: Option<(f32, f32)>,
    /// (10.12) le curseur, pour dessiner les mains virtuelles autour de lui
    pub curseur: (i32, i32, i32),
    /// (10.12, RS-7 « si on a le xion dans la main, on peut retourner l'objet, comme le tenir dans la main ») : ses gyroscopes (roulis, tangage, lacet en degrés)
    gyro: Arc<Mutex<Option<([f32; 3], Instant)>>>,
    gyro_ref: Option<(f32, f32, [f32; 3])>,
}

impl Mains {
    /// l'écoute UDP, dans son fil (rien n'arrive tant que xb-mains ne tourne pas : le jeu ne change pas)
    pub fn ecouter() -> Self {
        let m = Mains::default();
        // le xion dans la main : XBXR_GYRO = l'adresse de son état (Rosa : http://xerbot1.local:8766/etat), lu 20 fois par seconde
        if let Ok(url) = std::env::var("XBXR_GYRO") {
            let g = m.gyro.clone();
            std::thread::spawn(move || { let mut lacet = 0.0f32; let mut avant = Instant::now();
                loop {
                    if let Ok(r) = ureq::get(&url).timeout(std::time::Duration::from_millis(800)).call() { if let Ok(s) = r.into_string() { if let Ok(j) = serde_json::from_str::<serde_json::Value>(&s) {
                        let i = &j["imu"][0]; let dt = avant.elapsed().as_secs_f32().min(0.2); avant = Instant::now();
                        lacet += i["gyro"][2].as_f64().unwrap_or(0.0) as f32 * dt;
                        let v = [i["roulis"].as_f64().unwrap_or(0.0) as f32, i["tangage"].as_f64().unwrap_or(0.0) as f32, lacet];
                        if let Ok(mut x) = g.lock() { *x = Some((v, Instant::now())); } } } }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                } });
        }
        // (11.12, RS-7 « le cube qu'on utilise dans le jeu, manipulable, synchronisé avec la réalité ; la synchronisation parfaite ») : sans
        // XBXR_GYRO, le cube lui-même (bion-1, un xion) : son gyroscope arrive en UDP 8733 toutes les 50 ms, sans passer par un serveur ;
        // XBXR_CUBE=<nom> en choisit un. Le port est partagé (SO_REUSEADDR) avec xb labo et xb cube.
        else {
            let g = m.gyro.clone();
            let filtre = std::env::var("XBXR_CUBE").ok().filter(|x| !x.is_empty());
            std::thread::spawn(move || {
                use socket2::{Domain, Protocol, Socket, Type};
                let Ok(so) = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) else { return };
                let _ = so.set_reuse_address(true);
                #[cfg(unix)] let _ = so.set_reuse_port(true);
                if so.bind(&std::net::SocketAddr::from(([0, 0, 0, 0], 8733)).into()).is_err() { return; }
                let s: std::net::UdpSocket = so.into();
                let mut b = [0u8; 1024];
                while let Ok(n) = s.recv(&mut b) {
                    let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b[..n]) else { continue };
                    if let Some(f) = &filtre { if j["nom"].as_str() != Some(f.as_str()) { continue; } }
                    let Some(i) = j["imu"].as_array().filter(|a| a.len() == 3) else { continue };
                    let v = [i[0].as_f64().unwrap_or(0.0) as f32, i[1].as_f64().unwrap_or(0.0) as f32, i[2].as_f64().unwrap_or(0.0) as f32];
                    if let Ok(mut x) = g.lock() { *x = Some((v, Instant::now())); }
                }
            });
        }
        let d = m.dernier.clone();
        std::thread::spawn(move || {
            let Ok(s) = std::net::UdpSocket::bind("127.0.0.1:8745") else { return };
            let mut b = [0u8; 16384];   /* la main (21 points) et le corps (33) tiennent dans une ligne */
            while let Ok(n) = s.recv(&mut b) {
                let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b[..n]) else { continue };
                let points: Vec<[f32; 3]> = j["p"].as_array().map(|a| a.iter().filter_map(|q| { let q = q.as_array()?; Some([q.first()?.as_f64()? as f32, q.get(1)?.as_f64()? as f32, q.get(2)?.as_f64()? as f32]) }).collect()).unwrap_or_default();
                let corps = j["corps"].as_array().map(|a| a.iter().filter_map(|q| { let q = q.as_array()?; Some([q.first()?.as_f64()? as f32, q.get(1)?.as_f64()? as f32, q.get(2)?.as_f64()? as f32, q.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32]) }).collect()).unwrap_or_default();
                let tete = j["tete"].as_array().and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32]));
                let tete_img = j["tete_img"].as_array().and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32, a.get(3)?.as_f64()? as f32]));
                /* une ligne sans "pose" (le corps seul) : pas de main, la manette ne bouge pas (anciennes versions : toujours une main) */
                let pose = j["pose"].as_str().unwrap_or(if j.get("corps").is_some() && points.is_empty() { "" } else { "-" }).to_string();
                let e = Etat { pose, u: j["u"].as_f64().unwrap_or(0.5) as f32, v: j["v"].as_f64().unwrap_or(0.5) as f32, prof: j["prof"].as_f64().unwrap_or(0.0) as f32, points, corps, tete, tete_img };
                if let Ok(mut g) = d.lock() { *g = Some((e, Instant::now())); }
            }
        });
        m
    }
}

/// ce que la main demande à cette image
#[derive(Default)]
pub struct Ordres { pub poser: bool, pub enlever: bool, pub sorte_suivante: bool, pub exporter: bool, pub orbite: Vec2, pub curseur: Option<(i32, i32, i32)>, pub message: Option<String> }

impl Mains {
    /// une image : `ici` = le curseur du jeu, `quart` = l'orientation de la caméra (en quarts de tour, comme le clavier)
    pub fn image(&mut self, ici: (i32, i32, i32), quart: i32) -> Ordres {
        let mut o = Ordres::default();
        let e = self.dernier.lock().ok().and_then(|g| g.clone()).filter(|(_, t)| t.elapsed().as_millis() < 400).map(|x| x.0).filter(|e| !e.pose.is_empty());
        let Some(e) = e else {
            if self.ancre.take().is_some() { o.message = Some("✋ la main est partie".into()); }
            self.pose.clear(); self.depuis = 0; self.case = None; self.avant = None; return o;
        };
        if self.ancre.is_none() { self.ancre = Some((ici, (e.u, e.v, e.prof))); o.message = Some("✋ la main : pincer pose · poing enlève · V la sorte · ouverte tourne · pouce exporte".into()); }
        let (a, h) = self.ancre.unwrap();
        if e.pose == self.pose { self.depuis += 1; } else { self.pose = e.pose.clone(); self.depuis = 1; self.case = None; self.avant = None; }
        // le curseur : 16 cases pour toute la largeur de l'image, 10 en hauteur, 8 en profondeur ; tourné comme la caméra
        if e.pose != "OUVERTE" {
            let d = IVec3::new(((e.u - h.0) * 16.0).round() as i32, ((h.1 - e.v) * 10.0).round() as i32, ((e.prof - h.2) * 8.0).round() as i32);   /* la main plus proche : le curseur vient vers soi */
            let dm = match quart.rem_euclid(4) { 0 => d, 1 => IVec3::new(d.z, d.y, -d.x), 2 => IVec3::new(-d.x, d.y, -d.z), _ => IVec3::new(-d.z, d.y, d.x) };
            o.curseur = Some((a.0 + dm.x, (a.1 + dm.y).max(0), a.2 + dm.z));
        }
        let c = o.curseur.unwrap_or(ici);
        self.curseur = c;
        let stable = self.depuis >= 3;
        match e.pose.as_str() {
            // le pinceau et la gomme : une fois à chaque case nouvelle tant que la pose tient
            "PINCE" if stable && self.case != Some(c) => { o.poser = true; self.case = Some(c); }
            "POING" if stable && self.case != Some(c) => { o.enlever = true; self.case = Some(c); }
            "DEUX" if self.depuis == 3 => o.sorte_suivante = true,
            "POUCE" if self.depuis == 6 => o.exporter = true,
            "OUVERTE" => { if let Some((u0, v0)) = self.avant { o.orbite = Vec2::new((e.u - u0) * 6.0, (e.v - v0) * 3.0); } self.avant = Some((e.u, e.v)); }
            _ => {}
        }
        o
    }
}

impl Mains {
    /// le xion tenu en main : la caméra suit sa rotation (depuis le moment où il a commencé à parler) ; rend (lacet, tangage) de l'orbite
    pub fn gyro_orbite(&mut self, lacet: f32, tangage: f32) -> Option<(f32, f32)> {
        let g = self.gyro.lock().ok().and_then(|x| *x).filter(|(_, t)| t.elapsed().as_millis() < 1000).map(|x| x.0);
        let Some(v) = g else { self.gyro_ref = None; return None };
        let (l0, t0, v0) = *self.gyro_ref.get_or_insert((lacet, tangage, v));
        Some((l0 - (v[2] - v0[2]).to_radians(), (t0 + (v[1] - v0[1]).to_radians()).clamp(0.15, 1.45)))
    }
    pub fn etat(&self) -> Option<Etat> { self.dernier.lock().ok().and_then(|g| g.clone()).filter(|(_, t)| t.elapsed().as_millis() < 400).map(|x| x.0) }
}

/// les os de la main : le squelette des mains virtuelles
const OS: [(usize, usize); 21] = [(0, 1), (1, 2), (2, 3), (3, 4), (0, 5), (5, 6), (6, 7), (7, 8), (5, 9), (9, 10), (10, 11), (11, 12), (9, 13), (13, 14), (14, 15), (15, 16), (13, 17), (17, 18), (18, 19), (19, 20), (0, 17)];

/// (10.12, RS-7 « contrôler le jeu avec les mains, comme des mains virtuelles ») : ta main dans la scène, le bout de l'index sur le curseur,
/// orientée comme la caméra (droite, haut, profondeur) ; blanche quand tu pinces
pub fn dessiner(mut g: Gizmos, mains: Res<Mains>, cams: Query<&Transform, (With<Camera3d>, Without<crate::portail::Secondaire>)>) {
    let Some(e) = mains.etat() else { return };
    if e.points.len() != 21 { return; }
    let Ok(cam) = cams.single() else { return };
    let (droite, haut, avant) = (cam.right().as_vec3(), cam.up().as_vec3(), cam.forward().as_vec3());
    let c = Vec3::new(mains.curseur.0 as f32, mains.curseur.1 as f32, mains.curseur.2 as f32);
    let i8 = e.points[8]; let s = 14.0;
    let monde = |q: [f32; 3]| c + droite * (q[0] - i8[0]) * s + haut * (i8[1] - q[1]) * s - avant * (q[2] - i8[2]) * s;
    let couleur = if e.pose == "PINCE" { Color::srgb(1.0, 1.0, 1.0) } else { Color::srgb(1.0, 0.16, 0.78) };
    for (a, b) in OS { g.line(monde(e.points[a]), monde(e.points[b]), couleur); }
    for q in &e.points { g.sphere(Isometry3d::from_translation(monde(*q)), 0.07, couleur); }
}

/// (10.12, RS-7 « pas que les mains : la tête, le visage, le corps, tout ; que Rosa puisse être notre copie dans le nexus ») : ton corps dans
/// la scène, debout sur la grille à côté du curseur, 4 cases par mètre (1,70 m = 7 bions) ; il bouge comme toi (en miroir, comme une glace)
const OS_CORPS: [(usize, usize); 35] = [(0, 1), (1, 2), (2, 3), (3, 7), (0, 4), (4, 5), (5, 6), (6, 8), (9, 10), (11, 12), (11, 13), (13, 15), (15, 17), (15, 19), (15, 21), (17, 19),
    (12, 14), (14, 16), (16, 18), (16, 20), (16, 22), (18, 20), (11, 23), (12, 24), (23, 24), (23, 25), (24, 26), (25, 27), (26, 28), (27, 29), (28, 30), (29, 31), (30, 32), (27, 31), (28, 32)];

pub fn dessiner_corps(mut g: Gizmos, mains: Res<Mains>) {
    let Some(e) = mains.dernier.lock().ok().and_then(|g| g.clone()).filter(|(_, t)| t.elapsed().as_millis() < 600).map(|x| x.0) else { return };
    if e.corps.len() != 33 { return; }
    let s = 4.0;
    // les pieds sur la grille (le sol est à -0,5) : le point visible le plus bas
    let bas = e.corps.iter().filter(|q| q[3] > 0.5).map(|q| q[1]).fold(f32::MIN, f32::max);
    let bas = if bas == f32::MIN { 0.9 } else { bas };
    let c = Vec3::new(mains.curseur.0 as f32 - 5.0, -0.5 + bas * s, mains.curseur.2 as f32);
    let monde = |q: [f32; 4]| c + Vec3::new(q[0] * s, -q[1] * s, -q[2] * s);
    let os = Color::srgb(0.24, 0.94, 0.85); let tete = Color::srgb(1.0, 0.88, 0.4);
    for (a, b) in OS_CORPS { if e.corps[a][3] > 0.5 && e.corps[b][3] > 0.5 { g.line(monde(e.corps[a]), monde(e.corps[b]), if a <= 10 && b <= 10 { tete } else { os }); } }
    for (i, q) in e.corps.iter().enumerate() { if q[3] > 0.5 { g.sphere(Isometry3d::from_translation(monde(*q)), if i <= 10 { 0.06 } else { 0.1 }, if i <= 10 { tete } else { os }); } }
    // la tête : une sphère autour du visage, et son regard (une ligne qui part du nez, tournée du lacet)
    if e.corps[0][3] > 0.5 {
        let n = monde(e.corps[0]);
        let oreilles = (monde(e.corps[7]) + monde(e.corps[8])) / 2.0;
        let r = (monde(e.corps[7]) - monde(e.corps[8])).length().max(0.3) * 0.75;
        g.sphere(Isometry3d::from_translation(oreilles), r, tete);
        let lacet = e.tete.map(|t| t[0]).unwrap_or(0.0).to_radians();
        g.line(n, n + Vec3::new(lacet.sin(), 0.0, lacet.cos()) * 1.5, Color::srgba(1.0, 0.88, 0.4, 0.5));
    }
}
