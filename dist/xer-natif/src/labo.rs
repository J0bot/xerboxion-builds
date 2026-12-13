//! LE MODE LABO (`xer-natif --labo https://labo.j0bot.ch`, lancé par `xb labo`, 05.12.2026). RS-7, sur son Mac : « labo.j0bot.ch est
//! inutilisable sur macOS et il n'y a plus de place : il faut un xb labo pour accéder au build Rust d'un client du labo ultra optimisé ».
//! Le même petit xer natif (egui, sans WebView), une deuxième source : le labo lui-même, en HTTPS (ureq + rustls).
//!
//!   coord      GET  /coord/moteur[?depuis=<id>]  jeton coord.moteur (XB_LABO_JETON_COORD) → {messages:[{id, agent, topic, content,
//!              created_at, pieces}], dernier, max} : 50 au plus ; sans `depuis`, rien que `max`. 30 lectures par minute et par compte
//!              (depuis le 05.12), partagées avec le moteur qwen et `xb coord` → une lecture toutes les 15 s, 60 s après un refus.
//!              POST /coord/pieces multipart {content, cid, source=natif, fichiers[]}  jeton coord.envoyer (XB_LABO_JETON_ENVOI) : le texte
//!              et les pièces (un fichier lâché sur la fenêtre), au nom de rs-7. `source=natif` (05.12, RS-7 : ses messages tombaient dans
//!              le fil « raccourci ») : avec un jeton qui a aussi coord.moteur (le QR de `xb coord jeton` donne les deux), le message arrive
//!              sans topic, comme tapé dans coord ; un jeton coord.envoyer seul garde #raccourci (CoordPiecesController). Sinon
//!              POST /px/xb/tsoin {machine, commande, sortie} avec le jeton de xb init (droit atelier, XB_LABO_JETON) : le texte seul, #xb.
//!   les images (05.12, RS-7 : « y a pas les images dans le coord du labo ») : /coord/moteur dit les pièces de chaque message
//!              ({id, nom, type, taille, fichier[, px][, lien]}, jamais leur chemin) ; GET /coord/piece/<id> les sert au jeton coord.envoyer
//!              de l'appareil (le labo du 05.12, routes/coord.php ; le jeton du moteur qwen, coord.moteur seul, reçoit 403). Une image (png,
//!              jpeg, gif, webp : le crate `image` qu'eframe compile déjà, trois décodeurs de plus) devient une vignette dans son message,
//!              demandée seulement quand le message est à l'écran ; un clic l'ouvre en grand dans la fenêtre (Échap, × ou un clic à côté
//!              la ferme ; « ↗ visionneuse » sur demande). Une heic : la tuile « ◫ heic » (pas de décodeur en Rust pur), un clic l'ouvre
//!              dans la visionneuse du système. Les autres pièces : leur nom, un clic montre leur fiche (le QR, pour le téléphone).
//!              Le cache : `<home>/natif/cache/coord/<hôte>/<id>.<ext>`, 200 Mo au plus, les moins récemment vues partent d'abord ;
//!              48 vignettes au plus en mémoire graphique. Un thread « images » télécharge et décode : l'UI n'attend jamais.
//!   speedrun   « ⚑ jour N » : les jours à Europe/Zurich depuis le 05.12.2026 (jour 0) ; un clic → la fiche de /px/xerboxion.
//!   ploxions   GET /px/registry.json (public) ; une recherche ; un clic → la fiche du ploxion.
//!   la fiche   (05.12, le Mac de RS-7 n'a plus de place et Safari ne s'ouvre plus) : un clic sur un ploxion, un lien de coord ou
//!              « ⚑ jour N » n'ouvre RIEN dans le navigateur. Il montre dans la fenêtre le glyphe, le nom, l'id, la description et le QR
//!              de l'adresse (dessiné en pixels, à scanner avec le téléphone) ; « ⧉ copier l'adresse », et « ↗ navigateur » sur demande.
//!   le clavier (05.12, RS-7 : « la touche espace marche pas ») : la fenêtre n'a AUCUN raccourci à une touche ; tout va au champ qui a le
//!              focus (coord, la recherche). Échap ferme seulement ce qui est ouvert (l'image en grand, puis la fiche), et jamais pendant
//!              une saisie (`champ_actif`, `echap_ferme`). Rien dans ce code ni dans egui 0.29 / egui-winit 0.29 / winit 0.30 n'avale l'espace
//!              d'un TextEdit : prouvé par les tests `la_touche_espace_tape_un_espace` (Key + Text, ce qu'envoie egui-winit) et
//!              `l_espace_apres_une_touche_morte_sur_mac` (la suite IME de macOS pour « ^ » puis « e », puis l'espace), et sous Xvfb.
//!              Le message de RS-7 sans espaces (coord #4242) est arrivé SANS topic : il n'est donc pas parti de cette fenêtre (qui
//!              envoyait alors en #raccourci) mais de xb coord ou du web.
//! Pas ici, parce que le labo les sert à une session web seulement : les missions (/px/admin-missions.json) et la boucle (/coord/boucle.json).
//!
//! LES PLOXIONS EN NATIF (05.12, RS-7 : « je veux avoir accès à tous les ploxions en natif sur ce xer » ; puis « le but c'est d'avoir le
//! xer du labo en entier et en natif, parce qu'on peut coder avec mes glyphes ») : aujourd'hui, AUCUN ploxion ne s'ouvre en natif dans le
//! mode labo ; la fenêtre montre coord, le registre et la fiche de chacun. Pas de WebView : la direction est un xer entièrement natif,
//! dessiné avec ses glyphes : le cadre xer-2 en glyphes est `labo/cadre.rs` (`--glyphes`, XB_GLYPHES=1 ; le codec : ../glyphes).
//!   La source des panneaux XUI sans navigateur : il n'y en a pas (cherché le 05.12).
//!     - le xion du serveur : https://xion.j0bot.ch répond 401 à tout (une authentification Basic de traefik : les lectures de /store ne
//!       sont plus publiques), et le xion local du serveur (10.0.0.1:8730) a une collection xui/snapshot vide (`[]`) ;
//!     - le registre du labo (/px/registry.json, 763 ploxions) : id, nom, glyphe, description, catégorie, `provides`, `api` ; aucun
//!       XUI (sauf ce que jOSXui.fallback en tire : le titre, le glyphe, « ouvrir », c'est-à-dire la fiche) ;
//!     - le xer web : jOSXuiPublie publie l'instantané seulement depuis une page ouverte dans un navigateur, vers un xion en 127.0.0.1
//!       (?xion=1), et les describe() sont du JavaScript qui lit l'état de la page ; /xui/montre.json (la montre) est vide et veut
//!       la clé de la montre.
//!   Ce qui manque, ploxion par ploxion : `ploxions-natif.json` (à côté du Cargo.toml, régénéré par `ploxions-natif.py` depuis le
//!   registre et les vues du labo), rangé par ce que le cadre en glyphes aura à dessiner, la sorte la plus exigeante d'abord
//!   (une estimation par motifs dans le code des vues) :
//!       3d 56 · carte 28 · image 206 · formulaire 184 · jauge 7 · liste 28 · texte 224 · autre 30 (pas de vue : 29 idées, 1 page)
//!     en plus, hors dessin : capteurs 62 (caméra, micro, série, BLE, MIDI), son 41, une page d'ailleurs (iframe) 35, wasm 12.
//!     533 ont un describe() XUI (stat 402, text 194, list 77, action 73, gauge 16) : ceux-là s'ouvriraient dans les panneaux
//!     qui existent déjà (`panneau()` de main.rs) dès qu'un instantané arrive sans navigateur ; il faut pour ça que le xer web d'un
//!     appareil qui en a un (le téléphone) publie l'instantané AU LABO, rangé par compte, et que la fenêtre le lise avec le jeton de
//!     l'appareil (comme les pièces), ou que le serveur calcule ces panneaux lui-même. Ni l'un ni l'autre n'existe : pas de
//!     « ◈ ouvrir ici » tant qu'il n'y a rien à ouvrir.
//!
//! Les jetons arrivent par l'ENVIRONNEMENT (un argument se voit dans la liste des processus), en sont retirés aussitôt (ce que la fenêtre
//! ouvre ensuite n'en hérite pas) et ne partent que vers le labo : une image d'un lien (hors pièces) se télécharge sans jeton. L'UI ne
//! redessine que quand quelque chose arrive (et à minuit, heure de Zurich, pour le jour du speedrun).

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use crate::banc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui;
use egui::{pos2, vec2, Align, Align2, Color32, Key, KeyboardShortcut, Layout, Modifiers, Rect, RichText, Sense, Vec2};
use serde_json::{json, Value};

use crate::modele::{taille_lisible, texte};
use crate::{apercu, home_par_defaut, journal_fichier, nom_sur, ouvrir_externe, pastille, polices_avec_glyphes, Glyphes, GRIS, INFO_DUREE, ORANGE, ROUGE, VERSION, VERT};

/// Le cadre en glyphes (xer-2, le rice) : `--glyphes` ou `XB_GLYPHES=1`.
mod cadre;

pub const ENV_JETON: &str = "XB_LABO_JETON";
pub const ENV_JETON_COORD: &str = "XB_LABO_JETON_COORD";
pub const ENV_JETON_ENVOI: &str = "XB_LABO_JETON_ENVOI";
pub const ENV_MACHINE: &str = "XB_LABO_MACHINE";

const EN_TETE: &str = "X-Xer-Jeton";
const PERIODE: Duration = Duration::from_secs(15);
const RECUL: Duration = Duration::from_secs(60);
const ECART_MIN: Duration = Duration::from_secs(10);
/// Les messages montrés au départ (les derniers de coord).
const HISTOIRE: i64 = 30;
const GARDES: usize = 200;
/// Au-delà, un message se replie (« ▾ +N » le déplie).
const APERCU: usize = 1500;
const PIECES_MAX: usize = 12;
const IMAGE_MAX: u64 = 50 * 1024 * 1024;
/// Le cache des pièces de coord, `<home>/natif/cache/coord/` : 200 Mo au plus (le disque de RS-7 est plein), les plus vieilles parties d'abord.
const CACHE_MAX: u64 = 200 * 1024 * 1024;
/// Une pièce plus lourde ne se télécharge pas (ni vignette, ni visionneuse) : elle reste sur /coord.
const PIECE_MAX: u64 = 64 * 1024 * 1024;
/// La vignette d'une image : son plus grand côté en pixels (la texture), puis la place qu'elle prend dans le fil (en points).
const VIGNETTE_PX: u32 = 360;
const VIGNETTE_PTS: Vec2 = Vec2::new(240.0, 170.0);
/// Les vignettes gardées en mémoire graphique ; les autres se relisent du disque quand elles reviennent à l'écran.
const VIGNETTES_MAX: usize = 48;
/// L'image en grand : son plus grand côté en pixels, au plus (et jamais plus que ce que la carte graphique accepte).
const GRANDE_PX: u32 = 4096;
/// Jour 0 du speedrun du premier xerboxion (Europe/Zurich).
const JOUR0: (i64, u32, u32) = (2026, 12, 5);

const OR: Color32 = Color32::from_rgb(235, 200, 110);
const CIEL: Color32 = Color32::from_rgb(110, 190, 235);
const MAUVE: Color32 = Color32::from_rgb(180, 150, 235);
const CLAIR: Color32 = Color32::from_rgb(190, 190, 190);

// ───────────────────────────── les jetons ─────────────────────────────

#[derive(Clone, Default)]
pub struct Jetons {
    /// coord.moteur : lire coord.
    pub lire: Option<String>,
    /// coord.envoyer : le texte et les pièces (POST /coord/pieces).
    pub envoi: Option<String>,
    /// le jeton de xb init (droit atelier) : le texte seul (POST /px/xb/tsoin).
    pub ecrire: Option<String>,
    pub machine: String,
}

impl Jetons {
    /// Lus dans l'environnement puis RETIRÉS de l'environnement de ce processus : rien de ce qu'on lance ensuite n'en hérite.
    pub fn depuis_env() -> Jetons {
        let prendre = |n: &str| {
            let v = std::env::var(n).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            std::env::remove_var(n);
            v
        };
        let machine = [ENV_MACHINE, "HOSTNAME", "COMPUTERNAME"]
            .iter()
            .find_map(|n| std::env::var(n).ok().filter(|s| !s.trim().is_empty()))
            .unwrap_or_else(|| "xer-natif".to_string());
        Jetons {
            lire: prendre(ENV_JETON_COORD),
            envoi: prendre(ENV_JETON_ENVOI),
            ecrire: prendre(ENV_JETON),
            machine: machine.trim().chars().take(60).collect(),
        }
    }

    pub fn peut_ecrire(&self) -> bool {
        self.envoi.is_some() || self.ecrire.is_some()
    }
}

// ───────────────────────────── les erreurs ─────────────────────────────

#[derive(Debug, Clone)]
pub struct Echec {
    /// 0 = le réseau (pas de réponse HTTP).
    pub code: u16,
    pub texte: String,
}

impl Echec {
    fn reseau(t: impl Into<String>) -> Echec {
        Echec { code: 0, texte: t.into() }
    }

    pub fn lisible(&self) -> String {
        match self.code {
            0 => format!("réseau : {}", self.texte),
            401 | 403 | 404 if self.texte.is_empty() => format!("le labo refuse ce jeton ({})", self.code),
            401 | 403 | 404 => format!("le labo refuse ({}) : {}", self.code, self.texte),
            429 => "le labo demande d'attendre (30 lectures par minute, partagées avec xb coord)".to_string(),
            c if self.texte.is_empty() => format!("HTTP {c}"),
            c => format!("HTTP {c} : {}", self.texte),
        }
    }
}

fn echec(e: ureq::Error) -> Echec {
    match e {
        ureq::Error::Status(code, r) => {
            let corps = r.into_string().unwrap_or_default();
            let t = serde_json::from_str::<Value>(&corps)
                .ok()
                .and_then(|v| ["message", "texte", "error"].iter().find_map(|k| v.get(*k).and_then(|x| x.as_str()).map(String::from)))
                .unwrap_or_default();
            Echec { code, texte: t.trim().chars().take(200).collect() }
        }
        ureq::Error::Transport(t) => Echec::reseau(t.to_string()),
    }
}

fn lire_json(r: ureq::Response) -> Result<Value, Echec> {
    let code = r.status();
    if (300..400).contains(&code) {
        return Err(Echec { code, texte: "redirigé : cette route veut une session web".to_string() });
    }
    let corps = r.into_string().map_err(|e| Echec::reseau(format!("lecture : {e}")))?;
    serde_json::from_str(&corps).map_err(|e| Echec { code, texte: format!("JSON inattendu : {e}") })
}

// ───────────────────────────── ce que le labo sert ─────────────────────────────

/// Une pièce d'un message (05.12 : `GET /coord/moteur` dit lesquelles : `{id, nom, type, taille, fichier[, px][, lien]}`, jamais leur chemin).
/// Le fichier se lit à `GET /coord/piece/<id>` avec le jeton coord.envoyer de l'appareil.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub id: i64,
    pub nom: String,
    /// Le type MIME annoncé par le labo (`type`).
    pub mime: String,
    pub taille: u64,
    /// Un fichier sur le labo (sinon : un ploxion `px`, un lien `lien`).
    pub fichier: bool,
    pub px: Option<String>,
    pub lien: Option<String>,
}

/// Ce que la fenêtre fait d'une pièce : une vignette (png, jpeg, gif, webp), la tuile « ◫ heic » (pas de décodeur en Rust pur : la
/// visionneuse du système), ou son nom.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sorte {
    Image,
    Heic,
    Autre,
}

impl Piece {
    fn depuis(v: &Value) -> Option<Piece> {
        let id = v.get("id")?.as_i64()?;
        let champ = |k: &str| v.get(k).map(texte).unwrap_or_default();
        let option = |k: &str| Some(champ(k)).filter(|s| !s.trim().is_empty());
        Some(Piece {
            id,
            nom: Some(champ("nom")).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("pièce {id}")),
            mime: champ("type").trim().to_ascii_lowercase(),
            taille: v.get("taille").and_then(|x| x.as_u64()).unwrap_or(0),
            fichier: v.get("fichier").and_then(|x| x.as_bool()).unwrap_or(true),
            px: option("px"),
            lien: option("lien"),
        })
    }

    fn sorte(&self) -> Sorte {
        if !self.fichier {
            return Sorte::Autre;
        }
        let nom = self.nom.to_ascii_lowercase();
        let fin = |l: &[&str]| l.iter().any(|e| nom.ends_with(e));
        let vague = self.mime.is_empty() || self.mime == "application/octet-stream";
        if matches!(self.mime.as_str(), "image/heic" | "image/heif" | "image/heic-sequence" | "image/heif-sequence") || (vague && fin(&[".heic", ".heif"])) {
            Sorte::Heic
        } else if matches!(self.mime.as_str(), "image/png" | "image/jpeg" | "image/jpg" | "image/pjpeg" | "image/gif" | "image/webp")
            || (vague && fin(&[".png", ".jpg", ".jpeg", ".gif", ".webp"]))
        {
            Sorte::Image
        } else {
            Sorte::Autre
        }
    }

    /// Son nom dans le cache : `<id>.<extension>` (une pièce ne change jamais : l'id suffit).
    fn nom_cache(&self) -> String {
        let ext = Path::new(&self.nom)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .filter(|e| !e.is_empty() && e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or_else(|| "bin".to_string());
        format!("{}.{ext}", self.id)
    }
}

#[derive(Debug, Clone)]
pub struct Message {
    pub id: i64,
    pub agent: String,
    pub topic: String,
    pub contenu: String,
    /// created_at en secondes depuis l'époque (UTC).
    pub quand: Option<i64>,
    /// Vide avec un labo d'avant le 05.12 (qui ne les listait pas).
    pub pieces: Vec<Piece>,
}

