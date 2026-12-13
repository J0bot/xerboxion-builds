//! ∞ le monde : un open world infini en 3D, à la Minecraft, généré par l'univers de Higgs (xbxr::univers) en morceaux de 32 × 32 × 32
//! blocs (xbxr::morceau), chargés autour du joueur et déchargés loin de lui. Un mode à côté de la survie (l'écran de départ, ∞ monde) :
//! la survie, ses parties et ses bions restent tels quels.
//!
//! Le joueur est un bion (un cube aux six faces glyphes), vu à la troisième personne ; il marche, saute, nage ; la gravité est celle de
//! l'univers. Dans Lumière (h = 0) il n'y a pas de sol ni de gravité : il file à vitesse fixe, sans pouvoir s'arrêter, et ne fait que
//! tourner. L'origine flotte : quand le joueur s'éloigne, le monde est recentré sur lui (la précision des f32 du rendu) ; la physique,
//! elle, compte en f64 dans les coordonnées du monde.
//!
//! Le cocon : changer d'univers (un code au hasard, ou saisi : une lettre + 3 chiffres) régénère tout.
//! v0 : pas de modification des blocs, donc rien à sauver (plus tard : les modifications du joueur, en tsoins).

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::DVec3;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{futures::check_ready, AsyncComputeTaskPool, Task};
use bevy_egui::{egui, EguiContexts};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::Arc;
use xbxr::morceau::{cle_de, Maillage, Maillages, Morceau, TAILLE};
use xbxr::univers::{Bloc, Regime, Univers, GRAVITE_NOUS};

use crate::{dire, hasard, t, Etat, Geste, Glyphe, Rendu, Sorte, Touches, TEAL};

/// les morceaux chargés autour du joueur : un disque de ce rayon (en morceaux) ...
const RAYON: i64 = 5;
/// ... sur cette hauteur, au-dessus et en dessous
const HAUTEUR: i64 = 2;
/// les morceaux en cours de génération, au plus
const EN_VOL_MAX: usize = 12;
/// l'origine flottante : recentrer quand le joueur s'en éloigne de plus de tant de blocs
const RECENTRER: f64 = 256.0;
/// le demi-côté du joueur (un bion de 0,8 bloc)
const DEMI: f64 = 0.4;
const FOND: Color = Color::srgb(0.024, 0.024, 0.043);

/// tout ce qui appartient au monde (despawné quand on en sort ou qu'on change d'univers)
#[derive(Component)]
pub struct DuMonde;

#[derive(Component)]
pub struct Joueur;

/// un maillage de morceau, avec le coin du morceau dans le monde (pour le recentrage)
#[derive(Component)]
pub struct MorceauVu([i64; 3]);

#[derive(Resource)]
pub struct InfiniRendu { opaque: Handle<StandardMaterial>, translucide: Handle<StandardMaterial> }

struct Pret { entites: Vec<Entity>, morceau: Arc<Morceau> }

#[derive(Resource)]
pub struct Infini {
    pub univers: Arc<Univers>,
    /// l'origine du rendu, en blocs (un multiple de 32)
    origine: [i64; 3],
    /// les pieds du joueur, dans le monde
    pos: DVec3,
    vit: DVec3,
    au_sol: bool,
    /// la direction du vol dans Lumière (toujours de longueur 1)
    cap: DVec3,
    prets: HashMap<[i64; 3], Pret>,
    en_cours: HashMap<[i64; 3], Task<(Morceau, Maillages)>>,
    joueur: Option<Entity>,
    /// le cocon ouvert : le code en train d'être saisi
    pub cocon: Option<String>,
    quitter: bool,
    /* les intentions de la frame (les entrées) */
    voulu: Vec2,
    vertical: f32,
    saut: bool,
    /* la caméra orbitale */
    lacet: f32,
    tangage: f32,
    distance: f32,
    cible: DVec3,
}

