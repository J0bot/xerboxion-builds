//! xbxr : le jeu du xerboxion (Steam), tout en Rust (RS-7, 04.12.2026 : « ouvrir le terminal, taper xb xbxr, et commencer à travailler sur le
//! jeu Steam ; tout en Rust ; le but c'est de pouvoir l'utiliser uniquement avec le clavier ou avec une manette »).
//! v0 : on pose des bions dans la grille ; chaque bion a ses 6 faces glyphes (portion, wormion, ion, tsoin, ploxion, trion) et ses 8 blocs
//! de coin (les 4 grandes diagonales = les 4 signaux de son type) ; un cubion plein de 3 x 3 x 3 devient un bion de l'échelle au-dessus.
//! v1 (05.12, le vocal Tsoin-1.xos : « commencer une nouvelle partie, en survie ») : l'écran de départ (nouvelle partie ou continuer, le
//! mode, partir de rien ou d'un ploxion du registre) ; la survie (tu commences avec rien : le clickion donne les bions, la table de craft
//! fait les ploxions de base, le wiki du jeu s'ajoute au fur et à mesure) ; le créatif (tout est ouvert, le wiki entier) ; /op (la console :
//! /tp, /give, /mode, /wiki). Une partie par fichier dans ~/xerboxion/jeu/, le registre gardé à côté (registre.json) pour le hors ligne.
//! v2 (05.12, RS-7 sur son Mac, clavier suisse : « incompréhensible : au moins expliquer les touches de base ; et pouvoir changer les
//! touches, parce qu'il y a des ordis où des touches ne fonctionnent pas ») : l'aide (H, et la première fois dans une partie : un glyphe, une
//! touche, un mot par geste) ; l'écran ⌨ touches (dans le départ et dans l'aide : choisir un geste, presser sa nouvelle touche ; ↺ défaut),
//! gardé dans ~/xerboxion/jeu/touches.json (créé avec les valeurs par défaut). Le déplacement suit les touches physiques ; la console
//! s'ouvre par ⏎ (changeable) ou par le caractère « / » tapé (Maj+7 en suisse). La manette garde ses gestes.
//! v3 (06.12, RS-7 : « un vrai open world infini en 3D, à la Minecraft ; le monde procédural selon le boson de Higgs ») : le mode ∞ monde
//! (l'écran de départ) : un monde infini en morceaux de 32 × 32 × 32 blocs, généré par l'univers de son code (H702 : une lettre, 3 chiffres ;
//! le nombre donne le facteur de Higgs h) ; un bion à la troisième personne, la gravité de l'univers ; le cocon change d'univers. Le monde
//! et ses règles sont dans la bibliothèque sans Bevy (src/univers.rs, src/morceau.rs ; HIGGS.md), le jeu dans src/infini.rs. La survie
//! et ses parties ne changent pas.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod infini;
mod portail;   // (12.12) le mode portail : l'écran comme une fenêtre (la tête suivie, la projection hors axe)
mod mains;   // (10.12) les mains : xb-mains envoie l'état de la main, le jeu en fait une manette (modéliser en 3D avec les mains)