impl Message {
    fn depuis(v: &Value) -> Option<Message> {
        let id = v.get("id")?.as_i64()?;
        let champ = |k: &str| v.get(k).map(texte).unwrap_or_default();
        Some(Message {
            id,
            agent: champ("agent"),
            topic: champ("topic"),
            contenu: champ("content"),
            quand: v.get("created_at").and_then(|x| x.as_str()).and_then(epoch_iso),
            pieces: v.get("pieces").and_then(|p| p.as_array()).map(|a| a.iter().filter_map(Piece::depuis).take(PIECES_MAX * 2).collect()).unwrap_or_default(),
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Lot {
    pub messages: Vec<Message>,
    pub dernier: i64,
    pub max: i64,
}

impl Lot {
    fn depuis(v: &Value) -> Lot {
        Lot {
            messages: v.get("messages").and_then(|m| m.as_array()).map(|a| a.iter().filter_map(Message::depuis).collect()).unwrap_or_default(),
            dernier: v.get("dernier").and_then(|x| x.as_i64()).unwrap_or(0),
            max: v.get("max").and_then(|x| x.as_i64()).unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Plx {
    pub id: String,
    pub nom: String,
    pub icone: String,
    /// Le glyphe de sa famille (`cat_icon`) : celui de la fiche quand le sien est un emoji ou manque à la police.
    pub famille: String,
    pub desc: String,
    cle: String,
    cle_desc: String,
}

/// Une icône emoji (U+1F000 et plus, le sélecteur U+FE0F) ne s'affiche pas : des glyphes seulement (« c'est notre langage »).
fn sans_emoji(mut s: String) -> String {
    if s.chars().any(|c| c as u32 >= 0x1F000 || c as u32 == 0xFE0F) {
        s.clear();
    }
    s
}

/// `/px/registry.json` : `{ploxions:[{id, name, icon, cat_icon, description, enabled}]}` (ou un tableau).
fn registre_depuis(v: &Value) -> Vec<Plx> {
    let l = v.get("ploxions").and_then(|x| x.as_array()).or_else(|| v.as_array());
    l.map(|a| {
        a.iter()
            .filter(|p| p.get("enabled").and_then(|e| e.as_bool()) != Some(false))
            .filter_map(|p| {
                let champ = |k: &str| p.get(k).map(texte).unwrap_or_default();
                let id = champ("id");
                if id.is_empty() {
                    return None;
                }
                let nom = Some(champ("name")).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| id.clone());
                let icone = sans_emoji(champ("icon"));
                let famille = sans_emoji(champ("cat_icon"));
                let desc = champ("description");
                Some(Plx { cle: format!("{} {}", plier(&id), plier(&nom)), cle_desc: plier(&desc), id, nom, icone, famille, desc })
            })
            .collect()
    })
    .unwrap_or_default()
}

/// Minuscules et sans accents (la recherche « eclair » trouve « Éclair »).
fn plier(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'À' | 'Â' | 'Ä' | 'Á' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'í' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'ó' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            _ => c,
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Les ploxions trouvés : d'abord ceux dont l'id ou le nom commence par la recherche, puis ceux qui la contiennent, puis la description.
fn chercher(l: &[Plx], q: &str) -> Vec<usize> {
    let q = plier(q.trim());
    if q.is_empty() {
        return (0..l.len()).collect();
    }
    let (mut z, mut a, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, p) in l.iter().enumerate() {
        if p.id == q || plier(&p.nom) == q {
            z.push(i);
        } else if p.cle.starts_with(&q) || p.cle.split(' ').any(|m| m.starts_with(&q)) {
            a.push(i);
        } else if p.cle.contains(&q) {
            b.push(i);
        } else if p.cle_desc.contains(&q) {
            c.push(i);
        }
    }
    z.extend(a);
    z.extend(b);
    z.extend(c);
    z
}

// ───────────────────────────── le client ─────────────────────────────

#[derive(Clone)]
pub struct Labo {
    base: String,
    pub jetons: Jetons,
    /// Le labo : jamais de redirection suivie (un jeton ne part pas ailleurs ; une redirection = une session web demandée).
    agent: ureq::Agent,
    /// Les images des messages (n'importe quel hôte) : sans jeton, redirections suivies.
    libre: ureq::Agent,
}

impl Labo {
    pub fn new(base: &str, jetons: Jetons) -> Labo {
        let ua = concat!("xer-natif/", env!("CARGO_PKG_VERSION"));
        Labo {
            base: base.trim().trim_end_matches('/').to_string(),
            jetons,
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(8))
                .timeout_read(Duration::from_secs(30))
                .timeout_write(Duration::from_secs(600))
                .redirects(0)
                .user_agent(ua)
                .build(),
            libre: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(8))
                .timeout_read(Duration::from_secs(60))
                .redirects(4)
                .user_agent(ua)
                .build(),
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, chemin: &str) -> String {
        format!("{}{}", self.base, chemin)
    }

    fn get(&self, chemin: &str, jeton: Option<&str>) -> Result<Value, Echec> {
        let mut r = self.agent.get(&self.url(chemin)).set("Accept", "application/json");
        if let Some(j) = jeton {
            r = r.set(EN_TETE, j);
        }
        lire_json(r.call().map_err(echec)?)
    }

    /// (07.12) Les appareils du compte (GET /mes-appareils) avec le jeton de coord s'il porte « appareils.lire » (xb coord jeton, 1.86.1+).
    pub fn appareils(&self) -> Result<Value, Echec> {
        let j = self
            .jetons
            .lire
            .as_deref()
            .ok_or_else(|| Echec { code: 401, texte: "pas de jeton : xb coord jeton (il demande aussi « voir tes appareils »)".to_string() })?;
        self.get("/mes-appareils", Some(j))
    }

    /// `None` : rien que `max` ; `Some(d)` : les messages après `d` (50 au plus).
    pub fn coord(&self, depuis: Option<i64>) -> Result<Lot, Echec> {
        let j = self
            .jetons
            .lire
            .as_deref()
            .ok_or_else(|| Echec { code: 401, texte: "pas de jeton pour lire coord : xb coord jeton".to_string() })?;
        let chemin = match depuis {
            Some(d) => format!("/coord/moteur?depuis={}", d.max(1)),
            None => "/coord/moteur".to_string(),
        };
        Ok(Lot::depuis(&self.get(&chemin, Some(j))?))
    }

    /// Un message dans coord (et ses pièces) ; rend son id.
    pub fn dire(&self, contenu: &str, pieces: &[PathBuf]) -> Result<i64, Echec> {
        if let Some(j) = self.jetons.envoi.as_deref() {
            let (corps, longueur, limite) = multipart_coord(contenu, &cid(), pieces).map_err(Echec::reseau)?;
            let r = self
                .agent
                .post(&self.url("/coord/pieces"))
                .set("Accept", "application/json")
                .set(EN_TETE, j)
                .set("Content-Type", &format!("multipart/form-data; boundary={limite}"))
                .set("Content-Length", &longueur.to_string())
                .send(corps)
                .map_err(echec)?;
            return Ok(lire_json(r)?.get("id").and_then(|x| x.as_i64()).unwrap_or(0));
        }
        if !pieces.is_empty() {
            return Err(Echec { code: 403, texte: "les pièces demandent le droit coord.envoyer : xb coord jeton --coller".to_string() });
        }
        let j = self
            .jetons
            .ecrire
            .as_deref()
            .ok_or_else(|| Echec { code: 401, texte: "pas de jeton pour écrire : xb init".to_string() })?;
        let corps = serde_json::json!({ "machine": self.jetons.machine, "commande": "xb labo", "sortie": contenu });
        let r = self
            .agent
            .post(&self.url("/px/xb/tsoin"))
            .set("Accept", "application/json")
            .set("Content-Type", "application/json")
            .set(EN_TETE, j)
            .send_string(&corps.to_string())
            .map_err(echec)?;
        Ok(lire_json(r)?.get("id").and_then(|x| x.as_i64()).unwrap_or(0))
    }

    pub fn registre(&self) -> Result<Vec<Plx>, Echec> {
        Ok(registre_depuis(&self.get("/px/registry.json", None)?))
    }

    /// Une image d'un message → `vers` (sans jeton, 50 Mio au plus : le disque est compté).
    pub fn telecharger(&self, url: &str, vers: &Path) -> Result<u64, Echec> {
        let r = self.libre.get(url).call().map_err(echec)?;
        if let Some(p) = vers.parent() {
            std::fs::create_dir_all(p).map_err(|e| Echec::reseau(format!("{} : {e}", p.display())))?;
        }
        let mut f = std::fs::File::create(vers).map_err(|e| Echec::reseau(format!("{} : {e}", vers.display())))?;
        std::io::copy(&mut r.into_reader().take(IMAGE_MAX), &mut f).map_err(|e| Echec::reseau(format!("téléchargement : {e}")))
    }

    /// Une pièce de coord (`GET /coord/piece/<id>`) → `vers`, avec le jeton de l'appareil : coord.envoyer (le labo du 05.12 la sert à ce droit),
    /// sinon celui de la lecture (le jeton du QR de `xb coord jeton` porte souvent les deux). Écrite à côté puis renommée : jamais une moitié
    /// de fichier dans le cache. 64 Mio au plus.
    pub fn piece(&self, id: i64, vers: &Path) -> Result<u64, Echec> {
        let j = self.jetons.envoi.as_deref().or(self.jetons.lire.as_deref()).ok_or_else(|| Echec {
            code: 401,
            texte: "les images de coord se lisent avec le jeton de cet appareil : xb coord jeton".to_string(),
        })?;
        let r = self.agent.get(&self.url(&format!("/coord/piece/{id}"))).set(EN_TETE, j).call().map_err(echec)?;
        let code = r.status();
        if (300..400).contains(&code) {
            return Err(Echec { code, texte: "redirigé : ce labo ne sert les pièces qu'à une session web (il date d'avant le 05.12)".to_string() });
        }
        if let Some(p) = vers.parent() {
            std::fs::create_dir_all(p).map_err(|e| Echec::reseau(format!("{} : {e}", p.display())))?;
        }
        // un .part par porteur : deux porteurs peuvent prendre la même pièce (la vignette et la grande)
        let fil: String = format!("{:?}", thread::current().id()).chars().filter(|c| c.is_ascii_digit()).collect();
        let part = vers.with_extension(format!("{fil}.part"));
        let ecrit = (|| -> Result<u64, Echec> {
            let mut f = std::fs::File::create(&part).map_err(|e| Echec::reseau(format!("{} : {e}", part.display())))?;
            let n = std::io::copy(&mut r.into_reader().take(PIECE_MAX + 1), &mut f).map_err(|e| Echec::reseau(format!("téléchargement : {e}")))?;
            if n > PIECE_MAX {
                return Err(Echec { code: 413, texte: format!("plus de {} : elle reste sur /coord", taille_lisible(PIECE_MAX)) });
            }
            std::fs::rename(&part, vers).map_err(|e| Echec::reseau(format!("{} : {e}", vers.display())))?;
            Ok(n)
        })();
        if ecrit.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        ecrit
    }
}

fn nanos() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

/// L'identifiant d'un envoi (`cid`) : renvoyé deux fois, le labo ne le compte qu'une fois.
fn cid() -> String {
    format!("xl{:x}{:x}", nanos(), std::process::id())
}

/// Le corps multipart de POST /coord/pieces (content, cid, source, fichiers[]) : en flux, les fichiers ne sont jamais tout en mémoire.
/// `source=natif` (05.12) : avec un jeton qui a aussi coord.moteur (celui du QR de `xb coord jeton`), le labo range le message comme s'il était
/// tapé dans coord, sans topic, et pas dans le fil « raccourci » de l'iPhone (CoordPiecesController) ; un jeton coord.envoyer seul y reste.
fn multipart_coord(contenu: &str, cid: &str, fichiers: &[PathBuf]) -> Result<(Box<dyn Read + Send>, u64, String), String> {
    let limite = format!("----xerlabo{:x}", nanos());
    let champ = |nom: &str, val: &str| format!("--{limite}\r\nContent-Disposition: form-data; name=\"{nom}\"\r\n\r\n{val}\r\n");
    let tete = format!("{}{}{}", champ("content", contenu), champ("cid", cid), champ("source", "natif")).into_bytes();
    let mut total = tete.len() as u64;
    let mut corps: Box<dyn Read + Send> = Box::new(Cursor::new(tete));
    for f in fichiers {
        let meta = std::fs::metadata(f).map_err(|e| format!("{} : {e}", f.display()))?;
        if !meta.is_file() {
            return Err(format!("{} n'est pas un fichier", f.display()));
        }
        let nom = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "fichier".to_string())
            .replace(['"', '\r', '\n'], "_");
        let t = format!(
            "--{limite}\r\nContent-Disposition: form-data; name=\"fichiers[]\"; filename=\"{nom}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .into_bytes();
        total += t.len() as u64 + meta.len() + 2;
        let fichier = std::fs::File::open(f).map_err(|e| format!("{} : {e}", f.display()))?;
        corps = Box::new(corps.chain(Cursor::new(t)).chain(fichier).chain(Cursor::new(b"\r\n".to_vec())));
    }
    let fin = format!("--{limite}--\r\n").into_bytes();
    total += fin.len() as u64;
    Ok((Box::new(corps.chain(Cursor::new(fin))), total, limite))
}

// ───────────────────────────── le temps (Europe/Zurich, sans dépendance) ─────────────────────────────

/// (année, mois, jour) → jours depuis le 1970-01-01 (H. Hinnant, days_from_civil).
fn jours_civils(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let ere = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - ere * 400;
    let (m, d) = (m as i64, d as i64);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    ere * 146097 + doe - 719468
}

/// Jours depuis le 1970-01-01 → (année, mois, jour) (civil_from_days).
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let ere = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - ere * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (yoe + ere * 400 + i64::from(m <= 2), m, d)
}

/// Le dernier dimanche du mois (mars ou octobre : 31 jours), en jours depuis l'époque.
fn dernier_dimanche(y: i64, m: u32) -> i64 {
    let z = jours_civils(y, m, 31);
    z - (z + 4).rem_euclid(7)
}

/// Le décalage de Zurich à l'instant `t` (UTC, secondes) : +1 h, +2 h de l'heure d'été (du dernier dimanche de mars, 01:00 UTC, au
/// dernier dimanche d'octobre, 01:00 UTC : la règle de l'UE).
fn decalage_zurich(t: i64) -> i64 {
    let (y, _, _) = civil(t.div_euclid(86400));
    let ete = dernier_dimanche(y, 3) * 86400 + 3600..dernier_dimanche(y, 10) * 86400 + 3600;
    if ete.contains(&t) { 7200 } else { 3600 }
}

fn jour_zurich(t: i64) -> i64 {
    (t + decalage_zurich(t)).div_euclid(86400)
}

/// Le jour du speedrun du premier xerboxion : 0 le 05.12.2026 à Zurich.
pub fn jour_speedrun(t: i64) -> i64 {
    jour_zurich(t) - jours_civils(JOUR0.0, JOUR0.1, JOUR0.2)
}

fn secondes_avant_minuit(t: i64) -> u64 {
    (86400 - (t + decalage_zurich(t)).rem_euclid(86400)) as u64
}

/// Une capture de la fenêtre en PNG : `<dossier>/labo-natif-AAAAMMJJ-HHMMSS.png` (l'heure de Zurich).
struct Rec { debut: Instant, dernier: Instant, images: Vec<image::RgbaImage> }
static REC: std::sync::Mutex<Option<Rec>> = std::sync::Mutex::new(None);

fn enregistrer_capture(dossier: &std::path::Path, image: &egui::ColorImage, t: i64) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dossier).map_err(|e| format!("{} : {e}", dossier.display()))?;
    let l = t + decalage_zurich(t);
    let (y, m, d) = civil(l.div_euclid(86400));
    let s = l.rem_euclid(86400);
    let f = dossier.join(format!("labo-natif-{y:04}{m:02}{d:02}-{:02}{:02}{:02}.png", s / 3600, s / 60 % 60, s % 60));
    let [w, h] = image.size;
    let octets: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    let img = image::RgbaImage::from_raw(w as u32, h as u32, octets).ok_or("image vide")?;
    img.save_with_format(&f, image::ImageFormat::Png).map_err(|e| format!("{} : {e}", f.display()))?;
    Ok(f)
}

pub fn maintenant() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// « 14:05 » aujourd'hui, « 04.12 14:05 » un autre jour (heure de Zurich).
fn heure_lisible(t: i64, aujourdhui: i64) -> String {
    let l = t + decalage_zurich(t);
    let (_, m, d) = civil(l.div_euclid(86400));
    let s = l.rem_euclid(86400);
    let hm = format!("{:02}:{:02}", s / 3600, s % 3600 / 60);
    if l.div_euclid(86400) == aujourdhui { hm } else { format!("{d:02}.{m:02} {hm}") }
}

/// `2026-12-05T01:42:18+01:00`, `…Z`, `….000000Z` → secondes UTC.
fn epoch_iso(s: &str) -> Option<i64> {
    let n = |a: usize, l: usize| -> Option<i64> { s.get(a..a + l)?.parse::<i64>().ok() };
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 2)?, n(8, 2)?, n(11, 2)?, n(14, 2)?, n(17, 2)?);
    let reste = s.get(19..).unwrap_or("").trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let off = match reste.chars().next() {
        Some(c @ ('+' | '-')) => {
            let r = &reste[1..];
            let hh = r.get(0..2)?.parse::<i64>().ok()?;
            let mm = r.get(3..5).or_else(|| r.get(2..4)).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
            (if c == '-' { -1 } else { 1 }) * (hh * 3600 + mm * 60)
        }
        _ => 0,
    };
    Some(jours_civils(y, mo as u32, d as u32) * 86400 + h * 3600 + mi * 60 + se - off)
}

// ───────────────────────────── les liens dans un message ─────────────────────────────

#[derive(Debug, PartialEq)]
enum Morceau<'a> {
    Texte(&'a str),
    Lien(&'a str),
}

/// Une ligne coupée en texte et liens : `https://…`, `http://…`, et `/px/<id>` (un ploxion du labo).
fn morceaux(ligne: &str) -> Vec<Morceau<'_>> {
    let mut out = Vec::new();
    let (mut i, mut debut) = (0usize, 0usize);
    while i < ligne.len() {
        let reste = &ligne[i..];
        let avant_ok = i == 0 || !ligne[..i].chars().next_back().map(|c| c.is_alphanumeric() || matches!(c, '.' | '/' | '_' | '-')).unwrap_or(false);
        let est_lien = reste.starts_with("https://") || reste.starts_with("http://") || (reste.starts_with("/px/") && avant_ok);
        if est_lien {
            let fin = reste
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '«' | '»' | '`' | ')' | ']' | '}'))
                .unwrap_or(reste.len());
            let l = reste[..fin].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            let minimum = if l.starts_with('/') { 5 } else { l.find("://").map(|p| p + 4).unwrap_or(usize::MAX) };
            if l.len() >= minimum {
                if debut < i {
                    out.push(Morceau::Texte(&ligne[debut..i]));
                }
                out.push(Morceau::Lien(l));
                i += l.len();
                debut = i;
                continue;
            }
        }
        i += reste.chars().next().map(|c| c.len_utf8()).unwrap_or(1);
    }
    if debut < ligne.len() {
        out.push(Morceau::Texte(&ligne[debut..]));
    }
    out
}

fn chemin_de(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

fn est_image(url: &str) -> bool {
    let c = chemin_de(url).to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".heic", ".bmp"].iter().any(|e| c.ends_with(e))
}

fn nom_de(url: &str) -> String {
    let c = chemin_de(url).trim_end_matches('/');
    c.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("image").to_string()
}

fn lien_court(l: &str) -> String {
    let s = l.trim_start_matches("https://").trim_start_matches("http://");
    if s.chars().count() > 60 { format!("{}…", s.chars().take(59).collect::<String>()) } else { s.to_string() }
}

fn couleur_agent(a: &str) -> Color32 {
    match a {
        "rs-7" => OR,
        "qwen" => MAUVE,
        _ if a.starts_with("rs-") => CIEL,
        _ => CLAIR,
    }
}

fn hote(base: &str) -> &str {
    base.trim_start_matches("https://").trim_start_matches("http://")
}

// ───────────────────────────── les pièces : le cache sur le disque, les vignettes ─────────────────────────────

/// La racine du cache des pièces : `<home>/natif/cache/coord/` (home = `XERBOXION_HOME`, sinon `~/xerboxion`, comme le kit natif), sinon le
/// dossier temporaire. Un sous-dossier par labo (son hôte).
fn racine_cache() -> PathBuf {
    home_par_defaut()
        .map(|h| h.join("natif").join("cache").join("coord"))
        .unwrap_or_else(|| std::env::temp_dir().join("xer-natif-labo").join("coord"))
}

/// Une pièce lue (une vignette, l'image en grand) : la plus récente à partir (le cache part par la date de dernière utilisation).
fn toucher(f: &Path) {
    if let Ok(h) = std::fs::File::options().append(true).open(f) {
        let _ = h.set_modified(SystemTime::now());
    }
}

/// Garde le cache sous `max` octets : les fichiers les moins récemment utilisés partent d'abord (les dossiers et les liens restent).
/// Rend (les octets gardés, le nombre de fichiers retirés).
fn borner(racine: &Path, max: u64) -> (u64, usize) {
    let mut fichiers: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut pile = vec![racine.to_path_buf()];
    while let Some(d) = pile.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                pile.push(e.path());
            } else if t.is_file() {
                if let Ok(m) = e.metadata() {
                    fichiers.push((m.modified().unwrap_or(UNIX_EPOCH), m.len(), e.path()));
                }
            }
        }
    }
    let mut total: u64 = fichiers.iter().map(|f| f.1).sum();
    fichiers.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
    let mut retires = 0;
    for (_, l, p) in fichiers {
        if total <= max {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= l;
            retires += 1;
        }
    }
    (total, retires)
}

/// La pièce sur le disque : du cache si elle y est, sinon téléchargée (puis le cache est ramené sous 200 Mo).
fn piece_en_cache(labo: &Labo, racine: &Path, p: &Piece) -> Result<PathBuf, String> {
    if p.taille > PIECE_MAX {
        return Err(format!("plus de {} : elle reste sur /coord", taille_lisible(PIECE_MAX)));
    }
    let f = racine.join(nom_sur(&hote(labo.base()).replace(':', "_"))).join(p.nom_cache());
    if f.is_file() {
        toucher(&f);
        return Ok(f);
    }
    labo.piece(p.id, &f).map_err(|e| e.lisible())?;
    borner(racine, CACHE_MAX);
    Ok(f)
}

/// Une image du disque → des pixels pour egui, son plus grand côté ramené à `cote` au plus (la vignette, l'image en grand) : png, jpeg,
/// gif (la première image), webp ; le format se lit dans le fichier (pas dans son nom). Rend aussi sa taille d'origine.
fn decoder(f: &Path, cote: u32) -> Result<(egui::ColorImage, [u32; 2]), String> {
    let mut r = image::ImageReader::open(f).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(20_000);
    limites.max_image_height = Some(20_000);
    limites.max_alloc = Some(512 * 1024 * 1024);
    r.limits(limites);
    let img = r.decode().map_err(|e| match e {
        image::ImageError::Unsupported(_) => "format inconnu ici (la visionneuse du système l'ouvre)".to_string(),
        e => e.to_string(),
    })?;
    let orig = [img.width(), img.height()];
    let img = if img.width() > cote || img.height() > cote { img.thumbnail(cote, cote) } else { img };
    let rgba = img.to_rgba8();
    Ok((egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()), orig))
}

/// La place d'une image de `px` pixels dans un cadre de `cadre` points, sans l'agrandir au-delà d'un pixel par pixel de l'écran.
fn ajuster(px: [usize; 2], cadre: Vec2, ppp: f32) -> Vec2 {
    let t = vec2(px[0].max(1) as f32, px[1].max(1) as f32) / ppp.max(0.1);
    let k = (cadre.x / t.x).min(cadre.y / t.y).min(1.0);
    (t * k).max(Vec2::splat(1.0))
}

/// Une vignette du fil : demandée quand son message est à l'écran, jamais avant.
enum Vignette {
    Attente,
    Prete { tex: egui::TextureHandle, vu: u64 },
    Erreur(String),
}

/// L'image en grand, par-dessus la fenêtre (Échap, × ou un clic à côté la ferme).
struct Grand {
    piece: Piece,
    etat: EtatGrand,
}

enum EtatGrand {
    Attente,
    Prete(egui::TextureHandle, [u32; 2]),
    Erreur(String),
}

/// Échap ferme ce qui est ouvert (l'image en grand d'abord, puis la fiche), et rien d'autre ; jamais pendant une saisie : la touche qui
/// quitte un champ (egui lui retire le focus au début de l'image) ne ferme pas la fiche en plus. Aucun autre raccourci dans cette fenêtre.
fn echap_ferme(echap: bool, saisie_avant: bool, saisie: bool) -> bool {
    echap && !saisie_avant && !saisie
}

// ───────────────────────────── la fiche : le QR d'abord, le navigateur sur demande ─────────────────────────────

/// La marge claire autour du QR : 4 modules (la norme ; sans elle, le téléphone le lit mal).
const MARGE_QR: usize = 4;

/// Le QR d'une adresse, la marge comprise : (le côté en modules, les modules ligne après ligne, `true` = sombre). `None` : trop long.
fn qr_modules(texte: &str) -> Option<(usize, Vec<bool>)> {
    let q = qrcodegen::QrCode::encode_text(texte, qrcodegen::QrCodeEcc::Medium).ok()?;
    let n = q.size() as usize;
    let c = n + 2 * MARGE_QR;
    let mut v = vec![false; c * c];
    for y in 0..n {
        for x in 0..n {
            v[(y + MARGE_QR) * c + x + MARGE_QR] = q.get_module(x as i32, y as i32);
        }
    }
    Some((c, v))
}

/// L'id du ploxion d'une adresse du labo : `<base>/px/<id>[/…][?…]`.
fn id_ploxion<'a>(base: &str, url: &'a str) -> Option<&'a str> {
    let id = url.strip_prefix(base)?.strip_prefix("/px/")?.split(['/', '?', '#']).next()?;
    (!id.is_empty()).then_some(id)
}

/// Le glyphe d'un ploxion : le sien, sinon celui de sa famille ; jamais un emoji (le registre les retire), jamais un signe que la
/// police n'a pas (il s'afficherait en □).
fn glyphe_de(glyphes: &mut Glyphes, ctx: &egui::Context, p: &Plx) -> Option<String> {
    glyphes.icone(ctx, &p.icone).or_else(|| glyphes.icone(ctx, &p.famille))
}

/// Ce qu'un clic montre (un ploxion, un lien de coord, « ⚑ jour N ») : rien ne part tout seul dans le navigateur.
struct Fiche {
    adresse: String,
    glyphe: String,
    nom: String,
    /// L'id du ploxion (rien pour une adresse hors du labo).
    id: Option<String>,
    /// « ⚑ jour 3 · le speedrun du premier xerboxion ».
    note: Option<String>,
    desc: String,
    qr: Option<(usize, Vec<bool>)>,
    texture: Option<egui::TextureHandle>,
}

impl Fiche {
    fn new(adresse: String, note: Option<String>, base: &str, ploxions: &[Plx], glyphes: &mut Glyphes, ctx: &egui::Context) -> Fiche {
        let id = id_ploxion(base, &adresse).map(String::from);
        let p = id.as_deref().and_then(|i| ploxions.iter().find(|p| p.id == i));
        let (glyphe, nom, desc) = match (p, &id) {
            (Some(p), _) => (glyphe_de(glyphes, ctx, p).unwrap_or_else(|| "◇".to_string()), p.nom.clone(), p.desc.clone()),
            (None, Some(i)) => ("◇".to_string(), i.clone(), String::new()),
            (None, None) => ("↗".to_string(), lien_court(&adresse), String::new()),
        };
        Fiche { qr: qr_modules(&adresse), adresse, glyphe, nom, id, note, desc, texture: None }
    }
}

/// « ⧉ copier l'adresse » : ⧉ (U+29C9) n'est dans aucune police d'egui ; il est dessiné : deux carrés qui se chevauchent, au trait.
fn bouton_copier(ui: &mut egui::Ui, texte: &str) -> egui::Response {
    let galley = egui::WidgetText::from(texte).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let pad = ui.spacing().button_padding;
    let s = galley.size().y;
    let ecart = ui.spacing().icon_spacing;
    let taille = egui::vec2(2.0 * pad.x + s + ecart + galley.size().x, (galley.size().y + 2.0 * pad.y).max(ui.spacing().interact_size.y));
    let (rect, r) = ui.allocate_exact_size(taille, egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, texte));
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact(&r);
        let p = ui.painter();
        p.rect(rect.expand(v.expansion), v.rounding, v.weak_bg_fill, v.bg_stroke);
        let c = v.text_color();
        let icone = egui::Rect::from_center_size(egui::pos2(rect.left() + pad.x + s / 2.0, rect.center().y), egui::Vec2::splat(s * 0.66));
        let d = (icone.width() * 0.34).round();
        let carre = icone.size() - egui::Vec2::splat(d);
        let trait_ = egui::Stroke::new(1.0_f32, c);
        p.rect_stroke(p.round_rect_to_pixels(egui::Rect::from_min_size(icone.min, carre)), 0.0, trait_);
        p.rect_stroke(p.round_rect_to_pixels(egui::Rect::from_min_size(icone.min + egui::Vec2::splat(d), carre)), 0.0, trait_);
        p.galley(egui::pos2(rect.left() + pad.x + s + ecart, rect.center().y - galley.size().y / 2.0), galley, c);
    }
    r
}

// ───────────────────────────── les threads ─────────────────────────────

enum Msg {
    Coord(Result<Lot, Echec>),
    Envoye(Result<i64, String>),
    Registre(Result<Vec<Plx>, String>),
    Info(String),
    Erreur(String),
    /// La vignette d'une pièce (id) : ses pixels, ou pourquoi pas.
    Vignette(i64, Result<egui::ColorImage, String>),
    /// L'image en grand (id) : ses pixels et sa taille d'origine.
    Grande(i64, Result<(egui::ColorImage, [u32; 2]), String>),
}

enum Cmd {
    Dire(String, Vec<PathBuf>),
    Image(String),
    Registre,
}

/// Le thread des images de coord : une à la fois, du cache sur le disque ou téléchargée (le réseau et le décodage ne bloquent jamais l'UI).
enum CmdImage {
    Vignette(Piece),
    /// La pièce, et le plus grand côté que la carte graphique accepte.
    Grande(Piece, u32),
    /// Dans la visionneuse du système (heic, ou une image que la fenêtre ne sait pas lire).
    Ouvrir(Piece),
}