impl Infini {
    fn nouveau(u: Univers) -> Infini {
        let p = u.point_de_depart();
        let pos = DVec3::new(p[0], p[1], p[2]);
        Infini {
            origine: origine_pour(pos), pos, vit: DVec3::ZERO, au_sol: false, cap: DVec3::NEG_Z,
            prets: HashMap::new(), en_cours: HashMap::new(), joueur: None, cocon: None, quitter: false,
            voulu: Vec2::ZERO, vertical: 0.0, saut: false, lacet: 0.6, tangage: 0.45, distance: 9.0, cible: pos,
            univers: Arc::new(u),
        }
    }

    /// le bloc du monde en (x, y, z) : le morceau chargé s'il l'est, sinon l'univers lui-même (déterministe : c'est le même bloc)
    fn bloc(&self, x: i64, y: i64, z: i64) -> Bloc {
        match self.prets.get(&cle_de(x, y, z)) { Some(p) => p.morceau.bloc(x, y, z), None => self.univers.bloc(x, y, z) }
    }

    /// la boîte du joueur aux pieds `p` touche-t-elle un bloc solide ?
    fn heurte(&self, p: DVec3) -> bool {
        let e = 1e-6;
        let (x0, x1) = ((p.x - DEMI + e).floor() as i64, (p.x + DEMI - e).floor() as i64);
        let (y0, y1) = ((p.y + e).floor() as i64, (p.y + 2.0 * DEMI - e).floor() as i64);
        let (z0, z1) = ((p.z - DEMI + e).floor() as i64, (p.z + DEMI - e).floor() as i64);
        for x in x0..=x1 { for y in y0..=y1 { for z in z0..=z1 { if self.bloc(x, y, z).solide() { return true; } } } }
        false
    }

    /// avancer de `d` sur un axe ; collé contre le bloc s'il y en a un (vrai : on a touché)
    fn bouger(&mut self, axe: usize, d: f64) -> bool {
        if d == 0.0 { return false; }
        let mut p = self.pos;
        p[axe] += d;
        if !self.heurte(p) { self.pos = p; return false; }
        let (bas, haut) = if axe == 1 { (0.0, 2.0 * DEMI) } else { (DEMI, DEMI) };
        if d > 0.0 { p[axe] = (p[axe] + haut).floor() - haut - 1e-4; } else { p[axe] = (p[axe] - bas).floor() + 1.0 + bas + 1e-4; }
        if !self.heurte(p) { self.pos = p; }
        true
    }

    /// changer d'univers : tout est régénéré ; le joueur repart du point de départ du nouveau
    fn changer(&mut self, commands: &mut Commands, u: Univers) {
        for (_, p) in self.prets.drain() { for e in p.entites { commands.entity(e).despawn(); } }
        self.en_cours.clear();
        let p = u.point_de_depart();
        self.pos = DVec3::new(p[0], p[1], p[2]);
        self.vit = DVec3::ZERO;
        self.cible = self.pos;
        self.origine = origine_pour(self.pos);
        self.univers = Arc::new(u);
    }
}

fn origine_pour(p: DVec3) -> [i64; 3] {
    let c = cle_de(p.x.floor() as i64, p.y.floor() as i64, p.z.floor() as i64);
    [c[0] * TAILLE, c[1] * TAILLE, c[2] * TAILLE]
}

fn relatif(coin: [i64; 3], o: [i64; 3]) -> Vec3 { Vec3::new((coin[0] - o[0]) as f32, (coin[1] - o[1]) as f32, (coin[2] - o[2]) as f32) }

fn rendu_de(p: DVec3, o: [i64; 3]) -> Vec3 { Vec3::new((p.x - o[0] as f64) as f32, (p.y - o[1] as f64) as f32, (p.z - o[2] as f64) as f32) }

/// la virgule française, deux décimales (trois sous 0,1)
pub fn nombre(h: f64) -> String {
    if h == 0.0 { "0".into() } else if h < 0.1 { format!("{:.3}", h).replace('.', ",") } else { format!("{:.2}", h).replace('.', ",") }
}

/* ------------------------------------------------------------------ entrer, sortir */

