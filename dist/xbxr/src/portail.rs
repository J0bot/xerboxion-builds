//! ◇ le mode portail (12.12.2026). RS-7 : « que l'écran ne fasse pas l'effet d'un écran, mais d'un portail : quand tu bouges la tête ou les
//! yeux, ce que tu vois change, comme par une fenêtre » ; « les 6 écrans, les hublots du vaisseau » ; « le plus important, c'est le mode
//! portail sur mes 6 écrans, c'est le premier truc que je veux voir aujourd'hui ».
//! La tête vue par la webcam (xb mains envoie `tete_img` : le nez dans l'image, l'écart des oreilles) donne la place des yeux dans la pièce,
//! en mètres. Chaque écran est une fenêtre plein écran sur son moniteur, avec sa propre caméra : la caméra se met aux yeux et sa projection
//! devient « hors axe » pour CET écran (la projection généralisée de Kooima : le frustum passe exactement par les quatre coins de l'écran,
//! où qu'il soit et quel que soit son angle). Tous les écrans montrent le même monde, chacun par son trou : des hublots.
//!
//! La pièce : l'origine au centre de l'écran principal (celui de la webcam), x à droite, y en haut, z vers toi, en mètres.
//! <xerboxion>/etat/ecrans.json : où est chaque écran (écrit tout seul au premier lancement, d'après la place des moniteurs sur le bureau :
//! côte à côte, tournés de 30° vers toi ; corrige les nombres à la main, puis relance) :
//!   { "webcam": [0, 0.16, 0], "champ": 70,
//!     "ecrans": [ { "nom": "centre", "machine": "SILENTBEAST", "moniteur": "\\.\DISPLAY1", "largeur": 0.53, "hauteur": 0.30,
//!                   "centre": [0, 0, 0], "lacet": 0, "tangage": 0 }, … ] }
//!   lacet : tourné autour de la verticale (degrés ; l'écran de droite, tourné vers toi : négatif) ; tangage : penché (degrés).
//! Plusieurs ordinateurs (l'ordion) : chacun ouvre SES écrans (« machine ») ; celui qui a la webcam diffuse les yeux en UDP 8757 (le
//! réseau local, et XBXR_PAIRS=ip,ip) ; les autres s'en servent. Tous partagent la même pièce : décris les écrans de l'autre ordinateur
//! dans le même repère.
//!   XBXR_PORTAIL=1 (xb jeu --portail) · XBXR_ECRAN=0.53x0.30 (la taille d'un écran par défaut, en mètres) · XBXR_CHAMP=70 (la webcam)
use bevy::camera::{CameraProjection, RenderTarget, SubCameraView};
use bevy::math::Vec3A;
use bevy::prelude::*;
use bevy::window::{Monitor, MonitorSelection, PrimaryMonitor, PrimaryWindow, WindowMode, WindowRef};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct HorsAxe { pub gauche: f32, pub droite: f32, pub bas: f32, pub haut: f32, pub pres: f32, pub loin: f32 }

impl Default for HorsAxe { fn default() -> Self { HorsAxe { gauche: -0.05, droite: 0.05, bas: -0.03, haut: 0.03, pres: 0.1, loin: 1000.0 } } }

impl CameraProjection for HorsAxe {
    fn get_clip_from_view(&self) -> Mat4 {
        // la perspective infinie à profondeur inversée de Bevy, mais avec un frustum décalé (gauche ≠ -droite)
        let (l, r, b, t, n) = (self.gauche, self.droite, self.bas, self.haut, self.pres);
        Mat4::from_cols(Vec4::new(2.0 * n / (r - l), 0.0, 0.0, 0.0), Vec4::new(0.0, 2.0 * n / (t - b), 0.0, 0.0), Vec4::new((r + l) / (r - l), (t + b) / (t - b), 0.0, -1.0), Vec4::new(0.0, 0.0, n, 0.0))
    }
    fn get_clip_from_view_for_sub(&self, _sub: &SubCameraView) -> Mat4 { self.get_clip_from_view() }
    fn update(&mut self, _w: f32, _h: f32) {}
    fn far(&self) -> f32 { self.loin }
    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        let k = |z: f32| z.abs() / self.pres;
        let (a, b) = (k(z_near), k(z_far));
        [
            Vec3A::new(self.droite * a, self.bas * a, z_near), Vec3A::new(self.droite * a, self.haut * a, z_near), Vec3A::new(self.gauche * a, self.haut * a, z_near), Vec3A::new(self.gauche * a, self.bas * a, z_near),
            Vec3A::new(self.droite * b, self.bas * b, z_far), Vec3A::new(self.droite * b, self.haut * b, z_far), Vec3A::new(self.gauche * b, self.haut * b, z_far), Vec3A::new(self.gauche * b, self.bas * b, z_far),
        ]
    }
}