use bevy::asset::RenderAssetUsages;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::{MonitorSelection, WindowMode};
use bevy_egui::{egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/* ------------------------------------------------------------------ le ploxion ⧗ benchmark (07.12.2026)
   RS-7 : « le xb benchmark je veux que tu l'ajoutes en ploxion sur le xb natif, pck maintenant le xb natif c'est xb xer ». /bench dans la
   console : la mesure tourne dans un fil à part (le jeu ne gèle pas), le panneau s'affiche à droite ; le même cœur que « xb bench »
   (dist/xbench) et le même historique (<xerboxion>/etat/benchmark.jsonl) : chaque passage se compare au précédent, d'où qu'il vienne. */

#[derive(Default)]
struct BenchEtat {
    visible: bool,
    en_cours: bool,
    etape: String,
    lignes: Vec<(String, xbench::Ton, String, xbench::Ton)>,
}

static BENCH: std::sync::OnceLock<Arc<Mutex<BenchEtat>>> = std::sync::OnceLock::new();

fn bench() -> Arc<Mutex<BenchEtat>> { BENCH.get_or_init(|| Arc::new(Mutex::new(BenchEtat::default()))).clone() }

const BENCH_CIBLE: &str = "https://labo.j0bot.ch";

/// /bench : lance un passage (ou le referme avec /bench x) ; rend la réponse de la console
fn lancer_bench(fermer: bool) -> String {
    let b = bench();
    let Ok(mut e) = b.lock() else { return "◌ ⧗ benchmark indisponible".into() };
    if fermer { e.visible = false; return "⧗ fermé".into(); }
    e.visible = true;
    if e.en_cours { return "⧗ déjà en cours".into(); }
    e.en_cours = true;
    e.etape = "…".into();
    drop(e);
    let b2 = b.clone();
    std::thread::spawn(move || {
        let avant = xbench::precedent(BENCH_CIBLE);
        let suivi = b2.clone();
        let r = xbench::passage(BENCH_CIBLE, 5, true, concat!("xbxr ", env!("CARGO_PKG_VERSION")), &move |etape: &str| {
            if let Ok(mut e) = suivi.lock() { e.etape = etape.to_string(); }
        });
        xbench::garder(&r);
        let l = xbench::lignes(&r, avant.as_ref());
        if let Ok(mut e) = b2.lock() { e.lignes = l; e.en_cours = false; e.etape.clear(); }
    });
    "⧗ benchmark : la mesure tourne (≈ 20 s)".into()
}

/* ------------------------------------------------------------------ les sortes de bions et leurs glyphes */

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
enum Sorte { Energie, Usb, Antenne, Moteur, Memoire, App, Joint, Identite }

impl Sorte {
    const TOUTES: [Sorte; 8] = [Sorte::Energie, Sorte::Usb, Sorte::Antenne, Sorte::Moteur, Sorte::Memoire, Sorte::App, Sorte::Joint, Sorte::Identite];
    fn nom(self) -> &'static str {
        match self { Sorte::Energie => "énergie", Sorte::Usb => "usb", Sorte::Antenne => "antenne", Sorte::Moteur => "moteur",
            Sorte::Memoire => "mémoire", Sorte::App => "app", Sorte::Joint => "joint", Sorte::Identite => "identité" }
    }
    fn signe(self) -> &'static str {
        match self { Sorte::Energie => "⚡", Sorte::Usb => "⇄", Sorte::Antenne => "⌁", Sorte::Moteur => "△", Sorte::Memoire => "⧗",
            Sorte::App => "◇", Sorte::Joint => "◎", Sorte::Identite => "∿" }
    }
    fn couleur(self) -> Color {
        match self { Sorte::Energie => Color::srgb(1.0, 0.42, 0.37), Sorte::Usb => Color::srgb(0.30, 0.85, 0.45), Sorte::Antenne => Color::srgb(0.71, 0.61, 1.0),
            Sorte::Moteur => Color::srgb(1.0, 0.48, 0.10), Sorte::Memoire => Color::srgb(0.85, 0.55, 0.30), Sorte::App => Color::srgb(0.22, 0.88, 0.79),
            Sorte::Joint => Color::srgb(0.35, 0.55, 1.0), Sorte::Identite => Color::srgb(0.92, 0.92, 0.95) }
    }
    /// les 4 signaux des 4 grandes diagonales (les koins)
    fn signaux(self) -> [Color; 4] {
        match self {
            Sorte::Usb => [Color::srgb(0.12, 0.13, 0.16), Color::srgb(0.88, 0.21, 0.23), Color::srgb(0.95, 0.95, 0.95), Color::srgb(0.18, 0.75, 0.29)],
            Sorte::Energie => [Color::srgb(0.95, 0.25, 0.20), Color::srgb(1.0, 0.6, 0.1), Color::srgb(1.0, 0.85, 0.2), Color::srgb(0.95, 0.95, 0.6)],
            _ => { let c = self.couleur(); [c, c.darker(0.15), c.darker(0.3), c.darker(0.45)] }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Glyphe { Portion, Wormion, Ion, Tsoin, Ploxion, Trion }

/// les traits d'un glyphe dans le carré [-1, 1] : des segments et des cercles (trait fin, contours emboîtés, sans remplissage)
fn traits(g: Glyphe) -> (Vec<(Vec2, Vec2)>, Vec<(Vec2, f32)>) {
    let mut seg = Vec::new();
    let mut cer = Vec::new();
    let poly = |seg: &mut Vec<(Vec2, Vec2)>, pts: &[Vec2]| { for w in pts.windows(2) { seg.push((w[0], w[1])); } };
    match g {
        Glyphe::Portion => {
            for r in [0.8f32, 0.55, 0.3, 0.07] { poly(&mut seg, &[vec2(-r, -r), vec2(r, -r), vec2(r, r), vec2(-r, r), vec2(-r, -r)]); }
        }
        Glyphe::Wormion => { for r in [0.8f32, 0.55, 0.3, 0.07] { cer.push((Vec2::ZERO, r)); } }
        Glyphe::Ploxion => {
            for r in [0.85f32, 0.55, 0.25] { poly(&mut seg, &[vec2(0.0, -r), vec2(r, 0.0), vec2(0.0, r), vec2(-r, 0.0), vec2(0.0, -r)]); }
        }
        Glyphe::Trion => {
            for r in [0.85f32, 0.55, 0.25] {
                let p: Vec<Vec2> = [90.0f32, 210.0, 330.0, 90.0].iter().map(|a| vec2(r * a.to_radians().cos(), r * a.to_radians().sin() - 0.1)).collect();
                poly(&mut seg, &p);
            }
        }
        Glyphe::Ion => {
            let (mut p, mut a) = (vec2(-0.75, -0.55), 0.0f32);
            for l in [1.5f32, 1.32, 1.14, 0.96, 0.78, 0.6, 0.42, 0.26] {
                let q = p + l * vec2(a.to_radians().cos(), a.to_radians().sin());
                seg.push((p, q)); p = q; a += 120.0;
            }
        }
        Glyphe::Tsoin => {
            /* le glyphe du tsoin de RS-7 (04.12) : le cadre en sablier aux côtés courbés, 3 triangles pointe en bas, 2 cercles et un point, 3 triangles pointe en haut */
            poly(&mut seg, &[vec2(-0.62, 0.92), vec2(0.62, 0.92)]);
            poly(&mut seg, &[vec2(-0.62, -0.92), vec2(0.62, -0.92)]);
            for s in [-1.0f32, 1.0] {
                let p: Vec<Vec2> = (0..=16).map(|k| { let y = 0.92 - 1.84 * k as f32 / 16.0; vec2(s * (0.62 - 0.32 * (PI * (0.92 - y) / 1.84).sin()), y) }).collect();
                poly(&mut seg, &p);
            }
            for (w, h) in [(0.46f32, 0.5f32), (0.32, 0.36), (0.18, 0.22)] {
                poly(&mut seg, &[vec2(-w, 0.82), vec2(w, 0.82), vec2(0.0, 0.82 - h), vec2(-w, 0.82)]);
                poly(&mut seg, &[vec2(-w, -0.82), vec2(w, -0.82), vec2(0.0, -0.82 + h), vec2(-w, -0.82)]);
            }
            for r in [0.16f32, 0.09, 0.03] { cer.push((Vec2::ZERO, r)); }
        }
    }
    (seg, cer)
}

/// la texture d'un glyphe : des traits blancs sur fond noir (la teinte de la sorte vient du matériau)
fn texture(g: Glyphe) -> Image {
    const N: u32 = 128;
    let (seg, cer) = traits(g);
    let ep = 0.045f32;
    let mut data = vec![0u8; (N * N * 4) as usize];
    for j in 0..N {
        for i in 0..N {
            let p = vec2(i as f32 / (N - 1) as f32 * 2.0 - 1.0, 1.0 - j as f32 / (N - 1) as f32 * 2.0);
            let mut d = f32::MAX;
            for (a, b) in &seg { let ab = *b - *a; let t = ((p - *a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0); d = d.min((p - (*a + ab * t)).length()); }
            for (c, r) in &cer { d = d.min(((p - *c).length() - r).abs()); }
            let v = (1.0 - ((d - ep) / 0.02).clamp(0.0, 1.0)) * 255.0;
            let k = ((j * N + i) * 4) as usize;
            data[k] = v as u8; data[k + 1] = v as u8; data[k + 2] = v as u8; data[k + 3] = 255;
        }
    }
    Image::new(Extent3d { width: N, height: N, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
}


/// ce que la police montre : les glyphes que DejaVu n'a pas prennent leur plus proche voisin, les emoji tombent (des glyphes, jamais d'emoji)
fn vu(s: &str) -> String {
    s.chars().filter_map(|c| match c {
        '⧗' | '⧖' | '⌛' => Some('⧓'),
        '⟡' | '⟐' => Some('◇'),
        '⟁' => Some('△'),
        '⚿' => Some('⚷'),
        '⦿' => Some('◉'),
        '⦾' | '⌾' => Some('◎'),
        '⛰' => Some('▲'),
        '⧉' => Some('◫'),
        '⏚' => Some('⊥'),
        '⍟' => Some('✪'),
        '⎊' => Some('⊛'),
        '⏻' => Some('⊙'),
        '⎋' => Some('✕'),
        '⏛' => Some('⊓'),
        '⛨' => Some('✚'),
        '⸙' => Some('✿'),
        'ᗒ' => Some('▸'),
        'ᛒ' => Some('◈'),
        '✅' => Some('✓'),
        '❌' => Some('✕'),
        '➕' => Some('+'),
        '⭐' => Some('★'),
        '\u{FE0F}' | '\u{FE0E}' | '\u{200D}' => None,
        c if (c as u32) >= 0x1F000 => None,
        c => Some(c),
    }).collect()
}

/// sans majuscules ni accents, pour chercher
fn plat(s: &str) -> String {
    s.chars().flat_map(|c| c.to_lowercase()).map(|c| match c {
        'é' | 'è' | 'ê' | 'ë' => 'e', 'à' | 'â' | 'ä' => 'a', 'î' | 'ï' => 'i', 'ô' | 'ö' => 'o', 'ù' | 'û' | 'ü' => 'u', 'ç' => 'c', c => c,
    }).collect()
}

fn court(s: &str, n: usize) -> String {
    if s.chars().count() <= n { return s.to_string(); }
    let mut r: String = s.chars().take(n).collect();
    r.push('…');
    r
}

fn hache(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() { h ^= b as u64; h = h.wrapping_mul(0x0100_0000_01b3); }
    h
}

fn hasard() -> usize {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize ^ d.as_secs() as usize).unwrap_or(7)
}

/* ------------------------------------------------------------------ le registre des ploxions (gardé en cache à côté des parties) */

const REGISTRE_URL: &str = "https://labo.j0bot.ch/px/registry.json";

#[derive(Deserialize)]
struct PloxBrut {
    #[serde(default)]
    id: String,
    #[serde(default)]
    uuid: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    status: Option<String>,
}

#[derive(Deserialize)]
struct RegistreBrut {
    #[serde(default)]
    ploxions: Vec<PloxBrut>,
}

#[derive(Clone, Default)]
struct Plox { id: String, uuid: String, nom: String, signe: String, dit: String }

fn lire_registre(t: &str) -> Option<Vec<Plox>> {
    let r: RegistreBrut = serde_json::from_str(t).ok()?;
    let l: Vec<Plox> = r.ploxions.into_iter()
        .filter(|p| !p.id.is_empty() && p.status.as_deref() != Some("idea"))
        .map(|p| {
            let signe = vu(p.icon.as_deref().unwrap_or("")).trim().to_string();
            let nom = vu(p.name.as_deref().unwrap_or("")).trim().to_string();
            Plox {
                nom: if nom.is_empty() { p.id.clone() } else { nom },
                signe: if signe.is_empty() { "◇".to_string() } else { signe },
                dit: vu(p.description.as_deref().unwrap_or("")).trim().to_string(),
                id: p.id,
                uuid: p.uuid,
            }
        })
        .collect();
    if l.is_empty() { None } else { Some(l) }
}

/// la clé d'un ploxion pour ses recettes et sa sorte : son uuid, sinon son id
fn cle(p: &Plox) -> &str { if p.uuid.is_empty() { p.id.as_str() } else { p.uuid.as_str() } }

fn sorte_de(p: &Plox) -> usize { (hache(cle(p)) % 8) as usize }

/// la recette d'un ploxion du registre : trois sortes différentes, tirées de son uuid (toujours la même)
fn recette_gen(p: &Plox) -> Vec<(usize, u32)> {
    let h = hache(cle(p));
    let a = (h % 8) as usize;
    let b = (a + 1 + ((h >> 8) % 7) as usize) % 8;
    let mut c = ((h >> 16) % 8) as usize;
    while c == a || c == b { c = (c + 1) % 8; }
    vec![(a, 2 + ((h >> 24) % 5) as u32), (b, 2 + ((h >> 32) % 5) as u32), (c, 1 + ((h >> 40) % 4) as u32)]
}

/// etat : 0 en route, 1 le cache, 2 frais du labo, 3 hors ligne sans cache
#[derive(Resource)]
struct Registre { liste: Vec<Plox>, index: HashMap<String, usize>, etat: u8, version: u32, arrivee: Arc<Mutex<Option<Option<Vec<Plox>>>>> }

impl Registre {
    fn poser(&mut self, l: Vec<Plox>) {
        self.index = l.iter().enumerate().map(|(i, p)| (p.id.clone(), i)).collect();
        self.liste = l;
        self.version += 1;
    }
    fn cherche(&self, id: &str) -> Option<&Plox> { self.index.get(id).and_then(|i| self.liste.get(*i)) }
}

fn registre_initial() -> Registre {
    let cache = dossier_jeu().join("registre.json");
    let liste = std::fs::read_to_string(&cache).ok().and_then(|t| lire_registre(&t)).unwrap_or_default();
    let arrivee: Arc<Mutex<Option<Option<Vec<Plox>>>>> = Arc::new(Mutex::new(None));
    let fil = arrivee.clone();
    std::thread::spawn(move || {
        let texte = ureq::get(REGISTRE_URL).timeout(std::time::Duration::from_secs(20)).call().ok().and_then(|r| r.into_string().ok());
        let frais = texte.and_then(|t| {
            let l = lire_registre(&t)?;
            if let Some(d) = cache.parent() { let _ = std::fs::create_dir_all(d); }
            let _ = std::fs::write(&cache, &t);
            Some(l)
        });
        if let Ok(mut g) = fil.lock() { *g = Some(frais); }
    });
    let deja = !liste.is_empty();
    let mut r = Registre { liste: Vec::new(), index: HashMap::new(), etat: 0, version: 0, arrivee };
    r.poser(liste);
    if deja { r.etat = 1; }
    r
}

fn registre_arrive(mut reg: ResMut<Registre>) {
    let a = reg.arrivee.clone();
    let pris = a.try_lock().ok().and_then(|mut g| g.take());
    if let Some(res) = pris {
        match res {
            Some(l) => { reg.poser(l); reg.etat = 2; }
            None => { reg.etat = if reg.liste.is_empty() { 3 } else { 1 }; }
        }
    }
}

/* ------------------------------------------------------------------ les ploxions de base, la table de craft et le wiki du jeu */

struct Base { id: &'static str, signe: &'static str, nom: &'static str, dit: &'static str, recette: &'static [(usize, u32)], besoin: &'static str }

/// les sortes par leur rang : 0 ⚡ énergie, 1 ⇄ usb, 2 ⌁ antenne, 3 △ moteur, 4 ⧗ mémoire, 5 ◇ app, 6 ◎ joint, 7 ∿ identité
const BASES: &[Base] = &[
    Base { id: "bion", signe: "▵", nom: "Bion", dit: "la brique : une sorte, six faces glyphes, huit coins", recette: &[], besoin: "" },
    Base { id: "atelier", signe: "⚙", nom: "Atelier", dit: "la porte de contribution : prendre un ploxion, le changer, le voir tourner", recette: &[], besoin: "" },
    Base { id: "craftion", signe: "⚒", nom: "Table de craft", dit: "des bions de sortes différentes → un ploxion", recette: &[], besoin: "" },
    Base { id: "clickion", signe: "◈", nom: "Clickion", dit: "le clicker : un clic, un bion ; chaque cubion en ajoute un", recette: &[], besoin: "" },
    Base { id: "wiki", signe: "¶", nom: "Wiki", dit: "le wiki du jeu : chaque ploxion débloqué y ajoute sa page", recette: &[], besoin: "" },
    Base { id: "cubion", signe: "⬡", nom: "Cubion", dit: "27 bions posés en 3 × 3 × 3 → un bion × 3", recette: &[], besoin: "" },
    Base { id: "portion", signe: "▣", nom: "Portion", dit: "des carrés dans des carrés", recette: &[(0, 2), (4, 2)], besoin: "" },
    Base { id: "wormion", signe: "◎", nom: "Wormion", dit: "des ronds dans des ronds", recette: &[(2, 2), (6, 2)], besoin: "" },
    Base { id: "trion", signe: "△", nom: "Trion", dit: "portion + wormion croisés : un triangle coupé en quatre", recette: &[(3, 2), (5, 1), (6, 1)], besoin: "" },
    Base { id: "glyphes", signe: "⟁", nom: "Glyphes", dit: "l'atelier du langage : koin, kion, wormion, tsoin, portion", recette: &[(5, 2), (7, 1), (6, 1)], besoin: "trion" },
    Base { id: "braindump", signe: "✧", nom: "Braindump", dit: "tu déverses, ça tient", recette: &[(4, 3), (7, 1)], besoin: "" },
    Base { id: "todo", signe: "▥", nom: "Todo", dit: "à faire, en cours, fait", recette: &[(4, 2), (5, 2)], besoin: "" },
    Base { id: "horloge", signe: "◷", nom: "Horloge", dit: "l'heure du xer", recette: &[(0, 1), (4, 1), (5, 1)], besoin: "" },
    Base { id: "meteo", signe: "☼", nom: "Météo", dit: "le ciel, quatre jours", recette: &[(2, 2), (0, 1)], besoin: "" },
    Base { id: "son", signe: "♪", nom: "Son", dit: "le son du xerboxion : un synthé", recette: &[(0, 2), (3, 1), (5, 1)], besoin: "" },
    Base { id: "musique", signe: "♫", nom: "Musique", dit: "toute ta musique au même endroit", recette: &[(0, 2), (2, 1), (4, 2), (5, 1)], besoin: "son" },
    Base { id: "map", signe: "⌖", nom: "Map", dit: "la carte du réel", recette: &[(2, 2), (4, 1), (5, 1)], besoin: "" },
    Base { id: "mappion", signe: "⌖", nom: "Mappion", dit: "la carte comme mémoire vivante", recette: &[(2, 3), (4, 2), (7, 1)], besoin: "map" },
    Base { id: "coffre", signe: "⚿", nom: "Le Coffre", dit: "le coffre chiffré, la clé chez toi", recette: &[(7, 3), (4, 2)], besoin: "" },
    Base { id: "quetes", signe: "⚑", nom: "Quêtes", dit: "le journal de quêtes", recette: &[(5, 1), (7, 2), (6, 1)], besoin: "" },
    Base { id: "xerbot", signe: "⚇", nom: "Xerbot", dit: "le robot : son état, ses commandes", recette: &[(3, 3), (1, 2), (0, 2)], besoin: "" },
    Base { id: "xeroction", signe: "◆", nom: "Xeroction", dit: "inviter des xeroctions d'un geste", recette: &[(7, 3), (2, 2), (6, 2)], besoin: "coffre" },
    Base { id: "xerboxion", signe: "▣", nom: "Xerboxion", dit: "le cubion labo : le premier xerboxion", recette: &[(0, 3), (1, 3), (2, 3), (3, 3), (4, 3), (5, 3), (6, 3), (7, 3)], besoin: "cubion" },
];

/// ouverts dès le début de la survie : le système bion, l'atelier, la table de craft, le clickion, le wiki
const DEPART_BASE: [&str; 5] = ["bion", "atelier", "craftion", "clickion", "wiki"];

fn base_index(id: &str) -> Option<usize> { BASES.iter().position(|b| b.id == id) }
fn de_depart(id: &str) -> bool { DEPART_BASE.iter().any(|d| *d == id) }

#[derive(Clone, Copy)]
enum Entree { Cubion, Base(usize), Reg(usize) }

struct Fiche { id: String, signe: String, nom: String, dit: String }

fn fiche(e: Entree, reg: &Registre) -> Fiche {
    match e {
        Entree::Cubion => fiche(Entree::Base(base_index("cubion").unwrap_or(0)), reg),
        Entree::Base(i) => {
            let b = &BASES[i];
            let r = reg.cherche(b.id);
            Fiche {
                id: b.id.to_string(),
                signe: b.signe.to_string(),
                nom: r.map(|p| p.nom.clone()).unwrap_or_else(|| b.nom.to_string()),
                dit: r.map(|p| p.dit.clone()).filter(|d| !d.is_empty()).unwrap_or_else(|| b.dit.to_string()),
            }
        }
        Entree::Reg(i) => match reg.liste.get(i) {
            Some(p) => Fiche { id: p.id.clone(), signe: p.signe.clone(), nom: p.nom.clone(), dit: p.dit.clone() },
            None => Fiche { id: String::new(), signe: "◌".into(), nom: String::new(), dit: String::new() },
        },
    }
}

/// la recette, ce qu'il faut avoir ouvert avant, et le palier (un cubion posé d'abord)
fn recette(e: Entree, reg: &Registre) -> (Vec<(usize, u32)>, &'static str, bool) {
    match e {
        Entree::Cubion => (Vec::new(), "", false),
        Entree::Base(i) => (BASES[i].recette.to_vec(), BASES[i].besoin, false),
        Entree::Reg(i) => (reg.liste.get(i).map(recette_gen).unwrap_or_default(), "", true),
    }
}

fn ouvert(m: &Monde, id: &str) -> bool { m.mode == 1 || de_depart(id) || m.debloques.iter().any(|d| d == id) }
fn a_cubion(m: &Monde) -> bool { m.poses.iter().any(|p| p.echelle > 1) }

/// la table de craft : le cubion, les ploxions de base, puis tout le registre (après le premier cubion)
fn liste_craft(reg: &Registre) -> Vec<Entree> {
    let mut v = vec![Entree::Cubion];
    for (i, b) in BASES.iter().enumerate() { if !b.recette.is_empty() { v.push(Entree::Base(i)); } }
    for (i, p) in reg.liste.iter().enumerate() { if base_index(&p.id).is_none() { v.push(Entree::Reg(i)); } }
    v
}

/// le wiki du jeu : en survie ce qui est débloqué (dans l'ordre), en créatif tout
fn liste_wiki(m: &Monde, reg: &Registre) -> Vec<Entree> {
    let mut v = Vec::new();
    if m.mode == 1 {
        for i in 0..BASES.len() { v.push(Entree::Base(i)); }
        for (i, p) in reg.liste.iter().enumerate() { if base_index(&p.id).is_none() { v.push(Entree::Reg(i)); } }
        return v;
    }
    for (i, b) in BASES.iter().enumerate() { if de_depart(b.id) { v.push(Entree::Base(i)); } }
    for id in &m.debloques {
        if let Some(i) = base_index(id) {
            if !de_depart(id) { v.push(Entree::Base(i)); }
        } else if let Some(&i) = reg.index.get(id.as_str()) {
            v.push(Entree::Reg(i));
        }
    }
    v
}

fn total_wiki(reg: &Registre) -> usize { BASES.len() + reg.liste.iter().filter(|p| base_index(&p.id).is_none()).count() }

/// ✓ ouvert · ● faisable · ○ il manque des bions · ◌ pas encore (un autre ploxion ou un cubion d'abord)
fn statut(e: Entree, m: &Monde, reg: &Registre) -> &'static str {
    let f = fiche(e, reg);
    if m.mode == 1 || ouvert(m, &f.id) { return "✓"; }
    if let Entree::Cubion = e { return "○"; }
    let (rec, besoin, palier) = recette(e, reg);
    if (!besoin.is_empty() && !ouvert(m, besoin)) || (palier && !a_cubion(m)) { return "◌"; }
    if rec.iter().all(|(s, n)| m.stock[*s] >= *n) { "●" } else { "○" }
}

fn crafter(e: Entree, m: &mut Monde, reg: &Registre) -> String {
    let f = fiche(e, reg);
    if let Entree::Cubion = e { return "⬡ 27 bions en 3 × 3 × 3".into(); }
    if m.mode == 1 || ouvert(m, &f.id) { return format!("✓ {} {}", f.signe, f.nom); }
    let (rec, besoin, palier) = recette(e, reg);
    if !besoin.is_empty() && !ouvert(m, besoin) {
        let b = fiche(Entree::Base(base_index(besoin).unwrap_or(0)), reg);
        return format!("◌ d'abord {} {}", b.signe, b.nom);
    }
    if palier && !a_cubion(m) { return "◌ d'abord un ⬡ cubion".into(); }
    let manque: Vec<String> = rec.iter().filter(|(s, n)| m.stock[*s] < *n).map(|(s, n)| format!("{} {}", Sorte::TOUTES[*s].signe(), *n - m.stock[*s])).collect();
    if !manque.is_empty() { return format!("◌ il manque {}", manque.join(" ")); }
    for (s, n) in &rec { m.stock[*s] -= *n; }
    m.debloques.push(f.id.clone());
    garder(m);
    format!("¶ + {} {}", f.signe, f.nom)
}

/* ------------------------------------------------------------------ le monde : une partie par fichier dans ~/xerboxion/jeu/ */

#[derive(Clone, Serialize, Deserialize)]
struct Pose { x: i32, y: i32, z: i32, echelle: i32, sorte: Sorte }

/// mode : 0 survie, 1 créatif ; op : la console /op a tous ses ordres
#[derive(Resource, Serialize, Deserialize, Clone, Default)]
struct Monde {
    poses: Vec<Pose>,
    mode: u8,
    #[serde(default)]
    reserve: u32,
    #[serde(default)]
    nom: String,
    #[serde(default)]
    op: bool,
    #[serde(default)]
    stock: [u32; 8],
    #[serde(default)]
    debloques: Vec<String>,
    #[serde(default)]
    depart: Option<String>,
    #[serde(default)]
    clics: u64,
    /// l'aide montrée une fois, à la première entrée dans cette partie
    #[serde(default)]
    aide_vue: bool,
    #[serde(skip)]
    chemin: PathBuf,
}

const MODES: [&str; 2] = ["survie", "créatif"];

/// les modes de l'écran de départ : (glyphe, nom, jouable) ; ∞ monde : le monde infini de l'univers de Higgs (src/infini.rs)
const MODES_DEPART: [(&str, &str, bool); 9] = [
    ("◇", "survie", true), ("◈", "créatif", true), ("✦", "/op", true), ("∞", "monde", true),
    ("▣", "xerboxion", false), ("◎", "chill-tekk", false), ("◆", "xeroction", false), ("⟡", "seption", false), ("⌖", "mappion", false),
];

fn dossier_jeu() -> PathBuf {
    let home = std::env::var("XERBOXION_HOME").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".into())).join("xerboxion")
    });
    home.join("jeu")
}

fn garder(m: &Monde) {
    if m.chemin.as_os_str().is_empty() { return; }
    if let Some(d) = m.chemin.parent() { let _ = std::fs::create_dir_all(d); }
    if let Ok(t) = serde_json::to_string(m) { let _ = std::fs::write(&m.chemin, t); }
}

/// lit une partie ; les anciennes (xbxr-monde.json : une réserve sans sortes, mode 2 = /op) passent au format d'aujourd'hui
fn lire(chemin: &Path) -> Option<Monde> {
    let t = std::fs::read_to_string(chemin).ok()?;
    let mut m: Monde = serde_json::from_str(&t).ok()?;
    if m.mode >= 2 { m.op = m.op || m.mode == 2; m.mode = 1; }
    if m.reserve > 0 && m.stock.iter().all(|n| *n == 0) {
        for k in 0..m.reserve as usize { m.stock[k % 8] += 1; }
        m.reserve = 0;
    }
    if m.nom.is_empty() { m.nom = chemin.file_stem().and_then(|s| s.to_str()).unwrap_or("partie").to_string(); }
    m.chemin = chemin.to_path_buf();
    Some(m)
}

fn resume(m: &Monde) -> String {
    format!("{} · {}{} · ◈ {}", m.nom, MODES[m.mode.min(1) as usize], if m.op { " ✦" } else { "" }, m.poses.len())
}

/// les parties du dossier, la plus récente d'abord
fn parties() -> Vec<(PathBuf, String)> {
    let mut v: Vec<(std::time::SystemTime, PathBuf, String)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dossier_jeu()) {
        for e in rd.flatten() {
            let p = e.path();
            let nom = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if !nom.ends_with(".json") || nom == "registre.json" || nom == "touches.json" { continue; }
            let Some(m) = lire(&p) else { continue };
            let t = e.metadata().and_then(|md| md.modified()).unwrap_or(std::time::UNIX_EPOCH);
            v.push((t, p, resume(&m)));
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, p, r)| (p, r)).collect()
}