/// entrer dans le monde, dans l'univers `code` (notre univers si le code ne se lit pas)
pub fn entrer(commands: &mut Commands, etat: &mut Etat, code: &str) {
    let u = Univers::depuis_code(code).unwrap_or_else(|_| Univers::nous());
    let texte = format!("∞ {} · h {} · {} {}", u.code, nombre(u.h), u.regime.signe(), u.regime.nom());
    commands.insert_resource(Infini::nouveau(u));
    etat.monde = true;
    etat.menu = false;
    etat.console = false;
    etat.attente = 0.25;
    dire(etat, texte, 3.0);
}

/* ------------------------------------------------------------------ la texture chill-tekk : une face sombre, son contour pâle, un
   second contour emboîté ; répétée à chaque bloc (les uv sont en blocs), avec ses mipmaps (les traits fins ne scintillent pas au loin) */

fn texture_bloc() -> Image {
    const N: usize = 32;
    let mut niveaux: Vec<Vec<u8>> = Vec::new();
    let mut base = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let bord = x == 0 || y == 0 || x == N - 1 || y == N - 1;
            let dedans = ((x == 8 || x == N - 9) && (8..N - 8).contains(&y)) || ((y == 8 || y == N - 9) && (8..N - 8).contains(&x));
            let v = if bord { 235 } else if dedans { 110 } else { 20 };
            let k = (y * N + x) * 4;
            base[k..k + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    niveaux.push(base);
    let mut n = N;
    while n > 1 {
        let m = n / 2;
        let prec = niveaux.last().unwrap();
        let mut d = vec![0u8; m * m * 4];
        for y in 0..m { for x in 0..m { for c in 0..4 {
            let s: u32 = [(2 * x, 2 * y), (2 * x + 1, 2 * y), (2 * x, 2 * y + 1), (2 * x + 1, 2 * y + 1)].iter().map(|(a, b)| prec[(b * n + a) * 4 + c] as u32).sum();
            d[(y * m + x) * 4 + c] = (s / 4) as u8;
        } } }
        niveaux.push(d);
        n = m;
    }
    let nb = niveaux.len() as u32;
    let premier = niveaux[0].clone();
    let mut img = Image::new(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 }, TextureDimension::D2, premier,
        TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD);
    img.data = Some(niveaux.concat());
    img.texture_descriptor.mip_level_count = nb;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8, ..default()
    });
    img
}

pub fn preparer(mut commands: Commands, mut mats: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    let tex = images.add(texture_bloc());
    /* sans lumière (unlit) : la teinte du bloc (couleur des sommets, avec l'ombre de la face) × la texture ; le brouillard noir au loin */
    let opaque = mats.add(StandardMaterial { base_color: Color::WHITE, base_color_texture: Some(tex.clone()), unlit: true, ..default() });
    let translucide = mats.add(StandardMaterial { base_color: Color::WHITE, base_color_texture: Some(tex), unlit: true, alpha_mode: AlphaMode::Blend,
        cull_mode: None, double_sided: true, ..default() });
    commands.insert_resource(InfiniRendu { opaque, translucide });
}

fn mesh_de(m: Maillage) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.normales)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, m.couleurs)
        .with_inserted_indices(Indices::U32(m.indices))
}

/* ------------------------------------------------------------------ les entrées : marcher, sauter, le cocon, sortir */