pub fn actif() -> bool { std::env::var("XBXR_PORTAIL").map(|v| !v.is_empty() && v != "0").unwrap_or(false) }

fn taille_defaut() -> (f32, f32) {
    std::env::var("XBXR_ECRAN").ok().and_then(|s| { let (a, b) = s.split_once('x')?; Some((a.trim().parse().ok()?, b.trim().parse().ok()?)) }).unwrap_or((0.53, 0.30))
}

fn ici() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty()).unwrap_or_else(|| "machine".into())
}

fn fichier() -> std::path::PathBuf {
    std::env::var("XERBOXION_HOME").map(std::path::PathBuf::from).unwrap_or_else(|_| {
        std::path::PathBuf::from(std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".into())).join("xerboxion")
    }).join("etat").join("ecrans.json")
}

/// un écran de la pièce
#[derive(Clone, Debug)]
pub struct Ecran { pub nom: String, pub machine: Option<String>, pub moniteur: Option<String>, pub largeur: f32, pub hauteur: f32, pub centre: Vec3, pub lacet: f32, pub tangage: f32 }

impl Ecran {
    /// (à droite, en haut, vers toi) : les axes de l'écran dans la pièce
    pub fn axes(&self) -> (Vec3, Vec3, Vec3) {
        let r = Quat::from_rotation_y(self.lacet.to_radians()) * Quat::from_rotation_x(self.tangage.to_radians());
        (r * Vec3::X, r * Vec3::Y, r * Vec3::Z)
    }
    fn json(&self) -> serde_json::Value {
        let r = |x: f32| (x * 1000.0).round() / 1000.0;
        serde_json::json!({ "nom": self.nom, "machine": self.machine, "moniteur": self.moniteur, "largeur": r(self.largeur), "hauteur": r(self.hauteur),
            "centre": [r(self.centre.x), r(self.centre.y), r(self.centre.z)], "lacet": r(self.lacet), "tangage": r(self.tangage) })
    }
    fn de(j: &serde_json::Value) -> Option<Ecran> {
        let f = |v: &serde_json::Value| v.as_f64().map(|x| x as f32);
        let c = j["centre"].as_array()?;
        Some(Ecran { nom: j["nom"].as_str().unwrap_or("écran").into(), machine: j["machine"].as_str().map(String::from), moniteur: j["moniteur"].as_str().map(String::from),
            largeur: f(&j["largeur"])?, hauteur: f(&j["hauteur"])?, centre: Vec3::new(f(c.first()?)?, f(c.get(1)?)?, f(c.get(2)?)?),
            lacet: f(&j["lacet"]).unwrap_or(0.0), tangage: f(&j["tangage"]).unwrap_or(0.0) })
    }
}

/// la projection généralisée (Kooima, 2008) : les yeux `e` regardent par l'écran `s` ; rend l'orientation de la caméra et son frustum au
/// plan `n` (tout en mètres de la pièce)
pub fn projeter(e: Vec3, s: &Ecran, n: f32) -> (Quat, HorsAxe) {
    let (vr, vu, vn) = s.axes();
    let (dl, dh) = (vr * s.largeur / 2.0, vu * s.hauteur / 2.0);
    let (pa, pb, pc) = (s.centre - dl - dh, s.centre + dl - dh, s.centre - dl + dh);
    let (va, vb, vc) = (pa - e, pb - e, pc - e);
    // la distance des yeux au plan de l'écran (derrière l'écran : on la garde positive, l'image reste lisible)
    let d = (-va.dot(vn)).max(0.02);
    let k = n / d;
    (Quat::from_mat3(&Mat3::from_cols(vr, vu, vn)), HorsAxe { gauche: vr.dot(va) * k, droite: vr.dot(vb) * k, bas: vu.dot(va) * k, haut: vu.dot(vc) * k, pres: n, loin: 2000.0 })
}

/// la pièce : les écrans (tous, de toutes les machines), la webcam
#[derive(Resource)]
pub struct Piece { pub ecrans: Vec<Ecran>, pub webcam: Vec3, pub champ: f32, /** (12.12, RS-7 « je suis debout, je fais 1 m 80, et j'ai
    l'impression d'être à ras le sol ») le sol, en mètres sous le centre de l'écran principal (debout : 1,25 ; assis : 1,0) */ pub sol: f32, pub pret: bool, essais: u32 }

impl Default for Piece {
    fn default() -> Self {
        let (l, h) = taille_defaut();
        let seul = Ecran { nom: "centre".into(), machine: None, moniteur: None, largeur: l, hauteur: h, centre: Vec3::ZERO, lacet: 0.0, tangage: 0.0 };
        Piece { ecrans: vec![seul], webcam: Vec3::new(0.0, h / 2.0 + 0.01, 0.0), champ: std::env::var("XBXR_CHAMP").ok().and_then(|s| s.parse().ok()).unwrap_or(70.0), sol: 1.25, pret: false, essais: 0 }
    }
}

/// une caméra de hublot : l'écran n° i de la pièce
#[derive(Component)]
pub struct Hublot(pub usize);
/// les caméras ajoutées pour les autres écrans (les systèmes qui suivent la caméra principale les ignorent)
#[derive(Component)]
pub struct Secondaire;

/// la disposition devinée : la place des moniteurs sur le bureau de l'ordinateur → côte à côte dans la pièce, chacun tourné de 30° vers
/// toi par cran (un arc), ceux du dessus penchés vers toi ; l'écran principal au centre
fn deviner(mons: &[(Entity, Monitor, bool)], machine: &str) -> (Vec<Ecran>, Vec3) {
    let (l0, _) = taille_defaut();
    let p = mons.iter().position(|m| m.2).unwrap_or(0);
    let pm = &mons[p].1;
    let (pw, ph) = (pm.physical_width.max(1) as f32, pm.physical_height.max(1) as f32);
    let pc = Vec2::new(pm.physical_position.x as f32 + pw / 2.0, pm.physical_position.y as f32 + ph / 2.0);
    let rayon = 3.0f32;   // l'arc : 10° par écran environ pour un 24 pouces (les photos du 12.12 : les écrans de côté à peine tournés)
    let alpha = 2.0 * ((l0 / 2.0) / rayon).atan();
    let beta = 2.0 * ((l0 * ph / pw / 2.0) / rayon).atan();
    let mut v = vec![];
    for (i, (_, m, _)) in mons.iter().enumerate() {
        let (w, h) = (m.physical_width as f32, m.physical_height as f32);
        let c = Vec2::new(m.physical_position.x as f32 + w / 2.0, m.physical_position.y as f32 + h / 2.0);
        let (dx, dy) = ((c.x - pc.x) / pw, (c.y - pc.y) / ph);
        let (lacet, tangage) = (-dx * alpha, -dy * beta);
        let r = Quat::from_rotation_y(lacet) * Quat::from_rotation_x(tangage);
        let centre = Vec3::new(0.0, 0.0, rayon) + r * Vec3::new(0.0, 0.0, -rayon);
        let nom = if i == p { "centre".to_string() } else { format!("{}{}", if dx > 0.3 { "droite" } else if dx < -0.3 { "gauche" } else { "" }, if dy < -0.3 { "-haut" } else if dy > 0.3 { "-bas" } else { "" }).trim_start_matches('-').to_string() };
        v.push(Ecran { nom: if nom.is_empty() { format!("écran-{i}") } else { nom }, machine: Some(machine.into()), moniteur: m.name.clone(),
            largeur: l0 * w / pw, hauteur: l0 * h / pw, centre, lacet: lacet.to_degrees(), tangage: tangage.to_degrees() });
    }
    (v, Vec3::new(0.0, l0 * ph / pw / 2.0 + 0.01, 0.0))
}

/// ouvre une fenêtre plein écran par écran de CETTE machine, chacune avec sa caméra (le premier : la fenêtre principale)
#[allow(clippy::type_complexity)]
pub fn ouvrir(
    mut commands: Commands, mut piece: ResMut<Piece>,
    moniteurs: Query<(Entity, &Monitor, Has<PrimaryMonitor>)>,
    mut principale: Query<&mut Window, With<PrimaryWindow>>,
    cam0: Query<Entity, (With<Camera3d>, Without<Secondaire>)>,
) {
    if !actif() || piece.pret { return; }
    let mut mons: Vec<(Entity, Monitor, bool)> = moniteurs.iter().map(|(e, m, p)| (e, m.clone(), p)).collect();
    if mons.is_empty() { piece.essais += 1; if piece.essais > 300 { piece.pret = true; } return; }
    mons.sort_by_key(|m| (m.1.physical_position.x, m.1.physical_position.y));
    let machine = ici();
    // la pièce : le fichier, sinon devinée (et écrite, pour qu'on la corrige)
    let lu = std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let mut ecrans: Vec<Ecran> = lu.as_ref().and_then(|j| j["ecrans"].as_array()).map(|a| a.iter().filter_map(Ecran::de).collect()).unwrap_or_default();
    if let Some(j) = &lu {
        if let Some(w) = j["webcam"].as_array() { if w.len() == 3 { piece.webcam = Vec3::new(w[0].as_f64().unwrap_or(0.0) as f32, w[1].as_f64().unwrap_or(0.0) as f32, w[2].as_f64().unwrap_or(0.0) as f32); } }
        if let Some(c) = j["champ"].as_f64() { piece.champ = c as f32; }
        if let Some(c) = j["sol"].as_f64() { piece.sol = c as f32; }
    }
    // (12.12) la v1 devinait 30° par écran : un fichier sans "v" est redeviné (la webcam et le champ sont gardés)
    if lu.as_ref().map(|j| j["v"].is_null()).unwrap_or(false) { ecrans.clear(); }
    let a_moi = |e: &Ecran| e.machine.as_deref().map(|m| m.eq_ignore_ascii_case(&machine)).unwrap_or(true);
    if !ecrans.iter().any(a_moi) {
        let (devines, webcam) = deviner(&mons, &machine);
        if ecrans.is_empty() { piece.webcam = webcam; }
        ecrans.extend(devines);
        let j = serde_json::json!({ "v": 2, "webcam": [piece.webcam.x, piece.webcam.y, piece.webcam.z], "champ": piece.champ, "sol": piece.sol, "ecrans": ecrans.iter().map(|e| e.json()).collect::<Vec<_>>() });
        if let Some(d) = fichier().parent() { let _ = std::fs::create_dir_all(d); }
        let _ = std::fs::write(fichier(), serde_json::to_string_pretty(&j).unwrap_or_default());
        info!("◇ portail : {} écrans devinés, écrits dans {} (corrige les nombres, puis relance)", mons.len(), fichier().display());
    }
    // chaque écran de cette machine → son moniteur (par son nom, sinon dans l'ordre de gauche à droite)
    let mut libres: Vec<usize> = (0..mons.len()).collect();
    let mut premier = true;
    for (i, e) in ecrans.iter().enumerate().filter(|(_, e)| a_moi(e)) {
        let k = e.moniteur.as_ref().and_then(|n| libres.iter().position(|&x| mons[x].1.name.as_deref() == Some(n.as_str())))
            .or(if libres.is_empty() { None } else { Some(0) });
        let Some(k) = k else { warn!("◇ portail : plus de moniteur libre pour l'écran {}", e.nom); continue };
        let m = mons[libres.remove(k)].0;
        let mode = if std::env::var("XBXR_FENETRE").is_ok() { WindowMode::Windowed } else { WindowMode::BorderlessFullscreen(MonitorSelection::Entity(m)) };
        if premier {
            premier = false;
            if let Ok(mut w) = principale.single_mut() { w.mode = mode; w.title = format!("Xerboxion ◇ {}", e.nom); }
            if let Ok(c) = cam0.single() { commands.entity(c).insert(Hublot(i)); }
        } else {
            let w = commands.spawn(Window { title: format!("Xerboxion ◇ {}", e.nom), mode, decorations: false, ..default() }).id();
            commands.spawn((Camera3d::default(), RenderTarget::Window(WindowRef::Entity(w)), Hublot(i), Secondaire, Transform::default()));
        }
    }
    piece.ecrans = ecrans;
    piece.pret = true;
}

/// les yeux dans la pièce, en mètres, lissés ; `t` : quand ils ont été vus (ici ou par une autre machine)
#[derive(Resource, Default)]
pub struct Yeux { pub p: Option<Vec3>, pub t: Option<Instant>, envoi: Option<Instant>, filtre: [UnEuro; 3] }

/// (12.12, RS-7 « ça marche mais c'est junky ») : le filtre One Euro (Casiez, Roussel, Vogel 2012), le standard des écrans à suivi de
/// tête : une coupure basse quand la tête est immobile (plus de tremblement), qui monte avec la vitesse (pas de retard quand elle bouge)
#[derive(Default, Clone, Copy)]
pub struct UnEuro { x: Option<f32>, dx: f32, t: Option<Instant> }
impl UnEuro {
    fn alpha(coupure: f32, dt: f32) -> f32 { let tau = 1.0 / (2.0 * std::f32::consts::PI * coupure); 1.0 / (1.0 + tau / dt) }
    pub fn filtrer(&mut self, v: f32, coupure_min: f32, beta: f32) -> f32 {
        let now = Instant::now();
        let (Some(x), Some(t)) = (self.x, self.t) else { self.x = Some(v); self.t = Some(now); return v };
        let dt = now.duration_since(t).as_secs_f32().clamp(1e-3, 0.5);
        self.dx += Self::alpha(1.0, dt) * ((v - x) / dt - self.dx);
        let y = x + Self::alpha(coupure_min + beta * self.dx.abs(), dt) * (v - x);
        self.x = Some(y); self.t = Some(now);
        y
    }
}

/// les yeux reçus d'une autre machine de l'ordion (UDP 8757)
fn distants() -> &'static Arc<Mutex<Option<(Vec3, Instant)>>> {
    static D: OnceLock<Arc<Mutex<Option<(Vec3, Instant)>>>> = OnceLock::new();
    D.get_or_init(|| {
        let a = Arc::new(Mutex::new(None));
        let b = a.clone();
        std::thread::spawn(move || {
            let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:8757") else { return };
            let moi = ici();
            let mut buf = [0u8; 512];
            while let Ok(n) = s.recv(&mut buf) {
                let Ok(j) = serde_json::from_slice::<serde_json::Value>(&buf[..n]) else { continue };
                if j["de"].as_str() == Some(moi.as_str()) { continue; }
                let Some(y) = j["yeux"].as_array().filter(|a| a.len() == 3) else { continue };
                let f = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0) as f32;
                if let Ok(mut g) = b.lock() { *g = Some((Vec3::new(f(&y[0]), f(&y[1]), f(&y[2])), Instant::now())); }
            }
        });
        a
    })
}