fn lancer_images(labo: Arc<Labo>, racine: PathBuf, tx: Sender<Msg>, ctx: egui::Context, rx: Receiver<CmdImage>) {
    // (07.12, RS-7 : « active le multithreading ») : 4 porteurs sur la même file (le réseau et le décodage en parallèle)
    let rx = Arc::new(std::sync::Mutex::new(rx));
    for n in 0..4 {
        let (labo, racine, tx, ctx, rx) = (labo.clone(), racine.clone(), tx.clone(), ctx.clone(), rx.clone());
        let _ = thread::Builder::new().name(format!("images-{n}")).spawn(move || loop {
            let c = match rx.lock() {
                Ok(r) => match r.recv() {
                    Ok(c) => c,
                    Err(_) => return,
                },
                Err(_) => return,
            };
            let m = match c {
                CmdImage::Vignette(p) => {
                    Msg::Vignette(p.id, piece_en_cache(&labo, &racine, &p).and_then(|f| decoder(&f, VIGNETTE_PX)).map(|(img, _)| img))
                }
                CmdImage::Grande(p, cote) => Msg::Grande(p.id, piece_en_cache(&labo, &racine, &p).and_then(|f| decoder(&f, cote))),
                CmdImage::Ouvrir(p) => match piece_en_cache(&labo, &racine, &p) {
                    Ok(f) => {
                        ouvrir_externe(&f.to_string_lossy());
                        Msg::Info(format!("◫ {} · la visionneuse", p.nom))
                    }
                    Err(e) => Msg::Erreur(format!("◫ {} : {e}", p.nom)),
                },
            };
            if tx.send(m).is_err() {
                return;
            }
            ctx.request_repaint();
        });
    }
}