#[allow(clippy::too_many_arguments)]
pub fn entrees(mut commands: Commands, infini: Option<ResMut<Infini>>, mut etat: ResMut<Etat>, clavier: Res<ButtonInput<KeyCode>>,
               souris: Res<ButtonInput<MouseButton>>, mouvement: Res<AccumulatedMouseMotion>, molette: Res<AccumulatedMouseScroll>,
               manettes: Query<&Gamepad>, touches: Res<Touches>, temps: Res<Time>, mut cams: Query<Entity, (With<Camera3d>, Without<crate::portail::Secondaire>)>) {
    let Some(mut m) = infini else { return };
    if m.quitter || !etat.monde { return; }
    let dt = temps.delta_secs();
    m.voulu = Vec2::ZERO;
    m.vertical = 0.0;
    m.saut = false;
    if etat.attente > 0.0 { return; }
    let pad = |b: GamepadButton| manettes.iter().any(|g| g.just_pressed(b));

    /* le cocon ouvert : on tape le code (une lettre + 3 chiffres) ; ⏎ y va (vide : au hasard) ; Esc referme */
    if let Some(mut ligne) = m.cocon.take() {
        for c in etat.lettres.chars() { if c.is_ascii_alphanumeric() && ligne.chars().count() < 4 { ligne.push(c.to_ascii_uppercase()); } }
        for _ in 0..etat.retours { ligne.pop(); }
        if clavier.just_pressed(KeyCode::Escape) || pad(GamepadButton::East) { return; }
        if clavier.just_pressed(KeyCode::Enter) || clavier.just_pressed(KeyCode::NumpadEnter) || pad(GamepadButton::South) {
            let neuf = if ligne.is_empty() { Ok(Univers::au_hasard(hasard() as u64)) } else { Univers::depuis_code(&ligne) };
            match neuf {
                Ok(u) => cocon(&mut commands, &mut m, &mut etat, u),
                Err(e) => { dire(&mut etat, format!("◌ {}", e), 2.5); m.cocon = Some(ligne); }
            }
            return;
        }
        m.cocon = Some(ligne);
        return;
    }

    /* sortir : Esc (ou Start) ramène à l'écran de départ */
    if clavier.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start) {
        for (_, p) in m.prets.drain() { for e in p.entites { commands.entity(e).despawn(); } }
        m.en_cours.clear();
        if let Some(j) = m.joueur.take() { commands.entity(j).despawn(); }
        for c in cams.iter_mut() { commands.entity(c).remove::<DistanceFog>(); }
        m.quitter = true;
        commands.remove_resource::<Infini>();
        etat.monde = false;
        etat.etape = 0;
        etat.choix = 0;
        etat.parties_a_lire = true;
        etat.attente = 0.25;
        return;
    }
    /* le cocon : au hasard (la touche du mode, Select), ou saisi (la touche de la console, ou « / ») */
    if touches.appui(&clavier, Geste::Mode) || pad(GamepadButton::Select) {
        let u = Univers::au_hasard(hasard() as u64 ^ m.univers.graine);
        cocon(&mut commands, &mut m, &mut etat, u);
        return;
    }
    if touches.appui(&clavier, Geste::Console) || etat.lettres.contains('/') { m.cocon = Some(String::new()); return; }

    /* marcher : les touches physiques (WASD par défaut, changeables), les flèches, le stick gauche, la croix */
    let tient = |g: Geste| touches.tenu(&clavier, g);
    let mut d = Vec2::ZERO;
    if tient(Geste::Gauche) { d.x -= 1.0; }
    if tient(Geste::Droite) { d.x += 1.0; }
    if tient(Geste::Avant) { d.y += 1.0; }
    if tient(Geste::Arriere) { d.y -= 1.0; }
    let mut vert: f32 = 0.0;
    if tient(Geste::Monter) { vert += 1.0; }
    if tient(Geste::Descendre) { vert -= 1.0; }
    let mut cam = Vec2::ZERO;
    let mut saut = tient(Geste::Poser);
    for g in &manettes {
        let s = g.left_stick();
        if s.length() > 0.2 { d += s; }
        if g.pressed(GamepadButton::DPadLeft) { d.x -= 1.0; }
        if g.pressed(GamepadButton::DPadRight) { d.x += 1.0; }
        if g.pressed(GamepadButton::DPadUp) { d.y += 1.0; }
        if g.pressed(GamepadButton::DPadDown) { d.y -= 1.0; }
        if g.pressed(GamepadButton::RightTrigger2) { vert += 1.0; }
        if g.pressed(GamepadButton::LeftTrigger2) { vert -= 1.0; }
        if g.pressed(GamepadButton::South) { saut = true; }
        let r = g.right_stick();
        if r.length() > 0.15 { cam += r; }
    }
    if tient(Geste::TournerD) { cam.x += 1.0; }
    if tient(Geste::TournerG) { cam.x -= 1.0; }
    m.voulu = if d.length() > 1.0 { d.normalize() } else { d };
    m.vertical = vert.clamp(-1.0, 1.0);
    m.saut = saut;
    /* la caméra : Q E, le stick droit, la souris tenue (gauche ou droite), la molette */
    m.lacet -= cam.x * dt * 1.8;
    m.tangage = (m.tangage + cam.y * dt * 1.2).clamp(-0.6, 1.45);
    if souris.pressed(MouseButton::Left) || souris.pressed(MouseButton::Right) {
        m.lacet -= mouvement.delta.x * 0.006;
        m.tangage = (m.tangage + mouvement.delta.y * 0.006).clamp(-0.6, 1.45);
    }
    m.distance = (m.distance * (1.0 - molette.delta.y * 0.08)).clamp(3.0, 40.0);
}