/// une nouvelle partie : mode 0 survie, 1 créatif, 2 /op (créatif + la console entière) ; partir d'un ploxion le pose au centre
fn nouvelle(mode: usize, plox: Option<&Plox>) -> Monde {
    let dossier = dossier_jeu();
    let mut n = 1;
    while dossier.join(format!("partie-{}.json", n)).exists() { n += 1; }
    let mut m = Monde { mode: if mode == 0 { 0 } else { 1 }, op: mode == 2, nom: format!("partie {}", n), chemin: dossier.join(format!("partie-{}.json", n)), ..Default::default() };
    if let Some(p) = plox {
        let s = sorte_de(p);
        m.depart = Some(p.id.clone());
        m.debloques.push(p.id.clone());
        m.nom = format!("partie {} · {} {}", n, p.signe, p.nom);
        m.poses.push(Pose { x: 0, y: 0, z: 0, echelle: 1, sorte: Sorte::TOUTES[s] });
        m.stock[s] = 9;
    }
    garder(&m);
    m
}

/* ------------------------------------------------------------------ l'état du jeu : l'écran de départ, le curseur, le menu, la console */

#[derive(Resource, Default)]
struct Etat {
    jeu: bool,
    attente: f32,
    saute: bool,
    lettres: String,
    retours: u32,
    etape: u8,
    choix: usize,
    parties: Vec<(PathBuf, String)>,
    parties_a_lire: bool,
    mode_choisi: usize,
    filtre: String,
    depart_liste: Vec<usize>,
    liste_version: u32,
    liste_filtre: String,
    x: i32,
    y: i32,
    z: i32,
    sorte: usize,
    repete: f32,
    menu: bool,
    page: usize,
    choix_page: [usize; 4],
    console: bool,
    ligne: String,
    prop: Option<usize>,
    props: Vec<String>,
    journal: Vec<String>,
    start_tenu: bool,
    start_combo: bool,
    clic_anim: f32,
    msg: String,
    msg_reste: f32,
    /// l'aide (H, et la première fois qu'on entre dans une partie) ; l'écran ⌨ touches (depuis le départ ou depuis l'aide)
    aide: bool,
    ecran_touches: bool,
    touches_choix: usize,
    touches_attend: bool,
    touches_depuis_aide: bool,
    /// la première touche pressée dans la frame, avec ce qu'elle écrit sur ce clavier (l'écran ⌨ touches la lit)
    touche: Option<(KeyCode, String)>,
    /// dans le monde infini (∞ monde) : la survie, le départ et leur caméra se taisent, src/infini.rs prend la main
    monde: bool,
}

fn dire(e: &mut Etat, texte: String, duree: f32) { e.msg = texte; e.msg_reste = duree; }

#[derive(Resource)]
struct Orbite { lacet: f32, tangage: f32, distance: f32 }

#[derive(Resource)]
struct Rendu { corps: Handle<Mesh>, face: Handle<Mesh>, coin: Handle<Mesh>, sombre: Handle<StandardMaterial>, faces: HashMap<(Sorte, Glyphe), Handle<StandardMaterial>>, coins: HashMap<(Sorte, usize), Handle<StandardMaterial>> }

#[derive(Component)]
struct BionPose(usize);

#[derive(Resource, Default)]
struct Occupe(HashMap<(i32, i32, i32), usize>);

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "Xerboxion".into(), mode: if std::env::var("XBXR_FENETRE").is_ok() { WindowMode::Windowed } else { WindowMode::BorderlessFullscreen(MonitorSelection::Primary) }, ..default() }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .insert_resource(ClearColor(Color::srgb(0.024, 0.024, 0.043)))
        .insert_resource(Monde::default())
        .insert_resource(registre_initial())
        .insert_resource(Etat { parties_a_lire: true, ..default() })
        .insert_resource(Touches::charger(dossier_jeu().join("touches.json")))
        .insert_resource(Orbite { lacet: 0.7, tangage: 0.6, distance: 14.0 })
        .init_resource::<Occupe>()
        .insert_resource(mains::Mains::ecouter())
        .add_systems(Startup, (preparer, infini::preparer))
        .add_systems(Update, ((lettres, registre_arrive, aide_touches, console, entrees, depart).chain(), touches_fenetre, camera, grille, mains::dessiner, mains::dessiner_corps))
        .add_systems(Update, (infini::entrees, infini::physique, infini::morceaux, infini::camera).chain().after(lettres))
        .init_resource::<portail::Yeux>()
        .init_resource::<portail::Piece>()
        // (12.12) le portail sur tous les écrans : une fenêtre et une caméra par écran, puis chaque caméra à la place des yeux
        .add_systems(Update, (portail::ouvrir, portail::camera.after(camera).after(infini::camera)))
        .add_systems(EguiPrimaryContextPass, (hud, infini::hud).chain())
        .run();
}

fn preparer(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    commands.spawn((Camera3d::default(), Transform::from_xyz(8.0, 8.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y)));
    commands.spawn((DirectionalLight { illuminance: 6000.0, shadow_maps_enabled: true, ..default() }, Transform::from_xyz(4.0, 10.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let mut faces = HashMap::new();
    let mut coins = HashMap::new();
    let glyphes = [Glyphe::Portion, Glyphe::Wormion, Glyphe::Ion, Glyphe::Tsoin, Glyphe::Ploxion, Glyphe::Trion];
    let tex: HashMap<Glyphe, Handle<Image>> = glyphes.iter().map(|g| (*g, images.add(texture(*g)))).collect();
    for s in Sorte::TOUTES {
        let lin = s.couleur().to_linear();
        for g in glyphes {
            faces.insert((s, g), mats.add(StandardMaterial { base_color: s.couleur(), base_color_texture: Some(tex[&g].clone()),
                emissive: LinearRgba::new(lin.red * 1.6, lin.green * 1.6, lin.blue * 1.6, 1.0), emissive_texture: Some(tex[&g].clone()), perceptual_roughness: 0.7, ..default() }));
        }
        for (k, c) in s.signaux().iter().enumerate() { coins.insert((s, k), mats.add(StandardMaterial { base_color: *c, metallic: 0.6, perceptual_roughness: 0.35, ..default() })); }
    }
    commands.insert_resource(Rendu {
        corps: meshes.add(Cuboid::new(0.96, 0.96, 0.96)), face: meshes.add(Rectangle::new(0.84, 0.84)), coin: meshes.add(Cuboid::new(0.17, 0.17, 0.17)),
        sombre: mats.add(StandardMaterial { base_color: Color::srgb(0.07, 0.07, 0.09), perceptual_roughness: 0.9, ..default() }), faces, coins,
    });
}

fn refaire(commands: &mut Commands, monde: &Monde, rendu: &Rendu, anciens: &Query<Entity, With<BionPose>>, occ: &mut Occupe) {
    for e in anciens.iter() { commands.entity(e).despawn(); }
    occ.0.clear();
    for (i, p) in monde.poses.iter().enumerate() {
        poser_bion(commands, rendu, p, i);
        for dx in 0..p.echelle { for dy in 0..p.echelle { for dz in 0..p.echelle { occ.0.insert((p.x + dx, p.y + dy, p.z + dz), i); } } }
    }
}

fn poser_bion(commands: &mut Commands, r: &Rendu, p: &Pose, i: usize) {
    let e = p.echelle as f32;
    let centre = vec3(p.x as f32 + (e - 1.0) / 2.0, p.y as f32 + (e - 1.0) / 2.0, p.z as f32 + (e - 1.0) / 2.0);
    commands.spawn((Transform::from_translation(centre).with_scale(Vec3::splat(e)), Visibility::default(), BionPose(i))).with_children(|c| {
        c.spawn((Mesh3d(r.corps.clone()), MeshMaterial3d(r.sombre.clone()), Transform::default()));
        let faces = [
            (Glyphe::Portion, Transform::from_xyz(0.0, 0.485, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2))),
            (Glyphe::Wormion, Transform::from_xyz(0.0, -0.485, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2))),
            (Glyphe::Ploxion, Transform::from_xyz(0.0, 0.0, 0.485)),
            (Glyphe::Tsoin, Transform::from_xyz(0.0, 0.0, -0.485).with_rotation(Quat::from_rotation_y(PI))),
            (Glyphe::Ion, Transform::from_xyz(0.485, 0.0, 0.0).with_rotation(Quat::from_rotation_y(FRAC_PI_2))),
            (Glyphe::Trion, Transform::from_xyz(-0.485, 0.0, 0.0).with_rotation(Quat::from_rotation_y(-FRAC_PI_2))),
        ];
        for (g, t) in faces { c.spawn((Mesh3d(r.face.clone()), MeshMaterial3d(r.faces[&(p.sorte, g)].clone()), t)); }
        /* les 8 blocs de coin : les deux bouts d'une grande diagonale portent le même signal, marquage (x xor z, y xor z) */
        for x in 0..2 { for y in 0..2 { for z in 0..2 {
            let k = (((x ^ z) << 1) | (y ^ z)) as usize;
            let pos = vec3(x as f32 - 0.5, y as f32 - 0.5, z as f32 - 0.5) * 0.9;
            c.spawn((Mesh3d(r.coin.clone()), MeshMaterial3d(r.coins[&(p.sorte, k)].clone()), Transform::from_translation(pos)));
        } } }
    });
}

/// entrer dans une partie : le monde remplace l'ancien, les bions sont reposés
fn entrer(m: Monde, etat: &mut Etat, monde: &mut Monde, commands: &mut Commands, rendu: Option<&Rendu>, anciens: &Query<Entity, With<BionPose>>, occ: &mut Occupe) {
    *monde = m;
    etat.jeu = true;
    etat.menu = false;
    etat.console = false;
    etat.x = 0;
    etat.y = 0;
    etat.z = 0;
    etat.attente = 0.2;
    if let Some(r) = rendu { refaire(commands, monde, r, anciens, occ); }
    let t = format!("{} {}{}", if monde.mode == 0 { "◇" } else { "◈" }, monde.nom, if monde.op { " · ✦ /op" } else { "" });
    dire(etat, t, 2.5);
    /* la première fois dans cette partie : l'aide (les touches de base), une fois */
    if !monde.aide_vue {
        monde.aide_vue = true;
        garder(monde);
        etat.aide = true;
    }
}

/* ------------------------------------------------------------------ les touches : changeables (~/xerboxion/jeu/touches.json)
   (05.12, RS-7 sur son Mac, clavier suisse : « au moins il faut expliquer les touches de base, parce que là ça marche pas sur le Mac ; et il
   faut pouvoir changer les touches, parce qu'il y a des ordis où des touches ne fonctionnent pas »). Chaque geste a UNE touche à lui,
   changeable (l'écran ⌨ touches : dans le départ et dans l'aide), et parfois des touches de secours fixes (les flèches, ⌫…). Le
   déplacement suit les touches PHYSIQUES (KeyCode : WASD reste à sa place sur un clavier QWERTZ ou AZERTY) ; la console s'ouvre aussi par
   le CARACTÈRE « / » (Maj+7 sur le clavier suisse), lu dans le texte tapé. Fixes : Esc (le menu), 1 à 8 (la sorte), F11, Ctrl+Q.
   La manette garde ses gestes. */

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Geste { Avant, Arriere, Gauche, Droite, Monter, Descendre, TournerG, TournerD, Poser, Enlever, Clickion, Craft, Wiki, Koins, Mode, Console, Aide }

impl Geste {
    const TOUS: [Geste; 17] = [Geste::Avant, Geste::Arriere, Geste::Gauche, Geste::Droite, Geste::Monter, Geste::Descendre, Geste::TournerG,
        Geste::TournerD, Geste::Poser, Geste::Enlever, Geste::Clickion, Geste::Craft, Geste::Wiki, Geste::Koins, Geste::Mode, Geste::Console, Geste::Aide];
    /// son nom dans touches.json
    fn id(self) -> &'static str {
        match self { Geste::Avant => "avant", Geste::Arriere => "arriere", Geste::Gauche => "gauche", Geste::Droite => "droite", Geste::Monter => "monter",
            Geste::Descendre => "descendre", Geste::TournerG => "tourner-gauche", Geste::TournerD => "tourner-droite", Geste::Poser => "poser",
            Geste::Enlever => "enlever", Geste::Clickion => "clickion", Geste::Craft => "craft", Geste::Wiki => "wiki", Geste::Koins => "koins",
            Geste::Mode => "mode", Geste::Console => "console", Geste::Aide => "aide" }
    }
    /// le glyphe et le mot de l'aide (peu de texte : un glyphe, une touche, un mot)
    fn signe(self) -> &'static str {
        match self { Geste::Avant => "↑", Geste::Arriere => "↓", Geste::Gauche => "←", Geste::Droite => "→", Geste::Monter => "⇡", Geste::Descendre => "⇣",
            Geste::TournerG => "↶", Geste::TournerD => "↷", Geste::Poser => "▣", Geste::Enlever => "✕", Geste::Clickion => "◈", Geste::Craft => "⚒",
            Geste::Wiki => "¶", Geste::Koins => "⊞", Geste::Mode => "◇", Geste::Console => "✦", Geste::Aide => "?" }
    }
    fn mot(self) -> &'static str {
        match self { Geste::Avant => "avancer", Geste::Arriere => "reculer", Geste::Gauche => "gauche", Geste::Droite => "droite", Geste::Monter => "monter",
            Geste::Descendre => "descendre", Geste::TournerG => "tourner", Geste::TournerD => "tourner", Geste::Poser => "poser", Geste::Enlever => "enlever",
            Geste::Clickion => "clickion", Geste::Craft => "craft", Geste::Wiki => "wiki", Geste::Koins => "koins", Geste::Mode => "mode",
            Geste::Console => "console", Geste::Aide => "aide" }
    }
    fn defaut(self) -> KeyCode {
        match self { Geste::Avant => KeyCode::KeyW, Geste::Arriere => KeyCode::KeyS, Geste::Gauche => KeyCode::KeyA, Geste::Droite => KeyCode::KeyD,
            Geste::Monter => KeyCode::KeyR, Geste::Descendre => KeyCode::KeyF, Geste::TournerG => KeyCode::KeyQ, Geste::TournerD => KeyCode::KeyE,
            Geste::Poser => KeyCode::Space, Geste::Enlever => KeyCode::KeyX, Geste::Clickion => KeyCode::KeyC, Geste::Craft => KeyCode::KeyT,
            Geste::Wiki => KeyCode::KeyG, Geste::Koins => KeyCode::Tab, Geste::Mode => KeyCode::KeyM, Geste::Console => KeyCode::Enter, Geste::Aide => KeyCode::KeyH }
    }
    /// les touches de secours, fixes (elles marchent même quand la touche du geste a été changée)
    fn secours(self) -> &'static [KeyCode] {
        match self { Geste::Avant => &[KeyCode::ArrowUp], Geste::Arriere => &[KeyCode::ArrowDown], Geste::Gauche => &[KeyCode::ArrowLeft],
            Geste::Droite => &[KeyCode::ArrowRight], Geste::Monter => &[KeyCode::PageUp], Geste::Descendre => &[KeyCode::PageDown],
            Geste::Poser => &[KeyCode::NumpadEnter], Geste::Enlever => &[KeyCode::Backspace, KeyCode::Delete], _ => &[] }
    }
    /// le geste à la manette (inchangé)
    fn manette(self) -> &'static str {
        match self { Geste::Avant | Geste::Arriere | Geste::Gauche | Geste::Droite => "✛", Geste::Monter => "RT", Geste::Descendre => "LT",
            Geste::TournerG | Geste::TournerD => "stick ↻", Geste::Poser => "A", Geste::Enlever => "B", Geste::Clickion => "Y", Geste::Craft => "X",
            Geste::Koins => "⊞", Geste::Mode => "⧉", Geste::Console => "☰ + Y", Geste::Wiki | Geste::Aide => "" }
    }
}