/// La lecture de coord : les derniers messages, puis ce qui arrive après, toutes les 15 s (ou plus tôt sur demande, jamais moins de
/// 10 s entre deux lectures). Ne demande à l'UI de se redessiner que si quelque chose a changé.
fn lancer_coord(labo: Arc<Labo>, tx: Sender<Msg>, ctx: egui::Context, rx: Receiver<()>) {
    let _ = thread::Builder::new().name("coord".into()).spawn(move || {
        let mut dernier: Option<i64> = None;
        let mut etait_ok: Option<bool> = None;
        loop {
            let t0 = Instant::now();
            let r = match dernier {
                Some(d) => labo.coord(Some(d)),
                None => labo.coord(None).and_then(|l| labo.coord(Some((l.max - HISTOIRE).max(0)))),
            };
            let attente = match &r {
                Ok(l) => {
                    dernier = Some(l.messages.iter().map(|m| m.id).max().unwrap_or(0).max(l.dernier).max(dernier.unwrap_or(0)));
                    PERIODE
                }
                Err(_) => RECUL,
            };
            let ok = r.is_ok();
            let changer = !matches!(&r, Ok(l) if l.messages.is_empty()) || etait_ok != Some(ok);
            etait_ok = Some(ok);
            if tx.send(Msg::Coord(r)).is_err() {
                return;
            }
            if changer {
                ctx.request_repaint();
            }
            match rx.recv_timeout(attente) {
                Ok(()) => {
                    while rx.try_recv().is_ok() {}
                    let e = t0.elapsed();
                    if e < ECART_MIN {
                        thread::sleep(ECART_MIN - e);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

fn lancer_ops(labo: Arc<Labo>, tx: Sender<Msg>, ctx: egui::Context, rx: Receiver<Cmd>, tx_coord: Sender<()>) {
    let _ = thread::Builder::new().name("ops".into()).spawn(move || {
        while let Ok(c) = rx.recv() {
            let m = match c {
                Cmd::Dire(t, pieces) => {
                    let r = labo.dire(&t, &pieces).map_err(|e| e.lisible());
                    if r.is_ok() {
                        let _ = tx_coord.send(());
                    }
                    Msg::Envoye(r)
                }
                Cmd::Image(url) => {
                    let vers = std::env::temp_dir().join("xer-natif-labo").join(nom_sur(&nom_de(&url)));
                    match labo.telecharger(&url, &vers) {
                        Ok(_) => {
                            ouvrir_externe(&vers.to_string_lossy());
                            Msg::Info(format!("◫ {}", nom_de(&url)))
                        }
                        Err(e) => Msg::Erreur(format!("◫ {} : {}", nom_de(&url), e.lisible())),
                    }
                }
                Cmd::Registre => Msg::Registre(labo.registre().map_err(|e| e.lisible())),
            };
            if tx.send(m).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
}

// ───────────────────────────── l'application ─────────────────────────────

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct PersistLabo {
    brouillon: String,
    recherche: String,
}

enum Action {
    /// Un lien : sa fiche (le QR d'abord).
    Fiche(String),
    Image(String),
    Deplier(i64),
    /// Une vignette à l'écran pour la première fois : la demander au thread des images.
    Vignette(Piece),
    /// Une vignette prête, à l'écran dans cette image (les moins vues récemment quittent la mémoire graphique en premier).
    Vue(i64),
    /// Un clic sur une vignette : l'image en grand.
    Grande(Piece),
    /// Un clic sur une heic (ou une image illisible ici) : la visionneuse du système.
    Ouvrir(Piece),
}

pub struct AppLabo {
    labo: Arc<Labo>,
    rx: Receiver<Msg>,
    tx_ops: Sender<Cmd>,
    tx_coord: Sender<()>,
    messages: Vec<Message>,
    coord_max: i64,
    coord_erreur: Option<Echec>,
    coord_lu: bool,
    defiler: bool,
    deplies: HashSet<i64>,
    brouillon: String,
    pieces: Vec<PathBuf>,
    /// (08.12) les fichiers lâchés sur le xer, en attente d'une destination (coord, chaoxion, imprimante, xion…)
    lache: Vec<PathBuf>,
    /// Ce qui est parti et attend la réponse (le texte revient dans le champ si l'envoi échoue).
    en_vol: Option<(String, Vec<PathBuf>)>,
    ploxions: Vec<Plx>,
    ploxions_erreur: Option<String>,
    recherche: String,
    trouves: Vec<usize>,
    trouves_pour: Option<String>,
    erreur: Option<String>,
    info: Option<(String, Instant)>,
    derniere_relecture: Option<Instant>,
    glyphes: Glyphes,
    /// La fiche ouverte (un ploxion, un lien, « ⚑ jour N ») ; Échap ou × la ferme.
    fiche: Option<Fiche>,
    tx_images: Sender<CmdImage>,
    /// Les vignettes des pièces (id → état), demandées quand leur message est à l'écran.
    vignettes: HashMap<i64, Vignette>,
    /// L'image en grand, par-dessus tout.
    grand: Option<Grand>,
    /// Le numéro de l'image dessinée (pour savoir quelle vignette a été vue le plus récemment).
    trame: u64,
    /// Un champ avait le focus à la fin de l'image précédente : aucun raccourci (Échap compris) ne part.
    saisie_avant: bool,
    /// Le cadre en glyphes (`--glyphes`) ; sans lui, la fenêtre d'avant.
    cadre: Option<cadre::Xer2>,
    /// ◫ Les captures de la fenêtre (F12, ⌘/Ctrl + Maj + E) : `<home>/captures`.
    captures: PathBuf,
}

impl AppLabo {
    pub fn new(cc: &eframe::CreationContext<'_>, labo: Labo, glyphes: bool, home: Option<PathBuf>) -> AppLabo {
        // (11.12, RS-7 « xb labo allume les caméras et détecte les mouvements ») : xb mains au démarrage, si l'interrupteur est sur « avec »
        ploxions_natifs::mains::au_demarrage();
        // (12.12, docs/RESEAU-QUI-SE-REPARE.md, pas 2) : le gardien tient le pousseur de tsoins, l'ordion, le partage ; xb labo le lance
        // s'il ne tourne pas (maintenant, puis chaque minute)
        crate::gardien::veiller();
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark);
        polices_avec_glyphes(&cc.egui_ctx);
        let captures = home.clone().or_else(home_par_defaut).unwrap_or_else(|| PathBuf::from(".")).join("captures");
        let cadre = glyphes.then(|| {
            cadre::style(&cc.egui_ctx);
            cadre::Xer2::new(home, &cc.egui_ctx)
        });

        let labo = Arc::new(labo);
        let (tx, rx) = mpsc::channel();
        let (tx_ops, rx_ops) = mpsc::channel();
        let (tx_coord, rx_coord) = mpsc::channel();
        let (tx_images, rx_images) = mpsc::channel();
        if labo.jetons.lire.is_some() {
            lancer_coord(labo.clone(), tx.clone(), cc.egui_ctx.clone(), rx_coord);
        }
        lancer_images(labo.clone(), racine_cache(), tx.clone(), cc.egui_ctx.clone(), rx_images);
        lancer_ops(labo.clone(), tx, cc.egui_ctx.clone(), rx_ops, tx_coord.clone());
        let _ = tx_ops.send(Cmd::Registre);

        let p = cc.storage.and_then(|s| eframe::get_value::<PersistLabo>(s, "labo")).unwrap_or_default();
        AppLabo {
            labo,
            rx,
            tx_ops,
            tx_coord,
            messages: Vec::new(),
            coord_max: 0,
            coord_erreur: None,
            coord_lu: false,
            defiler: false,
            deplies: HashSet::new(),
            brouillon: p.brouillon,
            pieces: Vec::new(),
            lache: Vec::new(),
            en_vol: None,
            ploxions: Vec::new(),
            ploxions_erreur: None,
            recherche: p.recherche,
            trouves: Vec::new(),
            trouves_pour: None,
            erreur: None,
            info: None,
            derniere_relecture: None,
            glyphes: Glyphes::default(),
            fiche: None,
            tx_images,
            vignettes: HashMap::new(),
            grand: None,
            trame: 0,
            saisie_avant: false,
            cadre,
            captures,
        }
    }

    /// ◫ LA CAPTURE DE LA FENÊTRE (05.12.2026, RS-7 : « j'ai pas la commande pour faire des captures d'écran sans que ça s'enlève ») :
    /// F12, ou ⌘ (Ctrl hors Mac) + Maj + E, même pendant une saisie. C'est l'image de la fenêtre elle-même (aucun outil du système, rien ne
    /// prend le focus, donc rien ne s'enlève), gardée dans `<home>/captures/labo-natif-AAAAMMJJ-HHMMSS.png` et mise en pièce du prochain
    /// message (avec le droit coord.envoyer). Rend vrai quand une pièce s'ajoute.
    fn capturer(&mut self, ctx: &egui::Context) -> bool {
        // (11.12, RS-7 #5288 « il y a des traits qui apparaissent au hasard dans le xer ; il faut pouvoir faire des records de l'écran dans
        // coord, comme un live, pour que le xerboxion puisse corriger ») : ⌘/Ctrl + Maj + R enregistre la fenêtre (4 images par seconde,
        // 30 s au plus), puis l'animation (GIF) part en pièce du prochain message de coord
        let rec_touche = ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::R));
        let mut fini: Option<Vec<image::RgbaImage>> = None;
        let mut enregistre = false;
        if let Ok(mut g) = REC.lock() {
            if rec_touche {
                match g.take() {
                    Some(r) => fini = Some(r.images),
                    None => *g = Some(Rec { debut: Instant::now(), dernier: Instant::now() - Duration::from_secs(1), images: vec![] }),
                }
            }
            if let Some(r) = g.as_mut() {
                enregistre = true;
                if r.dernier.elapsed() >= Duration::from_millis(250) {
                    r.dernier = Instant::now();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                }
                ctx.request_repaint_after(Duration::from_millis(250));
                let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("rec")));
                let ecr = ctx.screen_rect();
                p.text(egui::pos2(ecr.center().x, ecr.min.y + 6.0), egui::Align2::CENTER_TOP, format!("◉ enregistrement {} s · Ctrl+Maj+R : fin", r.debut.elapsed().as_secs()), egui::FontId::monospace(13.0), Color32::from_rgb(230, 80, 80));
                if r.images.len() >= 120 { fini = g.take().map(|r| r.images); enregistre = false; }
            }
        }
        if let Some(images) = fini.filter(|v| !v.is_empty()) {
            let dossier = self.captures.clone();
            self.info = Some((format!("◉ {} images : l'animation se prépare, puis elle part en pièce du prochain message", images.len()), Instant::now()));
            std::thread::spawn(move || {
                let _ = std::fs::create_dir_all(&dossier);
                let f = dossier.join(format!("labo-natif-rec-{}.gif", maintenant()));
                let ok = (|| -> Result<(), String> {
                    let w = std::io::BufWriter::new(std::fs::File::create(&f).map_err(|e| e.to_string())?);
                    let mut enc = image::codecs::gif::GifEncoder::new_with_speed(w, 10);
                    enc.set_repeat(image::codecs::gif::Repeat::Infinite).map_err(|e| e.to_string())?;
                    for im in images { enc.encode_frame(image::Frame::from_parts(im, 0, 0, image::Delay::from_numer_denom_ms(250, 1))).map_err(|e| e.to_string())?; }
                    Ok(())
                })();
                match ok { Ok(()) => ploxions_natifs::tsoins::joindre(f), Err(e) => journal_fichier(&format!("enregistrement : {e}")) }
            });
        }
        if !enregistre && ctx.input(|i| i.key_pressed(Key::F12) || (i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::E))) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        let image = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        let Some(image) = image else { return false };
        if enregistre {
            // une image de l'enregistrement : réduite à 800 de large au plus
            let [w, h] = image.size;
            let octets: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, octets) {
                let k = (800.0 / w as f32).min(1.0);
                let im = if k < 1.0 { image::imageops::resize(&im, (w as f32 * k) as u32, (h as f32 * k) as u32, image::imageops::FilterType::Triangle) } else { im };
                if let Ok(mut g) = REC.lock() { if let Some(r) = g.as_mut() { r.images.push(im); } }
            }
            return false;
        }
        match enregistrer_capture(&self.captures, &image, maintenant()) {
            Ok(f) => {
                if self.labo.jetons.envoi.is_some() && self.pieces.len() < PIECES_MAX {
                    self.pieces.push(f);
                    self.info = Some(("◫ capture : en pièce du prochain message".to_string(), Instant::now()));
                    return true;
                }
                self.info = Some((format!("◫ {}", f.display()), Instant::now()));
            }
            Err(e) => {
                journal_fichier(&format!("capture : {e}"));
                self.erreur = Some(format!("◫ capture : {e}"));
            }
        }
        false
    }

    fn images_cmd(&mut self, c: CmdImage) {
        if self.tx_images.send(c).is_err() {
            self.erreur = Some("le thread des images est mort (relance xb labo)".to_string());
        }
    }

    /// Les vignettes au-delà de VIGNETTES_MAX quittent la mémoire graphique, les moins récemment vues d'abord (elles se relisent du disque).
    fn alleger_vignettes(&mut self) {
        let mut pretes: Vec<(u64, i64)> =
            self.vignettes.iter().filter_map(|(id, v)| if let Vignette::Prete { vu, .. } = v { Some((*vu, *id)) } else { None }).collect();
        if pretes.len() <= VIGNETTES_MAX {
            return;
        }
        pretes.sort();
        for (_, id) in pretes.iter().take(pretes.len() - VIGNETTES_MAX) {
            self.vignettes.remove(id);
        }
    }

    /// La fiche d'une adresse (un ploxion du labo s'il en est un : son glyphe, son nom, sa description).
    /// (07.12, RS-7 : « ce cube-là, c'est le xerboxion lui-même ; la souris dessus, la molette change de face ; un clic montre ses koins ;
    /// on ouvre le ploxion, on envoie une commande, on ouvre le xerminal ; ça devient le GUI ; pourriture-4 installé de base »). Le cube
    /// au trait du Figma (contours emboîtés, la lueur verte et violette du cube chill), en bas à droite, sur tous les écrans de xb labo.
    fn cube_ui(&mut self, ctx: &egui::Context) {
        let c = cube_etat();
        let Ok(mut e) = c.lock() else { return };
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        // l'angle va vers la face choisie (des quarts de tour), doucement
        let cible = e.face as f32 * std::f32::consts::FRAC_PI_2;
        let ecart = cible - e.angle;
        if ecart.abs() > 0.001 {
            e.angle += ecart * (dt * 9.0).min(1.0);
            ctx.request_repaint();
        }
        // (12.12, RS-7 « il faudrait que je voie dans xb labo tous les bails par rapport à ça ») : ◈ gardien, la dernière face
        let faces = ["◬ pourriture-4", "⬡ xion", "⧗ benchmark", "▸ xerminal", "⧉ tmux", "ε epsylaeu", "⌂ fournisseurs", "♫ musique", "▶ films", "⊕ jeux", "⬡ xerbots", "⊟ usb", "✎ ploxions", "⌬ chaoxion", "◈ gardien"];
        let mut clic = false;
        let ecr = ctx.screen_rect();
        egui::Area::new(egui::Id::new("le-cube")).order(egui::Order::Foreground).movable(true).default_pos(egui::pos2(ecr.max.x - 150.0, ecr.max.y - 200.0)).show(ctx, |ui| {
            let (rect, rep) = ui.allocate_exact_size(egui::vec2(112.0, 128.0), egui::Sense::click());
            let p = ui.painter();
            let centre = rect.center() - egui::vec2(0.0, 8.0);
            // (07.12, RS-7 : « il doit être plein et en 3D, sans ce halo ») : un cube plein, ses faces éclairées, triées de la plus loin à la
            // plus proche ; il respire (une petite oscillation) et se penche quand la souris est dessus
            let survol = rep.hovered();
            let t = ui.input(|i| i.time) as f32;
            ctx.request_repaint_after(Duration::from_millis(33));
            let lacet = e.angle + 0.62 + (t * 0.6).sin() * 0.12;
            let tangage = if survol { 0.62 } else { 0.48 } + (t * 0.45).cos() * 0.05;
            let (ca, sa) = (lacet.cos(), lacet.sin());
            let (cx, sx) = (tangage.cos(), tangage.sin());
            let tourner = |v: [f32; 3]| -> [f32; 3] {
                let x = v[0] * ca + v[2] * sa;
                let z = -v[0] * sa + v[2] * ca;
                let y = v[1] * cx - z * sx;
                let z2 = v[1] * sx + z * cx;
                [x, y, z2]
            };
            let r = 31.0f32;
            let ecran = |v: [f32; 3]| centre + egui::vec2(v[0] * r, v[1] * r);
            let sommets: [[f32; 3]; 8] = [[-1., -1., -1.], [1., -1., -1.], [1., 1., -1.], [-1., 1., -1.], [-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]];
            let tv: Vec<[f32; 3]> = sommets.iter().map(|v| tourner(*v)).collect();
            // les 6 faces (sommets dans l'ordre du tour) et leur normale
            let fs: [([usize; 4], [f32; 3]); 6] = [
                ([0, 1, 2, 3], [0., 0., -1.]),
                ([4, 5, 6, 7], [0., 0., 1.]),
                ([0, 1, 5, 4], [0., -1., 0.]),
                ([3, 2, 6, 7], [0., 1., 0.]),
                ([0, 3, 7, 4], [-1., 0., 0.]),
                ([1, 2, 6, 5], [1., 0., 0.]),
            ];
            let mut ordre: Vec<(f32, usize)> = fs.iter().enumerate().map(|(i, f)| (f.0.iter().map(|k| tv[*k][2]).sum::<f32>() / 4.0, i)).collect();
            ordre.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let lumiere = [-0.45f32, -0.7, -0.55];
            for (_, i) in ordre {
                let (idx, n) = fs[i];
                let nr = tourner(n);
                if nr[2] > 0.05 {
                    continue; // tournée vers l'arrière
                }
                let l = (nr[0] * lumiere[0] + nr[1] * lumiere[1] + nr[2] * lumiere[2]).max(0.0);
                let k = 0.28 + 0.72 * l;
                let fond = Color32::from_rgb((46.0 + 70.0 * k) as u8, (40.0 + 52.0 * k) as u8, (62.0 + 96.0 * k) as u8);
                let pts: Vec<egui::Pos2> = idx.iter().map(|k| ecran(tv[*k])).collect();
                p.add(egui::Shape::convex_polygon(pts.clone(), fond, egui::Stroke::new(1.2f32, Color32::from_rgba_unmultiplied(230, 236, 240, if survol { 235 } else { 190 }))));
                // les contours emboîtés de la face (le trait du trikion)
                let c0 = pts.iter().fold(egui::Vec2::ZERO, |a, q| a + q.to_vec2()) / 4.0;
                for f in [0.66f32, 0.36] {
                    let inner: Vec<egui::Pos2> = pts.iter().map(|q| (c0 + (q.to_vec2() - c0) * f).to_pos2()).collect();
                    p.add(egui::Shape::closed_line(inner, egui::Stroke::new(1.0f32, Color32::from_rgba_unmultiplied(225, 232, 238, (60.0 + 120.0 * k) as u8))));
                }
            }
            p.text(egui::pos2(rect.center().x, rect.bottom() - 6.0), egui::Align2::CENTER_BOTTOM, faces[e.face.rem_euclid(faces.len() as i32) as usize], egui::FontId::proportional(11.0), CLAIR);
            if survol {
                let d = ui.input(|i| i.raw_scroll_delta.y);
                if d.abs() > 0.5 && e.molette.elapsed() > Duration::from_millis(180) {
                    e.face += if d < 0.0 { 1 } else { -1 };
                    e.molette = Instant::now();
                    ctx.request_repaint();
                }
            }
            if rep.on_hover_text("le xerboxion · molette : changer de face · clic : ses koins").clicked() {
                clic = true;
            }
        });
        if clic {
            e.ouvert = !e.ouvert;
        }
        if e.eps.actif || e.eps.n > 0 {
            self.epsylaeu_ui(ctx, &mut e.eps, dt);
        }
        if !e.ouvert {
            return;
        }
        let face = e.face.rem_euclid(faces.len() as i32);
        let mut ouvrir: Option<String> = None;
        let mut fermer = false;
        egui::Window::new("◇ le xerboxion").id(egui::Id::new("cube-koins")).collapsible(true).resizable(true).default_size([820.0, 600.0]).max_size(ctx.screen_rect().size()).default_pos(egui::pos2(ctx.screen_rect().max.x - 820.0, ctx.screen_rect().max.y - 560.0)).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, f) in faces.iter().enumerate() {
                    if ui.selectable_label(face == i as i32, *f).clicked() {
                        e.face = i as i32 + (e.face - face);
                    }
                }
                if ui.small_button("×").clicked() {
                    fermer = true;
                }
            });
            ui.separator();
            match face {
                13 => crate::chaoxion::ui(ui, ctx),   // (08.12) ⌬ le chaoxion : un vrai explorateur, glisser-déposer
                14 => crate::gardien::ui(ui),   // (12.12) ◈ le gardien : le même état que xb gardien, le réseau, son journal
                7 => crate::medias::musique_ui(ui),
                8 => crate::medias::films_ui(ui, &self.labo.base().to_string()),
                9 => crate::jeux::ui(ui),
                10 => crate::medias::xerbots_ui(ui),
                12 => {
                    // ✎ ploxions : les ploxions natifs (dist/ploxions-natifs/src/p), écrits en Rust, découverts au build
                    let tous = ploxions_natifs::tous();
                    let cle = egui::Id::new("ploxion-natif-choisi");
                    let mut choisi: String = ui.data_mut(|d| d.get_temp::<String>(cle)).unwrap_or_else(|| tous.first().map(|p| p.id.to_string()).unwrap_or_default());
                    ui.horizontal_wrapped(|ui| {
                        for p in &tous {
                            if ui.selectable_label(choisi == p.id, format!("{} {}", p.glyphe, p.nom)).clicked() {
                                choisi = p.id.to_string();
                            }
                        }
                    });
                    ui.data_mut(|d| d.insert_temp(cle, choisi.clone()));
                    ui.separator();
                    match ploxions_natifs::trouver(&choisi) {
                        Some(p) => {
                            // (07.12, RS-7 : « je peux pas agrandir la fenêtre du xerboxion ») : la zone prend toute la place que la fenêtre lui donne
                            egui::ScrollArea::vertical().id_salt("ploxion-natif").auto_shrink([false, false]).max_height(ui.available_height().max(360.0)).show(ui, |ui| {
                                // un ploxion qui panique ne fait plus tomber xb labo : son erreur s'affiche à sa place
                                if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (p.ui)(ui))) {
                                    let m = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                                    ui.label(RichText::new(format!("✗ le ploxion {} a planté : {m} (journal/xer-natif.log)", p.id)).color(Color32::from_rgb(230, 120, 90)));
                                }
                            });
                        }
                        None => { ui.label(RichText::new("aucun ploxion natif : ajoute un fichier dans dist/ploxions-natifs/src/p").weak()); }
                    }
                }
                11 => {
                    // ⊟ usb : xb usb (santé, à jour, changements), et ses gestes ; la sortie de xb, telle quelle
                    ui.horizontal(|ui| {
                        for (lab, args) in [("↻ l'état", vec!["usb"]), ("⇄ répliquer", vec!["usb", "repliquer"]), ("⇩ mettre à jour la clé", vec!["usb", "maj"])] {
                            if ui.button(lab).clicked() && !e.en_cours {
                                e.en_cours = true;
                                e.sortie = format!("$ xb {}\n", args.join(" "));
                                let suivi = c.clone();
                                let ctx2 = ctx.clone();
                                let a: Vec<String> = args.iter().map(|x| x.to_string()).collect();
                                thread::spawn(move || {
                                    let o = xb_cmd().args(&a).env("NO_COLOR", "1").output();
                                    let t = o.map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or_else(|e| e.to_string());
                                    let propre: String = t.split('\r').last().map(|_| t.replace('\r', "\n")).unwrap_or(t).chars().filter(|c| *c != '\u{1b}').collect::<String>().replace("[K", "");
                                    if let Ok(mut e) = suivi.lock() { e.sortie.push_str(&propre); e.en_cours = false; }
                                    ctx2.request_repaint();
                                });
                            }
                        }
                        if e.en_cours { ui.label(RichText::new("◐ …").weak()); }
                    });
                    egui::ScrollArea::vertical().id_salt("usb").max_height(320.0).stick_to_bottom(true).show(ui, |ui| {
                        ui.label(RichText::new(&e.sortie).monospace().size(11.5).color(CLAIR));
                    });
                }
                6 => {
                    egui::ScrollArea::vertical().id_salt("fournisseurs").max_height(560.0).show(ui, |ui| crate::fournisseurs::ui(ui));
                }
                5 => {
                    // (07.12, RS-7 : « le plugin epsylaeu comme benchmark : il ouvre et charge tous les plugins ; si tu arrives à l'ouvrir, ta
                    // machine est assez puissante ; là où ça commence à cracher, c'est là qu'on doit s'arrêter » ; le post-it du mur : « la page qui
                    // fait crasher ton téléphone, ton ordinateur »). Ici en natif : chaque ploxion du labo s'ouvre (sa page chargée, sa tuile animée),
                    // par vagues de 8 tant que l'image tient ; sous 20 images/s pendant 2 s, on s'arrête : c'est la limite de cette machine.
                    ui.label(RichText::new(format!("{} ploxions à ouvrir (tous ceux du labo)", self.ploxions.len())).small().weak());
                    ui.horizontal(|ui| {
                        if !e.eps.actif && ui.button("▶ tout ouvrir").clicked() {
                            e.eps = Eps { actif: true, debut: Some(Instant::now()), ..Default::default() };
                        }
                        if e.eps.actif && ui.button("■ arrêter").clicked() {
                            e.eps.actif = false;
                            e.eps.resultat = Some(format!("arrêté à la main : {} ploxions ouverts", e.eps.n));
                        }
                    });
                    if let Some(r) = &e.eps.resultat { ui.label(RichText::new(r).color(CLAIR)); }
                    if e.eps.actif || e.eps.n > 0 {
                        let (ok, octets) = e.eps.charges.lock().map(|v| (v.len(), v.iter().sum::<u64>())).unwrap_or((0, 0));
                        ui.label(RichText::new(format!("ouverts {} · pages chargées {} ({:.1} Mo) · {:.0} images/s · mémoire {}", e.eps.n, ok, octets as f64 / 1e6, 1.0 / e.eps.dt.max(0.001), memoire().map(|m| format!("{m} Mo")).unwrap_or("?".into()))).monospace().size(11.0));
                    }
                }
                4 => {
                    // (07.12, RS-7 : « tmux, en vrai, c'est déjà le xion » ; « sans session, ça envoie à toutes ») : les sessions = des koins,
                    // un texte part dans la console choisie ou dans toutes ; xb xion tmux fait le contrôle (une faute corrigée, sinon rien ne part)
                    // (07.12, RS-7 : « le xb labo, c'est catastrophique, le xer ne répondait plus ») : xb xion tmux interroge toutes les
                    // machines (SSH, des secondes) : dans un fil à part, jamais dans le fil de la fenêtre ; la liste arrive quand elle arrive
                    static TMUX_LISTE: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);
                    static TMUX_SORTIE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
                    static TMUX_EN_COURS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                    use std::sync::atomic::Ordering as Ord_;
                    if let Some(l) = TMUX_LISTE.lock().ok().and_then(|mut x| x.take()) {
                        e.tmux = l;
                    }
                    if let Some(s) = TMUX_SORTIE.lock().ok().and_then(|mut x| x.take()) {
                        e.sortie = s;
                    }
                    let en_cours = TMUX_EN_COURS.load(Ord_::Relaxed);
                    if (e.tmux.is_empty() || ui.small_button(if en_cours { "… les sessions" } else { "↻ les sessions" }).clicked()) && !en_cours {
                        if e.tmux.is_empty() {
                            e.tmux = vec!["tout".into()];
                        }
                        TMUX_EN_COURS.store(true, Ord_::Relaxed);
                        let ctx = ui.ctx().clone();
                        thread::spawn(move || {
                            let mut v = vec!["tout".to_string()];
                            if let Ok(o) = xb_cmd().args(["xion", "tmux"]).env("NO_COLOR", "1").output() {
                                for l in String::from_utf8_lossy(&o.stdout).lines() {
                                    if let Some(r) = l.trim().strip_prefix("⧉ ") {
                                        if let Some(n) = r.split_whitespace().next() { v.push(n.to_string()); }
                                    }
                                }
                            }
                            if let Ok(mut x) = TMUX_LISTE.lock() { *x = Some(v); }
                            TMUX_EN_COURS.store(false, Ord_::Relaxed);
                            ctx.request_repaint();
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        for n in e.tmux.clone() {
                            let lab = if n == "tout" { "✺ toutes".to_string() } else { format!("⧉ {n}") };
                            if ui.selectable_label(e.tmux_cible == n, lab).clicked() { e.tmux_cible = n; }
                        }
                    });
                    if e.tmux_cible.is_empty() { e.tmux_cible = "tout".into(); }
                    ui.horizontal(|ui| {
                        let r = ui.add(egui::TextEdit::singleline(&mut e.commande).hint_text("un texte ou une commande").desired_width(320.0));
                        let go = ui.button("▸ envoyer").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                        if go && !e.commande.trim().is_empty() {
                            let (cible, texte) = (e.tmux_cible.clone(), e.commande.trim().to_string());
                            e.sortie = format!("… vers {cible}");
                            e.commande.clear();
                            let ctx = ui.ctx().clone();
                            thread::spawn(move || {
                                let o = xb_cmd().args(["tmux", "send", &cible, &texte]).env("NO_COLOR", "1").output();
                                let s = match o { Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(), Err(err) => format!("xb ne se lance pas : {err}") };
                                if let Ok(mut x) = TMUX_SORTIE.lock() { *x = Some(s); }
                                ctx.request_repaint();
                            });
                        }
                    });
                    if !e.sortie.is_empty() { ui.label(RichText::new(&e.sortie).monospace().size(11.5).color(CLAIR)); }
                }
                3 => {
                    // le xerminal en Rust, embarqué tel quel (la même crate que dans le navigateur)
                    let x = e.xerminal.get_or_insert_with(xerminal_natif);
                    ui.set_min_height(260.0);
                    x.ui(ui);
                }
                _ => {
                    let id = ["pourriture-4", "xion", "benchmark"][face as usize];
                    ui.horizontal(|ui| {
                        if ui.button(format!("◇ ouvrir le ploxion {id}")).clicked() {
                            ouvrir = Some(format!("{}/px/{id}", self.labo.base()));
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("⌘ une commande xb, ici :").small().weak());
                    ui.horizontal(|ui| {
                        let r = ui.add(egui::TextEdit::singleline(&mut e.commande).hint_text("ex. cartes, bench, audit, repliquer").desired_width(300.0));
                        let go = ui.button("▸").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                        if go && !e.commande.trim().is_empty() && !e.en_cours {
                            e.en_cours = true;
                            e.sortie = format!("$ xb {}\n", e.commande.trim());
                            let args: Vec<String> = e.commande.split_whitespace().map(String::from).collect();
                            let suivi = c.clone();
                            let ctx2 = ctx.clone();
                            thread::spawn(move || {
                                let out = xb_cmd().args(&args).env("NO_COLOR", "1").output();
                                let texte = match out {
                                    Ok(o) => format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
                                    Err(err) => format!("xb ne se lance pas : {err}"),
                                };
                                // les couleurs du terminal retirées
                                let mut propre = String::new();
                                let mut dans = false;
                                for ch in texte.chars() {
                                    if ch == '\u{1b}' { dans = true; continue; }
                                    if dans { if ch.is_ascii_alphabetic() { dans = false; } continue; }
                                    propre.push(ch);
                                }
                                if let Ok(mut e) = suivi.lock() { e.sortie.push_str(&propre); e.en_cours = false; }
                                ctx2.request_repaint();
                            });
                        }
                    });
                    if !e.sortie.is_empty() {
                        egui::ScrollArea::vertical().max_height(200.0).stick_to_bottom(true).show(ui, |ui| {
                            ui.label(RichText::new(&e.sortie).monospace().size(11.5).color(CLAIR));
                        });
                    }
                    if e.en_cours {
                        ui.label(RichText::new("⧗ …").weak());
                    }
                }
            }
        });
        if fermer {
            e.ouvert = false;
        }
        drop(e);
        if let Some(u) = ouvrir {
            self.ouvrir_fiche(ctx, u, None);
        }
    }

    /// ε : la grande fenêtre où tous les ploxions s'ouvrent (une tuile animée par ploxion, sa page chargée en fond).
    fn epsylaeu_ui(&mut self, ctx: &egui::Context, eps: &mut Eps, dt: f32) {
        if eps.actif {
            eps.dt = if eps.dt == 0.0 { dt } else { eps.dt * 0.9 + dt * 0.1 };
            eps.lent = if eps.dt > 1.0 / 20.0 && eps.n > 0 { eps.lent + dt } else { 0.0 };
            let total = self.ploxions.len();
            if eps.lent > 2.0 {
                eps.actif = false;
                eps.resultat = Some(format!("✗ ça commence à cracher à {} ploxions (sous 20 images/s) : la limite de cette machine, sur {total}", eps.n));
            } else if eps.n >= total {
                eps.actif = false;
                let s = eps.debut.map(|d| d.elapsed().as_secs_f32()).unwrap_or(0.0);
                eps.resultat = Some(format!("✓ les {total} ploxions ouverts en {s:.0} s, {:.0} images/s : cette machine fait tourner le xerboxion", 1.0 / eps.dt.max(0.001)));
            } else {
                let de = eps.n;
                eps.n = (eps.n + 8).min(total);
                let base = self.labo.base().to_string();
                let ids: Vec<String> = self.ploxions[de..eps.n].iter().map(|p| p.id.clone()).collect();
                // au plus 4 pages en même temps (une file, 4 porteurs) : le benchmark mesure cette machine, il ne doit pas charger le labo
                if eps.file.is_none() {
                    let (tx, rx) = mpsc::channel::<String>();
                    let rx = Arc::new(std::sync::Mutex::new(rx));
                    for _ in 0..4 {
                        let (rx, charges) = (rx.clone(), eps.charges.clone());
                        thread::spawn(move || loop {
                            let Ok(u) = rx.lock().map(|r| r.recv()) else { return };
                            let Ok(u) = u else { return };
                            if let Ok(r) = ureq::get(&u).timeout(Duration::from_secs(20)).call() {
                                let mut v = vec![];
                                let _ = r.into_reader().read_to_end(&mut v);
                                if let Ok(mut c) = charges.lock() { c.push(v.len() as u64); }
                            }
                        });
                    }
                    eps.file = Some(tx);
                }
                if let Some(tx) = &eps.file {
                    for id in ids { let _ = tx.send(format!("{base}/px/{id}")); }
                }
            }
            ctx.request_repaint();
        }
        let t = ctx.input(|i| i.time) as f32;
        let mut ouvert = true;
        let n = eps.n.min(self.ploxions.len());
        egui::Window::new(format!("ε epsylaeu · {n} ouverts")).id(egui::Id::new("epsylaeu")).open(&mut ouvert).default_size([760.0, 520.0]).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for i in 0..n {
                        let g = glyphe_de(&mut self.glyphes, ctx, &self.ploxions[i]).unwrap_or_else(|| "◇".into());
                        let (r, _) = ui.allocate_exact_size(egui::vec2(46.0, 46.0), egui::Sense::hover());
                        let p = ui.painter();
                        let a = t * 0.9 + i as f32 * 0.37;
                        for k in 0..3 {
                            let rr = 19.0 - k as f32 * 5.0;
                            let pts: Vec<egui::Pos2> = (0..4).map(|q| { let an = a + q as f32 * std::f32::consts::FRAC_PI_2 + k as f32 * 0.3; r.center() + egui::vec2(an.cos() * rr, an.sin() * rr) }).collect();
                            p.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.0f32, Color32::from_rgba_unmultiplied(210, 225, 220, 120 - k as u8 * 30))));
                        }
                        p.text(r.center(), egui::Align2::CENTER_CENTER, g, egui::FontId::proportional(15.0), CLAIR);
                    }
                });
            });
        });
        if !ouvert {
            *eps = Eps::default();
        }
    }

    /// (07.12, RS-7 : « il faut avoir le xerminal dans le xer de base ») : le xerminal en Rust, ouvert au démarrage, F2 le montre ou le cache.
    fn xerminal_ui(&mut self, ctx: &egui::Context) {
        static OUVERT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        use std::sync::atomic::Ordering;
        if ctx.input(|i| i.key_pressed(Key::F2)) {
            OUVERT.fetch_xor(true, Ordering::Relaxed);
        }
        let mut ouvert = OUVERT.load(Ordering::Relaxed);
        if !ouvert {
            return;
        }
        let c = cube_etat();
        let Ok(mut e) = c.lock() else { return };
        let x = e.xerminal.get_or_insert_with(xerminal_natif);
        egui::Window::new("▸ xerminal").id(egui::Id::new("xerminal-base")).open(&mut ouvert).default_size([560.0, 300.0]).default_pos(ctx.screen_rect().left_bottom() + egui::vec2(24.0, -380.0)).movable(true).resizable(true).collapsible(true).show(ctx, |ui| {
            ui.set_min_height(220.0);
            x.ui(ui);
        });
        OUVERT.store(ouvert, Ordering::Relaxed);
    }

    /// Ouvre le cube sur sa face tmux (les sessions).
    fn cube_tmux(&mut self) {
        if let Ok(mut e) = cube_etat().lock() {
            e.ouvert = true;
            e.face = 4;
        }
    }

    /// π dans le cadre en glyphes (en haut à gauche, discret) : « il faut toujours un écran qui montre à combien de chiffres de π on est ».
    fn pi_ui(&mut self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::new("pi-cadre")).order(egui::Order::Foreground).anchor(egui::Align2::LEFT_TOP, egui::vec2(18.0, 8.0)).show(ctx, |ui| {
            static IPS: std::sync::Mutex<f32> = std::sync::Mutex::new(60.0);
            let dt = ui.input(|i| i.unstable_dt).max(0.001);
            let ips = IPS.lock().map(|mut v| { *v = *v * 0.95 + (1.0 / dt) * 0.05; *v }).unwrap_or(0.0);
            let (mode, n) = crate::tsoin::MACHINE.lock().map(|m| (m.xerboxion, m.n)).unwrap_or((false, 0));
            let tsoin = if crate::tsoin::en_rejeu() { " · ▶ rejeu".to_string() } else if mode { format!(" · ◉ tsoin {n}") } else { " · chill-tekk".to_string() };
            ui.label(RichText::new(format!("π {} · {:.0} i/s{tsoin}", pi_profondeur(), ips)).color(CLAIR).size(13.0))
                .on_hover_text("CubionLink : les chiffres de π de cet appareil (l'année − 2000)");
        });
    }

    fn ouvrir_fiche(&mut self, ctx: &egui::Context, adresse: String, note: Option<String>) {
        self.fiche = Some(Fiche::new(adresse, note, self.labo.base(), &self.ploxions, &mut self.glyphes, ctx));
    }

    fn envoyer_cmd(&mut self, c: Cmd) {
        if self.tx_ops.send(c).is_err() {
            self.erreur = Some("le thread des opérations est mort (relance xb labo)".to_string());
        }
    }

    fn fusionner(&mut self, l: Vec<Message>) {
        for m in l {
            match self.messages.binary_search_by_key(&m.id, |x| x.id) {
                Ok(i) => self.messages[i] = m,
                Err(i) => self.messages.insert(i, m),
            }
        }
        if self.messages.len() > GARDES {
            let n = self.messages.len() - GARDES;
            self.messages.drain(..n);
        }
    }

    fn recevoir(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Coord(Ok(lot)) => {
                    self.coord_max = self.coord_max.max(lot.max);
                    self.coord_erreur = None;
                    if !lot.messages.is_empty() {
                        self.defiler = true;
                        self.fusionner(lot.messages);
                    }
                    self.coord_lu = true;
                }
                Msg::Coord(Err(e)) => self.coord_erreur = Some(e),
                Msg::Envoye(Ok(id)) => {
                    if let Some((t, _)) = self.en_vol.take() {
                        // l'écho tout de suite, remplacé par le vrai message à la prochaine lecture (même id)
                        if id > 0 {
                            self.fusionner(vec![Message { id, agent: "rs-7".into(), topic: String::new(), contenu: t, quand: Some(maintenant()), pieces: Vec::new() }]);
                            self.defiler = true;
                        }
                    }
                    self.info = Some((format!("↵ #{id}"), Instant::now()));
                }
                Msg::Envoye(Err(e)) => {
                    if let Some((t, p)) = self.en_vol.take() {
                        self.brouillon = if self.brouillon.trim().is_empty() { t } else { format!("{t}\n{}", self.brouillon) };
                        let mut p = p;
                        p.extend(std::mem::take(&mut self.pieces));
                        self.pieces = p;
                    }
                    journal_fichier(&format!("coord : {e}"));
                    self.erreur = Some(format!("rien n'est parti : {e}"));
                }
                Msg::Registre(Ok(l)) => {
                    self.ploxions = l;
                    self.ploxions_erreur = None;
                    self.trouves_pour = None;
                    // une fiche ouverte avant le registre (« ⚑ jour N » au démarrage) prend le nom et la description
                    if let Some(f) = self.fiche.take() {
                        self.ouvrir_fiche(ctx, f.adresse, f.note);
                    }
                }
                Msg::Registre(Err(e)) => self.ploxions_erreur = Some(e),
                Msg::Info(t) => self.info = Some((t, Instant::now())),
                Msg::Erreur(e) => {
                    journal_fichier(&e);
                    self.erreur = Some(e);
                }
                Msg::Vignette(id, r) => {
                    // une vignette qui n'est plus attendue (retirée entre-temps) n'est pas gardée
                    if matches!(self.vignettes.get(&id), Some(Vignette::Attente)) {
                        let v = match r {
                            Ok(img) => Vignette::Prete { tex: ctx.load_texture(format!("coord-piece-{id}"), img, egui::TextureOptions::LINEAR), vu: self.trame },
                            Err(e) => {
                                journal_fichier(&format!("coord : la pièce {id} : {e}"));
                                Vignette::Erreur(e)
                            }
                        };
                        self.vignettes.insert(id, v);
                        self.alleger_vignettes();
                    }
                }
                Msg::Grande(id, r) => {
                    if let Some(g) = self.grand.as_mut().filter(|g| g.piece.id == id) {
                        g.etat = match r {
                            Ok((img, orig)) => EtatGrand::Prete(ctx.load_texture(format!("coord-grande-{id}"), img, egui::TextureOptions::LINEAR), orig),
                            Err(e) => EtatGrand::Erreur(e),
                        };
                    }
                }
            }
        }
    }

    fn envoyer(&mut self) {
        let t = self.brouillon.trim().to_string();
        if self.en_vol.is_some() || (t.is_empty() && self.pieces.is_empty()) {
            return;
        }
        let mut pieces = std::mem::take(&mut self.pieces);
        self.brouillon.clear();
        // (07.12, « HTTP 422 : le texte ne peut contenir plus de 4000 caractères ») : un texte trop long part EN PIÈCE (collé-….txt),
        // le message garde son début ; rien n'est refusé
        let t = if t.chars().count() > 3900 && self.labo.jetons.envoi.is_some() {
            let f = self.captures.join(format!("colle-{}.txt", maintenant()));
            if std::fs::create_dir_all(&self.captures).is_ok() && std::fs::write(&f, &t).is_ok() {
                pieces.push(f);
                let debut: String = t.chars().take(300).collect();
                format!("{debut}… (le texte entier : collé.txt)")
            } else {
                t
            }
        } else {
            t
        };
        self.en_vol = Some((t.clone(), pieces.clone()));
        self.envoyer_cmd(Cmd::Dire(t, pieces));
    }

    fn relire(&mut self) {
        if self.derniere_relecture.map(|q| q.elapsed() < ECART_MIN).unwrap_or(false) {
            return;
        }
        self.derniere_relecture = Some(Instant::now());
        let _ = self.tx_coord.send(());
        self.envoyer_cmd(Cmd::Registre);
    }

    /// ◫ COLLER (07.12, RS-7 : « je dois pouvoir envoyer des captures d'écran, copier des gros textes ou envoyer des fichiers avec Ctrl+V,
    /// ou les glisser dedans ; là c'est inutilisable »). Un gros texte collé (plus de 2 000 signes) devient une pièce `collé-….txt` au lieu
    /// de remplir le champ ; une image du presse-papiers (Win+Maj+S, Impr. écran) devient un PNG en pièce ; des fichiers copiés dans
    /// l'explorateur deviennent des pièces. egui avale Ctrl+V quand le presse-papiers n'a pas de texte : on le voit au relâché de V.
    fn coller(&mut self, ctx: &egui::Context) {
        // (07.12, RS-7 : « le Ctrl+V d'une capture Win+Maj+S ne marche toujours pas ; j'en fais plein d'affilée et j'utilise Win+V ») :
        // sous Windows, le numéro de séquence du presse-papiers dit qu'il a changé ; une image neuve entre si la fenêtre a le focus à ce
        // moment (Win+V choisit puis colle), sinon au prochain Ctrl pressé dans la fenêtre (Win+Maj+S, puis Ctrl+V)
        #[cfg(windows)]
        {
            use std::cell::Cell;
            thread_local! { static VU: Cell<u32> = const { Cell::new(0) }; static NEUF: Cell<bool> = const { Cell::new(false) }; static CTRL: Cell<bool> = const { Cell::new(false) }; }
            let seq = clipboard_win::raw::seq_num().map(|n| n.get()).unwrap_or(0);
            let focus = ctx.input(|i| i.focused);
            let ctrl = ctx.input(|i| i.modifiers.command);
            let ctrl_presse = ctrl && !CTRL.with(|c| c.get());
            CTRL.with(|c| c.set(ctrl));
            if seq != 0 && VU.with(|v| v.get()) == 0 {
                VU.with(|v| v.set(seq));
            } else if seq != 0 && seq != VU.with(|v| v.get()) {
                VU.with(|v| v.set(seq));
                NEUF.with(|n| n.set(true));
                if focus && self.labo.jetons.envoi.is_some() && arboard::Clipboard::new().and_then(|mut c| c.get_image().map(|_| ())).is_ok() {
                    let n = self.coller_presse_papiers();
                    NEUF.with(|x| x.set(false));
                    if n > 0 {
                        self.info = Some(("◫ la capture du presse-papiers : en pièce".to_string(), Instant::now()));
                    }
                }
            }
            if ctrl_presse && focus && NEUF.with(|n| n.get()) && self.labo.jetons.envoi.is_some() {
                if arboard::Clipboard::new().and_then(|mut c| c.get_image().map(|_| ())).is_ok() {
                    let n = self.coller_presse_papiers();
                    if n > 0 {
                        self.info = Some(("◫ la capture : en pièce".to_string(), Instant::now()));
                    }
                }
                NEUF.with(|x| x.set(false));
            }
        }
        let gros: Vec<String> = ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Paste(t) = e { (t.chars().count() > 2000).then(|| t.clone()) } else { None }).collect());
        let texte_colle = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
        let relache_v = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::V, pressed: false, modifiers, .. } if modifiers.command)));
        if !gros.is_empty() {
            // le gros texte ne va pas dans le champ : on le retire des événements avant que le champ le lise
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(t) if t.chars().count() > 2000)));
        }
        if (gros.is_empty() && !relache_v) || (relache_v && texte_colle && gros.is_empty()) {
            return;
        }
        if self.labo.jetons.envoi.is_none() {
            self.erreur = Some("◫ coller une pièce demande le droit coord.envoyer : xb coord jeton --coller".to_string());
            return;
        }
        let mut ajoutes = 0;
        for t in gros {
            let f = self.captures.join(format!("colle-{}.txt", maintenant()));
            if std::fs::create_dir_all(&self.captures).is_ok() && std::fs::write(&f, t).is_ok() && self.pieces.len() < PIECES_MAX {
                self.pieces.push(f);
                ajoutes += 1;
            }
        }
        if relache_v && !texte_colle {
            ajoutes += self.coller_presse_papiers();
        }
        if ajoutes > 0 {
            self.info = Some((format!("◫ {ajoutes} pièce(s) collée(s) : elles partent avec le prochain message"), Instant::now()));
        }
    }

    /// Le presse-papiers → des pièces : les fichiers copiés, sinon l'image (une capture). Rend combien de pièces s'ajoutent ; ce qui rate va
    /// dans le journal (pour comprendre, la prochaine fois).
    fn coller_presse_papiers(&mut self) -> usize {
        let mut ajoutes = 0;
        let mut cb = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                journal_fichier(&format!("coller : le presse-papiers ne s'ouvre pas : {e}"));
                self.erreur = Some(format!("◫ le presse-papiers ne s'ouvre pas : {e}"));
                return 0;
            }
        };
        match cb.get().file_list() {
            Ok(liste) => {
                for p in liste {
                    if p.is_file() && self.pieces.len() < PIECES_MAX && !self.pieces.contains(&p) {
                        self.pieces.push(p);
                        ajoutes += 1;
                    }
                }
            }
            Err(e) => journal_fichier(&format!("coller : pas de fichiers : {e}")),
        }
        if ajoutes == 0 {
            match cb.get_image() {
                Ok(img) => {
                    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.bytes);
                    match enregistrer_capture(&self.captures, &ci, maintenant()) {
                        Ok(f) if self.pieces.len() < PIECES_MAX => {
                            self.pieces.push(f);
                            ajoutes += 1;
                        }
                        Ok(_) => {}
                        Err(e) => self.erreur = Some(format!("◫ l'image collée : {e}")),
                    }
                }
                Err(e) => {
                    journal_fichier(&format!("coller : pas d'image : {e}"));
                    if ajoutes == 0 {
                        self.erreur = Some(format!("◫ rien à coller (ni fichier ni image) : {e}"));
                    }
                }
            }
        }
        ajoutes
    }

    /// Des fichiers lâchés sur la fenêtre : des pièces pour le prochain message.
    /// (08.12, RS-7 : « le glisser-déposer directement dans le xer : c'est ce qui me débloque tout ») : un fichier lâché n'importe où
    /// sur le xer attend sa destination dans le panneau ◫ (coord, le chaoxion, une imprimante pour un G-code, le xion pour un .ir,
    /// le rice pour un .glyphes, ou l'ouvrir) ; survolé, le xer s'éclaire.
    fn deposer_si_lache(&mut self, ctx: &egui::Context) {
        let survol = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if survol {
            let r = ctx.screen_rect();
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("depot-survol")));
            p.rect_stroke(r.shrink(6.0), 0.0, egui::Stroke::new(2.0, Color32::from_rgb(201, 184, 255)));
            p.text(r.center(), Align2::CENTER_CENTER, "◫ lâche ici", egui::FontId::proportional(28.0), Color32::from_rgb(201, 184, 255));
        }
        let laches: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        // (11.12) ✉ coord du ploxion tsoins : droit dans les pièces du prochain message (sans le droit d'écrire : le choix habituel, qui le dit)
        let joints = ploxions_natifs::tsoins::prendre_a_joindre();
        if !joints.is_empty() {
            if self.labo.jetons.peut_ecrire() {
                for p in joints { if p.is_file() && self.pieces.len() < PIECES_MAX && !self.pieces.contains(&p) { self.pieces.push(p); } }
                self.info = Some(("✉ le tsoin attend dans coord : écris un mot et envoie".to_string(), std::time::Instant::now()));
            } else { for p in joints { if !self.lache.contains(&p) { self.lache.push(p); } } }
        }
        for p in laches {
            if p.exists() && !self.lache.contains(&p) {
                self.lache.push(p);
            }
        }
        if self.lache.is_empty() {
            return;
        }
        let ext = |p: &PathBuf| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let tous_gcode = self.lache.iter().all(|p| matches!(ext(p).as_str(), "gcode" | "bgcode"));
        let tous_ir = self.lache.iter().all(|p| ext(p) == "ir");
        let un_rice = self.lache.len() == 1 && ext(&self.lache[0]) == "glyphes";
        let mut faire: Option<&str> = None;
        let k_imp = egui::Id::new("depot-imprimante");
        let mut imp: String = ctx.data_mut(|d| d.get_temp(k_imp).unwrap_or_default());
        egui::Window::new("◫ déposé").id(egui::Id::new("depot")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            for p in &self.lache {
                ui.label(RichText::new(p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()).monospace());
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("✉ dans coord").on_hover_text("en pièces jointes du prochain message").clicked() {
                    faire = Some("coord");
                }
                if ui.button("⌬ dans le chaoxion").clicked() {
                    faire = Some("chaoxion");
                }
                if tous_ir && ui.button("◉ au xion (télécommandes)").clicked() {
                    faire = Some("ir");
                }
                if un_rice && ui.button("◬ comme rice du xer").clicked() {
                    faire = Some("rice");
                }
                if self.lache.len() == 1 && ui.button("◇ ouvrir").clicked() {
                    faire = Some("ouvrir");
                }
                if ui.button("✕").clicked() {
                    faire = Some("rien");
                }
            });
            if tous_gcode {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut imp).hint_text("imprimante (epsilon…)").desired_width(140.0));
                    if ui.add_enabled(!imp.trim().is_empty(), egui::Button::new("▤ imprimer")).clicked() {
                        faire = Some("imprimer");
                    }
                });
            }
        });
        ctx.data_mut(|d| d.insert_temp(k_imp, imp.clone()));
        let Some(f) = faire else { return };
        let fichiers = std::mem::take(&mut self.lache);
        let lancer = |args: Vec<String>, ctx: &egui::Context| {
            let ctx = ctx.clone();
            thread::spawn(move || {
                let o = xb_cmd().args(&args).env("NO_COLOR", "1").output();
                let t = o.map(|o| String::from_utf8_lossy(&o.stdout).lines().last().unwrap_or("").to_string()).unwrap_or_else(|e| e.to_string());
                if let Ok(mut q) = DEPOT_RETOUR.lock() {
                    *q = Some(t);
                }
                ctx.request_repaint();
            });
        };
        let chemins: Vec<String> = fichiers.iter().map(|p| p.display().to_string()).collect();
        match f {
            "coord" => {
                if self.labo.jetons.envoi.is_none() {
                    self.erreur = Some("◫ les pièces demandent le droit coord.envoyer : xb coord jeton --coller".to_string());
                }
                for p in fichiers {
                    if p.is_file() && self.pieces.len() < PIECES_MAX && !self.pieces.contains(&p) {
                        self.pieces.push(p);
                    }
                }
            }
            "chaoxion" => lancer([vec!["chaoxion".to_string(), "deposer".to_string()], chemins].concat(), ctx),
            "ir" => lancer([vec!["xion".to_string(), "ir".to_string(), "partager".to_string()], chemins].concat(), ctx),
            "imprimer" => {
                for c in chemins {
                    lancer(vec!["imprimante".into(), "envoyer".into(), imp.trim().to_string(), c, "--lancer".into()], ctx);
                }
            }
            "rice" => {
                let dest = xbench::home().join("etat").join("xer.glyphes");
                let r = std::fs::copy(&fichiers[0], &dest);
                self.info = Some((if r.is_ok() { format!("◬ rice posé : {}", dest.display()) } else { "◬ le rice ne s'est pas copié".into() }, Instant::now()));
            }
            "ouvrir" => ouvrir_externe(&chemins[0]),
            _ => {}
        }
    }

    fn haut_ui(&mut self, ctx: &egui::Context) {
        let base = self.labo.base().to_string();
        let n = jour_speedrun(maintenant()).max(0);
        let (couleur, etat, detail) = if self.labo.jetons.lire.is_none() {
            (GRIS, "coord : xb coord jeton".to_string(), "pas de jeton pour lire coord (droit coord.moteur)".to_string())
        } else if let Some(e) = &self.coord_erreur {
            (if e.code == 429 || e.code == 0 { ORANGE } else { ROUGE }, "coord".to_string(), e.lisible())
        } else if self.coord_lu {
            (VERT, format!("coord #{}", self.coord_max), "relu toutes les 15 s".to_string())
        } else {
            (GRIS, "coord …".to_string(), String::new())
        };
        let (mut relire, mut jour) = (false, false);
        egui::TopBottomPanel::top("haut").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("◈ labo");
                ui.label(RichText::new(hote(&base)).weak().small());
                ui.separator();
                if ui
                    .button(RichText::new(format!("⚑ jour {n}")).strong().color(OR))
                    .on_hover_text("le speedrun du premier xerboxion · /px/xerboxion")
                    .clicked()
                {
                    jour = true;
                }
                // (07.12, RS-7 : « il faut toujours un écran qui montre à combien de chiffres de π on est ») : CubionLink, l'année − 2000
                ui.label(RichText::new(format!("π {}", pi_profondeur())).strong().color(CLAIR))
                    .on_hover_text("CubionLink : les chiffres de π de cet appareil (l'année − 2000, +1 le 1er janvier à minuit, heure de Zurich)");
                ui.separator();
                pastille(ui, couleur);
                let r = ui.label(RichText::new(etat).weak());
                if !detail.is_empty() {
                    r.on_hover_text(detail);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("⟳").on_hover_text("relire coord et les ploxions").clicked() {
                        relire = true;
                    }
                    ui.label(RichText::new(format!("natif {VERSION}")).weak().small());
                });
            });
            ui.add_space(4.0);
        });
        if relire {
            self.relire();
        }
        if jour {
            self.ouvrir_fiche(ctx, format!("{base}/px/xerboxion"), Some(format!("⚑ jour {n} · le speedrun du premier xerboxion")));
        }
    }

    fn bandeaux_ui(&mut self, ctx: &egui::Context) {
        let mut fermer_erreur = false;
        if let Some(e) = &self.erreur {
            egui::TopBottomPanel::top("erreur")
                .frame(egui::Frame::none().fill(Color32::from_rgb(110, 28, 28)).inner_margin(6.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(e).color(Color32::WHITE)).wrap());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| fermer_erreur = ui.small_button("×").clicked());
                    });
                });
        }
        if fermer_erreur {
            self.erreur = None;
        }
        if let Some((t, q)) = &self.info {
            if q.elapsed() > INFO_DUREE {
                self.info = None;
            } else {
                egui::TopBottomPanel::top("info")
                    .frame(egui::Frame::none().fill(Color32::from_rgb(28, 70, 45)).inner_margin(6.0))
                    .show(ctx, |ui| {
                        ui.label(RichText::new(t).color(Color32::WHITE));
                    });
            }
        }
    }

    fn ecrire_ui(&mut self, ctx: &egui::Context) {
        let mut envoyer = false;
        egui::TopBottomPanel::bottom("ecrire").show(ctx, |ui| {
            ui.add_space(4.0);
            envoyer = self.ecrire_dans(ui);
            ui.add_space(4.0);
        });
        if envoyer {
            self.envoyer();
        }
    }

    /// Le champ d'envoi de coord et ses pièces, dans `ui` (le bas de la fenêtre, ou le bas du centre du cadre en glyphes). Vrai : envoyer.
    fn ecrire_dans(&mut self, ui: &mut egui::Ui) -> bool {
        let mut envoyer = false;
        if !self.labo.jetons.peut_ecrire() {
            ui.label(RichText::new("◌ lecture seule · écrire : xb coord jeton --coller (le droit coord.envoyer)").weak());
            return false;
        }
        if !self.pieces.is_empty() {
            let mut retirer = None;
            ui.horizontal_wrapped(|ui| {
                for (i, p) in self.pieces.iter().enumerate() {
                    let nom = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if ui.small_button(format!("◫ {nom} ×")).on_hover_text(p.to_string_lossy()).clicked() {
                        retirer = Some(i);
                    }
                }
            });
            if let Some(i) = retirer {
                self.pieces.remove(i);
            }
        }
        let occupe = self.en_vol.is_some();
        // une rangée (pas de with_layout : il prendrait toute la hauteur du panneau) : le champ, puis ↵ à droite
        ui.horizontal(|ui| {
            let pret = !occupe && (!self.brouillon.trim().is_empty() || !self.pieces.is_empty());
            let aide = if self.labo.jetons.envoi.is_some() {
                "Entrée envoie · Maj+Entrée : une ligne · Ctrl+V : une capture, des fichiers, un gros texte · un fichier lâché sur la fenêtre part en pièce"
            } else {
                "Entrée envoie · Maj+Entrée : une ligne"
            };
            let r = ui.add(champ_coord(&mut self.brouillon, (ui.available_width() - 70.0).max(80.0)));
            if r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift) {
                envoyer = true;
            }
            if self.labo.jetons.envoi.is_some() && ui.small_button("◫").on_hover_text("coller : la capture ou les fichiers du presse-papiers (Ctrl+V marche aussi)").clicked() {
                let n = self.coller_presse_papiers();
                if n > 0 {
                    self.info = Some((format!("◫ {n} pièce(s) collée(s)"), Instant::now()));
                }
            }
            if ui.add_enabled(pret, egui::Button::new(if occupe { "…" } else { "↵" })).on_hover_text(aide).clicked() {
                envoyer = true;
            }
        });
        envoyer
    }

    fn ploxions_ui(&mut self, ctx: &egui::Context) {
        if self.trouves_pour.as_deref() != Some(self.recherche.as_str()) {
            self.trouves = chercher(&self.ploxions, &self.recherche);
            self.trouves_pour = Some(self.recherche.clone());
        }
        let base = self.labo.base().to_string();
        let mut choisi: Option<String> = None;
        egui::SidePanel::left("ploxions").resizable(true).default_width(250.0).width_range(160.0..=460.0).show(ctx, |ui| {
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.recherche).id(egui::Id::new(CHAMP_RECHERCHE)).hint_text("chercher un ploxion").desired_width(f32::INFINITY));
            let etat = match (&self.ploxions_erreur, self.ploxions.is_empty()) {
                (Some(e), _) => format!("ploxions : {e}"),
                (None, true) => "ploxions …".to_string(),
                _ => format!("{} / {}", self.trouves.len(), self.ploxions.len()),
            };
            ui.label(RichText::new(etat).weak().small());
            ui.separator();
            let h = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y);
            let (ploxions, trouves, glyphes) = (&self.ploxions, &self.trouves, &mut self.glyphes);
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, h, trouves.len(), |ui, rangees| {
                for i in rangees {
                    let Some(p) = trouves.get(i).and_then(|j| ploxions.get(*j)) else { continue };
                    let t = match glyphe_de(glyphes, ctx, p) {
                        Some(g) => format!("{g}  {}", p.nom),
                        None => p.nom.clone(),
                    };
                    let aide = if p.desc.is_empty() { format!("/px/{}", p.id) } else { format!("{}\n/px/{}", p.desc, p.id) };
                    if ui.add(egui::Button::new(t).frame(false).truncate()).on_hover_text(aide).clicked() {
                        choisi = Some(format!("{base}/px/{}", p.id));
                    }
                }
            });
        });
        if let Some(a) = choisi {
            self.ouvrir_fiche(ctx, a, None);
        }
    }

    fn coord_ui(&mut self, ctx: &egui::Context) {
        let mut actions: Vec<Action> = Vec::new();
        egui::CentralPanel::default().show(ctx, |ui| {
            self.coord_dans(ui, &mut actions, 0.0);
        });
        self.faire(ctx, actions);
    }

    /// Le fil de coord dans `ui` (le centre de la fenêtre, ou le centre du cadre en glyphes). `defile` : des points à faire défiler vers
    /// le bas (le clavier du cadre ; négatif : vers le haut). Renvoie la position du fil, de 0 (en haut) à 1 (en bas), s'il défile.
    fn coord_dans(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>, defile: f32) -> Option<f32> {
        let base = self.labo.base().to_string();
        let aujourdhui = jour_zurich(maintenant());
        if self.labo.jetons.lire.is_none() {
            ui.centered_and_justified(|ui| ui.label(RichText::new("◌ coord se lit avec son jeton : xb coord jeton (un QR)").weak()));
            return None;
        }
        if self.messages.is_empty() {
            let t = match &self.coord_erreur {
                Some(e) => format!("◌ coord : {}", e.lisible()),
                None => "◌ coord …".to_string(),
            };
            ui.centered_and_justified(|ui| ui.label(RichText::new(t).weak()));
            return None;
        }
        let defiler = std::mem::take(&mut self.defiler);
        // l'image où le fil saute en bas (des messages arrivent) se dessine encore depuis l'ancienne position : aucune vignette n'y est
        // demandée (sinon celles du haut, hors de l'écran ensuite, partiraient au démarrage) ; le saut est instantané, l'image suivante
        // demande celles qui sont vraiment à l'écran
        let demander = !defiler;
        if defiler || defile != 0.0 {
            ui.ctx().request_repaint();
        }
        // un défilement au clavier vers le haut décroche le fil du bas (sinon stick_to_bottom le ramènerait aussitôt)
        let sortie = egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(defile >= 0.0).animated(false).show(ui, |ui| {
            if defile != 0.0 {
                ui.scroll_with_delta(vec2(0.0, -defile));
            }
            for m in &self.messages {
                message_ui(ui, m, self.deplies.contains(&m.id), &base, aujourdhui, &self.vignettes, demander, actions);
            }
            ui.add_space(6.0);
            if defiler {
                ui.scroll_to_cursor(Some(Align::BOTTOM));
            }
        });
        let reste = sortie.content_size.y - sortie.inner_rect.height();
        (reste > 1.0).then(|| (sortie.state.offset.y / reste).clamp(0.0, 1.0))
    }

    /// Ce que les clics du fil demandent (une fiche, une image, une vignette…).
    fn faire(&mut self, ctx: &egui::Context, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Fiche(u) => self.ouvrir_fiche(ctx, u, None),
                Action::Image(u) => {
                    self.info = Some((format!("◫ {} …", nom_de(&u)), Instant::now()));
                    self.envoyer_cmd(Cmd::Image(u));
                }
                Action::Deplier(id) => {
                    if !self.deplies.remove(&id) {
                        self.deplies.insert(id);
                    }
                }
                Action::Vignette(p) => {
                    if !self.vignettes.contains_key(&p.id) {
                        self.vignettes.insert(p.id, Vignette::Attente);
                        self.images_cmd(CmdImage::Vignette(p));
                    }
                }
                Action::Vue(id) => {
                    if let Some(Vignette::Prete { vu, .. }) = self.vignettes.get_mut(&id) {
                        *vu = self.trame;
                    }
                }
                Action::Grande(p) => {
                    let cote = (ctx.input(|i| i.max_texture_side) as u32).clamp(512, GRANDE_PX);
                    self.grand = Some(Grand { piece: p.clone(), etat: EtatGrand::Attente });
                    self.images_cmd(CmdImage::Grande(p, cote));
                }
                Action::Ouvrir(p) => {
                    self.info = Some((format!("◫ {} …", p.nom), Instant::now()));
                    self.images_cmd(CmdImage::Ouvrir(p));
                }
            }
        }
    }

    /// L'image en grand, par-dessus toute la fenêtre : ajustée à la place (jamais plus d'un pixel par pixel de l'écran), son nom, sa taille
    /// d'origine, « ↗ visionneuse » (le fichier du cache, dans l'app du système) et × ; Échap ou un clic à côté de l'image la ferme.
    fn grand_ui(&mut self, ctx: &egui::Context) {
        let Some(g) = self.grand.as_ref() else { return };
        let ecran = ctx.screen_rect();
        let ppp = ctx.pixels_per_point();
        let (mut fermer, mut visionneuse) = (false, false);
        egui::Area::new(egui::Id::new("labo-grand")).order(egui::Order::Foreground).fixed_pos(ecran.min).show(ctx, |ui| {
            let (fond, r_fond) = ui.allocate_exact_size(ecran.size(), Sense::click());
            ui.painter().rect_filled(fond, 0.0, Color32::from_black_alpha(235));
            let barre = Rect::from_min_size(fond.min + vec2(14.0, 6.0), vec2(fond.width() - 28.0, 30.0));
            let zone = Rect::from_min_max(pos2(fond.min.x + 16.0, barre.max.y + 8.0), fond.max - vec2(16.0, 16.0));
            let image = match &g.etat {
                EtatGrand::Prete(tex, _) => {
                    let r = Rect::from_center_size(zone.center(), ajuster(tex.size(), zone.size(), ppp));
                    let r = Rect::from_min_size(ui.painter().round_pos_to_pixels(r.min), r.size());
                    ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    Some(r)
                }
                EtatGrand::Attente => {
                    ui.painter().text(zone.center(), Align2::CENTER_CENTER, "◫ …", egui::FontId::proportional(22.0), GRIS);
                    None
                }
                EtatGrand::Erreur(e) => {
                    ui.painter().text(zone.center(), Align2::CENTER_CENTER, format!("◌ {e}"), egui::FontId::proportional(16.0), ORANGE);
                    None
                }
            };
            let mut b = ui.new_child(egui::UiBuilder::new().max_rect(barre).layout(Layout::left_to_right(Align::Center)));
            b.label(RichText::new(format!("◫ {}", g.piece.nom)).strong().color(Color32::WHITE));
            if let EtatGrand::Prete(_, [w, h]) = &g.etat {
                b.label(RichText::new(format!("{w} × {h} · {}", taille_lisible(g.piece.taille))).weak());
            }
            b.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("×").on_hover_text("fermer · Échap").clicked() {
                    fermer = true;
                }
                if ui.button("↗ visionneuse").on_hover_text("la visionneuse du système (le fichier du cache)").clicked() {
                    visionneuse = true;
                }
            });
            let sur_image = image.zip(r_fond.interact_pointer_pos()).map(|(r, p)| r.contains(p)).unwrap_or(false);
            if r_fond.clicked() && !sur_image {
                fermer = true;
            }
        });
        if visionneuse {
            let p = g.piece.clone();
            self.images_cmd(CmdImage::Ouvrir(p));
        }
        if fermer {
            self.grand = None;
        }
    }

    /// La fiche, au milieu de la fenêtre : le glyphe, le nom, l'id, la description, le QR de l'adresse (des pixels nets : la texture
    /// en NEAREST, un module = un nombre entier de pixels de l'écran), puis « ⧉ copier l'adresse » et « ↗ navigateur ».
    fn fiche_ui(&mut self, ctx: &egui::Context) {
        let _ = LABO_ACCES.set((*self.labo).clone());
        let Some(f) = self.fiche.as_mut() else { return };
        // Échap : décidé dans update() (echap_ferme), jamais ici
        let ecran = ctx.screen_rect();
        let largeur = (ecran.width() - 48.0).clamp(240.0, 360.0);
        let qr = fiche_qr(ctx, f, ecran.height() - 270.0, largeur);
        let mut issue = FicheIssue::default();
        egui::Window::new("fiche")
            .id(egui::Id::new("labo-fiche"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(largeur);
                issue = fiche_corps(ui, f, qr);
            });
        self.fiche_suite(ctx, issue);
    }

    fn fiche_suite(&mut self, ctx: &egui::Context, issue: FicheIssue) {
        let Some(f) = self.fiche.as_ref() else { return };
        let adresse = f.adresse.clone();
        if issue.copier {
            ctx.copy_text(adresse.clone());
            self.info = Some((format!("copié · {}", lien_court(&adresse)), Instant::now()));
        }
        if issue.naviguer {
            ouvrir_externe(&adresse);
        }
        if issue.brave {
            let ok = if cfg!(windows) {
                ["C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe", "C:\\Program Files (x86)\\BraveSoftware\\Brave-Browser\\Application\\brave.exe"]
                    .iter()
                    .find(|p| std::path::Path::new(p).is_file())
                    .map(|p| std::process::Command::new(p).arg(&adresse).spawn().is_ok())
                    .unwrap_or_else(|| std::process::Command::new("cmd").args(["/C", "start", "", "brave", &adresse]).spawn().is_ok())
            } else {
                ["brave-browser", "brave"].iter().any(|b| std::process::Command::new(b).arg(&adresse).spawn().is_ok())
            };
            if !ok {
                self.erreur = Some("◇ Brave n'est pas là : ↗ navigateur".to_string());
            }
        }
        if issue.telecharger {
            let dossier = xbench::home().join("telechargements");
            let nom = adresse.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("fichier").to_string();
            let jeton = self.labo.jetons.envoi.clone().or_else(|| self.labo.jetons.lire.clone());
            let base = self.labo.base().to_string();
            let a = adresse.clone();
            self.info = Some((format!("⇩ {nom}…"), Instant::now()));
            std::thread::spawn(move || {
                let mut r = ureq::get(&a).timeout(std::time::Duration::from_secs(600));
                // le jeton seulement vers le labo lui-même
                if let Some(j) = jeton.filter(|_| a.starts_with(&base)) {
                    r = r.set("X-Xer-Jeton", &j);
                }
                let ok = r.call().ok().and_then(|rep| {
                    let _ = std::fs::create_dir_all(&dossier);
                    let f = dossier.join(&nom);
                    let mut sortie = std::fs::File::create(&f).ok()?;
                    std::io::copy(&mut rep.into_reader(), &mut sortie).ok()?;
                    Some(f)
                });
                match ok {
                    Some(f) => {
                        journal_fichier(&format!("téléchargé : {}", f.display()));
                        let _ = if cfg!(windows) { std::process::Command::new("explorer").arg(format!("/select,{}", f.display())).spawn() } else { std::process::Command::new("xdg-open").arg(&dossier).spawn() };
                    }
                    None => journal_fichier(&format!("téléchargement raté : {a}")),
                }
            });
        }
        if issue.fermer {
            self.fiche = None;
        }
    }
}