/// le cocon : de cet univers à l'autre (Rosa : « vous vous déplacez de l'univers H702 à l'univers A304 »)
fn cocon(commands: &mut Commands, m: &mut Infini, etat: &mut Etat, u: Univers) {
    let texte = format!("◇ {} → {} · h {} · {} {}", m.univers.code, u.code, nombre(u.h), u.regime.signe(), u.regime.nom());
    m.changer(commands, u);
    dire(etat, texte, 3.5);
}

/* ------------------------------------------------------------------ la physique : la gravité de l'univers, les collisions, le vol */

pub fn physique(infini: Option<ResMut<Infini>>, temps: Res<Time>, mut etat: ResMut<Etat>) {
    let Some(mut m) = infini else { return };
    if m.quitter { return; }
    let dt = temps.delta_secs_f64().min(0.05);
    if dt <= 0.0 { return; }
    let (lacet, regles) = (m.lacet as f64, m.univers.regles.clone());
    let avant = DVec3::new(-lacet.sin(), 0.0, -lacet.cos());
    let droite = DVec3::new(lacet.cos(), 0.0, -lacet.sin());
    let voulu = droite * m.voulu.x as f64 + avant * m.voulu.y as f64;

    if m.univers.regime == Regime::Lumiere {
        /* ◇ JEU, d'après le réel : sans masse, la seule vitesse est c. On ne s'arrête pas ; on tourne. */
        let vise = voulu + DVec3::Y * m.vertical as f64;
        if vise.length_squared() > 1e-6 {
            let c = (m.cap + (vise.normalize() - m.cap) * (4.0 * dt).min(1.0)).normalize_or_zero();
            if c != DVec3::ZERO { m.cap = c; }
        }
        let pas = m.cap * regles.vitesse_lumiere as f64 * dt;
        m.pos += pas;
        m.vit = m.cap * regles.vitesse_lumiere as f64;
        return;
    }

    let g = regles.gravite as f64;
    let (cx, cy, cz) = (m.pos.x.floor() as i64, (m.pos.y + DEMI).floor() as i64, m.pos.z.floor() as i64);
    let dans_eau = m.bloc(cx, cy, cz) == Bloc::Eau;
    let vitesse = if dans_eau { 3.0 } else { 5.0 };
    let prise = if m.au_sol || dans_eau { 1.0 - (-14.0 * dt).exp() } else { 1.0 - (-3.0 * dt).exp() };
    let cible = voulu * vitesse;
    m.vit.x += (cible.x - m.vit.x) * prise;
    m.vit.z += (cible.z - m.vit.z) * prise;
    if dans_eau {
        m.vit.y = (m.vit.y - g * 0.25 * dt).max(-3.0);
        if m.saut { m.vit.y = 3.5; }
    } else {
        m.vit.y = (m.vit.y - g * dt).max(-60.0);
        if m.saut && m.au_sol { m.vit.y = regles.saut as f64; }
    }
    let depl = m.vit * dt;
    let n = (depl.abs().max_element() / 0.4).ceil().max(1.0) as usize;
    let etait_au_sol = m.au_sol;
    m.au_sol = false;
    for _ in 0..n {
        let d = depl / n as f64;
        if m.bouger(1, d.y) {
            if d.y < 0.0 { m.au_sol = true; }
            m.vit.y = 0.0;
        }
        for axe in [0usize, 2] {
            let da = d[axe];
            if m.bouger(axe, da) {
                /* une marche d'un bloc : on la monte d'elle-même (si on était au sol et qu'il y a la place) */
                let mut haut = m.pos;
                haut.y = haut.y.floor() + 1.0 + 1e-4;
                let mut loin = haut;
                loin[axe] += da.signum() * 0.05;
                if (etait_au_sol || m.au_sol) && !m.heurte(haut) && !m.heurte(loin) && haut.y - m.pos.y <= 1.01 {
                    m.pos = loin;
                } else {
                    m.vit[axe] = 0.0;
                }
            }
        }
    }
    /* tombé du monde (Hydrogène : le vide sous les îles) : retour au point de départ */
    let (bas, _) = m.univers.plage_y();
    if bas > i64::MIN && m.pos.y < bas as f64 - 64.0 {
        let p = m.univers.point_de_depart();
        m.pos = DVec3::new(p[0], p[1], p[2]);
        m.vit = DVec3::ZERO;
        m.cible = m.pos;
        dire(&mut etat, "↺ le vide · retour au départ".into(), 2.0);
    }
}