/// les touches fixes : jamais données à un geste (Esc ouvre le menu, 1 à 8 la sorte, F11 le plein écran, Ctrl la sortie, Cmd au système)
const FIXES: &[KeyCode] = &[KeyCode::Escape, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6,
    KeyCode::Digit7, KeyCode::Digit8, KeyCode::F11, KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight];

/// les touches qu'un geste peut prendre, par leur nom dans touches.json (le nom de KeyCode : « KeyW », « Space », « ArrowUp »…)
const CODES: &[KeyCode] = &[
    KeyCode::KeyA, KeyCode::KeyB, KeyCode::KeyC, KeyCode::KeyD, KeyCode::KeyE, KeyCode::KeyF, KeyCode::KeyG, KeyCode::KeyH, KeyCode::KeyI, KeyCode::KeyJ,
    KeyCode::KeyK, KeyCode::KeyL, KeyCode::KeyM, KeyCode::KeyN, KeyCode::KeyO, KeyCode::KeyP, KeyCode::KeyQ, KeyCode::KeyR, KeyCode::KeyS, KeyCode::KeyT,
    KeyCode::KeyU, KeyCode::KeyV, KeyCode::KeyW, KeyCode::KeyX, KeyCode::KeyY, KeyCode::KeyZ,
    KeyCode::Digit0, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
    KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5, KeyCode::F6, KeyCode::F7, KeyCode::F8, KeyCode::F9, KeyCode::F10, KeyCode::F11, KeyCode::F12,
    KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::Space, KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Tab,
    KeyCode::Backspace, KeyCode::Delete, KeyCode::Insert, KeyCode::Home, KeyCode::End, KeyCode::PageUp, KeyCode::PageDown, KeyCode::Escape,
    KeyCode::Minus, KeyCode::Equal, KeyCode::BracketLeft, KeyCode::BracketRight, KeyCode::Backslash, KeyCode::Semicolon, KeyCode::Quote, KeyCode::Backquote,
    KeyCode::Comma, KeyCode::Period, KeyCode::Slash, KeyCode::IntlBackslash,
    KeyCode::Numpad0, KeyCode::Numpad1, KeyCode::Numpad2, KeyCode::Numpad3, KeyCode::Numpad4, KeyCode::Numpad5, KeyCode::Numpad6, KeyCode::Numpad7,
    KeyCode::Numpad8, KeyCode::Numpad9, KeyCode::NumpadAdd, KeyCode::NumpadSubtract, KeyCode::NumpadMultiply, KeyCode::NumpadDivide, KeyCode::NumpadDecimal,
    KeyCode::ShiftLeft, KeyCode::ShiftRight, KeyCode::AltLeft, KeyCode::AltRight, KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft,
    KeyCode::SuperRight, KeyCode::CapsLock, KeyCode::ContextMenu, KeyCode::IntlRo, KeyCode::IntlYen, KeyCode::NumpadEqual, KeyCode::NumpadComma,
];

fn nom_code(k: KeyCode) -> String { format!("{:?}", k) }
fn code_de(nom: &str) -> Option<KeyCode> { CODES.iter().copied().find(|k| nom_code(*k) == nom) }

/// l'étiquette d'une touche quand on ne sait que sa place (les valeurs par défaut) ; une touche changée garde ce que le clavier a écrit dessus
fn etiquette(k: KeyCode) -> String {
    let n = nom_code(k);
    let s = match k {
        KeyCode::Space => "␣", KeyCode::Enter => "⏎", KeyCode::NumpadEnter => "⏎ pavé", KeyCode::Tab => "⇥", KeyCode::Backspace => "⌫",
        KeyCode::Delete => "⌦", KeyCode::Escape => "Esc", KeyCode::ArrowUp => "↑", KeyCode::ArrowDown => "↓", KeyCode::ArrowLeft => "←",
        KeyCode::ArrowRight => "→", KeyCode::PageUp => "⇞", KeyCode::PageDown => "⇟", KeyCode::Home => "⇱", KeyCode::End => "⇲",
        KeyCode::ShiftLeft | KeyCode::ShiftRight => "⇧", KeyCode::AltLeft | KeyCode::AltRight => "⌥", KeyCode::CapsLock => "⇪",
        _ => {
            if let Some(l) = n.strip_prefix("Key") { return l.to_string(); }
            if let Some(d) = n.strip_prefix("Digit") { return d.to_string(); }
            return n;
        }
    };
    s.to_string()
}

/// l'étiquette d'une touche qu'on vient de presser : le caractère qu'elle écrit sur CE clavier (« Ö », « § »), sinon celle de sa place
fn etiquette_lue(k: KeyCode, logique: &Key) -> String {
    match logique {
        Key::Character(c) if !c.trim().is_empty() && c.chars().all(|x| !x.is_control()) => c.to_uppercase(),
        _ => etiquette(k),
    }
}

#[derive(Resource)]
struct Touches { lies: HashMap<Geste, (KeyCode, String)>, chemin: PathBuf }