/// Ce que la fiche demande : la fermer, copier l'adresse, l'ouvrir dans le navigateur.
#[derive(Default, Clone, Copy)]
struct FicheIssue {
    fermer: bool,
    copier: bool,
    naviguer: bool,
    /// (07.12, RS-7 : « quand je clique sur un lien, ça ouvre sur le browser, alors qu'on a un xer natif : il faut pouvoir télécharger
    /// depuis là, ou ouvrir sur Brave ») : le fichier dans <xerboxion>/telechargements ; Brave
    telecharger: bool,
    brave: bool,
}

/// La texture du QR de la fiche et son côté en points : la hauteur `haut` au plus (300 points au plus), jamais moins de 3 pixels par module.
fn fiche_qr(ctx: &egui::Context, f: &mut Fiche, haut: f32, largeur: f32) -> Option<(egui::TextureId, f32)> {
    let ppp = ctx.pixels_per_point();
    f.qr.as_ref().map(|(c, m)| {
        let c = *c;
        let cote_max = haut.clamp(96.0, 300.0).min(largeur);
        let px = ((cote_max * ppp) / c as f32).floor().max(3.0);
        let tex = f
            .texture
            .get_or_insert_with(|| {
                let pixels = m.iter().map(|&sombre| if sombre { Color32::BLACK } else { Color32::WHITE }).collect();
                ctx.load_texture("labo-fiche-qr", egui::ColorImage { size: [c, c], pixels }, egui::TextureOptions::NEAREST)
            })
            .id();
        (tex, px * c as f32 / ppp)
    })
}