/* ------------------------------------------------------------------ les morceaux : charger, mailler, décharger, recentrer */

#[allow(clippy::too_many_arguments)]
pub fn morceaux(mut commands: Commands, infini: Option<ResMut<Infini>>, rendu: Res<InfiniRendu>, rendu_bion: Option<Res<Rendu>>,
                mut meshes: ResMut<Assets<Mesh>>, mut vus: Query<(&MorceauVu, &mut Transform)>, cams: Query<Entity, (With<Camera3d>, Without<crate::portail::Secondaire>)>) {
    let Some(mut m) = infini else { return };
    if m.quitter { return; }

    /* le joueur : un bion (six faces glyphes de la sorte ◇ app), et le brouillard noir au loin */
    if m.joueur.is_none() {
        if let Some(r) = rendu_bion.as_deref() {
            m.joueur = Some(joueur(&mut commands, r));
            let loin = (RAYON * TAILLE) as f32;
            for c in cams.iter() {
                commands.entity(c).insert(DistanceFog { color: FOND, falloff: FogFalloff::Linear { start: loin * 0.55, end: loin * 0.95 }, ..default() });
            }
        }
    }

    /* l'origine flottante */
    let o = m.origine;
    let ecart = DVec3::new(m.pos.x - o[0] as f64, m.pos.y - o[1] as f64, m.pos.z - o[2] as f64);
    if ecart.abs().max_element() > RECENTRER {
        let neuve = origine_pour(m.pos);
        m.origine = neuve;
        for (c, mut tr) in vus.iter_mut() { tr.translation = relatif(c.0, neuve); }
    }
    let origine = m.origine;

    /* les morceaux finis : leurs maillages entrent dans le monde */
    let mut finis: Vec<([i64; 3], Morceau, Maillages)> = Vec::new();
    for (cle, tache) in m.en_cours.iter_mut() {
        if let Some((mo, ma)) = check_ready(tache) { finis.push((*cle, mo, ma)); }
    }
    for (cle, mo, ma) in finis {
        m.en_cours.remove(&cle);
        let coin = mo.coin();
        let mut entites = Vec::new();
        for (maillage, mat) in [(ma.opaque, rendu.opaque.clone()), (ma.translucide, rendu.translucide.clone())] {
            if let Some(mm) = maillage {
                entites.push(commands.spawn((Mesh3d(meshes.add(mesh_de(mm))), MeshMaterial3d(mat), Transform::from_translation(relatif(coin, origine)),
                    MorceauVu(coin), DuMonde, NotShadowCaster, NotShadowReceiver)).id());
            }
        }
        m.prets.insert(cle, Pret { entites, morceau: Arc::new(mo) });
    }

    /* les morceaux qui manquent autour du joueur, les plus proches d'abord */
    let pc = cle_de(m.pos.x.floor() as i64, m.pos.y.floor() as i64, m.pos.z.floor() as i64);
    let (bas, haut) = m.univers.plage_y();
    if m.en_cours.len() < EN_VOL_MAX {
        let mut manque: Vec<(i64, [i64; 3])> = Vec::new();
        for dy in -HAUTEUR..=HAUTEUR {
            for dz in -RAYON..=RAYON {
                for dx in -RAYON..=RAYON {
                    if dx * dx + dz * dz > RAYON * RAYON + RAYON { continue; }
                    let cle = [pc[0] + dx, pc[1] + dy, pc[2] + dz];
                    let (y0, y1) = (cle[1] * TAILLE, cle[1] * TAILLE + TAILLE - 1);
                    if y0 > haut || y1 < bas { continue; }
                    if m.prets.contains_key(&cle) || m.en_cours.contains_key(&cle) { continue; }
                    manque.push((dx * dx + dz * dz + 4 * dy * dy, cle));
                }
            }
        }
        manque.sort_by_key(|(d, _)| *d);
        let pool = AsyncComputeTaskPool::get();
        let place = EN_VOL_MAX - m.en_cours.len();
        for (_, cle) in manque.into_iter().take(place) {
            let u = m.univers.clone();
            let tache = pool.spawn(async move {
                let mo = Morceau::generer(&u, cle);
                let ma = mo.mailler();
                (mo, ma)
            });
            m.en_cours.insert(cle, tache);
        }
    }

    /* décharger loin du joueur (un peu plus loin que le chargement, pour ne pas clignoter à la frontière) */
    let loin = |cle: &[i64; 3]| {
        let (dx, dy, dz) = (cle[0] - pc[0], cle[1] - pc[1], cle[2] - pc[2]);
        dx * dx + dz * dz > (RAYON + 2) * (RAYON + 2) || dy.abs() > HAUTEUR + 1
    };
    let partir: Vec<[i64; 3]> = m.prets.keys().filter(|c| loin(c)).copied().collect();
    for cle in partir {
        if let Some(p) = m.prets.remove(&cle) { for e in p.entites { commands.entity(e).despawn(); } }
    }
    m.en_cours.retain(|c, _| !loin(c));
}