#[derive(Serialize, Deserialize)]
struct ToucheLue { code: String, #[serde(default)] nom: String }

#[derive(Serialize, Deserialize)]
struct FichierTouches { v: u32, touches: std::collections::BTreeMap<String, ToucheLue> }

impl Touches {
    fn par_defaut(chemin: PathBuf) -> Touches {
        Touches { lies: Geste::TOUS.iter().map(|g| (*g, (g.defaut(), etiquette(g.defaut())))).collect(), chemin }
    }
    /// touches.json lu (un geste inconnu, une touche illisible ou fixe : sa valeur par défaut) ; créé avec les valeurs par défaut s'il manque
    fn charger(chemin: PathBuf) -> Touches {
        let mut t = Touches::par_defaut(chemin);
        match std::fs::read_to_string(&t.chemin).ok().and_then(|s| serde_json::from_str::<FichierTouches>(&s).ok()) {
            Some(f) => {
                for g in Geste::TOUS {
                    if let Some(k) = f.touches.get(g.id()).and_then(|l| code_de(&l.code).filter(|k| !FIXES.contains(k)).map(|k| (k, l.nom.clone()))) {
                        let nom = if k.1.trim().is_empty() { etiquette(k.0) } else { k.1 };
                        t.lies.insert(g, (k.0, nom));
                    }
                }
            }
            None => { if !t.chemin.exists() { t.garder(); } }
        }
        t
    }
    fn garder(&self) {
        let touches = Geste::TOUS.iter().map(|g| {
            let (k, nom) = self.lies.get(g).cloned().unwrap_or((g.defaut(), etiquette(g.defaut())));
            (g.id().to_string(), ToucheLue { code: nom_code(k), nom })
        }).collect();
        if let Some(d) = self.chemin.parent() { let _ = std::fs::create_dir_all(d); }
        if let Ok(s) = serde_json::to_string_pretty(&FichierTouches { v: 1, touches }) { let _ = std::fs::write(&self.chemin, s); }
    }
    fn code(&self, g: Geste) -> KeyCode { self.lies.get(&g).map(|x| x.0).unwrap_or(g.defaut()) }
    fn nom(&self, g: Geste) -> String { self.lies.get(&g).map(|x| x.1.clone()).unwrap_or_else(|| etiquette(g.defaut())) }
    fn tenu(&self, c: &ButtonInput<KeyCode>, g: Geste) -> bool { c.pressed(self.code(g)) || g.secours().iter().any(|k| c.pressed(*k)) }
    fn appui(&self, c: &ButtonInput<KeyCode>, g: Geste) -> bool { c.just_pressed(self.code(g)) || g.secours().iter().any(|k| c.just_pressed(*k)) }
    /// donner la touche `k` au geste `g` : une touche fixe ou de secours d'un autre geste est refusée ; prise par un autre geste, les deux
    /// échangent leurs touches. Enregistré aussitôt.
    fn lier(&mut self, g: Geste, k: KeyCode, nom: String) -> Result<String, String> {
        if FIXES.contains(&k) { return Err(format!("◌ {} reste fixe", nom)); }
        if let Some(a) = Geste::TOUS.iter().find(|a| **a != g && a.secours().contains(&k)) { return Err(format!("◌ {} : déjà {} {}", nom, a.signe(), a.mot())); }
        let ancien = self.lies.get(&g).cloned().unwrap_or((g.defaut(), etiquette(g.defaut())));
        let echange = Geste::TOUS.iter().copied().find(|a| *a != g && self.code(*a) == k);
        if let Some(a) = echange { self.lies.insert(a, ancien.clone()); }
        self.lies.insert(g, (k, nom.clone()));
        self.garder();
        Ok(match echange {
            Some(a) => format!("{} {} → {} · {} {} → {}", g.signe(), g.mot(), nom, a.signe(), a.mot(), ancien.1),
            None => format!("{} {} → {}", g.signe(), g.mot(), nom),
        })
    }
    fn remettre(&mut self) { let c = self.chemin.clone(); *self = Touches::par_defaut(c); self.garder(); }
}

/* ------------------------------------------------------------------ les entrées : clavier ou manette */

/// les lettres tapées dans la frame (la console, le filtre de l'écran de départ) : le TEXTE tapé, sinon le caractère de la touche logique
/// (« / » = Maj+7 sur un clavier suisse : lu par ce qu'il écrit, pas par sa place) ; Retour arrière compté à part ; la première touche de la
/// frame gardée avec son étiquette (l'écran ⌨ touches)
fn lettres(mut lus: MessageReader<KeyboardInput>, temps: Res<Time>, mut etat: ResMut<Etat>) {
    etat.attente = (etat.attente - temps.delta_secs()).max(0.0);
    etat.lettres.clear();
    etat.retours = 0;
    etat.touche = None;
    for ev in lus.read() {
        if ev.state != ButtonState::Pressed { continue; }
        if etat.touche.is_none() && !ev.repeat { etat.touche = Some((ev.key_code, etiquette_lue(ev.key_code, &ev.logical_key))); }
        if ev.logical_key == Key::Backspace { etat.retours += 1; continue; }
        let texte = match (&ev.text, &ev.logical_key) { (Some(t), _) => t.to_string(), (None, Key::Character(c)) => c.to_string(), _ => String::new() };
        for c in texte.chars() { if !c.is_control() { etat.lettres.push(c); } }
    }
}

/// l'aide et l'écran ⌨ touches : quand l'un est ouvert, il prend le clavier et la manette (les autres systèmes s'arrêtent)
fn aide_touches(clavier: Res<ButtonInput<KeyCode>>, manettes: Query<&Gamepad>, mut etat: ResMut<Etat>, mut touches: ResMut<Touches>) {
    if !etat.aide && !etat.ecran_touches { return; }
    let pad = |b: GamepadButton| manettes.iter().any(|m| m.just_pressed(b));
    let ok = clavier.just_pressed(KeyCode::Enter) || clavier.just_pressed(KeyCode::NumpadEnter) || clavier.just_pressed(KeyCode::Space) || pad(GamepadButton::South);
    let retour = clavier.just_pressed(KeyCode::Escape) || pad(GamepadButton::East);
    etat.saute = true;
    if etat.ecran_touches {
        let n = Geste::TOUS.len() + 1;
        if etat.touches_attend {
            /* la touche suivante devient celle du geste ; Esc annule */
            if retour { etat.touches_attend = false; return; }
            if let Some((k, nom)) = etat.touche.clone() {
                etat.touches_attend = false;
                let g = Geste::TOUS[etat.touches_choix.min(Geste::TOUS.len() - 1)];
                let texte = match touches.lier(g, k, nom) { Ok(x) | Err(x) => x };
                dire(&mut etat, texte, 2.5);
            }
            return;
        }
        if retour {
            etat.ecran_touches = false;
            etat.aide = etat.touches_depuis_aide;
            return;
        }
        /* les flèches et la croix : fixes ici (si une touche ne marche pas, on peut toujours revenir la changer) */
        let mut c = etat.touches_choix as i32;
        if clavier.just_pressed(KeyCode::ArrowUp) || pad(GamepadButton::DPadUp) { c -= 1; }
        if clavier.just_pressed(KeyCode::ArrowDown) || pad(GamepadButton::DPadDown) { c += 1; }
        etat.touches_choix = c.rem_euclid(n as i32) as usize;
        if ok {
            if etat.touches_choix < Geste::TOUS.len() {
                etat.touches_attend = true;
            } else {
                touches.remettre();
                dire(&mut etat, "↺ les touches par défaut".into(), 2.0);
            }
        }
        return;
    }
    /* l'aide : la touche de l'aide ou Esc la ferment ; ⏎ ouvre l'écran ⌨ touches */
    if retour || touches.appui(&clavier, Geste::Aide) { etat.aide = false; return; }
    if ok { etat.ecran_touches = true; etat.touches_depuis_aide = true; etat.touches_choix = 0; }
}

fn touches_fenetre(clavier: Res<ButtonInput<KeyCode>>, mut fenetres: Query<&mut Window>, mut sortie: MessageWriter<AppExit>, monde: Res<Monde>) {
    if (clavier.pressed(KeyCode::ControlLeft) || clavier.pressed(KeyCode::ControlRight)) && clavier.just_pressed(KeyCode::KeyQ) { garder(&monde); sortie.write(AppExit::Success); return; }
    if clavier.just_pressed(KeyCode::F11) { if let Ok(mut f) = fenetres.single_mut() { f.mode = if matches!(f.mode, WindowMode::Windowed) { WindowMode::BorderlessFullscreen(MonitorSelection::Current) } else { WindowMode::Windowed }; } }
}

fn vue_liste(n: usize, choix: usize, h: usize) -> std::ops::Range<usize> {
    if n <= h { return 0..n; }
    let debut = choix.saturating_sub(h / 2).min(n - h);
    debut..debut + h
}

/// l'écran de départ : 0 les parties (nouvelle ou continuer), 1 le mode, 2 le point de départ (rien ou un ploxion du registre)
#[allow(clippy::too_many_arguments)]
fn depart(clavier: Res<ButtonInput<KeyCode>>, manettes: Query<&Gamepad>, temps: Res<Time>, mut etat: ResMut<Etat>, mut monde: ResMut<Monde>,
          registre: Res<Registre>, mut commands: Commands, rendu: Option<Res<Rendu>>, anciens: Query<Entity, With<BionPose>>, mut occ: ResMut<Occupe>, mut orb: ResMut<Orbite>,
          touches: Res<Touches>) {
    if etat.jeu || etat.monde { return; }
    let dt = temps.delta_secs();
    orb.lacet += dt * 0.08;
    if etat.parties_a_lire { etat.parties = parties(); etat.parties_a_lire = false; }
    if etat.aide || etat.ecran_touches { return; }
    if etat.liste_version != registre.version || etat.liste_filtre != etat.filtre {
        let q = plat(&etat.filtre);
        let l: Vec<usize> = registre.liste.iter().enumerate()
            .filter(|(_, p)| q.is_empty() || plat(&p.nom).contains(q.as_str()) || plat(&p.id).contains(q.as_str()))
            .map(|(i, _)| i).collect();
        etat.depart_liste = l;
        etat.liste_version = registre.version;
        etat.liste_filtre = etat.filtre.clone();
    }
    if etat.attente > 0.0 { return; }
    let appui = |k: &[KeyCode], b: &[GamepadButton]| k.iter().any(|k| clavier.just_pressed(*k)) || manettes.iter().any(|m| b.iter().any(|b| m.just_pressed(*b)));
    let tenu = |k: &[KeyCode]| k.iter().any(|k| clavier.pressed(*k));
    let etape = etat.etape;
    /* à l'étape 2, les lettres vont au filtre ; ailleurs Retour arrière revient d'un pas */
    if etape == 2 {
        let l: String = etat.lettres.chars().filter(|c| !c.is_whitespace()).collect();
        if !l.is_empty() { etat.filtre.push_str(&l); etat.choix = 0; }
        let r = etat.retours;
        if r > 0 {
            if etat.filtre.is_empty() { etat.etape = 1; etat.choix = etat.mode_choisi; return; }
            for _ in 0..r { etat.filtre.pop(); }
            etat.choix = 0;
        }
    } else if etat.retours > 0 && etape > 0 {
        etat.etape -= 1;
        etat.choix = 0;
        return;
    }
    let libre = etape != 2;
    let mut dz = 0i32;
    /* ↑ ↓ toujours ; la touche d'« avancer » et de « reculer » (W S par défaut) hors du filtre, où les lettres s'écrivent */
    if tenu(&[KeyCode::ArrowUp]) || (libre && touches.tenu(&clavier, Geste::Avant)) { dz -= 1; }
    if tenu(&[KeyCode::ArrowDown]) || (libre && touches.tenu(&clavier, Geste::Arriere)) { dz += 1; }
    for m in &manettes {
        let s = m.left_stick();
        if s.y > 0.5 { dz -= 1; } else if s.y < -0.5 { dz += 1; }
        if m.pressed(GamepadButton::DPadUp) { dz -= 1; }
        if m.pressed(GamepadButton::DPadDown) { dz += 1; }
    }
    let n = (match etape { 0 => 2 + etat.parties.len(), 1 => MODES_DEPART.len(), _ => 2 + etat.depart_liste.len() }) as i32;
    let mut c = etat.choix as i32;
    etat.repete -= dt;
    if dz != 0 {
        if etat.repete <= 0.0 { c += dz.signum(); etat.repete = 0.16; }
    } else {
        etat.repete = 0.0;
    }
    if appui(&[KeyCode::PageUp], &[GamepadButton::LeftTrigger, GamepadButton::LeftTrigger2]) { c -= 10; }
    if appui(&[KeyCode::PageDown], &[GamepadButton::RightTrigger, GamepadButton::RightTrigger2]) { c += 10; }
    etat.choix = c.clamp(0, (n - 1).max(0)) as usize;
    if appui(&[KeyCode::Escape], &[GamepadButton::East]) {
        if etape > 0 {
            etat.etape -= 1;
            etat.choix = if etape == 2 { etat.mode_choisi } else { 0 };
            etat.filtre.clear();
        }
        return;
    }
    if !appui(&[KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space], &[GamepadButton::South, GamepadButton::Start]) { return; }
    let choix = etat.choix;
    match etape {
        0 => {
            if choix == 0 { etat.etape = 1; etat.choix = 0; return; }
            /* la dernière ligne : l'écran ⌨ touches */
            if choix == 1 + etat.parties.len() { etat.ecran_touches = true; etat.touches_depuis_aide = false; etat.touches_choix = 0; return; }
            let Some((chemin, _)) = etat.parties.get(choix - 1).cloned() else { return };
            match lire(&chemin) {
                Some(m) => entrer(m, &mut etat, &mut monde, &mut commands, rendu.as_deref(), &anciens, &mut occ),
                None => dire(&mut etat, "◌ partie illisible".into(), 2.0),
            }
        }
        1 => {
            let (g, nom, jouable) = MODES_DEPART[choix.min(MODES_DEPART.len() - 1)];
            if jouable && nom == "monde" {
                /* ∞ monde : les bions de la dernière partie s'effacent (ils reviennent avec elle), le monde de notre univers s'ouvre */
                for e in anciens.iter() { commands.entity(e).despawn(); }
                occ.0.clear();
                infini::entrer(&mut commands, &mut etat, "M500");
            } else if jouable {
                etat.mode_choisi = choix;
                etat.etape = 2;
                etat.choix = 0;
                etat.filtre.clear();
            } else {
                dire(&mut etat, format!("{} {} · ◌ à venir", g, nom), 2.0);
            }
        }
        _ => {
            let plox: Option<Plox> = match choix {
                0 => None,
                1 => {
                    let l = &etat.depart_liste;
                    if l.is_empty() { None } else { registre.liste.get(l[hasard() % l.len()]).cloned() }
                }
                k => etat.depart_liste.get(k - 2).and_then(|i| registre.liste.get(*i)).cloned(),
            };
            let m = nouvelle(etat.mode_choisi, plox.as_ref());
            entrer(m, &mut etat, &mut monde, &mut commands, rendu.as_deref(), &anciens, &mut occ);
        }
    }
}

fn ouvrir_console(e: &mut Etat, manette: bool) {
    e.console = true;
    e.menu = false;
    e.ligne = "/".into();
    e.prop = if manette { Some(0) } else { None };
    e.saute = true;
}

fn fermer_console(e: &mut Etat) {
    e.console = false;
    e.ligne.clear();
    e.prop = None;
    e.props.clear();
    e.saute = true;
}

fn sorte_par_nom(a: &str) -> Option<usize> {
    let p = plat(a);
    if p.is_empty() { return None; }
    if let Ok(n) = p.parse::<usize>() { if (1..=8).contains(&n) { return Some(n - 1); } }
    Sorte::TOUTES.iter().position(|s| plat(s.nom()).starts_with(p.as_str()) || s.signe() == a)
}

/// ce que la console propose (la manette choisit dans cette liste, le clavier la complète avec Tab)
fn propositions(etat: &Etat, monde: &Monde, reg: &Registre) -> Vec<String> {
    let l = plat(etat.ligne.trim_start());
    let mut v: Vec<String> = Vec::new();
    if let Some(q) = l.strip_prefix("/wiki ") {
        let q = q.trim();
        for e in liste_wiki(monde, reg) {
            let f = fiche(e, reg);
            if q.is_empty() || plat(&f.id).contains(q) || plat(&f.nom).contains(q) {
                v.push(format!("/wiki {}", f.id));
                if v.len() >= 6 { break; }
            }
        }
        return v;
    }
    let mut tout: Vec<String> = Vec::new();
    if monde.op {
        tout.push("/tp 0 0 0".into());
        tout.push(format!("/give {} 27", Sorte::TOUTES[etat.sorte].nom()));
        tout.push("/mode survie".into());
        tout.push("/mode créatif".into());
    }
    tout.push("/wiki".into());
    tout.push("/bench".into());
    if monde.op { for k in 1..8 { tout.push(format!("/give {} 27", Sorte::TOUTES[(etat.sorte + k) % 8].nom())); } }
    for p in tout {
        if plat(&p).starts_with(l.as_str()) { v.push(p); }
        if v.len() >= 6 { break; }
    }
    v
}

/// un ordre de la console ; /tp /give /mode demandent /op, /wiki est à tous
fn commande(cmd: &str, etat: &mut Etat, monde: &mut Monde, reg: &Registre) -> String {
    let mots: Vec<&str> = cmd.split_whitespace().collect();
    let Some(tete) = mots.first() else { return String::new() };
    let tete = plat(tete.trim_start_matches('/'));
    let reste = plat(&mots[1..].join(" "));
    match tete.as_str() {
        "tp" => {
            if !monde.op { return "◌ /tp : /op".into(); }
            let v: Vec<i32> = mots[1..].iter().filter_map(|m| m.parse::<i32>().ok()).collect();
            if v.len() < 3 { return "◌ /tp x y z".into(); }
            etat.x = v[0];
            etat.y = v[1].max(0);
            etat.z = v[2];
            format!("✦ tp {} {} {}", etat.x, etat.y, etat.z)
        }
        "give" => {
            if !monde.op { return "◌ /give : /op".into(); }
            let Some(s) = mots.get(1).and_then(|a| sorte_par_nom(a)) else { return "◌ /give sorte n".into() };
            let n = mots.get(2).and_then(|a| a.parse::<u32>().ok()).unwrap_or(27).min(9999);
            monde.stock[s] = monde.stock[s].saturating_add(n);
            garder(monde);
            let t = Sorte::TOUTES[s];
            format!("✦ + {} {} {}", n, t.signe(), t.nom())
        }
        "mode" => {
            if !monde.op { return "◌ /mode : /op".into(); }
            if reste.starts_with('s') || reste == "0" { monde.mode = 0; }
            else if reste.starts_with('c') || reste == "1" { monde.mode = 1; }
            else { return "◌ /mode survie | créatif".into(); }
            garder(monde);
            format!("✦ mode {}", MODES[monde.mode.min(1) as usize])
        }
        "wiki" => {
            let liste = liste_wiki(monde, reg);
            if reste.is_empty() { etat.menu = true; etat.page = 2; return "¶".into(); }
            let exact = liste.iter().position(|e| plat(&fiche(*e, reg).id) == reste);
            let proche = exact.or_else(|| liste.iter().position(|e| { let f = fiche(*e, reg); plat(&f.nom).contains(reste.as_str()) || plat(&f.id).contains(reste.as_str()) }));
            if let Some(i) = proche {
                etat.menu = true;
                etat.page = 2;
                etat.choix_page[2] = i;
                let f = fiche(liste[i], reg);
                return format!("¶ {} {}", f.signe, f.nom);
            }
            let connu = base_index(&reste).map(|i| BASES[i].nom.to_string()).or_else(|| reg.cherche(&reste).map(|p| p.nom.clone()));
            match connu { Some(nom) => format!("◌ ¶ {} : pas encore", nom), None => format!("◌ ¶ {} ?", reste) }
        }
        "bench" | "benchmark" => lancer_bench(reste.starts_with('x') || reste.starts_with('f')),
        _ => "◌ /tp /give /mode /wiki /bench".into(),
    }
}

/// la console /op : « / » au clavier, Start + Y à la manette
fn console(clavier: Res<ButtonInput<KeyCode>>, manettes: Query<&Gamepad>, mut etat: ResMut<Etat>, mut monde: ResMut<Monde>, registre: Res<Registre>) {
    if !etat.jeu || etat.aide || etat.ecran_touches || etat.attente > 0.0 { return; }
    if !etat.console {
        if etat.lettres.contains('/') { ouvrir_console(&mut etat, false); }
        return;
    }
    let pad = |b: GamepadButton| manettes.iter().any(|m| m.just_pressed(b));
    let l = etat.lettres.clone();
    if !l.is_empty() { etat.ligne.push_str(&l); etat.prop = None; }
    let r = etat.retours;
    if r > 0 {
        for _ in 0..r { etat.ligne.pop(); }
        etat.prop = None;
        if etat.ligne.is_empty() { fermer_console(&mut etat); return; }
    }
    if clavier.just_pressed(KeyCode::Escape) || pad(GamepadButton::East) { fermer_console(&mut etat); return; }
    let props = propositions(&etat, &monde, &registre);
    let np = props.len();
    if np == 0 {
        etat.prop = None;
    } else {
        if clavier.just_pressed(KeyCode::ArrowUp) || pad(GamepadButton::DPadUp) {
            etat.prop = Some(match etat.prop { None | Some(0) => np - 1, Some(i) => i - 1 });
        }
        if clavier.just_pressed(KeyCode::ArrowDown) || pad(GamepadButton::DPadDown) {
            etat.prop = Some(match etat.prop { None => 0, Some(i) => (i + 1) % np });
        }
        if let Some(i) = etat.prop { if i >= np { etat.prop = Some(np - 1); } }
    }
    if clavier.just_pressed(KeyCode::Tab) || pad(GamepadButton::West) {
        if let Some(p) = props.get(etat.prop.unwrap_or(0)) { etat.ligne = format!("{} ", p.trim_end()); etat.prop = None; }
    }
    let au_clavier = clavier.just_pressed(KeyCode::Enter) || clavier.just_pressed(KeyCode::NumpadEnter);
    let a_la_manette = pad(GamepadButton::South);
    if au_clavier || a_la_manette {
        let choisi = match etat.prop { Some(i) => props.get(i).cloned(), None if a_la_manette => props.first().cloned(), None => None };
        let cmd = choisi.unwrap_or_else(|| etat.ligne.clone());
        let rep = commande(&cmd, &mut etat, &mut monde, &registre);
        let trace = format!("{}  {}", cmd.trim(), rep);
        etat.journal.push(trace);
        if etat.journal.len() > 5 { etat.journal.remove(0); }
        dire(&mut etat, rep, 2.5);
        fermer_console(&mut etat);
        return;
    }
    etat.props = propositions(&etat, &monde, &registre);
}

fn basculer_menu(e: &mut Etat, page: usize) {
    if e.menu && e.page == page { e.menu = false; return; }
    e.menu = true;
    e.page = page;
    if page == 0 { e.choix_page[0] = e.sorte; }
}

#[allow(clippy::too_many_arguments)]
fn entrees(clavier: Res<ButtonInput<KeyCode>>, manettes: Query<&Gamepad>, temps: Res<Time>, mut etat: ResMut<Etat>, mut monde: ResMut<Monde>,
           mut orb: ResMut<Orbite>, mut commands: Commands, rendu: Option<Res<Rendu>>, anciens: Query<Entity, With<BionPose>>, mut occ: ResMut<Occupe>,
           registre: Res<Registre>, touches: Res<Touches>, mut mains: ResMut<mains::Mains>) {
    if std::mem::take(&mut etat.saute) || !etat.jeu || etat.console || etat.aide || etat.ecran_touches || etat.attente > 0.0 { return; }
    let geste = |g: Geste| touches.appui(&clavier, g);
    let tient = |g: Geste| touches.tenu(&clavier, g);
    let dt = temps.delta_secs();
    let appui = |k: &[KeyCode], b: &[GamepadButton]| k.iter().any(|k| clavier.just_pressed(*k)) || manettes.iter().any(|m| b.iter().any(|b| m.just_pressed(*b)));
    let pad = |b: GamepadButton| manettes.iter().any(|m| m.just_pressed(b));
    /* Start + Y : la console /op ; Start seul (au relâché) : le menu */
    if pad(GamepadButton::Start) { etat.start_tenu = true; etat.start_combo = false; }
    if pad(GamepadButton::North) && manettes.iter().any(|m| m.pressed(GamepadButton::Start)) {
        etat.start_combo = true;
        ouvrir_console(&mut etat, true);
        return;
    }
    if manettes.iter().any(|m| m.just_released(GamepadButton::Start)) {
        let bascule = etat.start_tenu && !etat.start_combo;
        etat.start_tenu = false;
        etat.start_combo = false;
        if bascule { let p = etat.page; basculer_menu(&mut etat, p); return; }
    }
    /* l'aide : H (la touche du geste « aide ») */
    if geste(Geste::Aide) { etat.aide = true; etat.menu = false; return; }
    /* les koins : le bouton Xbox ou Tab ; la table de craft : X ou T ; le wiki : G ; Échap ouvre et ferme le menu (les touches : touches.json) */
    if geste(Geste::Koins) || pad(GamepadButton::Mode) { basculer_menu(&mut etat, 0); return; }
    if geste(Geste::Craft) || pad(GamepadButton::West) { basculer_menu(&mut etat, 1); return; }
    if geste(Geste::Wiki) { basculer_menu(&mut etat, 2); return; }
    if appui(&[KeyCode::Escape], &[]) { etat.menu = !etat.menu; return; }
    /* la console : ⏎ (la touche du geste), ou le caractère « / » (lu dans le texte tapé, système console) */
    if !etat.menu && geste(Geste::Console) { ouvrir_console(&mut etat, false); return; }
    /* la direction : les touches PHYSIQUES (WASD reste à sa place sur un clavier suisse ou français), les flèches, le stick gauche, la croix */
    let mut d = IVec3::ZERO;
    if tient(Geste::Gauche) { d.x -= 1; }
    if tient(Geste::Droite) { d.x += 1; }
    if tient(Geste::Avant) { d.z -= 1; }
    if tient(Geste::Arriere) { d.z += 1; }
    if tient(Geste::Monter) { d.y += 1; }
    if tient(Geste::Descendre) { d.y -= 1; }
    let mut cam = Vec2::ZERO;
    for m in &manettes {
        let s = m.left_stick();
        if s.x < -0.5 { d.x -= 1; } else if s.x > 0.5 { d.x += 1; }
        if s.y > 0.5 { d.z -= 1; } else if s.y < -0.5 { d.z += 1; }
        if m.pressed(GamepadButton::DPadLeft) { d.x -= 1; }
        if m.pressed(GamepadButton::DPadRight) { d.x += 1; }
        if m.pressed(GamepadButton::DPadUp) { d.z -= 1; }
        if m.pressed(GamepadButton::DPadDown) { d.z += 1; }
        if m.pressed(GamepadButton::RightTrigger2) { d.y += 1; }
        if m.pressed(GamepadButton::LeftTrigger2) { d.y -= 1; }
        cam += m.right_stick();
    }
    if !etat.menu {
        if tient(Geste::TournerD) { cam.x += 1.0; }
        if tient(Geste::TournerG) { cam.x -= 1.0; }
    }
    orb.lacet += cam.x * dt * 1.8;
    orb.tangage = (orb.tangage + cam.y * dt * 1.2).clamp(0.15, 1.45);
    etat.repete -= dt;
    let pret = d != IVec3::ZERO && etat.repete <= 0.0;
    if d == IVec3::ZERO { etat.repete = 0.0; } else if pret { etat.repete = 0.14; }

    /* le menu : ⊞ koins · ⚒ craft · ¶ wiki · ⌂ départ ; Q E ou LB RB changent de page */
    if etat.menu {
        if geste(Geste::TournerG) || pad(GamepadButton::LeftTrigger) { etat.page = (etat.page + 3) % 4; }
        if geste(Geste::TournerD) || pad(GamepadButton::RightTrigger) { etat.page = (etat.page + 1) % 4; }
        let page = etat.page.min(3);
        let n = match page { 0 => 8, 1 => liste_craft(&registre).len(), 2 => liste_wiki(&monde, &registre).len(), _ => 1 };
        let mut c = etat.choix_page[page] as i32;
        if pret {
            if page == 0 { c += d.x.signum() + d.z.signum() * 4; } else { c += d.z.signum() - d.y.signum() * 10; }
        }
        let n = n.max(1) as i32;
        c = if page == 0 { c.rem_euclid(8) } else { c.clamp(0, n - 1) };
        etat.choix_page[page] = c as usize;
        if geste(Geste::Poser) || appui(&[KeyCode::Enter, KeyCode::NumpadEnter], &[GamepadButton::South]) {
            match page {
                0 => {
                    let s = etat.choix_page[0];
                    etat.sorte = s;
                    etat.menu = false;
                    dire(&mut etat, format!("{} {}", Sorte::TOUTES[s].signe(), Sorte::TOUTES[s].nom()), 1.5);
                }
                1 => {
                    if let Some(e) = liste_craft(&registre).get(etat.choix_page[1]).copied() {
                        let r = crafter(e, &mut monde, &registre);
                        dire(&mut etat, r, 2.5);
                    }
                }
                2 => {}
                _ => {
                    garder(&monde);
                    etat.jeu = false;
                    etat.menu = false;
                    etat.etape = 0;
                    etat.choix = 0;
                    etat.parties_a_lire = true;
                    etat.attente = 0.25;
                }
            }
        }
        if appui(&[KeyCode::Backspace], &[GamepadButton::East]) || geste(Geste::Enlever) { etat.menu = false; }
        return;
    }

    /* la direction suit la caméra : « haut » s'éloigne de soi, quel que soit l'angle */
    let quart = ((orb.lacet / FRAC_PI_2).round() as i32).rem_euclid(4);
    let dm = match quart { 0 => d, 1 => IVec3::new(d.z, d.y, -d.x), 2 => IVec3::new(-d.x, d.y, -d.z), _ => IVec3::new(-d.z, d.y, d.x) };
    if pret {
        etat.x += dm.x;
        etat.y = (etat.y + dm.y).max(0);
        etat.z += dm.z;
    }
    // (10.12) la main (xb-mains) : le curseur, la caméra, la sorte, l'export ; poser et enlever passent plus bas, comme une touche
    let om = mains.image((etat.x, etat.y, etat.z), quart);
    if let Some(c) = om.curseur { etat.x = c.0; etat.y = c.1; etat.z = c.2; }
    orb.lacet += om.orbite.x;
    if let Some((l, tg)) = mains.gyro_orbite(orb.lacet, orb.tangage) { orb.lacet = l; orb.tangage = tg; }   /* le xion tenu en main tourne la scène */
    orb.tangage = (orb.tangage + om.orbite.y).clamp(0.15, 1.45);
    if let Some(m) = om.message { dire(&mut etat, m, 3.0); }
    if om.sorte_suivante { etat.sorte = (etat.sorte + 1) % 8; let s = etat.sorte; dire(&mut etat, format!("{} {}", Sorte::TOUTES[s].signe(), Sorte::TOUTES[s].nom()), 1.5); }
    if om.exporter { let r = exporter_sc(&monde); dire(&mut etat, r, 5.0); }
    if geste(Geste::Mode) || pad(GamepadButton::Select) {
        if a_cubion(&monde) || monde.mode > 0 || monde.op {
            monde.mode = if monde.mode == 0 { 1 } else { 0 };
            let t = format!("mode {}", MODES[monde.mode.min(1) as usize]);
            dire(&mut etat, t, 2.0);
            garder(&monde);
        } else {
            dire(&mut etat, "◈ le créatif s'ouvre au premier cubion 3 × 3 × 3".into(), 2.0);
        }
    }
    for (k, i) in [(KeyCode::Digit1, 0), (KeyCode::Digit2, 1), (KeyCode::Digit3, 2), (KeyCode::Digit4, 3), (KeyCode::Digit5, 4), (KeyCode::Digit6, 5), (KeyCode::Digit7, 6), (KeyCode::Digit8, 7)] {
        if clavier.just_pressed(k) { etat.sorte = i; }
    }
    if pad(GamepadButton::RightTrigger) { etat.sorte = (etat.sorte + 1) % 8; }
    if pad(GamepadButton::LeftTrigger) { etat.sorte = (etat.sorte + 7) % 8; }
    let s = etat.sorte;
    /* le clickion : C ou Y, un clic donne des bions de la sorte choisie (1, plus un par cubion posé) */
    if geste(Geste::Clickion) || pad(GamepadButton::North) {
        let k = 1 + monde.poses.iter().filter(|p| p.echelle > 1).count() as u32;
        monde.stock[s] = monde.stock[s].saturating_add(k);
        monde.clics += 1;
        etat.clic_anim = 1.0;
        garder(&monde);
    }
    let mut change = false;
    let ici = (etat.x, etat.y, etat.z);
    if geste(Geste::Poser) || pad(GamepadButton::South) || om.poser {
        if occ.0.contains_key(&ici) {
            dire(&mut etat, "◌ la place est prise".into(), 1.2);
        } else if monde.mode == 0 && monde.stock[s] == 0 {
            dire(&mut etat, format!("◌ {} 0 · ◈ {} / Y", Sorte::TOUTES[s].signe(), touches.nom(Geste::Clickion)), 2.0);
        } else {
            if monde.mode == 0 { monde.stock[s] -= 1; }
            monde.poses.push(Pose { x: ici.0, y: ici.1, z: ici.2, echelle: 1, sorte: Sorte::TOUTES[s] });
            change = true;
            if let Some(t) = cubion(&monde, ici) {
                fusionner(&mut monde, t);
                let neuf = !monde.debloques.iter().any(|d| d == "cubion");
                if neuf { monde.debloques.push("cubion".into()); }
                let t = if neuf { "◈ cubion : 27 bions → un bion × 3 · ¶ + ⬡ cubion · M créatif" } else { "◈ cubion : 27 bions → un bion × 3" };
                dire(&mut etat, t.into(), 3.0);
            }
        }
    }
    if geste(Geste::Enlever) || pad(GamepadButton::East) || om.enlever {
        if let Some(&i) = occ.0.get(&ici) {
            if i < monde.poses.len() {
                let p = monde.poses.remove(i);
                if monde.mode == 0 { let k = p.sorte as usize; monde.stock[k] = monde.stock[k].saturating_add((p.echelle * p.echelle * p.echelle) as u32); }
                change = true;
            }
        }
    }
    if change { garder(&monde); if let Some(r) = rendu { refaire(&mut commands, &monde, &r, &anciens, &mut occ); } }
}

/// (10.12) la scène pour SolidCraft : chaque bion (16 mm) et chaque cubion (16 × son échelle), à sa place ; le jeu a Y en haut, SolidCraft Z
fn exporter_sc(m: &Monde) -> String {
    let cubes: Vec<xbxr::solidcraft::Cube> = m.poses.iter().map(|p| { let e = p.echelle as f32; let c = |v: i32| (v as f32 + e / 2.0) * 16.0;
        xbxr::solidcraft::Cube { centre: [c(p.x), -c(p.z), c(p.y)], cote: e * 16.0 } }).collect();
    if cubes.is_empty() { return "◌ rien à exporter : pince pour poser des bions".into(); }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let chaoxion = dossier_jeu().parent().map(|p| p.join("chaoxion")).filter(|p| p.exists());
    let d = chaoxion.map(|c| c.join("modeles")).unwrap_or_else(|| dossier_jeu().join("modeles"));
    let _ = std::fs::create_dir_all(&d);
    let f = d.join(format!("xbxr-{t}.sc"));
    match std::fs::write(&f, xbxr::solidcraft::fichier_sc(&format!("xbxr-{t}"), &cubes)) {
        Ok(()) => format!("◱ SolidCraft : {} ({} cubes)", f.display(), cubes.len()),
        Err(e) => format!("✗ l'export : {e}"),
    }
}

/// un cubion plein de 3 x 3 x 3 bions de 1 qui contient ce point ? (son coin)
fn cubion(m: &Monde, p: (i32, i32, i32)) -> Option<(i32, i32, i32)> {
    let mut un: HashMap<(i32, i32, i32), ()> = HashMap::new();
    for q in &m.poses { if q.echelle == 1 { un.insert((q.x, q.y, q.z), ()); } }
    for ox in (p.0 - 2)..=p.0 { for oy in (p.1 - 2).max(0)..=p.1 { for oz in (p.2 - 2)..=p.2 {
        let plein = (0..3).all(|dx| (0..3).all(|dy| (0..3).all(|dz| un.contains_key(&(ox + dx, oy + dy, oz + dz)))));
        if plein { return Some((ox, oy, oz)); }
    } } }
    None
}

/// les 27 deviennent un seul bion × 3, de la sorte la plus nombreuse
fn fusionner(m: &mut Monde, c: (i32, i32, i32)) {
    let dedans = |q: &Pose| q.echelle == 1 && (c.0..c.0 + 3).contains(&q.x) && (c.1..c.1 + 3).contains(&q.y) && (c.2..c.2 + 3).contains(&q.z);
    let mut compte: HashMap<Sorte, u32> = HashMap::new();
    for q in m.poses.iter().filter(|q| dedans(q)) { *compte.entry(q.sorte).or_default() += 1; }
    let sorte = compte.into_iter().max_by_key(|(_, n)| *n).map(|(s, _)| s).unwrap_or(Sorte::Energie);
    m.poses.retain(|q| !dedans(q));
    m.poses.push(Pose { x: c.0, y: c.1, z: c.2, echelle: 3, sorte });
}

fn camera(etat: Res<Etat>, orb: Res<Orbite>, molette: Res<AccumulatedMouseScroll>, mut orb_m: Local<f32>, mut cams: Query<&mut Transform, (With<Camera3d>, Without<portail::Secondaire>)>) {
    if etat.monde { return; }
    if *orb_m == 0.0 { *orb_m = orb.distance; }
    *orb_m = (*orb_m * (1.0 - molette.delta.y * 0.08)).clamp(4.0, 60.0);
    let cible = if etat.jeu { vec3(etat.x as f32, etat.y as f32, etat.z as f32) } else { Vec3::ZERO };
    let dir = vec3(orb.lacet.sin() * orb.tangage.cos(), orb.tangage.sin(), orb.lacet.cos() * orb.tangage.cos());
    if let Ok(mut t) = cams.single_mut() {
        let voulu = Transform::from_translation(cible + dir * *orb_m).looking_at(cible, Vec3::Y);
        t.translation = t.translation.lerp(voulu.translation, 0.18);
        t.rotation = t.rotation.slerp(voulu.rotation, 0.18);
    }
}

/// la grille du sol et le curseur (des traits, comme les glyphes)
fn grille(mut g: Gizmos, etat: Res<Etat>) {
    if etat.monde { return; }
    let c = Color::srgba(0.22, 0.88, 0.79, 0.18);
    let (cx, cz) = if etat.jeu { (etat.x as f32, etat.z as f32) } else { (0.0, 0.0) };
    for i in -12..=12 {
        let f = i as f32 - 0.5;
        g.line(vec3(cx + f, -0.5, cz - 12.5), vec3(cx + f, -0.5, cz + 12.5), c);
        g.line(vec3(cx - 12.5, -0.5, cz + f), vec3(cx + 12.5, -0.5, cz + f), c);
    }
    if !etat.jeu { return; }
    let s = Sorte::TOUTES[etat.sorte].couleur();
    g.cube(Transform::from_xyz(etat.x as f32, etat.y as f32, etat.z as f32).with_scale(Vec3::splat(1.04)), s);
    if etat.y > 0 { g.line(vec3(etat.x as f32, etat.y as f32 - 0.5, etat.z as f32), vec3(etat.x as f32, -0.5, etat.z as f32), s.with_alpha(0.4)); }
}

/* ------------------------------------------------------------------ le HUD (peu de texte : étiquettes, nombres, glyphes) */

fn t(s: impl AsRef<str>) -> egui::RichText { egui::RichText::new(vu(s.as_ref())) }

const TEAL: egui::Color32 = egui::Color32::from_rgb(56, 225, 201);

fn ligne(ui: &mut egui::Ui, texte: &str, choisi: bool, actif: bool, taille: f32) {
    let r = t(format!("{} {}", if choisi { "▸" } else { "  " }, texte)).size(taille);
    ui.label(if choisi { r.color(TEAL).strong() } else if actif { r } else { r.weak() });
}

#[allow(clippy::too_many_arguments)]
fn hud(mut contexts: EguiContexts, monde: Res<Monde>, mut etat: ResMut<Etat>, temps: Res<Time>, registre: Res<Registre>, manettes: Query<&Gamepad>, mut police: Local<bool>,
       touches: Res<Touches>) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !*police {
        /* la police DejaVu dans l'exécutable : les glyphes (◇ ◈ ⊞ ⚒ ¶ ⬡) s'affichent partout, sans fichier à côté */
        let mut f = egui::FontDefinitions::default();
        f.font_data.insert("dejavu".into(), egui::FontData::from_static(include_bytes!("../assets/fonts/DejaVuSans.ttf")).into());
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] { f.families.entry(fam).or_default().insert(0, "dejavu".into()); }
        ctx.set_fonts(f);
        *police = true;
    }
    let dt = temps.delta_secs();
    etat.clic_anim = (etat.clic_anim - dt * 4.0).max(0.0);
    let msg = if etat.msg_reste > 0.0 { etat.msg_reste -= dt; Some(etat.msg.clone()) } else { None };
    let e: &Etat = &etat;
    let fond = egui::Color32::from_rgba_unmultiplied(6, 6, 11, 232);
    let bord = egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(56, 225, 201, 90));
    let c = |col: Color| { let l = col.to_srgba(); egui::Color32::from_rgb((l.red * 255.0) as u8, (l.green * 255.0) as u8, (l.blue * 255.0) as u8) };
    let pad = manettes.iter().next().is_some();

    let tn = |g: Geste| touches.nom(g);
    if e.monde {
        /* le HUD du monde : infini::hud */
    } else if !e.jeu {
        /* l'écran de départ (caché derrière l'écran ⌨ touches quand on l'ouvre d'ici) */
        if !e.ecran_touches { egui::Area::new(egui::Id::new("depart")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            egui::Frame::new().fill(fond).stroke(bord).inner_margin(28.0).show(ui, |ui| {
                ui.set_min_width(480.0);
                ui.set_max_width(560.0);
                ui.label(t("▣ xerboxion").size(36.0).color(TEAL));
                ui.label(t(["◇ partie", "◈ mode", "⌖ départ"][(e.etape as usize).min(2)]).size(16.0).weak());
                ui.add_space(12.0);
                match e.etape {
                    0 => {
                        let n = 2 + e.parties.len();
                        for i in vue_liste(n, e.choix, 10) {
                            let txt = if i == 0 { "+ nouvelle partie".to_string() } else if i == n - 1 { "⌨ touches".to_string() } else { format!("↻ {}", e.parties[i - 1].1) };
                            ligne(ui, &txt, i == e.choix, true, 20.0);
                        }
                    }
                    1 => {
                        for (i, (g, nom, jouable)) in MODES_DEPART.iter().enumerate() {
                            let txt = if *jouable { format!("{} {}", g, nom) } else { format!("{} {}   ◌ à venir", g, nom) };
                            ligne(ui, &txt, i == e.choix, *jouable, 20.0);
                        }
                    }
                    _ => {
                        ui.label(t(format!("⊙ {}▏", e.filtre)).size(16.0).color(TEAL));
                        let n = 2 + e.depart_liste.len();
                        let plox = |k: usize| e.depart_liste.get(k).and_then(|i| registre.liste.get(*i));
                        for i in vue_liste(n, e.choix, 10) {
                            let txt = match i {
                                0 => "○ rien".to_string(),
                                1 => "◇ au hasard".to_string(),
                                k => plox(k - 2).map(|p| format!("{} {}", p.signe, p.nom)).unwrap_or_default(),
                            };
                            ligne(ui, &txt, i == e.choix, true, 19.0);
                        }
                        if e.choix >= 2 {
                            if let Some(p) = plox(e.choix - 2) { ui.add_space(6.0); ui.label(t(court(&p.dit, 180)).size(13.0).weak()); }
                        }
                    }
                }
                ui.add_space(12.0);
                let etat_reg = match registre.etat {
                    0 => "⇩ registre".to_string(),
                    1 => format!("◫ registre {} · cache", registre.liste.len()),
                    2 => format!("✓ registre {}", registre.liste.len()),
                    _ => "◌ registre hors ligne".to_string(),
                };
                ui.label(t(etat_reg).size(12.0).weak());
                let aide = if pad { "↕ choisir · A ok · B retour · LT RT ±10" } else if e.etape == 2 { "↑↓ choisir · lettres : filtre · ⏎ ok · Esc retour" } else { "↑↓ choisir · ⏎ ok · Esc retour" };
                ui.label(t(aide).size(12.0).weak());
            });
        }); }
    } else {
        let s = Sorte::TOUTES[e.sorte.min(7)];
        let nb_wiki = liste_wiki(&monde, &registre).len();
        /* la barre du bas */
        egui::Area::new(egui::Id::new("barre")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -18.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(t(format!("{} {}", if monde.mode == 0 { "◇" } else { "◈" }, MODES[monde.mode.min(1) as usize])).size(20.0).color(TEAL));
                if monde.op { ui.label(t("  ✦ /op").size(20.0).color(TEAL)); }
                ui.label(t(format!("  {} {}", s.signe(), s.nom())).size(20.0).color(c(s.couleur())));
                if monde.mode == 0 { ui.label(t(format!(" ▣ {}", monde.stock[e.sorte.min(7)])).size(20.0)); }
                ui.label(t(format!("  ◈ {}", monde.poses.len())).size(20.0));
                ui.label(t(format!("  ¶ {}", nb_wiki)).size(20.0));
            });
            let aide = if pad { "A poser · B enlever · Y ◈ · X ⚒ · ☰ menu · ☰ + Y /op · LB RB sorte · LT RT bas haut".to_string() }
                       else { format!("{} poser · {} enlever · {} ◈ · {} ⚒ · {} ¶ · {} ⊞ · {} / op · {} mode · {} {} haut bas · {} aide",
                           tn(Geste::Poser), tn(Geste::Enlever), tn(Geste::Clickion), tn(Geste::Craft), tn(Geste::Wiki), tn(Geste::Koins), tn(Geste::Console),
                           tn(Geste::Mode), tn(Geste::Monter), tn(Geste::Descendre), tn(Geste::Aide)) };
            ui.label(t(aide).size(13.0).weak());
        });
        if monde.mode == 0 {
            /* la réserve de la survie, sorte par sorte */
            egui::Area::new(egui::Id::new("stock")).anchor(egui::Align2::LEFT_CENTER, [18.0, 0.0]).show(ctx, |ui| {
                for (i, so) in Sorte::TOUTES.iter().enumerate() {
                    let r = t(format!("{} {}", so.signe(), monde.stock[i])).size(18.0).color(c(so.couleur()));
                    ui.label(if i == e.sorte { r.strong().underline() } else { r });
                }
            });
            /* le but (05.12, RS-7 : « je ne comprends pas ce qui se passe ni ce que je dois faire ; le but, c'est de faire le xerboxion,
               non ? ») : le xerboxion (3 bions de chaque sorte, après un cubion), ce qui est fait, et la prochaine action avec sa touche */
            let fait = ouvert(&monde, "xerboxion");
            let cub = a_cubion(&monde);
            let manque: Vec<usize> = (0..8).filter(|i| monde.stock[*i] < 3).collect();
            let suite = if fait { "✓ le xerboxion est fait : M créatif, ou ⚒ les autres ploxions".to_string() }
                else if !cub { format!("pose 27 bions en 3 × 3 × 3 ({}) : un ⬡ cubion", tn(Geste::Poser)) }
                else if let Some(i) = manque.first() { format!("choisis {} (touche {}), puis ◈ ({})", Sorte::TOUTES[*i].signe(), i + 1, tn(Geste::Clickion)) }
                else { format!("⚒ ({}) : crafte le ▣ xerboxion", tn(Geste::Craft)) };
            egui::Area::new(egui::Id::new("but")).anchor(egui::Align2::LEFT_TOP, [18.0, 18.0]).show(ctx, |ui| {
                egui::Frame::new().fill(fond).stroke(bord).inner_margin(12.0).show(ui, |ui| {
                    ui.label(t("▣ le but : le xerboxion").size(17.0).color(TEAL));
                    ui.label(t(format!("{} ⬡ un cubion", if cub { "✓" } else { "◌" })).size(14.0));
                    ui.horizontal(|ui| {
                        for (i, so) in Sorte::TOUTES.iter().enumerate() {
                            let ok = monde.stock[i] >= 3 || fait;
                            ui.label(t(format!("{}{}", so.signe(), if ok { "✓" } else { "◌" })).size(15.0).color(if ok { c(so.couleur()) } else { egui::Color32::from_gray(110) }));
                        }
                    });
                    ui.label(t(format!("3 bions de chaque sorte · → {}", suite)).size(13.0).weak());
                });
            });
            /* le clickion */
            let k = 1 + monde.poses.iter().filter(|p| p.echelle > 1).count();
            egui::Area::new(egui::Id::new("clickion")).anchor(egui::Align2::RIGHT_BOTTOM, [-28.0, -28.0]).show(ctx, |ui| {
                egui::Frame::new().fill(fond).stroke(bord).inner_margin(14.0).show(ui, |ui| {
                    ui.label(t("◈").size(40.0 + 22.0 * e.clic_anim).color(TEAL));
                    ui.label(t(format!("+{} {}", k, s.signe())).size(16.0).color(c(s.couleur())));
                    ui.label(t(if pad { "Y".to_string() } else { tn(Geste::Clickion) }).size(12.0).weak());
                });
            });
        }
        if e.menu {
            egui::Area::new(egui::Id::new("menu")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                egui::Frame::new().fill(fond).stroke(bord).inner_margin(20.0).show(ui, |ui| {
                    ui.set_min_width(640.0);
                    ui.horizontal(|ui| {
                        for (i, nom) in ["⊞ koins", "⚒ craft", "¶ wiki", "⌂ départ"].iter().enumerate() {
                            let r = t(*nom).size(19.0);
                            ui.label(if i == e.page { r.color(TEAL).underline() } else { r.weak() });
                            ui.add_space(16.0);
                        }
                    });
                    ui.add_space(10.0);
                    match e.page {
                        0 => {
                            egui::Grid::new("koins").spacing([18.0, 14.0]).show(ui, |ui| {
                                for (i, so) in Sorte::TOUTES.iter().enumerate() {
                                    let txt = if monde.mode == 0 { format!("{} {}  {}", so.signe(), so.nom(), monde.stock[i]) } else { format!("{} {}", so.signe(), so.nom()) };
                                    let r = t(txt).size(22.0).color(c(so.couleur()));
                                    ui.label(if i == e.choix_page[0] { r.underline().strong() } else { r });
                                    if i % 4 == 3 { ui.end_row(); }
                                }
                            });
                        }
                        1 => {
                            let liste = liste_craft(&registre);
                            let ch = e.choix_page[1].min(liste.len().saturating_sub(1));
                            for i in vue_liste(liste.len(), ch, 9) {
                                let en = liste[i];
                                let f = fiche(en, &registre);
                                let cout = match en {
                                    Entree::Cubion => "27 ▵ · 3 × 3 × 3".to_string(),
                                    _ => recette(en, &registre).0.iter().map(|(so, n)| format!("{}{}", Sorte::TOUTES[*so].signe(), n)).collect::<Vec<_>>().join(" "),
                                };
                                let st = statut(en, &monde, &registre);
                                ligne(ui, &format!("{} {} {}    {}", st, f.signe, f.nom, cout), i == ch, st != "◌", 17.0);
                            }
                            if let Some(en) = liste.get(ch) {
                                let (_, besoin, palier) = recette(*en, &registre);
                                let mut avant: Vec<String> = Vec::new();
                                if !besoin.is_empty() && !ouvert(&monde, besoin) { let b = fiche(Entree::Base(base_index(besoin).unwrap_or(0)), &registre); avant.push(format!("← {} {}", b.signe, b.nom)); }
                                if palier && !a_cubion(&monde) { avant.push("← ⬡ cubion".into()); }
                                ui.add_space(8.0);
                                if !avant.is_empty() { ui.label(t(avant.join("  ")).size(14.0).color(TEAL)); }
                                ui.vertical(|ui| { ui.set_max_width(600.0); ui.label(t(court(&fiche(*en, &registre).dit, 200)).size(13.0).weak()); });
                            }
                            ui.label(t(format!("⚒ {} · ✓ ouvert · ● faisable · ○ manque · ◌ pas encore", liste.len())).size(12.0).weak());
                        }
                        2 => {
                            let liste = liste_wiki(&monde, &registre);
                            let ch = e.choix_page[2].min(liste.len().saturating_sub(1));
                            ui.horizontal_top(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_min_width(230.0);
                                    for i in vue_liste(liste.len(), ch, 12) {
                                        let f = fiche(liste[i], &registre);
                                        ligne(ui, &format!("{} {}", f.signe, f.nom), i == ch, true, 16.0);
                                    }
                                });
                                ui.add_space(18.0);
                                ui.vertical(|ui| {
                                    ui.set_max_width(420.0);
                                    if let Some(en) = liste.get(ch) {
                                        let f = fiche(*en, &registre);
                                        ui.label(t(format!("{} {}", f.signe, f.nom)).size(26.0).color(TEAL));
                                        ui.label(t(&f.id).size(12.0).weak());
                                        ui.add_space(6.0);
                                        ui.label(t(court(&f.dit, 460)).size(14.0));
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.label(t(format!("¶ {} / {}", liste.len(), total_wiki(&registre))).size(12.0).weak());
                        }
                        _ => {
                            ligne(ui, "⌂ retour au départ", true, true, 20.0);
                            ui.label(t(format!("◇ {}", monde.nom)).size(13.0).weak());
                        }
                    }
                    ui.add_space(10.0);
                    let aide = if pad { "LB RB page · ↕ ↔ · LT RT ±10 · A ok · B fermer".to_string() } else {
                        format!("{} {} page · ↑↓ ←→ · {} {} ±10 · {} ok · Esc fermer", tn(Geste::TournerG), tn(Geste::TournerD), tn(Geste::Monter), tn(Geste::Descendre), tn(Geste::Poser)) };
                    ui.label(t(aide).size(12.0).weak());
                });
            });
        }
        if e.console {
            egui::Area::new(egui::Id::new("console")).anchor(egui::Align2::LEFT_BOTTOM, [20.0, -90.0]).show(ctx, |ui| {
                egui::Frame::new().fill(fond).stroke(bord).inner_margin(14.0).show(ui, |ui| {
                    ui.set_min_width(440.0);
                    for l in &e.journal { ui.label(t(l).size(13.0).weak()); }
                    ui.label(t(format!("{} {}▏", if monde.op { "✦" } else { "◌" }, e.ligne)).size(20.0).color(TEAL));
                    for (i, p) in e.props.iter().enumerate() { ligne(ui, p, e.prop == Some(i), true, 15.0); }
                    let aide = if pad { "↕ · A ok · X compléter · B fermer" } else { "↑↓ · Tab compléter · ⏎ ok · Esc fermer" };
                    ui.label(t(aide).size(12.0).weak());
                });
            });
        }
    }
    /* l'écran ⌨ touches : choisir un geste, presser sa nouvelle touche ; ↺ remet les valeurs par défaut */
    if e.ecran_touches {
        egui::Area::new(egui::Id::new("touches")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            egui::Frame::new().fill(fond).stroke(bord).inner_margin(24.0).show(ui, |ui| {
                ui.set_min_width(420.0);
                ui.label(t("⌨ touches").size(28.0).color(TEAL));
                ui.add_space(8.0);
                egui::Grid::new("touches-liste").spacing([18.0, 4.0]).show(ui, |ui| {
                    for (i, g) in Geste::TOUS.iter().enumerate() {
                        let choisi = i == e.touches_choix;
                        let fl = t(if choisi { "▸" } else { " " }).size(17.0).color(TEAL);
                        ui.label(fl);
                        ui.label(t(g.signe()).size(18.0).color(if choisi { TEAL } else { egui::Color32::GRAY }));
                        let mot = t(g.mot()).size(17.0);
                        ui.label(if choisi { mot.color(TEAL).strong() } else { mot });
                        let nom = if choisi && e.touches_attend { t("◌ …").size(17.0).color(TEAL) } else { t(touches.nom(*g)).size(17.0).strong() };
                        ui.label(nom);
                        ui.end_row();
                    }
                    let choisi = e.touches_choix == Geste::TOUS.len();
                    ui.label(t(if choisi { "▸" } else { " " }).size(17.0).color(TEAL));
                    ui.label(t("↺").size(18.0).color(if choisi { TEAL } else { egui::Color32::GRAY }));
                    let r = t("défaut").size(17.0);
                    ui.label(if choisi { r.color(TEAL).strong() } else { r });
                    ui.end_row();
                });
                ui.add_space(8.0);
                let bas = if e.touches_attend {
                    format!("◌ presse la touche de « {} » · Esc annule", Geste::TOUS[e.touches_choix.min(Geste::TOUS.len() - 1)].mot())
                } else if pad { "✛ choisir · A changer · B retour".to_string() } else { "↑↓ choisir · ⏎ changer · Esc retour".to_string() };
                ui.label(t(bas).size(13.0).color(if e.touches_attend { TEAL } else { egui::Color32::GRAY }));
                ui.label(t("~/xerboxion/jeu/touches.json").size(11.0).weak());
            });
        });
    } else if e.aide {
        /* l'aide : chaque geste, sa touche, un mot ; puis les touches fixes */
        egui::Area::new(egui::Id::new("aide")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            egui::Frame::new().fill(fond).stroke(bord).inner_margin(24.0).show(ui, |ui| {
                ui.label(t("? aide").size(28.0).color(TEAL));
                ui.add_space(8.0);
                let mut lignes: Vec<(String, String, String, String)> =
                    Geste::TOUS.iter().map(|g| (g.signe().to_string(), touches.nom(*g), g.mot().to_string(), g.manette().to_string())).collect();
                for (s, kk, m, p) in [("☰", "Esc", "menu", "☰"), ("◆", "1 – 8", "sorte", "LB RB"), ("✦", "/", "console", ""), ("▭", "F11", "plein écran", ""), ("⏻", "Ctrl Q", "quitter", "")] {
                    lignes.push((s.into(), kk.into(), m.into(), p.into()));
                }
                let moitie = lignes.len().div_ceil(2);
                egui::Grid::new("aide-liste").spacing([14.0, 5.0]).show(ui, |ui| {
                    for i in 0..moitie {
                        for j in [i, i + moitie] {
                            if let Some((s, kk, m, p)) = lignes.get(j) {
                                ui.label(t(s).size(18.0).color(egui::Color32::GRAY));
                                ui.label(t(kk).size(18.0).color(TEAL).strong());
                                ui.label(t(m).size(16.0));
                                ui.label(t(p).size(13.0).weak());
                            }
                            if j == i { ui.label("      "); }
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(10.0);
                ui.label(t(format!("⏎ ⌨ touches · {} / Esc fermer", tn(Geste::Aide))).size(13.0).weak());
            });
        });
    }
    /* le panneau ⧗ benchmark (à droite, par-dessus le jeu) */
    if let Ok(b) = bench().lock() {
        if b.visible {
            egui::Area::new(egui::Id::new("bench")).order(egui::Order::Foreground).anchor(egui::Align2::RIGHT_TOP, [-18.0, 18.0]).show(ctx, |ui| {
                egui::Frame::new().fill(fond).stroke(bord).inner_margin(14.0).show(ui, |ui| {
                    ui.set_min_width(420.0);
                    if b.en_cours { ui.label(t(format!("⧗ mesure : {} …", b.etape)).size(15.0).color(TEAL)); }
                    for (texte, ton, ecart, ton_e) in &b.lignes {
                        let couleur = |x: &xbench::Ton| match x {
                            xbench::Ton::Mieux => Some(egui::Color32::from_rgb(95, 224, 150)),
                            xbench::Ton::Pire => Some(egui::Color32::from_rgb(255, 123, 123)),
                            xbench::Ton::Titre => Some(TEAL),
                            _ => None,
                        };
                        ui.horizontal(|ui| {
                            let mut r = t(texte).size(13.0).monospace();
                            if let Some(c) = couleur(ton) { r = r.color(c); } else if *ton == xbench::Ton::Pale { r = r.weak(); }
                            ui.label(r);
                            if !ecart.is_empty() {
                                let mut r = t(ecart).size(13.0).monospace();
                                if let Some(c) = couleur(ton_e) { r = r.color(c); } else { r = r.weak(); }
                                ui.label(r);
                            }
                        });
                    }
                    ui.label(t("/bench refaire · /bench x fermer").size(12.0).weak());
                });
            });
        }
    }
    if let Some(m) = msg {
        egui::Area::new(egui::Id::new("msg")).anchor(egui::Align2::CENTER_TOP, [0.0, 24.0]).show(ctx, |ui| { ui.label(t(m).size(22.0)); });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("xbxr-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn chaque_geste_a_une_touche_a_lui() {
        for k in CODES { assert_eq!(code_de(&nom_code(*k)), Some(*k)); }
        let defauts: Vec<KeyCode> = Geste::TOUS.iter().map(|g| g.defaut()).collect();
        for (i, k) in defauts.iter().enumerate() {
            assert!(!defauts[i + 1..].contains(k), "{k:?} donnée deux fois");
            assert!(!FIXES.contains(k) && CODES.contains(k));
            assert!(Geste::TOUS.iter().all(|g| !g.secours().contains(k)), "{k:?} est aussi une touche de secours");
        }
        assert_eq!(etiquette(KeyCode::KeyW), "W");
        assert_eq!(etiquette(KeyCode::Space), "␣");
        assert_eq!(etiquette_lue(KeyCode::Semicolon, &Key::Character("ö".into())), "Ö");
    }

    #[test]
    fn changer_une_touche_l_echange_et_l_enregistre() {
        let d = dossier("touches");
        let f = d.join("touches.json");
        let mut t = Touches::charger(f.clone());
        assert!(f.exists(), "créé avec les valeurs par défaut");
        // la touche du clickion (C) donnée à « poser » : les deux échangent
        assert!(t.lier(Geste::Poser, KeyCode::KeyC, "C".into()).is_ok());
        assert_eq!((t.code(Geste::Poser), t.code(Geste::Clickion)), (KeyCode::KeyC, KeyCode::Space));
        // une touche fixe, une touche de secours d'un autre geste : refusées
        assert!(t.lier(Geste::Craft, KeyCode::Escape, "Esc".into()).is_err());
        assert!(t.lier(Geste::Craft, KeyCode::ArrowUp, "↑".into()).is_err());
        // relu du fichier, avec l'étiquette écrite par le clavier
        assert!(t.lier(Geste::Console, KeyCode::Semicolon, "Ö".into()).is_ok());
        let r = Touches::charger(f.clone());
        assert_eq!((r.code(Geste::Poser), r.code(Geste::Console), r.nom(Geste::Console)), (KeyCode::KeyC, KeyCode::Semicolon, "Ö".to_string()));
        // ↺ défaut
        let mut r = r;
        r.remettre();
        assert_eq!(Touches::charger(f).code(Geste::Poser), KeyCode::Space);
        let _ = std::fs::remove_dir_all(&d);
    }
}