/* ── le ploxion benchmark, en natif dans xb labo (07.12.2026 ; RS-7 : « le xb benchmark je veux que tu l'ajoutes en ploxion sur le xb natif »,
   puis « je parlais de xb labo, c'est ça le truc de base avec xb xer ») : sa fiche a un bouton ▶ mesurer ; la mesure tourne dans un fil à
   part (la fenêtre ne gèle pas) avec le même cœur que « xb bench » (dist/xbench) et le même historique (<xerboxion>/etat/benchmark.jsonl). */

#[derive(Default)]
struct BenchEtat {
    en_cours: bool,
    etape: String,
    lignes: Vec<(String, xbench::Ton, String, xbench::Ton)>,
}

static BENCH: std::sync::OnceLock<Arc<std::sync::Mutex<BenchEtat>>> = std::sync::OnceLock::new();

fn bench_etat() -> Arc<std::sync::Mutex<BenchEtat>> {
    BENCH.get_or_init(|| Arc::new(std::sync::Mutex::new(BenchEtat::default()))).clone()
}

fn bench_lancer(ctx: egui::Context, cible: String) {
    let b = bench_etat();
    {
        let Ok(mut e) = b.lock() else { return };
        if e.en_cours {
            return;
        }
        e.en_cours = true;
        e.etape = "…".into();
    }
    thread::spawn(move || {
        let avant = xbench::precedent(&cible);
        let (suivi, c2) = (b.clone(), ctx.clone());
        let r = xbench::passage(&cible, 5, true, concat!("xb labo ", env!("CARGO_PKG_VERSION")), &move |etape: &str| {
            if let Ok(mut e) = suivi.lock() {
                e.etape = etape.to_string();
            }
            c2.request_repaint();
        });
        xbench::garder(&r);
        let l = xbench::lignes(&r, avant.as_ref());
        if let Ok(mut e) = b.lock() {
            e.lignes = l;
            e.en_cours = false;
            e.etape.clear();
        }
        ctx.request_repaint();
    });
}

/* ── le ploxion xion, en natif (07.12.2026 ; RS-7 : « tous les nouveaux ploxions de cette nuit doivent marcher dans xb labo nativement, à
   commencer par la partie xerbot et xion ») : la liste des appareils du compte, lue au labo avec le jeton (droit « appareils.lire »). */

#[derive(Default)]
struct XionEtat {
    en_cours: bool,
    lu: Option<Instant>,
    erreur: Option<String>,
    appareils: Vec<Value>,
}

static XION: std::sync::OnceLock<Arc<std::sync::Mutex<XionEtat>>> = std::sync::OnceLock::new();
static LABO_ACCES: std::sync::OnceLock<Labo> = std::sync::OnceLock::new();

fn xion_etat() -> Arc<std::sync::Mutex<XionEtat>> {
    XION.get_or_init(|| Arc::new(std::sync::Mutex::new(XionEtat::default()))).clone()
}

fn xion_lire(ctx: egui::Context) {
    let Some(labo) = LABO_ACCES.get().cloned() else { return };
    let x = xion_etat();
    {
        let Ok(mut e) = x.lock() else { return };
        if e.en_cours {
            return;
        }
        e.en_cours = true;
    }
    thread::spawn(move || {
        let r = labo.appareils();
        if let Ok(mut e) = x.lock() {
            e.en_cours = false;
            e.lu = Some(Instant::now());
            match r {
                Ok(v) => {
                    e.erreur = None;
                    let mut l: Vec<Value> = v.get("appareils").and_then(|a| a.as_array()).cloned().unwrap_or_default();
                    // les vivants d'abord, puis les plus récemment vus
                    l.sort_by(|a, b| {
                        let va = a.get("vivant").and_then(|x| x.as_bool()).unwrap_or(false);
                        let vb = b.get("vivant").and_then(|x| x.as_bool()).unwrap_or(false);
                        vb.cmp(&va).then_with(|| vu_s(b).cmp(&vu_s(a)))
                    });
                    e.appareils = l;
                }
                Err(err) => e.erreur = Some(if err.code == 403 { "ce jeton n'a pas « appareils.lire » : refais xb coord jeton (xb 1.86.1)".to_string() } else { err.texte }),
            }
        }
        ctx.request_repaint();
    });
}

/// « vu » en secondes depuis l'époque (le labo l'écrit en secondes ou en millisecondes).
fn vu_s(a: &Value) -> i64 {
    let v = a.get("vu").and_then(|x| x.as_i64()).unwrap_or(0);
    if v > 10_000_000_000 { v / 1000 } else { v }
}

fn il_y_a(s: i64) -> String {
    let maintenant = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let d = (maintenant - s).max(0);
    if s == 0 { "jamais".into() } else if d < 90 { "à l'instant".into() } else if d < 5400 { format!("il y a {} min", d / 60) } else if d < 172_800 { format!("il y a {} h", d / 3600) } else { format!("il y a {} j", d / 86400) }
}

fn xion_ui(ui: &mut egui::Ui) {
    let x = xion_etat();
    let premiere = x.lock().map(|e| e.lu.is_none() && !e.en_cours).unwrap_or(false);
    if premiere {
        xion_lire(ui.ctx().clone());
    }
    let Ok(e) = x.lock() else { return };
    ui.add_space(4.0);
    let vivants = e.appareils.iter().filter(|a| a.get("vivant").and_then(|v| v.as_bool()).unwrap_or(false)).count();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("⬡ {} appareils · {} en ligne", e.appareils.len(), vivants)).color(OR));
        if e.en_cours {
            ui.label(RichText::new("⧗ …").weak());
        } else if ui.small_button("↻").on_hover_text("relire").clicked() {
            drop(e);
            xion_lire(ui.ctx().clone());
            return;
        }
    });
    let Ok(e) = x.lock() else { return };
    if let Some(err) = &e.erreur {
        ui.label(RichText::new(format!("◌ {err}")).color(Color32::from_rgb(255, 123, 123)));
    }
    egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
        for a in &e.appareils {
            let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let vivant = a.get("vivant").and_then(|v| v.as_bool()).unwrap_or(false);
            let nom = if s("alias").is_empty() { s("nom") } else { format!("{} ({})", s("alias"), s("nom")) };
            let entrees: Vec<String> = a
                .pointer("/io/entrees")
                .and_then(|v| v.as_array())
                .map(|l| l.iter().filter_map(|x| x.get("nom").and_then(|n| n.as_str()).map(|n| n.chars().take(28).collect())).take(3).collect())
                .unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(RichText::new(if vivant { "●" } else { "◌" }).color(if vivant { Color32::from_rgb(95, 224, 150) } else { CLAIR }));
                ui.label(RichText::new(nom).color(CLAIR).strong());
                ui.label(RichText::new(format!("{} · xb {} · {}", s("os"), s("version"), il_y_a(vu_s(a)))).small().weak());
            });
            if !entrees.is_empty() {
                ui.label(RichText::new(format!("    ⇄ {}", entrees.join(" · "))).small().weak());
            }
        }
    });
}

/* ── pourriture-4, en natif (07.12.2026 ; RS-7 : « le premier vrai ploxion que je veux dans xb labo, c'est pourriture-4, en full Rust,
   et faire mes premiers logs dans 1 h max ») : le journal personnel de la station. Palier 1 : le HUD (SOL, LOGS, LOG ENTRY, l'habitat),
   écrire un log (titre, texte, fichiers glissés dans la fenêtre), le journal entier relu (les anciens logs du labo arrivent par
   xb repliquer : boxions/<nexus>/storage/boxion/u<n>/p4__logs.json et pourriture-4__journal.json). Les nouveaux logs vivent dans
   <xerboxion>/pourriture-4/ (logs.jsonl + fichiers/) : rien n'est jamais effacé ni écrasé. Personne d'autre que toi ne les voit.
   Palier 2 : la vidéo (la caméra en Rust), et les logs remontés au labo (un droit d'écriture du journal). */

const P4_DEBUT: i64 = 1_778_889_600; // 2026-05-16 00:00 UTC : le départ de la mission (SOL 000), comme le ploxion web

#[derive(Default)]
struct P4Etat {
    lu: bool,
    logs: Vec<Value>,
    entree: i64,
    titre: String,
    texte: String,
    pieces: Vec<PathBuf>,
    info: Option<String>,
    /// le log déplié (son id)
    ouvert: Option<String>,
}

static P4: std::sync::OnceLock<Arc<std::sync::Mutex<P4Etat>>> = std::sync::OnceLock::new();

fn p4_etat() -> Arc<std::sync::Mutex<P4Etat>> {
    P4.get_or_init(|| Arc::new(std::sync::Mutex::new(P4Etat::default()))).clone()
}

fn p4_dossier() -> PathBuf {
    xbench::home().join("pourriture-4")
}

fn p4_sol(ts: i64) -> i64 {
    ((ts - P4_DEBUT) / 86_400).max(0)
}

/// Le journal entier : les logs d'ici (logs.jsonl) + ceux du labo répliqués (le fil p4__logs et le terminal pourriture-4__journal).
fn p4_charger(e: &mut P4Etat) {
    let mut logs: Vec<Value> = vec![];
    if let Ok(t) = std::fs::read_to_string(p4_dossier().join("logs.jsonl")) {
        logs.extend(t.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()));
    }
    let mut entree = 0i64;
    let boxions = xbench::home().join("boxions");
    for nexus in std::fs::read_dir(&boxions).into_iter().flatten().flatten() {
        let b = nexus.path().join("storage").join("boxion");
        for u in std::fs::read_dir(&b).into_iter().flatten().flatten() {
            let lire = |n: &str| std::fs::read_to_string(u.path().join(n)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|v| v.get("data").cloned().unwrap_or(v));
            if let Some(Value::Array(l)) = lire("p4__logs.json") {
                logs.extend(l.into_iter().filter(|x| x.get("del").is_none()));
            }
            if let Some(j) = lire("pourriture-4__journal.json") {
                entree = entree.max(j.get("entry").and_then(|x| x.as_i64()).unwrap_or(0));
                if let Some(Value::Array(l)) = j.get("logs").cloned() {
                    for x in l {
                        let n = x.get("n").and_then(|v| v.as_i64()).unwrap_or(0);
                        entree = entree.max(n + 1);
                        logs.push(json!({ "id": format!("terminal-{n}"), "title": format!("log {n} · sol {}", x.get("sol").and_then(|v| v.as_str()).unwrap_or("?")),
                            "text": x.get("nom").and_then(|v| v.as_str()).unwrap_or(""), "quand": x.get("quand").cloned().unwrap_or(Value::Null), "terminal": true }));
                    }
                }
            }
        }
    }
    // l'union par id (le plus récent garde sa place), puis du plus récent au plus ancien
    let mut vus = HashSet::new();
    logs.retain(|x| x.get("id").and_then(|v| v.as_str()).map(|i| vus.insert(i.to_string())).unwrap_or(true));
    // la clé de tri : ts (secondes) pour le fil et ce qui est écrit ici ; la date ISO « quand » pour les logs du terminal (même ordre)
    let cle = |x: &Value| x.get("ts").and_then(|v| v.as_i64()).map(|t| format!("{t:012}")).unwrap_or_else(|| {
        x.get("quand").and_then(|v| v.as_str()).and_then(|q| q.get(..10)).and_then(|d| {
            let p: Vec<i64> = d.split('-').filter_map(|n| n.parse().ok()).collect();
            (p.len() == 3).then(|| format!("{:012}", (p[0] - 1970) * 31_557_600 + (p[1] - 1) * 2_629_800 + (p[2] - 1) * 86_400))
        }).unwrap_or_else(|| "000000000000".into())
    });
    logs.sort_by(|a, b| cle(b).cmp(&cle(a)));
    e.entree = entree.max(logs.iter().filter_map(|x| x.get("n").and_then(|v| v.as_i64())).max().map(|n| n + 1).unwrap_or(0));
    e.logs = logs;
    e.lu = true;
}

fn p4_transmettre(e: &mut P4Etat) -> Result<(), String> {
    let d = p4_dossier();
    let fd = d.join("fichiers");
    std::fs::create_dir_all(&fd).map_err(|x| x.to_string())?;
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let n = e.entree.max(1);
    let id = format!("natif-{ts}-{n}");
    let mut medias = vec![];
    for p in &e.pieces {
        let nom = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "piece".into());
        let cible = fd.join(format!("POURRITURE-4_sol{:03}_log{n}_{nom}", p4_sol(ts)));
        std::fs::copy(p, &cible).map_err(|x| format!("{nom} : {x}"))?;
        medias.push(cible.display().to_string());
    }
    let log = json!({ "id": id, "n": n, "ts": ts, "sol": format!("{:03}", p4_sol(ts)), "author": "RS-7", "title": e.titre.trim(), "text": e.texte.trim(),
        "fichiers": medias, "appareil": { "nom": std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default(), "type": "natif" }, "a_remonter": true });
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(d.join("logs.jsonl")).map_err(|x| x.to_string())?;
    writeln!(f, "{log}").map_err(|x| x.to_string())?;
    e.titre.clear();
    e.texte.clear();
    e.pieces.clear();
    e.info = Some(format!("◬ log {n} transmis (sol {:03}) · {}", p4_sol(ts), d.display()));
    p4_charger(e);
    Ok(())
}

fn p4_ui(ui: &mut egui::Ui) {
    let x = p4_etat();
    let Ok(mut e) = x.lock() else { return };
    if !e.lu {
        p4_charger(&mut e);
    }
    // les fichiers glissés dans la fenêtre rejoignent le log en cours
    let deposes: Vec<PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    e.pieces.extend(deposes);
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for (k, v) in [("SOL", format!("{:03}", p4_sol(ts))), ("LOGS", e.logs.len().to_string()), ("LOG ENTRY", e.entree.max(1).to_string())] {
            ui.label(RichText::new(k).small().weak());
            ui.label(RichText::new(v).monospace().strong().color(OR));
            ui.add_space(8.0);
        }
    });
    ui.add(egui::TextEdit::singleline(&mut e.titre).hint_text("titre du log").desired_width(f32::INFINITY));
    ui.add(egui::TextEdit::multiline(&mut e.texte).hint_text("ce qui se passe à bord…").desired_rows(3).desired_width(f32::INFINITY));
    let mut retirer = None;
    for (i, p) in e.pieces.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("⊞ {}", p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default())).small().color(CLAIR));
            if ui.small_button("×").clicked() {
                retirer = Some(i);
            }
        });
    }
    if let Some(i) = retirer {
        e.pieces.remove(i);
    }
    ui.horizontal(|ui| {
        let pret = !e.titre.trim().is_empty() || !e.texte.trim().is_empty() || !e.pieces.is_empty();
        if ui.add_enabled(pret, egui::Button::new("◬ transmettre")).clicked() {
            if let Err(err) = p4_transmettre(&mut e) {
                e.info = Some(format!("◌ {err}"));
            }
        }
        ui.label(RichText::new("glisse des fichiers dans la fenêtre pour les joindre").small().weak());
    });
    if let Some(i) = &e.info {
        ui.label(RichText::new(i).small().color(OR));
    }
    ui.separator();
    let mut ouvrir: Option<String> = None;
    let ouvert = e.ouvert.clone();
    let mut basculer: Option<String> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for l in e.logs.iter().take(400) {
            let s = |k: &str| l.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let id = s("id");
            let quand = l.get("ts").and_then(|v| v.as_i64()).map(|t| format!("sol {:03}", p4_sol(t))).unwrap_or_else(|| s("quand").chars().take(10).collect());
            let r = ui.horizontal(|ui| {
                ui.label(RichText::new(if l.get("terminal").is_some() { "≋" } else if l.get("a_remonter").is_some() { "◬" } else { "△" }).color(OR));
                let titre = ui.add(egui::Label::new(RichText::new(s("title")).strong().color(CLAIR)).sense(egui::Sense::click()));
                ui.label(RichText::new(quand).small().weak());
                titre
            }).inner;
            if r.clicked() {
                basculer = Some(id.clone());
            }
            // déplié : le texte entier et ses vidéos / fichiers
            if ouvert.as_deref() == Some(id.as_str()) {
                let t = s("text");
                let mut medias: Vec<String> = l.get("fichiers").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                if t.ends_with(".webm") || t.ends_with(".mp4") || t.ends_with(".mkv") {
                    medias.push(t.clone());
                } else if !t.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&t).color(CLAIR)).wrap());
                }
                for m in medias {
                    let nom = std::path::Path::new(&m).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or(m.clone());
                    if ui.button(format!("▶ {nom}")).clicked() {
                        ouvrir = Some(m);
                    }
                }
                ui.add_space(6.0);
            }
        }
    });
    if let Some(b) = basculer {
        e.ouvert = if e.ouvert.as_deref() == Some(b.as_str()) { None } else { Some(b) };
    }
    if let Some(m) = ouvrir {
        e.info = Some(match p4_trouver_media(&m) {
            Some(p) => {
                crate::medias::ouvrir(&p.display().to_string());
                format!("▶ {}", p.display())
            }
            None => format!("◌ {m} : pas sur cette machine (cherché dans pourriture-4/fichiers, Téléchargements, Vidéos, la réplication)"),
        });
    }
}

/// Une vidéo d'un log : un chemin qui existe, sinon son nom cherché là où le terminal web l'a posée (Téléchargements), dans les fichiers de
/// pourriture-4, les Vidéos et la réplication.
fn p4_trouver_media(m: &str) -> Option<PathBuf> {
    let p = PathBuf::from(m);
    if p.is_file() {
        return Some(p);
    }
    let nom = p.file_name()?.to_string_lossy().to_string();
    let h = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    let mut lieux = vec![p4_dossier().join("fichiers"), h.join("Downloads"), h.join("Téléchargements"), h.join("Videos"), h.join("Vidéos"), h.join("Desktop")];
    lieux.push(xbench::home().join("boxions"));
    fn chercher(d: &std::path::Path, nom: &str, prof: u32) -> Option<PathBuf> {
        if prof > 6 {
            return None;
        }
        for e in std::fs::read_dir(d).ok()?.flatten() {
            let q = e.path();
            if q.is_dir() {
                if let Some(t) = chercher(&q, nom, prof + 1) {
                    return Some(t);
                }
            } else if q.file_name().map(|x| x.to_string_lossy() == nom).unwrap_or(false) {
                return Some(q);
            }
        }
        None
    }
    lieux.iter().find_map(|d| chercher(d, &nom, 0))
}

/// Le xerminal en natif : le vrai xb derrière « xb … », et un vrai core derrière santé et ls (celui de cette machine s'il tourne,
/// sinon core-n1) ; le labo n'a pas ces adresses (d'où les 404).
fn xerminal_natif() -> xerminal::Xerminal {
    let local = ureq::get("http://127.0.0.1:8730/healthz").timeout(Duration::from_millis(600)).call().is_ok();
    let base = if local { "http://127.0.0.1:8730" } else { "https://core-n1.j0bot.ch" };
    let mut x = xerminal::Xerminal::nouveau(base, if cfg!(windows) { "windows" } else { "linux" });
    x.xb_natif = Some(xb_exe());
    x
}

/// Une commande xb, sans console qui s'ouvre sous Windows (xb labo est une fenêtre : chaque xb lancé ouvrait un terminal noir).
/// La dernière ligne de xb après un dépôt (le chaoxion, une imprimante…), montrée dans le bandeau.
static DEPOT_RETOUR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// (08.12) pour les onglets dans d'autres fichiers (le chaoxion) : le même xb, sans fenêtre sous Windows
pub fn xb_cmd_pub() -> std::process::Command { xb_cmd() }