/// le joueur : un bion de 0,8 bloc, ses six faces glyphes
fn joueur(commands: &mut Commands, r: &Rendu) -> Entity {
    let s = Sorte::App;
    commands.spawn((Transform::from_scale(Vec3::splat((2.0 * DEMI) as f32)), Visibility::default(), Joueur, DuMonde)).with_children(|c| {
        c.spawn((Mesh3d(r.corps.clone()), MeshMaterial3d(r.sombre.clone()), Transform::default()));
        let faces = [
            (Glyphe::Portion, Transform::from_xyz(0.0, 0.485, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2))),
            (Glyphe::Wormion, Transform::from_xyz(0.0, -0.485, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2))),
            (Glyphe::Ploxion, Transform::from_xyz(0.0, 0.0, 0.485)),
            (Glyphe::Tsoin, Transform::from_xyz(0.0, 0.0, -0.485).with_rotation(Quat::from_rotation_y(PI))),
            (Glyphe::Ion, Transform::from_xyz(0.485, 0.0, 0.0).with_rotation(Quat::from_rotation_y(FRAC_PI_2))),
            (Glyphe::Trion, Transform::from_xyz(-0.485, 0.0, 0.0).with_rotation(Quat::from_rotation_y(-FRAC_PI_2))),
        ];
        for (g, tr) in faces { c.spawn((Mesh3d(r.face.clone()), MeshMaterial3d(r.faces[&(s, g)].clone()), tr)); }
    }).id()
}

/* ------------------------------------------------------------------ la caméra : orbitale, derrière le joueur */

pub fn camera(infini: Option<ResMut<Infini>>, temps: Res<Time>, mut joueurs: Query<&mut Transform, (With<Joueur>, Without<Camera3d>)>,
              mut cams: Query<&mut Transform, (With<Camera3d>, Without<Joueur>, Without<crate::portail::Secondaire>)>) {
    let Some(mut m) = infini else { return };
    if m.quitter { return; }
    let dt = temps.delta_secs_f64().min(0.1);
    let centre = m.pos + DVec3::Y * DEMI;
    let k = 1.0 - (-12.0 * dt).exp();
    let cible = m.cible + (centre - m.cible) * k;
    m.cible = cible;
    let o = m.origine;
    if let Ok(mut tr) = joueurs.single_mut() {
        tr.translation = rendu_de(centre, o);
        /* le bion se tourne vers où il va */
        let v = Vec2::new(m.vit.x as f32, m.vit.z as f32);
        if v.length() > 0.3 { tr.rotation = tr.rotation.slerp(Quat::from_rotation_y(f32::atan2(-v.x, -v.y)), (8.0 * dt as f32).min(1.0)); }
    }
    let c = rendu_de(cible, o);
    let dir = Vec3::new(m.lacet.sin() * m.tangage.cos(), m.tangage.sin(), m.lacet.cos() * m.tangage.cos());
    if let Ok(mut tr) = cams.single_mut() {
        *tr = Transform::from_translation(c + dir * m.distance).looking_at(c, Vec3::Y);
    }
}