fn diffuser(p: Vec3) {
    static S: OnceLock<Option<std::net::UdpSocket>> = OnceLock::new();
    let Some(s) = S.get_or_init(|| { let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?; s.set_broadcast(true).ok()?; Some(s) }) else { return };
    let m = serde_json::json!({ "yeux": [p.x, p.y, p.z], "de": ici() }).to_string();
    let _ = s.send_to(m.as_bytes(), "255.255.255.255:8757");
    for pair in std::env::var("XBXR_PAIRS").unwrap_or_default().split(',').map(str::trim).filter(|x| !x.is_empty()) {
        let _ = s.send_to(m.as_bytes(), if pair.contains(':') { pair.to_string() } else { format!("{pair}:8757") });
    }
}

/// où est la pièce dans le monde du jeu : la place de l'écran principal, et combien de mètres du jeu pour un mètre réel
const CENTRE_Z: f32 = 6.0;
/// (12.12) 1 : un mètre réel = un mètre du jeu, l'effet de fenêtre (4 amplifiait chaque tremblement par 4) ; XBXR_ECHELLE pour essayer
fn echelle() -> f32 { std::env::var("XBXR_ECHELLE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0) }

#[allow(clippy::type_complexity)]
pub fn camera(mains: Res<crate::mains::Mains>, piece: Res<Piece>, mut yeux: ResMut<Yeux>, mut cams: Query<(&mut Transform, &mut Projection, Option<&Hublot>), With<Camera3d>>) {
    if !actif() { return; }
    let _ = distants();
    // la tête vue par la webcam d'ici → les yeux dans la pièce (la webcam regarde vers toi, le long de +z)
    let mut vu_ici = false;
    if let Some(t) = mains.etat().and_then(|e| e.tete_img) {
        let large = 2.0 * (piece.champ.to_radians() / 2.0).tan();
        if t[2] > 0.01 {
            let d: f32 = (0.15 / (t[2] * large)).clamp(0.2, 3.0);     // l'écart des oreilles (15 cm) dit la distance
            let cible = piece.webcam + Vec3::new((t[0] - 0.5) * large * d, -(t[1] - 0.5) * large * t[3] * d, d);
            // x et y : coupure 1 Hz ; la distance (l'écart des oreilles, bruité) : 0,3 Hz
            let f = &mut yeux.filtre;
            let p = Vec3::new(f[0].filtrer(cible.x, 1.0, 0.8), f[1].filtrer(cible.y, 1.0, 0.8), f[2].filtrer(cible.z, 0.3, 0.4));
            yeux.p = Some(p);
            yeux.t = Some(Instant::now());
            vu_ici = true;
            // les autres machines de l'ordion s'en servent (60 fois par seconde au plus)
            if yeux.envoi.map(|x| x.elapsed().as_millis() >= 16).unwrap_or(true) { diffuser(yeux.p.unwrap_or(cible)); yeux.envoi = Some(Instant::now()); }
        }
    }
    if !vu_ici {
        if let Some((p, t)) = distants().lock().ok().and_then(|g| *g) {
            if t.elapsed().as_millis() < 500 { yeux.p = Some(match yeux.p { Some(a) => a.lerp(p, 0.5), None => p }); yeux.t = Some(t); }
        }
    }
    let e = yeux.p.unwrap_or(Vec3::new(0.0, 0.0, 0.6));
    let pres = 0.05;
    let ech = echelle();
    // le centre de l'écran principal est à « sol » mètres au-dessus du sol du jeu (y = 0)
    let centre = Vec3::new(0.0, piece.sol * ech, CENTRE_Z);
    for (mut tr, mut p, h) in cams.iter_mut() {
        let Some(s) = piece.ecrans.get(h.map(|h| h.0).unwrap_or(0)) else { continue };
        let (rot, proj) = projeter(e, s, pres);
        tr.translation = centre + e * ech;
        tr.rotation = rot;
        *p = Projection::custom(HorsAxe { pres: proj.pres * ech, gauche: proj.gauche * ech, droite: proj.droite * ech, bas: proj.bas * ech, haut: proj.haut * ech, loin: proj.loin });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ecran(centre: Vec3, lacet: f32) -> Ecran { Ecran { nom: "t".into(), machine: None, moniteur: None, largeur: 0.5, hauteur: 0.3, centre, lacet, tangage: 0.0 } }

    #[test]
    fn de_face_comme_avant() {
        // un seul écran au centre, les yeux à 60 cm devant, décalés : la v0 (un écran) donnait exactement ça
        let e = Vec3::new(0.1, -0.05, 0.6);
        let (q, h) = projeter(e, &ecran(Vec3::ZERO, 0.0), 0.05);
        let k = 0.05 / 0.6;
        assert!(q.abs_diff_eq(Quat::IDENTITY, 1e-6));
        assert!((h.gauche - (-0.25 - 0.1) * k).abs() < 1e-6 && (h.droite - (0.25 - 0.1) * k).abs() < 1e-6);
        assert!((h.bas - (-0.15 + 0.05) * k).abs() < 1e-6 && (h.haut - (0.15 + 0.05) * k).abs() < 1e-6);
    }

    #[test]
    fn les_coins_tombent_sur_les_bords() {
        // un écran tourné de 30° : chaque coin, vu des yeux, doit tomber exactement sur le bord du frustum (x = ±1, y = ±1 en clip)
        let s = ecran(Vec3::new(0.6, 0.1, 0.2), -30.0);
        let e = Vec3::new(-0.05, 0.08, 0.7);
        let (q, h) = projeter(e, &s, 0.05);
        let vue = Mat4::from_rotation_translation(q, e).inverse();
        let clip = h.get_clip_from_view() * vue;
        let (vr, vu, _) = s.axes();
        for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let coin = s.centre + vr * sx * s.largeur / 2.0 + vu * sy * s.hauteur / 2.0;
            let c = clip * coin.extend(1.0);
            let (x, y) = (c.x / c.w, c.y / c.w);
            assert!((x - sx).abs() < 1e-4 && (y - sy).abs() < 1e-4, "coin ({sx},{sy}) → ({x},{y})");
        }
    }

    #[test]
    fn l_ecran_de_droite_se_tourne_vers_toi() {
        // l'écran de droite (lacet négatif) : sa normale pointe vers la gauche, vers la place des yeux
        let (_, _, n) = ecran(Vec3::new(0.5, 0.0, 0.13), -30.0).axes();
        assert!(n.x < -0.4 && n.z > 0.8);
    }
}