fn xb_cmd() -> std::process::Command {
    let mut c = std::process::Command::new(xb_exe());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// xb : celui posé à côté de xb labo (l'installation MSI), sinon celui du PATH.
pub fn xb_exe() -> std::path::PathBuf {
    let nom = if cfg!(windows) { "xb.exe" } else { "xb" };
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(nom))).filter(|p| p.is_file()).unwrap_or_else(|| std::path::PathBuf::from(nom))
}

/// π du CubionLink : l'année à Zurich (UTC+1 en hiver, le saut est le 1er janvier) − 2000.
fn pi_profondeur() -> i64 {
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let z = (unix + 3600).div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    yoe + era * 400 + if mp >= 10 { 1 } else { 0 } - 2000
}

struct CubeEtat {
    angle: f32,
    face: i32,
    molette: Instant,
    ouvert: bool,
    commande: String,
    sortie: String,
    en_cours: bool,
    xerminal: Option<xerminal::Xerminal>,
    tmux: Vec<String>,
    tmux_cible: String,
    eps: Eps,
}

#[derive(Default)]
struct Eps {
    actif: bool,
    n: usize,
    debut: Option<Instant>,
    dt: f32,
    lent: f32,
    resultat: Option<String>,
    charges: Arc<std::sync::Mutex<Vec<u64>>>,
    /// la file des pages à charger (lâchée = les porteurs s'arrêtent)
    file: Option<Sender<String>>,
}

/// La mémoire de ce processus (Mo) : /proc sous Linux ; ailleurs, pas encore.
fn memoire() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = s.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096 / 1_000_000)
}

static CUBE: std::sync::OnceLock<Arc<std::sync::Mutex<CubeEtat>>> = std::sync::OnceLock::new();

fn cube_etat() -> Arc<std::sync::Mutex<CubeEtat>> {
    CUBE.get_or_init(|| Arc::new(std::sync::Mutex::new(CubeEtat { angle: 0.0, face: 0, molette: Instant::now(), ouvert: false, commande: String::new(), sortie: String::new(), en_cours: false, xerminal: None, tmux: vec![], tmux_cible: String::new(), eps: Eps::default() }))).clone()
}

/// La partie « ▶ mesurer » de la fiche du ploxion benchmark.
fn bench_ui(ui: &mut egui::Ui, cible: &str) {
    let b = bench_etat();
    let Ok(e) = b.lock() else { return };
    ui.add_space(4.0);
    if e.en_cours {
        ui.label(RichText::new(format!("⧗ mesure : {} …", e.etape)).color(OR));
    } else if ui.button(if e.lignes.is_empty() { "▶ mesurer" } else { "▶ refaire la mesure" }).on_hover_text(cible).clicked() {
        drop(e);
        bench_lancer(ui.ctx().clone(), cible.to_string());
        return;
    }
    let couleur = |t: &xbench::Ton| match t {
        xbench::Ton::Mieux => Some(Color32::from_rgb(95, 224, 150)),
        xbench::Ton::Pire => Some(Color32::from_rgb(255, 123, 123)),
        xbench::Ton::Titre => Some(OR),
        _ => None,
    };
    egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
        for (texte, ton, ecart, ton_e) in &e.lignes {
            ui.horizontal(|ui| {
                let mut r = RichText::new(texte).monospace().size(12.0);
                if let Some(c) = couleur(ton) { r = r.color(c); } else if *ton == xbench::Ton::Pale { r = r.weak(); } else { r = r.color(CLAIR); }
                ui.label(r);
                if !ecart.is_empty() {
                    let mut r = RichText::new(ecart).monospace().size(12.0);
                    if let Some(c) = couleur(ton_e) { r = r.color(c); } else { r = r.weak(); }
                    ui.label(r);
                }
            });
        }
    });
}

/// (11.12, RS-7 #5277 « maintenant que j'ai Rosa et le bion, je veux les voir dans mon xer : on a le cube du xerboxion, mais je veux
/// aussi le xion qui flotte, et le bion qui flotte, et que je clique dessus et que ça s'ouvre : ça devient un kion ») : Rosa (le xion, 96)
/// et bion-1 (le bion, 64) tournent lentement autour du cube, à leur taille ; le survol les arrête ; bion-1 prend la pose de son gyroscope
/// quand il parle (UDP 8733) ; un clic ouvre son ploxion (Rosa : les xerbots ; bion-1 : mon cubion)
fn kions_flottants(ctx: &egui::Context) {
    let Some(cube) = ctx.memory(|m| m.area_rect(egui::Id::new("le-cube"))) else { return };
    let centre_cube = cube.center() - egui::vec2(0.0, 8.0);
    let t = ctx.input(|i| i.time) as f32;
    let vivants = ploxions_natifs::cubion::cubions();
    let arret = egui::Id::new("kions-arret");
    // le temps de l'orbite ne passe pas pendant un survol (on attrape un kion immobile)
    let (mut phase, dernier): (f32, f32) = ctx.data_mut(|d| d.get_temp(arret).unwrap_or((0.0, t)));
    let survole = ["kion-rosa", "kion-bion"].iter().any(|k| ctx.memory(|m| m.area_rect(egui::Id::new(*k))).zip(ctx.pointer_hover_pos()).map(|(r, p)| r.contains(p)).unwrap_or(false));
    if !survole { phase += (t - dernier).clamp(0.0, 0.1) * 0.22; }
    ctx.data_mut(|d| d.insert_temp(arret, (phase, t)));
    // (id, nom, ploxion, taille / 128, teinte, le gyroscope de qui, décalage sur l'orbite)
    let objets: [(&str, &str, &str, f32, [f32; 3], Option<&str>, f32); 2] = [
        ("kion-rosa", "◈ Rosa", "xerbots", 0.75, [70.0, 118.0, 128.0], Some("rosa"), 0.0),
        ("kion-bion", "◇ bion-1", "cubion", 0.5, [150.0, 118.0, 66.0], Some("bion-1"), std::f32::consts::PI),
    ];
    for (id, nom, ploxion, echelle, teinte, gyro, dec) in objets {
        let a = phase + dec;
        let pos = centre_cube + egui::vec2(a.cos() * 104.0, a.sin() * 26.0 + (t * 1.1 + dec).sin() * 4.0) - egui::vec2(42.0, 40.0);
        let vivant = gyro.and_then(|n| vivants.iter().find(|c| c.nom == n)).map(|c| c.imu);
        let imu = vivant.unwrap_or([0.0, 0.0, (t * 14.0 + dec * 40.0) % 360.0]);
        let mut clic = false;
        egui::Area::new(egui::Id::new(id)).order(egui::Order::Foreground).current_pos(pos).interactable(true).show(ctx, |ui| {
            let (rect, rep) = ui.allocate_exact_size(egui::vec2(84.0, 92.0), egui::Sense::click());
            let survol = rep.hovered();
            let c = rect.center() - egui::vec2(0.0, 8.0);
            let r = 31.0 * echelle;
            // la caméra : un peu au-dessus, un peu de côté ; le bion : x à droite, y vers l'arrière, z en haut
            let (ca, sa, cb, sb) = (0.5f32.cos(), 0.5f32.sin(), 0.45f32.cos(), 0.45f32.sin());
            let vue = |v: [f32; 3]| -> [f32; 3] {
                let w = ploxions_natifs::cubion::tourner(v, imu);
                let (x, prof) = (w[0] * ca - w[1] * sa, w[0] * sa + w[1] * ca);
                let y = -w[2];
                [x, y * cb - prof * sb, y * sb + prof * cb]
            };
            let sommets: [[f32; 3]; 8] = [[-1., -1., -1.], [1., -1., -1.], [1., 1., -1.], [-1., 1., -1.], [-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]];
            let tv: Vec<[f32; 3]> = sommets.iter().map(|v| vue(*v)).collect();
            let fs: [([usize; 4], [f32; 3]); 6] = [([0, 1, 2, 3], [0., 0., -1.]), ([4, 5, 6, 7], [0., 0., 1.]), ([0, 1, 5, 4], [0., -1., 0.]), ([3, 2, 6, 7], [0., 1., 0.]), ([0, 3, 7, 4], [-1., 0., 0.]), ([1, 2, 6, 5], [1., 0., 0.])];
            let mut ordre: Vec<(f32, usize)> = fs.iter().enumerate().map(|(i, f)| (f.0.iter().map(|k| tv[*k][2]).sum::<f32>() / 4.0, i)).collect();
            ordre.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            let lumiere = [-0.45f32, -0.7, -0.55];
            let p = ui.painter();
            for (_, i) in ordre {
                let (idx, n) = fs[i];
                let nr = vue(n);
                if nr[2] > 0.05 { continue; }
                let l = (nr[0] * lumiere[0] + nr[1] * lumiere[1] + nr[2] * lumiere[2]).max(0.0);
                let k = 0.28 + 0.72 * l;
                let fond = Color32::from_rgb((teinte[0] * (0.45 + 0.55 * k)) as u8, (teinte[1] * (0.45 + 0.55 * k)) as u8, (teinte[2] * (0.45 + 0.55 * k)) as u8);
                let pts: Vec<egui::Pos2> = idx.iter().map(|k| c + egui::vec2(tv[*k][0] * r, tv[*k][1] * r)).collect();
                p.add(egui::Shape::convex_polygon(pts.clone(), fond, egui::Stroke::new(1.1f32, Color32::from_rgba_unmultiplied(230, 236, 240, if survol { 235 } else { 175 }))));
                let c0 = pts.iter().fold(egui::Vec2::ZERO, |a, q| a + q.to_vec2()) / 4.0;
                let inner: Vec<egui::Pos2> = pts.iter().map(|q| (c0 + (q.to_vec2() - c0) * 0.55).to_pos2()).collect();
                p.add(egui::Shape::closed_line(inner, egui::Stroke::new(1.0f32, Color32::from_rgba_unmultiplied(225, 232, 238, (50.0 + 110.0 * k) as u8))));
            }
            let etat = if gyro.is_none() { "" } else if vivant.is_some() { " ●" } else { " ◌" };
            p.text(egui::pos2(rect.center().x, rect.bottom() - 4.0), egui::Align2::CENTER_BOTTOM, format!("{nom}{etat}"), egui::FontId::proportional(10.5), if survol { Color32::WHITE } else { CLAIR });
            let aide = match (id, vivant.is_some()) { ("kion-rosa", true) => "Rosa : sa pose en direct (son gyroscope) · clic : les xerbots", ("kion-rosa", false) => "Rosa : son gyroscope ne répond pas (◌, xerbot1:8766) · clic : les xerbots", (_, true) => "bion-1 : sa pose en direct (le gyroscope) · clic : mon cubion", _ => "bion-1 : son gyroscope ne parle pas (◌) · clic : mon cubion" };
            if rep.on_hover_text(aide).clicked() { clic = true; }
        });
        if clic { ouvrir_natif(ctx, ploxion); }
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(40));
}

/// Le corps de la fiche dans `ui` (la fenêtre au milieu, ou le centre du cadre en glyphes).
/// Les ploxions qui vivent en natif dans xb labo (leur fiche = le ploxion lui-même, sur toute la place, sans description ni QR).
/// (11.12) ouvrir un ploxion natif (ou une face du xerboxion : « xerbots ») dans la fenêtre du xerboxion, depuis le cadre ou une commande
pub(crate) fn ouvrir_natif(ctx: &egui::Context, id: &str) {
    let e = cube_etat();
    if let Ok(mut e) = e.lock() {
        e.ouvert = true;
        if id == "xerbots" { e.face = 10; } else if id == "gardien" { e.face = 14; } else { e.face = 12; ctx.data_mut(|d| d.insert_temp(egui::Id::new("ploxion-natif-choisi"), id.to_string())); }
    }
    ctx.request_repaint();
}

pub(crate) fn ploxion_natif(id: Option<&str>) -> bool {
    matches!(id, Some("pourriture-4" | "xion" | "benchmark"))
}

fn fiche_corps(ui: &mut egui::Ui, f: &Fiche, qr: Option<(egui::TextureId, f32)>) -> FicheIssue {
    let mut issue = FicheIssue::default();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&f.glyphe).size(32.0).color(CLAIR));
        // le nom ne passe pas sous × : coupé (« … », entier au survol)
        let reste = (ui.available_width() - 30.0).max(60.0);
        ui.vertical(|ui| {
            ui.set_max_width(reste);
            ui.add(egui::Label::new(RichText::new(&f.nom).heading().strong()).truncate());
            if let Some(id) = &f.id {
                ui.label(RichText::new(id).monospace().weak());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ui.small_button("×").on_hover_text("fermer · Échap").clicked() {
                issue.fermer = true;
            }
        });
    });
    if let Some(n) = &f.note {
        ui.label(RichText::new(n).color(OR));
    }
    if !f.desc.is_empty() && !ploxion_natif(f.id.as_deref()) {
        egui::ScrollArea::vertical().max_height(78.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(&f.desc).color(CLAIR)).wrap());
        });
    }
    if f.id.as_deref() == Some("pourriture-4") {
        p4_ui(ui);
    }
    if f.id.as_deref() == Some("xion") {
        xion_ui(ui);
    }
    if f.id.as_deref() == Some("benchmark") {
        // la cible : le labo de cette adresse (https://labo.j0bot.ch/px/benchmark → https://labo.j0bot.ch)
        let cible = f.adresse.split("/px/").next().unwrap_or("https://labo.j0bot.ch").trim_end_matches('/').to_string();
        bench_ui(ui, &cible);
    }
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        match qr {
            Some((tex, cote)) => {
                let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(cote), egui::Sense::click());
                let rect = egui::Rect::from_min_size(ui.painter().round_pos_to_pixels(rect.min), rect.size());
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(tex, rect, uv, Color32::WHITE);
                if r.on_hover_text("à scanner avec le téléphone · un clic copie l'adresse").clicked() {
                    issue.copier = true;
                }
            }
            None => {
                ui.label(RichText::new("◌ l'adresse est trop longue pour un QR").weak());
            }
        }
        ui.add(egui::Label::new(RichText::new(&f.adresse).monospace().small().weak()).selectable(true).wrap());
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if bouton_copier(ui, "copier l'adresse").clicked() {
            issue.copier = true;
        }
        let fichier = f.adresse.split('?').next().unwrap_or("").rsplit('/').next().map(|d| d.contains('.') && !d.ends_with(".html")).unwrap_or(false);
        if fichier && ui.button("⇩ ici").on_hover_text("télécharger dans <xerboxion>/telechargements, sans navigateur").clicked() {
            issue.telecharger = true;
        }
        if ui.button("◇ Brave").on_hover_text("ouvrir dans Brave (ta session xeroction y est peut-être)").clicked() {
            issue.brave = true;
        }
        if ui.button("↗ navigateur").on_hover_text("le navigateur du système").clicked() {
            issue.naviguer = true;
        }
    });
    issue
}

const CHAMP_COORD: &str = "labo-coord-champ";
const CHAMP_RECHERCHE: &str = "labo-recherche";

/// Un des deux champs de la fenêtre (coord, la recherche des ploxions) a le focus : la saisie, où aucun raccourci ne part. Pas
/// `wants_keyboard_input()` seul : il est vrai aussi pour un bouton qui a le focus (après Tab), et Échap doit alors fermer la fiche.
fn champ_actif(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused()).is_some_and(|id| id == egui::Id::new(CHAMP_COORD) || id == egui::Id::new(CHAMP_RECHERCHE) || est_un_champ(ctx, id))
}

/// Ce widget est-il un champ de texte ? (un TextEdit garde son état sous son id ; un bouton n'en a pas)
fn est_un_champ(ctx: &egui::Context, id: egui::Id) -> bool {
    egui::text_edit::TextEditState::load(ctx, id).is_some()
}

/// Le champ d'envoi de coord : plusieurs lignes, Entrée envoie (lu par l'appelant), Maj+Entrée va à la ligne. Toutes les autres touches, espace
/// compris, sont au champ : la fenêtre n'a aucun raccourci à une touche (le test `la_touche_espace_tape_un_espace` le tient).
fn champ_coord(brouillon: &mut String, largeur: f32) -> egui::TextEdit<'_> {
    egui::TextEdit::multiline(brouillon)
        .id(egui::Id::new(CHAMP_COORD))
        .hint_text("coord")
        .desired_rows(2)
        .desired_width(largeur)
        .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
}

#[allow(clippy::too_many_arguments)]
fn message_ui(
    ui: &mut egui::Ui,
    m: &Message,
    deplie: bool,
    base: &str,
    aujourdhui: i64,
    vignettes: &HashMap<i64, Vignette>,
    demander: bool,
    actions: &mut Vec<Action>,
) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&m.agent).color(couleur_agent(&m.agent)).strong());
        let mut meta = format!("#{}", m.id);
        if let Some(t) = m.quand {
            meta.push_str(&format!(" · {}", heure_lisible(t, aujourdhui)));
        }
        if !m.topic.is_empty() {
            meta.push_str(&format!(" · #{}", m.topic));
        }
        ui.label(RichText::new(meta).weak().small());
    });
    let c = m.contenu.trim();
    if c.is_empty() {
        if m.pieces.is_empty() {
            // un labo d'avant le 05.12 ne dit pas quelles pièces a un message
            ui.label(RichText::new("◫ les pièces : sur /coord").weak());
        } else {
            pieces_ui(ui, m, base, vignettes, demander, actions);
        }
        return;
    }
    let total = c.chars().count();
    let montre = if !deplie && total > APERCU { &c[..c.char_indices().nth(APERCU).map(|(i, _)| i).unwrap_or(c.len())] } else { c };
    for ligne in montre.lines() {
        if ligne.trim().is_empty() {
            ui.add_space(4.0);
            continue;
        }
        let ms = morceaux(ligne);
        if !ms.iter().any(|x| matches!(x, Morceau::Lien(_))) {
            ui.add(egui::Label::new(ligne).wrap());
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for mo in ms {
                match mo {
                    Morceau::Texte(t) => {
                        ui.label(t);
                    }
                    Morceau::Lien(l) => {
                        let cible = if l.starts_with('/') { format!("{base}{l}") } else { l.to_string() };
                        let image = est_image(&cible);
                        let t = if image { format!("◫ {}", nom_de(&cible)) } else { lien_court(l) };
                        if ui.link(t).on_hover_text(&cible).clicked() {
                            actions.push(if image { Action::Image(cible) } else { Action::Fiche(cible) });
                        }
                    }
                }
            }
        });
    }
    if total > APERCU {
        let t = if deplie { "▴".to_string() } else { format!("▾ +{}", total - APERCU) };
        if ui.small_button(t).clicked() {
            actions.push(Action::Deplier(m.id));
        }
    }
    if !m.pieces.is_empty() {
        pieces_ui(ui, m, base, vignettes, demander, actions);
    }
}

/// Un cadre au trait (jamais arrondi) avec un mot au milieu : la vignette qui arrive, la tuile « ◫ heic », une image illisible ici.
fn tuile(ui: &egui::Ui, rect: Rect, texte: &str, couleur: Color32) {
    let p = ui.painter();
    p.rect_stroke(rect.shrink(0.5), 0.0, egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color));
    p.text(rect.center(), Align2::CENTER_CENTER, texte, egui::FontId::proportional(15.0), couleur);
}

/// Les pièces d'un message : une vignette par image (demandée seulement quand elle est à l'écran ; un clic l'ouvre en grand), « ◫ heic »
/// (un clic : la visionneuse du système), et le nom des autres (un clic : leur fiche, le QR de leur adresse, pour le téléphone).
fn pieces_ui(ui: &mut egui::Ui, m: &Message, base: &str, vignettes: &HashMap<i64, Vignette>, demander: bool, actions: &mut Vec<Action>) {
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        for p in &m.pieces {
            let aide = if p.taille > 0 { format!("{} · {}", p.nom, taille_lisible(p.taille)) } else { p.nom.clone() };
            match p.sorte() {
                Sorte::Image => {
                    let etat = vignettes.get(&p.id);
                    let taille = match etat {
                        Some(Vignette::Prete { tex, .. }) => ajuster(tex.size(), VIGNETTE_PTS, ui.ctx().pixels_per_point()),
                        _ => vec2(200.0, 120.0),
                    };
                    let (rect, r) = ui.allocate_exact_size(taille, Sense::click());
                    if ui.is_rect_visible(rect) {
                        match etat {
                            None => {
                                if demander {
                                    actions.push(Action::Vignette(p.clone()));
                                }
                                tuile(ui, rect, "◫ …", GRIS);
                            }
                            Some(Vignette::Attente) => tuile(ui, rect, "◫ …", GRIS),
                            Some(Vignette::Prete { tex, .. }) => {
                                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                                ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
                                if r.hovered() {
                                    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0_f32, CIEL));
                                }
                                actions.push(Action::Vue(p.id));
                            }
                            Some(Vignette::Erreur(_)) => tuile(ui, rect, &format!("◫ {}", apercu(&p.nom, 22)), ORANGE),
                        }
                    }
                    let erreur = if let Some(Vignette::Erreur(e)) = etat { Some(e.clone()) } else { None };
                    let r = r.on_hover_text(match &erreur {
                        Some(e) => format!("{aide}\n{e}\nun clic : la visionneuse du système"),
                        None => format!("{aide}\nun clic : en grand"),
                    });
                    if r.clicked() {
                        actions.push(if erreur.is_some() { Action::Ouvrir(p.clone()) } else { Action::Grande(p.clone()) });
                    }
                }
                Sorte::Heic => {
                    let (rect, r) = ui.allocate_exact_size(vec2(120.0, 80.0), Sense::click());
                    if ui.is_rect_visible(rect) {
                        tuile(ui, rect, "◫ heic", CLAIR);
                    }
                    if r.on_hover_text(format!("{aide}\nheic : un clic l'ouvre dans la visionneuse du système")).clicked() {
                        actions.push(Action::Ouvrir(p.clone()));
                    }
                }
                Sorte::Autre => {
                    let (texte, cible) = match (&p.px, &p.lien) {
                        (Some(px), _) => (format!("◇ {}", p.nom), format!("{base}/px/{px}")),
                        (None, Some(l)) => (format!("↗ {}", lien_court(l)), l.clone()),
                        _ => (format!("◫ {}", apercu(&p.nom, 40)), format!("{base}/coord/piece/{}", p.id)),
                    };
                    if ui.link(texte).on_hover_text(&aide).clicked() {
                        actions.push(Action::Fiche(cible));
                    }
                }
            }
        }
    });
}