/* ------------------------------------------------------------------ le HUD du monde : discret (le code, h, le régime ; le cocon) */

pub fn hud(mut contexts: EguiContexts, infini: Option<Res<Infini>>, etat: Res<Etat>, touches: Res<Touches>, manettes: Query<&Gamepad>) -> Result {
    let Some(m) = infini else { return Ok(()) };
    if m.quitter || !etat.monde { return Ok(()); }
    let ctx = contexts.ctx_mut()?;
    let u = &m.univers;
    let fond = egui::Color32::from_rgba_unmultiplied(6, 6, 11, 200);
    let bord = egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(56, 225, 201, 90));
    let pad = manettes.iter().next().is_some();
    let tn = |g: Geste| touches.nom(g);
    egui::Area::new(egui::Id::new("infini-univers")).anchor(egui::Align2::LEFT_TOP, [18.0, 18.0]).show(ctx, |ui| {
        egui::Frame::new().fill(fond).stroke(bord).inner_margin(12.0).show(ui, |ui| {
            ui.label(t(format!("∞ {}", u.code)).size(26.0).color(TEAL));
            ui.label(t(format!("h {} · {} {}", nombre(u.h), u.regime.signe(), u.regime.nom())).size(16.0));
            let g = if u.regles.gravite > 0.0 { format!("↓ g × {}", nombre((u.regles.gravite / GRAVITE_NOUS) as f64)) } else { "↓ g 0 · ✧ c".to_string() };
            ui.label(t(g).size(13.0).weak());
            let p = m.pos;
            ui.label(t(format!("⌖ {} {} {}", p.x.floor() as i64, p.y.floor() as i64, p.z.floor() as i64)).size(12.0).weak());
        });
    });
    let aide = if pad { "✛ ↔ · A saut · ⧉ cocon ◇ · ☰ ⌂".to_string() } else if u.regime == Regime::Lumiere {
        format!("{}{}{}{} cap · {} {} haut bas · {} ◇ cocon · {} cocon · Esc ⌂", tn(Geste::Avant), tn(Geste::Gauche), tn(Geste::Arriere), tn(Geste::Droite),
            tn(Geste::Monter), tn(Geste::Descendre), tn(Geste::Mode), tn(Geste::Console))
    } else {
        format!("{}{}{}{} ↔ · {} saut · {} {} ↶↷ · {} ◇ cocon · {} cocon · Esc ⌂", tn(Geste::Avant), tn(Geste::Gauche), tn(Geste::Arriere), tn(Geste::Droite),
            tn(Geste::Poser), tn(Geste::TournerG), tn(Geste::TournerD), tn(Geste::Mode), tn(Geste::Console))
    };
    egui::Area::new(egui::Id::new("infini-aide")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -16.0]).show(ctx, |ui| {
        ui.label(t(aide).size(13.0).weak());
    });
    if let Some(ligne) = &m.cocon {
        egui::Area::new(egui::Id::new("infini-cocon")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            egui::Frame::new().fill(fond).stroke(bord).inner_margin(22.0).show(ui, |ui| {
                ui.set_min_width(320.0);
                ui.label(t("◇ cocon").size(22.0).color(TEAL));
                ui.label(t(format!("{} → {}▏", u.code, ligne)).size(30.0).color(TEAL));
                ui.label(t("lettre + 3 chiffres · ⏎ · vide : au hasard · Esc").size(13.0).weak());
            });
        });
    }
    Ok(())
}