impl eframe::App for AppLabo {
    /// la machine à tsoins : chaque évènement d'entrée, enregistré (mode xerboxion) ou rejoué
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        // (10.12, RS-7 « le premier vrai ploxion : on va contrôler le xer ») : la main (xb mains) devient des évènements du xer, avant la
        // machine à tsoins (ils sont enregistrés comme ceux du clavier et de la souris)
        ploxions_natifs::mains::injecter(raw);
        crate::tsoin::crochet(raw);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        crate::ecran::touches(ctx);
        ploxions_natifs::mains::dessiner(ctx);   /* le curseur de la main, par-dessus tout (il s'efface sans main) */
        ploxions_natifs::voix::dessiner(ctx);    /* (11.12) ce que xb voix entend, en sous-titre */
        ploxions_natifs::mains::dessiner_cameras(ctx);   /* (11.12) les caméras de xb mains dans la vue, le babyfoot aussi */
        crate::medias::fenetres_xerbots(ctx);            /* (11.12) les appareils ouverts dans leur fenêtre (⧉) */
        // (07.12, RS-7 : « zoomer et dézoomer le xer avec Ctrl+molette, tout ») : le zoom de toute la fenêtre, de 0,4 à 3
        let z = ctx.input(|i| if i.modifiers.command { i.zoom_delta() } else { 1.0 });
        if (z - 1.0).abs() > 0.001 {
            ctx.set_zoom_factor((ctx.zoom_factor() * z).clamp(0.4, 3.0));
        }
        if let Some(x) = self.cadre.take() {
            let x = self.update_cadre(ctx, x);
            self.cadre = Some(x);
            // le cube (le xerboxion), π et le menu d'Échap, aussi dans le cadre en glyphes
            self.cube_ui(ctx);
            kions_flottants(ctx);
            crate::portail::appliquer(ctx);
            self.pi_ui(ctx);
            self.xerminal_ui(ctx);
            if crate::ecran::menu_ui(ctx) {
                self.cube_tmux();
            }
            return;
        }
        self.trame += 1;
        // Échap, décidé avant les widgets : egui a déjà retiré le focus d'un champ quitté par Échap, saisie_avant s'en souvient
        let echap = echap_ferme(ctx.input(|i| i.key_pressed(Key::Escape)), self.saisie_avant, champ_actif(ctx));
        // (07.12, RS-7 : « c'est catastrophique, le xer ne répondait plus ; un benchmark du système entier ») : chaque partie de la trame
        // est chronométrée ; une trame de plus de 50 ms s'écrit dans etat/xb-labo-lenteurs.log avec la partie fautive ; F3 montre le tableau
        let t0 = Instant::now();
        let mut parts: Vec<(&'static str, f32)> = Vec::with_capacity(16);
        macro_rules! mesure {
            ($nom:expr, $e:expr) => {{
                let t = Instant::now();
                let r = $e;
                parts.push(($nom, t.elapsed().as_secs_f32() * 1000.0));
                r
            }};
        }
        mesure!("recevoir", self.recevoir(ctx));
        mesure!("deposer", self.deposer_si_lache(ctx));
        mesure!("coller", self.coller(ctx));
        mesure!("capturer", self.capturer(ctx));
        mesure!("haut", self.haut_ui(ctx));
        mesure!("bandeaux", self.bandeaux_ui(ctx));
        mesure!("ecrire", self.ecrire_ui(ctx));
        mesure!("ploxions", self.ploxions_ui(ctx));
        mesure!("coord", self.coord_ui(ctx));
        mesure!("fiche", self.fiche_ui(ctx));
        mesure!("cube", self.cube_ui(ctx));
        mesure!("kions", kions_flottants(ctx));
        mesure!("portail", crate::portail::appliquer(ctx));
        mesure!("xerminal", self.xerminal_ui(ctx));
        if mesure!("menu", crate::ecran::menu_ui(ctx)) {
            mesure!("cube_tmux", self.cube_tmux());
        }
        mesure!("grand", self.grand_ui(ctx));
        banc::trame(ctx, t0.elapsed().as_secs_f32() * 1000.0, &parts);
        if echap {
            if self.grand.is_some() {
                self.grand = None;
            } else if self.fiche.is_some() {
                self.fiche = None;
            } else {
                crate::ecran::ouvrir_menu();
            }
        }
        self.saisie_avant = champ_actif(ctx);
        // pas de boucle : un dessin quand quelque chose arrive (les threads le demandent), quand le bandeau vert s'efface, et à minuit
        if let Some((_, q)) = &self.info {
            ctx.request_repaint_after(INFO_DUREE.saturating_sub(q.elapsed()) + Duration::from_millis(50));
        }
        ctx.request_repaint_after(Duration::from_secs(secondes_avant_minuit(maintenant()) + 1));
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "labo", &PersistLabo { brouillon: self.brouillon.clone(), recherche: self.recherche.clone() });
    }
}

/// La fenêtre du mode labo. `glyphes` : dans le cadre en glyphes (xer-2, le rice `<home>/etat/xer.glyphes`) ; `taille` : la taille de la
/// fenêtre au départ (sinon celle d'avant, ou 1100 × 760).
pub fn lancer(base: &str, glyphes: bool, home: Option<PathBuf>, taille: Option<[f32; 2]>) -> Result<(), String> {
    let labo = Labo::new(base, Jetons::depuis_env());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Xerboxion · labo")
            .with_app_id("xer-natif-labo")
            .with_inner_size(taille.unwrap_or([1100.0, 760.0]))
            .with_min_inner_size([520.0, 360.0])
            .with_drag_and_drop(true),
        persist_window: taille.is_none(),
        ..Default::default()
    };
    eframe::run_native("xer-natif-labo", options, Box::new(move |cc| Ok(Box::new(AppLabo::new(cc, labo, glyphes, home))))).map_err(|e| e.to_string())
}

/// `--labo URL --sonde` : sans fenêtre, ce que le mode labo voit (le diagnostic, et le test de bout en bout sans écran).
/// `--dire T [--piece P]…` : envoie aussi un message (le test de l'écriture, contre un faux labo).
pub fn sonde(base: &str, dire: Option<&str>, pieces: &[PathBuf]) {
    let labo = Labo::new(base, Jetons::depuis_env());
    let oui = |b: bool| if b { "oui" } else { "non" };
    let j = &labo.jetons;
    println!("labo      : {}", labo.base());
    println!("speedrun  : ⚑ jour {}", jour_speedrun(maintenant()));
    println!("jetons    : lire coord {} · pièces {} · texte {} · machine {}", oui(j.lire.is_some()), oui(j.envoi.is_some()), oui(j.peut_ecrire()), j.machine);
    match labo.registre() {
        Ok(l) => println!(
            "ploxions  : {} · « xerbox » → {}",
            l.len(),
            chercher(&l, "xerbox").iter().take(4).map(|i| l[*i].id.as_str()).collect::<Vec<_>>().join(", ")
        ),
        Err(e) => println!("ploxions  : ERREUR {}", e.lisible()),
    }
    if j.lire.is_some() {
        match labo.coord(None) {
            Ok(l) => {
                println!("coord     : #{} au plus", l.max);
                match labo.coord(Some(l.max - 5)) {
                    Ok(l2) => {
                        let a = jour_zurich(maintenant());
                        for m in &l2.messages {
                            let h = m.quand.map(|t| heure_lisible(t, a)).unwrap_or_default();
                            let pieces = if m.pieces.is_empty() { String::new() } else { format!(" · ◫ {}", m.pieces.len()) };
                            let texte = if !m.contenu.trim().is_empty() {
                                m.contenu.as_str()
                            } else if m.pieces.is_empty() {
                                "◫ les pièces : sur /coord"
                            } else {
                                ""
                            };
                            println!("            #{} {} {} {}{pieces}", m.id, h, m.agent, apercu(texte, 70));
                        }
                        // la première image de ces messages : dans le cache (téléchargée avec le jeton de l'appareil), puis décodée en vignette
                        if let Some(p) = l2.messages.iter().flat_map(|m| m.pieces.iter()).find(|p| p.sorte() == Sorte::Image) {
                            let racine = racine_cache();
                            match piece_en_cache(&labo, &racine, p).and_then(|f| decoder(&f, VIGNETTE_PX).map(|(img, o)| (f, img, o))) {
                                Ok((f, img, [w, h])) => println!(
                                    "image     : ◫ {} ({}) · {w} × {h} → vignette {} × {} · {}",
                                    p.nom,
                                    taille_lisible(p.taille),
                                    img.size[0],
                                    img.size[1],
                                    f.display()
                                ),
                                Err(e) => println!("image     : ◫ {} : ERREUR {e}", p.nom),
                            }
                            let (garde, _) = borner(&racine, CACHE_MAX);
                            println!("cache     : {} · {} sur {} au plus", racine.display(), taille_lisible(garde), taille_lisible(CACHE_MAX));
                        }
                    }
                    Err(e) => println!("coord     : ERREUR {}", e.lisible()),
                }
            }
            Err(e) => println!("coord     : ERREUR {}", e.lisible()),
        }
    } else {
        println!("coord     : pas de jeton de lecture (xb coord jeton)");
    }
    if let Some(t) = dire {
        match labo.dire(t, pieces) {
            Ok(id) => println!("dire      : ↵ #{id}{}", if pieces.is_empty() { String::new() } else { format!(" · ◫ {}", pieces.len()) }),
            Err(e) => println!("dire      : ERREUR {}", e.lisible()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speedrun_jour0_a_zurich() {
        // 05.12.2026 00:30 à Zurich = 04.12 23:30 UTC (heure d'hiver, +1 h) : jour 0 ; 23:59 la veille : jour -1
        let j0 = jours_civils(2026, 12, 5) * 86400;
        assert_eq!(jour_speedrun(j0 - 1800), 0);
        assert_eq!(jour_speedrun(j0 - 3601), -1);
        assert_eq!(jour_speedrun(j0 + 22 * 3600 + 59 * 60), 0);
        assert_eq!(jour_speedrun(j0 + 23 * 3600), 1);
        // l'été : 02.07.2027 00:30 à Zurich = 01.07 22:30 UTC (+2 h)
        let ete = jours_civils(2027, 7, 1) * 86400 + 22 * 3600 + 30 * 60;
        assert_eq!(jour_speedrun(ete), jours_civils(2027, 7, 2) - jours_civils(2026, 12, 5));
        assert_eq!(decalage_zurich(ete), 7200);
    }

    #[test]
    fn heure_d_ete_regle_ue() {
        // 2027 : du 28 mars 01:00 UTC au 31 octobre 01:00 UTC
        assert_eq!(dernier_dimanche(2027, 3), jours_civils(2027, 3, 28));
        assert_eq!(dernier_dimanche(2027, 10), jours_civils(2027, 10, 31));
        let debut = jours_civils(2027, 3, 28) * 86400 + 3600;
        assert_eq!(decalage_zurich(debut - 1), 3600);
        assert_eq!(decalage_zurich(debut), 7200);
        assert_eq!(civil(jours_civils(2026, 12, 5)), (2026, 12, 5));
        assert_eq!(civil(jours_civils(2028, 2, 29)), (2028, 2, 29));
    }

    #[test]
    fn dates_iso() {
        let t = jours_civils(2026, 12, 5) * 86400 + 42 * 60 + 18;
        assert_eq!(epoch_iso("2026-12-05T00:42:18+00:00"), Some(t));
        assert_eq!(epoch_iso("2026-12-05T01:42:18+01:00"), Some(t));
        assert_eq!(epoch_iso("2026-12-05T00:42:18.000000Z"), Some(t));
        assert_eq!(epoch_iso("2026-12-05T00:42:18Z"), Some(t));
        assert_eq!(epoch_iso("pas une date"), None);
        assert_eq!(heure_lisible(t, jour_zurich(t)), "01:42");
        assert_eq!(heure_lisible(t, jour_zurich(t) + 1), "05.12 01:42");
    }

    #[test]
    fn liens() {
        assert_eq!(
            morceaux("voir https://labo.j0bot.ch/x.png, puis /px/xerboxion."),
            vec![
                Morceau::Texte("voir "),
                Morceau::Lien("https://labo.j0bot.ch/x.png"),
                Morceau::Texte(", puis "),
                Morceau::Lien("/px/xerboxion"),
                Morceau::Texte("."),
            ]
        );
        assert_eq!(morceaux("a/px/b et (https://a.b/c)"), vec![Morceau::Texte("a/px/b et ("), Morceau::Lien("https://a.b/c"), Morceau::Texte(")")]);
        assert_eq!(morceaux("é « /px/ » https://"), vec![Morceau::Texte("é « /px/ » https://")]);
        assert!(est_image("https://a/b/C.PNG?x=1"));
        assert!(!est_image("https://a/b.png/page"));
        assert_eq!(nom_de("https://a/b/c.jpg#z"), "c.jpg");
    }

    #[test]
    fn registre_et_recherche() {
        let v: Value = serde_json::json!({ "ploxions": [
            { "id": "coord", "name": "Coord", "icon": "◈", "cat_icon": "◈", "description": "la coordination" },
            { "id": "eclair", "name": "Éclair", "icon": "⚡\u{fe0f}", "cat_icon": "\u{1F3B5}", "description": null },
            { "id": "musique", "name": "Musique", "icon": "\u{1F3B5}", "description": "le son, l'éclairage" },
            { "id": "off", "name": "Off", "enabled": false },
            { "name": "sans id" }
        ]});
        let l = registre_depuis(&v);
        assert_eq!(l.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["coord", "eclair", "musique"]);
        assert_eq!(l[0].icone, "◈");
        assert!(l[1].icone.is_empty() && l[2].icone.is_empty());
        assert_eq!(l[0].famille, "◈");
        assert!(l[1].famille.is_empty() && l[2].famille.is_empty());
        assert_eq!(chercher(&l, "ÉCL"), vec![1, 2]);
        assert_eq!(chercher(&l, ""), vec![0, 1, 2]);
    }

    #[test]
    fn fiche_qr_et_id() {
        let base = "https://labo.j0bot.ch";
        let (c, m) = qr_modules("https://labo.j0bot.ch/px/baby-foot-robot-4d").unwrap();
        // 43 octets, correction M : la version 4 (33 modules ; la 3 en tient 42), plus la marge de 4 de chaque côté
        assert_eq!(c, 33 + 2 * MARGE_QR);
        assert_eq!(m.len(), c * c);
        // la marge est claire ; le motif de repérage en haut à gauche : un carré sombre de 7, un anneau clair, un cœur sombre de 3
        assert!((0..c).all(|i| !m[i] && !m[(c - 1) * c + i] && !m[i * c] && !m[i * c + c - 1]));
        let at = |x: usize, y: usize| m[(y + MARGE_QR) * c + x + MARGE_QR];
        assert!((0..7).all(|i| at(i, 0) && at(0, i) && at(i, 6) && at(6, i)));
        assert!(!at(1, 1) && !at(5, 5) && at(2, 2) && at(4, 4) && !at(7, 7));
        // une adresse de 4000 octets ne tient dans aucun QR
        assert!(qr_modules(&"x".repeat(4000)).is_none());

        assert_eq!(id_ploxion(base, "https://labo.j0bot.ch/px/xerboxion"), Some("xerboxion"));
        assert_eq!(id_ploxion(base, "https://labo.j0bot.ch/px/musique/index.html?x=1"), Some("musique"));
        assert_eq!(id_ploxion(base, "https://labo.j0bot.ch/px/coord#bas"), Some("coord"));
        assert_eq!(id_ploxion(base, "https://labo.j0bot.ch/px/"), None);
        assert_eq!(id_ploxion(base, "https://labo.j0bot.ch/coord"), None);
        assert_eq!(id_ploxion(base, "https://ailleurs.ch/px/xerboxion"), None);
    }

    #[test]
    fn multipart_longueur() {
        let d = std::env::temp_dir().join(format!("xer-natif-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("ma \"capture\".png");
        std::fs::write(&f, b"12345").unwrap();
        let (mut r, n, l) = multipart_coord("salut", "cid12345", &[f.clone()]).unwrap();
        let mut tout = Vec::new();
        r.read_to_end(&mut tout).unwrap();
        assert_eq!(tout.len() as u64, n);
        let t = String::from_utf8(tout).unwrap();
        assert!(t.starts_with(&format!("--{l}\r\nContent-Disposition: form-data; name=\"content\"\r\n\r\nsalut\r\n")));
        // (05.12) source=natif : le labo range le message comme tapé dans coord, pas dans le fil « raccourci »
        assert!(t.contains(&format!("--{l}\r\nContent-Disposition: form-data; name=\"source\"\r\n\r\nnatif\r\n")));
        assert!(t.contains("name=\"fichiers[]\"; filename=\"ma _capture_.png\""));
        assert!(t.contains("\r\n\r\n12345\r\n"));
        assert!(t.ends_with(&format!("--{l}--\r\n")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn les_pieces_d_un_message() {
        let v = serde_json::json!({ "id": 4243, "agent": "rs-7", "topic": null, "content": "", "created_at": "2026-12-05T03:13:22+01:00",
            "pieces": [
                { "id": 1, "nom": "Capture d’écran 2026-12-05 à 2.50.25 AM.png", "type": "image/png", "taille": 88067, "fichier": true },
                { "id": 2, "nom": "IMG_0042.HEIC", "type": "image/heic", "taille": 2000000, "fichier": true },
                { "id": 3, "nom": "photo.jpg", "type": "application/octet-stream", "taille": 10 },
                { "id": 4, "nom": "notes.pdf", "type": "application/pdf", "taille": 5 },
                { "id": 5, "nom": "coord", "type": null, "taille": 0, "fichier": false, "px": "coord" },
                { "nom": "sans id" }
            ] });
        let m = Message::depuis(&v).unwrap();
        assert_eq!(m.pieces.iter().map(|p| p.id).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
        assert_eq!(m.pieces.iter().map(|p| p.sorte()).collect::<Vec<_>>(), [Sorte::Image, Sorte::Heic, Sorte::Image, Sorte::Autre, Sorte::Autre]);
        assert_eq!(m.pieces[4].px.as_deref(), Some("coord"));
        assert_eq!(m.pieces[0].nom_cache(), "1.png");
        assert_eq!(m.pieces[1].nom_cache(), "2.heic");
        assert_eq!(Piece { nom: "sans extension".into(), ..m.pieces[3].clone() }.nom_cache(), "4.bin");
        // un labo d'avant le 05.12 : pas de « pieces »
        assert!(Message::depuis(&serde_json::json!({ "id": 1, "content": "x" })).unwrap().pieces.is_empty());
    }

    fn dossier_essai(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("xer-natif-{nom}-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn le_cache_reste_sous_sa_borne_les_plus_vieux_d_abord() {
        let d = dossier_essai("cache");
        std::fs::create_dir_all(d.join("labo.j0bot.ch")).unwrap();
        let t0 = SystemTime::now() - Duration::from_secs(3600);
        for (i, (nom, ko)) in [("labo.j0bot.ch/1.png", 40), ("labo.j0bot.ch/2.jpg", 30), ("labo.j0bot.ch/3.png", 20), ("autre/4.webp", 10)].iter().enumerate() {
            let f = d.join(nom);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, vec![0u8; ko * 1024]).unwrap();
            std::fs::File::options().append(true).open(&f).unwrap().set_modified(t0 + Duration::from_secs(60 * i as u64)).unwrap();
        }
        // 1.png, le plus vieux, vient d'être relu : il devient le plus récent
        toucher(&d.join("labo.j0bot.ch/1.png"));
        // 100 Kio pour 60 au plus : 2.jpg (le plus vieux maintenant) part, puis 3.png ; 4.webp et 1.png restent
        assert_eq!(borner(&d, 60 * 1024), (50 * 1024, 2));
        assert!(!d.join("labo.j0bot.ch/2.jpg").exists() && !d.join("labo.j0bot.ch/3.png").exists());
        assert!(d.join("labo.j0bot.ch/1.png").exists() && d.join("autre/4.webp").exists());
        // déjà sous la borne : rien ne part
        assert_eq!(borner(&d, 60 * 1024), (50 * 1024, 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn png_jpeg_gif_webp_en_vignette_heic_non() {
        let d = dossier_essai("images");
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(900, 450, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 120])));
        for (nom, format) in [("a.png", image::ImageFormat::Png), ("b.jpg", image::ImageFormat::Jpeg), ("c.gif", image::ImageFormat::Gif), ("d.webp", image::ImageFormat::WebP)] {
            // le nom ment exprès (« .bin ») : le format se lit dans le fichier
            let f = d.join(format!("{nom}.bin"));
            img.save_with_format(&f, format).unwrap();
            let (v, orig) = decoder(&f, VIGNETTE_PX).unwrap_or_else(|e| panic!("{nom} : {e}"));
            assert_eq!(orig, [900, 450], "{nom}");
            assert_eq!(v.size, [360, 180], "{nom} : le plus grand côté ramené à 360, les proportions gardées");
            let (g, _) = decoder(&f, 4096).unwrap();
            assert_eq!(g.size, [900, 450], "{nom} : jamais agrandie");
        }
        let h = d.join("e.heic");
        std::fs::write(&h, b"\x00\x00\x00\x18ftypheic\x00\x00\x00\x00mif1heic").unwrap();
        assert!(decoder(&h, VIGNETTE_PX).is_err(), "pas de décodeur heic en Rust pur : la visionneuse du système");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ajuster_sans_agrandir() {
        let proche = |a: Vec2, b: Vec2| assert!((a - b).length() < 0.01, "{a:?} ≠ {b:?}");
        // 900 × 450 pixels dans 240 × 170 points, écran 1× : la largeur commande
        proche(ajuster([900, 450], VIGNETTE_PTS, 1.0), vec2(240.0, 120.0));
        // un écran retina (2×) : 360 × 180 pixels = 180 × 90 points, ça tient tel quel
        proche(ajuster([360, 180], VIGNETTE_PTS, 2.0), vec2(180.0, 90.0));
        // une petite image n'est jamais agrandie
        proche(ajuster([64, 40], vec2(1000.0, 800.0), 1.0), vec2(64.0, 40.0));
    }

    /// Une image egui sans fenêtre, avec le champ de coord tel que la fenêtre le construit, et les événements donnés.
    fn tour(ctx: &egui::Context, events: Vec<egui::Event>, texte: &mut String) {
        let entree = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))), ..Default::default() };
        let _ = ctx.run(entree, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add(champ_coord(texte, 400.0));
            });
        });
    }

    fn touche(k: Key, texte: Option<&str>) -> Vec<egui::Event> {
        let cle = |pressed| egui::Event::Key { key: k, physical_key: Some(k), pressed, repeat: false, modifiers: Modifiers::NONE };
        let mut v = vec![cle(true)];
        if let Some(t) = texte {
            v.push(egui::Event::Text(t.to_string()));
        }
        v.push(cle(false));
        v
    }

    fn champ_pret() -> (egui::Context, String) {
        let ctx = egui::Context::default();
        let mut texte = String::new();
        tour(&ctx, vec![], &mut texte);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new(CHAMP_COORD)));
        tour(&ctx, vec![], &mut texte);
        assert!(champ_actif(&ctx), "le champ de coord a le focus");
        (ctx, texte)
    }

    #[test]
    fn la_touche_espace_tape_un_espace() {
        // ce que egui-winit envoie pour une touche (Linux, Windows, et macOS hors composition) : Key, puis Text, puis Key relâchée
        let (ctx, mut texte) = champ_pret();
        for (k, t) in [(Key::A, "a"), (Key::Space, " "), (Key::B, "b"), (Key::Space, " "), (Key::C, "c")] {
            tour(&ctx, touche(k, Some(t)), &mut texte);
        }
        assert_eq!(texte, "a b c");
        // Entrée n'écrit rien dans le champ (elle envoie : l'appelant la lit), Maj+Entrée va à la ligne
        tour(&ctx, touche(Key::Enter, None), &mut texte);
        assert_eq!(texte, "a b c");
    }

    #[test]
    fn l_espace_apres_une_touche_morte_sur_mac() {
        // macOS (winit 0.30 → egui-winit 0.29) : « ^ » puis « e » sur un clavier suisse romand passent par l'IME (Enabled, Preedit « ^ »,
        // puis Preedit vide → Disabled, Commit « ê », Disabled) ; l'espace qui suit est une touche ordinaire (Key + Text)
        use egui::{Event, ImeEvent};
        let (ctx, mut texte) = champ_pret();
        tour(&ctx, touche(Key::A, Some("a")), &mut texte);
        tour(&ctx, touche(Key::Space, Some(" ")), &mut texte);
        tour(&ctx, vec![Event::Ime(ImeEvent::Enabled), Event::Ime(ImeEvent::Preedit("^".into()))], &mut texte);
        tour(&ctx, vec![Event::Ime(ImeEvent::Disabled), Event::Ime(ImeEvent::Commit("ê".into())), Event::Ime(ImeEvent::Disabled)], &mut texte);
        tour(&ctx, touche(Key::Space, Some(" ")), &mut texte);
        tour(&ctx, touche(Key::C, Some("c")), &mut texte);
        assert_eq!(texte, "a ê c");
    }

    #[test]
    fn echap_ferme_seulement_hors_saisie() {
        assert!(echap_ferme(true, false, false));
        assert!(!echap_ferme(false, false, false));
        // la touche qui quitte le champ (egui lui a déjà retiré le focus) ne ferme pas la fiche en plus
        assert!(!echap_ferme(true, true, false));
        assert!(!echap_ferme(true, false, true));
        // dans la fenêtre : Échap retire le focus du champ (egui), la fiche reste ; le second Échap la fermera
        let (ctx, mut texte) = champ_pret();
        let avant = champ_actif(&ctx);
        tour(&ctx, touche(Key::Escape, None), &mut texte);
        assert!(avant && !champ_actif(&ctx));
        assert!(!echap_ferme(true, avant, champ_actif(&ctx)));
    }

}
