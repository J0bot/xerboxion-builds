//! XERBOXION — LE XER NATIF (`xer-natif.exe`), niveau 3 du plan docs/plans/xer-natif-v0.md :
//! l'interface rendue par des WIDGETS NATIFS (egui/eframe, OpenGL via glow) à partir de XUI — zéro moteur web.
//! RS-7 : « mais pourquoi pas utiliser directement un GUI avec Rust natif ? » — c'est ceci.
//!
//! D'où viennent les données : TOUT passe par le xion local (`xion.exe serve`, http://127.0.0.1:8730) :
//!   • HUD (barre du haut)  : `/healthz` toutes les 5 s (mode · type · xerion · ploxions) + le HUD de l'instantané ;
//!   • Fichiers (gauche)    : le dossier du xerion (ou du nexus) via `/fichiers/*` — liste, fil d'Ariane, nouveau
//!                            dossier, renommer, supprimer, ouvrir (téléchargé dans un tmp → app système, ou navigateur),
//!                            et le GLISSER-DÉPOSER natif depuis l'explorateur (→ `POST /fichiers/write`) ;
//!   • Panneaux (centre)    : l'INSTANTANÉ XUI publié par le xer web dans le store (`GET /store/xui/snapshot`) :
//!                            un panneau par ploxion (stat / gauge / action / list / text) ; une action = `POST /emit` ;
//!   • Journal (bas)        : les 5 derniers événements du bus (`GET /events`, SSE) + la dernière action envoyée ;
//!   • Boxions (onglet du panneau gauche) : les MIROIRS des autres boxions (`<home>/boxions/<nom>/`, plan
//!                            dossier-xerboxion-v0 §2) via `/boxions` (liste, ajouter avec le jeton du labo, importer,
//!                            retirer) ; la progression arrive par les événements `boxions.import` du bus ; la racine
//!                            « Boxions (miroirs) » du panneau Fichiers les parcourt en LECTURE SEULE.
//! RS-7 (22.09) : « le seul xer que j'utilise c'est labo.j0bot.ch » → bouton « ◈ Ouvrir le labo » et compteur « miroirs : N boxions,
//! M fichiers ». (05.12, RS-7 : « le xer web c'est xerboxion.org, donc le labo ; ce xer [celui du core], je l'ai jamais utilisé » ; « ça doit
//! fonctionner nativement ») : « Ouvrir le labo » lance le mode labo NATIF (`--labo`, src/labo.rs), jamais un navigateur ; les deux « Ouvrir le
//! xer web » (le xer du core en 127.0.0.1, avec ses emoji) sont partis. Sans instantané, le centre dit que les panneaux viendront du labo.
//!
//! Trois threads de fond (sonde, opérations fichiers/bus, flux SSE) parlent à l'UI par des channels : l'UI ne bloque
//! JAMAIS sur le réseau. Toute erreur = bandeau rouge (+ `<home>/journal/xer-natif.log`), jamais de panic.
//!
//! Args : --xion URL (défaut http://127.0.0.1:8730) · --ecran N (titre) · --home P (« Dossier xerboxion ») ·
//!        --jeton T (X-Xer-Token, sinon env XER_STORE_TOKEN, sinon rien : loopback ouvert) · --aide
//! Build (depuis le labo Linux) : cargo build --target x86_64-pc-windows-gnu (linker mingw dans .cargo/config.toml).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // release : pas de console derrière la fenêtre

mod api;
mod banc;
mod chaoxion;
mod fournisseurs;
mod gardien;   // (12.12) ◈ le gardien : ce qui doit tourner, relancé seul ; xb labo le lance s'il ne tourne pas
mod ecran;
mod jeux;
mod labo;
mod logo;
mod tsoin;
mod medias;
mod portail;
mod modele;

use std::collections::{HashMap, VecDeque};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Align, Align2, Color32, Layout, RichText, Vec2};

use api::Client;
use modele::{nom_boxion_ok, sous_item, taille_lisible, Boxion, Entree, Evenement, ImportProgres, Item, Listing, Ploxion, Sante, Snapshot};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const XION_DEFAUT: &str = "http://127.0.0.1:8730";
/// Période de la sonde (/healthz + /store/xui/snapshot).
const PERIODE: Duration = Duration::from_secs(5);
const LARGEUR_PANNEAU: f32 = 280.0;
const JOURNAL_MAX: usize = 5;
const INFO_DUREE: Duration = Duration::from_secs(6);

const VERT: Color32 = Color32::from_rgb(90, 200, 120);
const ORANGE: Color32 = Color32::from_rgb(235, 170, 60);
const ROUGE: Color32 = Color32::from_rgb(230, 80, 80);
const GRIS: Color32 = Color32::from_rgb(120, 120, 120);

/// Le xer que RS-7 utilise vraiment (bouton « Ouvrir le labo », pré-remplissage du formulaire boxion).
const LABO_URL: &str = "https://labo.j0bot.ch";
/// Comment obtenir un jeton d'accès par appareil (texte d'aide du formulaire « Ajouter un boxion »).
const JETON_AIDE: &str =
    "le jeton s'obtient dans le labo : Fichiers → Ce PC (xion) → Importer ce boxion, ou Réglages › Données › Jetons";
const LECTURE_SEULE: &str = "miroir en lecture seule";
/// Les racines de `/fichiers/*` : (nom pour le xion, libellé, aide). `boxions` = les miroirs, lecture seule.
const RACINES: [(&str, &str, &str); 3] = [
    ("xerion", "Mes fichiers", "le dossier du xerion (<home>/xerions/<xerion>/fichiers)"),
    ("nexus", "Nexus", "ce qui est partagé (<home>/nexus)"),
    ("boxions", "Boxions (miroirs)", "les miroirs tirés des autres boxions (<home>/boxions/<nom>/fs et /boxion) — lecture seule"),
];
const ONGLET_FICHIERS: &str = "fichiers";
const ONGLET_BOXIONS: &str = "boxions";

const AIDE: &str = "xer-natif.exe — le xer natif (egui) du xerboxion\n\
\n\
  --xion URL     le xion local (défaut http://127.0.0.1:8730)\n\
  --ecran N      numéro d'écran (titre de la fenêtre, défaut 1)\n\
  --home P       LE dossier xerboxion (bouton « Dossier xerboxion » ; sinon celui que /healthz annonce,\n\
                 sinon %XERBOXION_HOME%, sinon %USERPROFILE%\\xerboxion)\n\
  --jeton T      jeton X-Xer-Token (sinon env XER_STORE_TOKEN ; en loopback mode xerboxion : aucun)\n\
  --sonde        sans fenêtre : healthz, instantané, racines, boxions, 4 s de bus, puis sort (diagnostic)\n\
  --labo URL     le mode labo (xb labo) : coord, le jour du speedrun et les ploxions de ce labo, en HTTPS ; les jetons\n\
                 par l'environnement (XB_LABO_JETON_COORD lire coord, XB_LABO_JETON_ENVOI le texte et les pièces,\n\
                 XB_LABO_JETON le texte seul), jamais en argument ; avec --sonde : sans fenêtre, ce qu'il voit\n\
                 (--dire T [--piece P]… : envoie aussi un message)\n\
  --glyphes      le mode labo dans le cadre en glyphes (xer-2) ; ou XB_GLYPHES=1. Le rice : <home>/etat/xer.glyphes\n\
  --cadre NOM    un cadre livré à la place du rice (telephone-1, telephone-2 : ses téléphones du trikion ; ou XB_CADRE) ; implique --glyphes\n\
                 (WASD et les flèches, Entrée ouvre, Échap revient, / cherche, 1 à 4 les koins)\n\
                 ◫ F12 ou ⌘/Ctrl+Maj+E : la capture de la fenêtre (<home>/captures), en pièce du prochain message\n\
  --taille LxH   la taille de la fenêtre au départ (1440x900)\n\
  --aide         cette aide\n\
\n\
Journal des erreurs : <home>\\journal\\xer-natif.log";

// ───────────────────────────── arguments & journal ─────────────────────────────

#[derive(Debug, Clone)]
struct Args {
    xion: String,
    ecran: u32,
    home: Option<PathBuf>,
    jeton: Option<String>,
    aide: bool,
    /// Sans fenêtre : interroge le xion une fois et sort (diagnostic, testable sans écran).
    sonde: bool,
    /// Le mode labo (`xb labo`) : l'adresse du labo (les jetons, eux, viennent de l'environnement : labo::Jetons).
    labo: Option<String>,
    /// `--labo … --sonde --dire T` : envoie aussi un message (le test de l'écriture).
    dire: Option<String>,
    pieces: Vec<PathBuf>,
    /// `--glyphes` (ou XB_GLYPHES=1) : le mode labo dans le cadre en glyphes (xer-2, le rice).
    glyphes: bool,
    /// `--taille 1440x900` : la taille de la fenêtre au départ.
    taille: Option<[f32; 2]>,
}

fn args() -> Result<Args, String> {
    let mut a = Args {
        xion: XION_DEFAUT.to_string(),
        ecran: 1,
        home: None,
        jeton: std::env::var("XER_STORE_TOKEN").ok().filter(|s| !s.trim().is_empty()),
        aide: false,
        sonde: false,
        labo: None,
        dire: None,
        pieces: Vec::new(),
        glyphes: std::env::var("XB_GLYPHES").map(|v| !matches!(v.trim(), "" | "0" | "non")).unwrap_or(false)
            || std::env::var("XB_CADRE").map(|v| !v.trim().is_empty()).unwrap_or(false),
        taille: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--xion" => a.xion = it.next().ok_or("--xion attend une URL")?,
            "--ecran" => {
                a.ecran = it
                    .next()
                    .and_then(|v| v.trim().parse::<u32>().ok())
                    .ok_or("--ecran attend un nombre")?
            }
            "--home" => a.home = Some(PathBuf::from(it.next().ok_or("--home attend un chemin")?)),
            "--jeton" => a.jeton = it.next().filter(|s| !s.trim().is_empty()),
            "--aide" | "-h" | "--help" => a.aide = true,
            "--sonde" => a.sonde = true,
            "--labo" => {
                let u = it.next().ok_or("--labo attend l'adresse du labo")?;
                let u = u.trim().trim_end_matches('/').to_string();
                if !(u.starts_with("https://") || u.starts_with("http://")) {
                    return Err(format!("--labo attend http(s)://… : {u}"));
                }
                a.labo = Some(u);
            }
            "--dire" => a.dire = Some(it.next().ok_or("--dire attend un texte")?),
            "--piece" => a.pieces.push(PathBuf::from(it.next().ok_or("--piece attend un fichier")?)),
            "--glyphes" => a.glyphes = true,
            "--cadre" => {
                let n = it.next().ok_or("--cadre attend un nom (telephone-1, telephone-2, xer-2)")?;
                if glyphes::cadre::livre(n.trim()).is_none() {
                    return Err(format!("--cadre : pas de cadre livré « {n} » (xer-2, telephone-1, telephone-2, exemple-trapezes)"));
                }
                // lu par labo::cadre::Xer2::new (comme XB_CADRE), avant tout thread
                std::env::set_var("XB_CADRE", n.trim());
                a.glyphes = true;
            }
            "--taille" => {
                let t = it.next().ok_or("--taille attend LARGEURxHAUTEUR")?;
                let (l, h) = t.split_once(['x', 'X', '×']).ok_or("--taille attend LARGEURxHAUTEUR (1440x900)")?;
                let (l, h) = (l.trim().parse::<f32>().map_err(|_| "--taille : la largeur")?, h.trim().parse::<f32>().map_err(|_| "--taille : la hauteur")?);
                a.taille = Some([l.clamp(320.0, 8192.0), h.clamp(240.0, 8192.0)]);
            }
            autre => return Err(format!("argument inconnu : {autre}")),
        }
    }
    let x = a.xion.trim().trim_end_matches('/').to_string();
    a.xion = if x.starts_with("http://") || x.starts_with("https://") { x } else { format!("http://{x}") };
    // Mode boxion : le lanceur pose XER_STORE_TOKEN au xion et l'écrit dans <home>\etat\jeton.txt ; nous, lancés
    // à part, ne l'héritons pas → on le lit là (sinon /store et /fichiers répondent 401/403).
    if a.jeton.is_none() {
        a.jeton = a.home.clone().or_else(home_par_defaut).and_then(|h| jeton_fichier(&h));
    }
    Ok(a)
}

/// `<home>/etat/jeton.txt` (écrit par le lanceur en mode boxion), s'il existe et fait au moins 16 caractères.
fn jeton_fichier(home: &std::path::Path) -> Option<String> {
    let t = std::fs::read_to_string(home.join("etat").join("jeton.txt")).ok()?;
    let t = t.trim().to_string();
    (t.len() >= 16).then_some(t)
}

/// `%XERBOXION_HOME%`, sinon `%USERPROFILE%\xerboxion` / `$HOME/xerboxion` (même règle que le cœur).
fn home_par_defaut() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("XERBOXION_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()))
        .map(|h| PathBuf::from(h).join("xerboxion"))
}

static JOURNAL: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Journal des erreurs, best-effort : stderr + `<home>/journal/xer-natif.log`.
fn journal_fichier(msg: &str) {
    eprintln!("[xer-natif] {msg}");
    if let Some(Some(p)) = JOURNAL.get() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(mut f) = OpenOptions::new().append(true).create(true).open(p) {
            let t = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = writeln!(f, "{t} {msg}");
        }
    }
}

/// Release Windows : rattache stdout/stderr à la console du parent (`AttachConsole(ATTACH_PARENT_PROCESS)`),
/// best-effort (sans console parente : rien ne change).
#[cfg(all(windows, not(debug_assertions)))]
fn attacher_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY : appel Win32 documenté, sans pointeur ; l'échec (pas de console) est ignoré.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Ouvre un dossier, un fichier (application associée) ou un lien (navigateur par défaut) — sans bloquer.
fn ouvrir_externe(cible: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // explorer.exe fait ShellExecute : un dossier → l'explorateur, un fichier → son app, une URL → le navigateur.
        if Command::new("explorer.exe").arg(cible).creation_flags(CREATE_NO_WINDOW).spawn().is_err() {
            journal_fichier(&format!("impossible d'ouvrir {cible}"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(cible).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(cible).spawn();
    }
}

/// « Ouvrir le labo » (05.12, RS-7 : « le xer web c'est xerboxion.org, donc le labo » ; « ça doit fonctionner nativement, le xer du
/// labo ») : le mode labo natif de ce même exécutable (`--labo https://labo.j0bot.ch`, = `xb labo`), jamais le navigateur ni le lanceur
/// WebView. La fenêtre hérite de l'environnement : les jetons que `xb` y a posés (XB_LABO_JETON_*) la suivent ; sans eux, elle le dit.
fn ouvrir_labo() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cet exécutable : {e}"))?;
    Command::new(&exe).arg("--labo").arg(LABO_URL).spawn().map(|_| ()).map_err(|e| format!("{} --labo : {e}", exe.display()))
}

fn racine_libelle(racine: &str) -> &'static str {
    RACINES.iter().find(|(r, _, _)| *r == racine).map(|(_, l, _)| *l).unwrap_or("Mes fichiers")
}

/// La racine `boxions` (les miroirs) ne s'écrit jamais depuis le natif : ce que le xion y met vient des imports.
fn racine_lecture_seule(racine: &str) -> bool {
    racine == "boxions"
}

// ───────────────────────────── messages entre threads ─────────────────────────────

/// Des threads de fond vers l'UI.
enum Msg {
    Sante(Result<Sante, String>),
    Snapshot(Result<Option<Snapshot>, String>),
    Listing(Result<Listing, String>),
    Info(String),
    Action(String),
    Erreur(String),
    Evenement(Evenement),
    Bus(bool),
    /// `GET /boxions` (par la sonde toutes les 5 s, et après chaque mutation).
    Boxions(Result<Vec<Boxion>, String>),
    /// Réponse de `POST /boxions` : Ok(nom) → le formulaire se vide.
    BoxionAjoute(Result<String, String>),
}

/// De l'UI vers le thread des opérations (fichiers + bus), traitées dans l'ordre.
enum Cmd {
    Lister { racine: String, dir: String },
    Mkdir { racine: String, dir: String, path: String },
    Supprimer { racine: String, dir: String, path: String },
    Deplacer { racine: String, dir: String, from: String, to: String },
    Deposer { racine: String, dir: String, fichiers: Vec<PathBuf> },
    Ouvrir { racine: String, path: String, nom: String },
    Emettre { topic: String, payload: String },
    Boxions,
    BoxionAjouter { nom: String, url: String, jeton: String },
    BoxionRetirer { nom: String },
    BoxionImporter { nom: String, fs: bool, boxion: bool },
}

/// La sonde : /healthz + /store/xui/snapshot toutes les 5 s, ou tout de suite sur demande.
fn lancer_sonde(client: Arc<Client>, tx: Sender<Msg>, ctx: egui::Context, rx: Receiver<()>) {
    let _ = thread::Builder::new().name("sonde".into()).spawn(move || loop {
        if tx.send(Msg::Sante(client.sante())).is_err() {
            return;
        }
        let _ = tx.send(Msg::Snapshot(client.snapshot()));
        let _ = tx.send(Msg::Boxions(client.boxions()));
        ctx.request_repaint();
        match rx.recv_timeout(PERIODE) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while rx.try_recv().is_ok() {} // plusieurs demandes = une seule sonde
    });
}

/// Les opérations : fichiers (list/mkdir/delete/move/write/read) et émissions sur le bus.
fn lancer_ops(client: Arc<Client>, tx: Sender<Msg>, ctx: egui::Context, rx: Receiver<Cmd>) {
    let _ = thread::Builder::new().name("ops".into()).spawn(move || {
        let relister = |racine: &str, dir: &str| {
            let _ = tx.send(Msg::Listing(client.lister(racine, dir)));
        };
        while let Ok(cmd) = rx.recv() {
            match cmd {
                Cmd::Lister { racine, dir } => relister(&racine, &dir),
                Cmd::Mkdir { racine, dir, path } => {
                    let _ = match client.mkdir(&racine, &path) {
                        Ok(()) => tx.send(Msg::Info(format!("dossier créé : {path}"))),
                        Err(e) => tx.send(Msg::Erreur(format!("nouveau dossier {path} : {e}"))),
                    };
                    relister(&racine, &dir);
                }
                Cmd::Supprimer { racine, dir, path } => {
                    let _ = match client.supprimer(&racine, &path) {
                        Ok(()) => tx.send(Msg::Info(format!("supprimé : {path}"))),
                        Err(e) => tx.send(Msg::Erreur(format!("supprimer {path} : {e}"))),
                    };
                    relister(&racine, &dir);
                }
                Cmd::Deplacer { racine, dir, from, to } => {
                    let _ = match client.deplacer(&racine, &from, &to) {
                        Ok(()) => tx.send(Msg::Info(format!("renommé : {from} → {to}"))),
                        Err(e) => tx.send(Msg::Erreur(format!("renommer {from} : {e}"))),
                    };
                    relister(&racine, &dir);
                }
                Cmd::Deposer { racine, dir, fichiers } => {
                    let mut n = 0usize;
                    for f in &fichiers {
                        match client.deposer(&racine, &dir, f) {
                            Ok(_) => n += 1,
                            Err(e) => {
                                let _ = tx.send(Msg::Erreur(format!("dépôt : {e}")));
                            }
                        }
                        ctx.request_repaint();
                    }
                    if n > 0 {
                        let _ = tx.send(Msg::Info(format!("{n} fichier(s) déposé(s) dans {dir}")));
                    }
                    relister(&racine, &dir);
                }
                Cmd::Ouvrir { racine, path, nom } => {
                    let vers = std::env::temp_dir().join("xer-natif").join(nom_sur(&nom));
                    let _ = match client.telecharger(&racine, &path, &vers) {
                        Ok(_) => {
                            ouvrir_externe(&vers.to_string_lossy());
                            tx.send(Msg::Info(format!("ouvert : {nom}")))
                        }
                        Err(e) => tx.send(Msg::Erreur(format!("ouvrir {path} : {e}"))),
                    };
                }
                Cmd::Emettre { topic, payload } => {
                    let _ = match client.emettre(&topic, &payload) {
                        Ok(()) => tx.send(Msg::Action(topic)),
                        Err(e) => tx.send(Msg::Erreur(format!("action {topic} : {e}"))),
                    };
                }
                Cmd::Boxions => {
                    let _ = tx.send(Msg::Boxions(client.boxions()));
                }
                Cmd::BoxionAjouter { nom, url, jeton } => {
                    let r = client.boxion_ajouter(&nom, &url, &jeton).map(|()| nom.clone());
                    let _ = tx.send(Msg::BoxionAjoute(r.map_err(|e| format!("ajouter le boxion {nom} : {e}"))));
                    let _ = tx.send(Msg::Boxions(client.boxions()));
                }
                Cmd::BoxionRetirer { nom } => {
                    let _ = match client.boxion_retirer(&nom) {
                        Ok(()) => tx.send(Msg::Info(format!("boxion retiré : {nom}"))),
                        Err(e) => tx.send(Msg::Erreur(format!("retirer le boxion {nom} : {e}"))),
                    };
                    let _ = tx.send(Msg::Boxions(client.boxions()));
                }
                Cmd::BoxionImporter { nom, fs, boxion } => {
                    let quoi = match (fs, boxion) {
                        (true, true) => "fs + silo boxion",
                        (true, false) => "fs",
                        (false, true) => "silo boxion",
                        (false, false) => "rien",
                    };
                    let _ = match client.boxion_importer(&nom, fs, boxion) {
                        Ok(()) => tx.send(Msg::Info(format!("import de {nom} lancé ({quoi}) — progression dans l'onglet Boxions"))),
                        Err(e) => tx.send(Msg::Erreur(format!("importer {nom} : {e}"))),
                    };
                    let _ = tx.send(Msg::Boxions(client.boxions()));
                }
            }
            ctx.request_repaint();
        }
    });
}

/// Le flux du bus (/events, SSE) : se reconnecte tout seul.
fn lancer_bus(client: Arc<Client>, tx: Sender<Msg>, ctx: egui::Context) {
    let _ = thread::Builder::new().name("bus".into()).spawn(move || loop {
        let res = client.evenements(
            || {
                let _ = tx.send(Msg::Bus(true));
                ctx.request_repaint();
            },
            |ev| {
                let _ = tx.send(Msg::Evenement(ev));
                ctx.request_repaint();
            },
        );
        if tx.send(Msg::Bus(false)).is_err() {
            return;
        }
        ctx.request_repaint();
        if let Err(e) = res {
            eprintln!("[xer-natif] bus : {e} — reconnexion dans 3 s");
        }
        thread::sleep(Duration::from_secs(3));
    });
}

// ───────────────────────────── petites aides ─────────────────────────────

/// Un nom de fichier sûr pour le dossier temporaire.
fn nom_sur(nom: &str) -> String {
    let n: String = nom
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let n = n.trim().trim_matches('.').to_string();
    if n.is_empty() { "fichier".to_string() } else { n }
}

fn parent(dir: &str) -> String {
    let d = dir.trim_end_matches('/');
    match d.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(i) => d[..i].to_string(),
    }
}

fn joindre(dir: &str, nom: &str) -> String {
    if dir == "/" || dir.is_empty() {
        format!("/{nom}")
    } else {
        format!("{}/{nom}", dir.trim_end_matches('/'))
    }
}

fn apercu(s: &str, n: usize) -> String {
    let s = s.replace(['\n', '\r'], " ");
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s
    }
}

fn pastille(ui: &mut egui::Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 4.5, c);
}

/// Hack (déjà embarquée pour le monospace) en dernier recours du texte : les glyphes géométriques (◇ ◈ ▣ ◫ ◌ ▸ ↵) s'affichent au lieu
/// de □ ; les deux modes (local, labo) passent par ici.
fn polices_avec_glyphes(ctx: &egui::Context) {
    let mut polices = egui::FontDefinitions::default();
    if polices.font_data.contains_key("Hack") {
        polices.families.entry(egui::FontFamily::Proportional).or_default().push("Hack".to_owned());
    }
    ctx.set_fonts(polices);
}

/// Les icônes des ploxions sont des emoji : la police d'egui (Ubuntu + NotoEmoji mono) n'a pas tout. On affiche
/// l'icône seulement si TOUS ses glyphes existent (sélecteurs de variante et modificateurs retirés), sinon rien.
#[derive(Default)]
struct Glyphes {
    cache: HashMap<String, Option<String>>,
}

impl Glyphes {
    fn icone(&mut self, ctx: &egui::Context, brut: &str) -> Option<String> {
        let brut = brut.trim();
        if brut.is_empty() {
            return None;
        }
        if let Some(r) = self.cache.get(brut) {
            return r.clone();
        }
        let propre: String = brut
            .chars()
            .filter(|c| !matches!(*c as u32, 0xFE0E | 0xFE0F | 0x200D | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F))
            .collect();
        let ok = !propre.is_empty()
            && propre.chars().count() <= 3
            && ctx.fonts(|f| f.has_glyphs(&egui::FontId::proportional(16.0), &propre));
        let r = if ok { Some(propre) } else { None };
        self.cache.insert(brut.to_string(), r.clone());
        r
    }
}

// ───────────────────────────── l'application ─────────────────────────────

/// Ce qui survit entre deux lancements (eframe persistence).
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Persist {
    racine: String,
    dir: String,
    filtre: String,
    #[serde(default)]
    onglet: String,
    #[serde(default)]
    importer_fs: Option<bool>,
    #[serde(default)]
    importer_boxion: Option<bool>,
}

struct App {
    args: Args,
    client: Arc<Client>,
    rx: Receiver<Msg>,
    tx_ops: Sender<Cmd>,
    tx_sonde: Sender<()>,
    // HUD
    sante: Option<Sante>,
    sante_erreur: Option<String>,
    home_xion: Option<PathBuf>,
    // panneaux
    snapshot: Option<Arc<Snapshot>>,
    snapshot_erreur: Option<String>,
    filtre: String,
    // fichiers
    racine: String,
    dir: String,
    entrees: Vec<Entree>,
    listing_erreur: Option<String>,
    selection: Option<String>,
    nouveau_dossier: Option<String>,
    renommage: Option<(Entree, String)>,
    suppression: Option<Entree>,
    survol: bool,
    // boxions (miroirs)
    onglet: String,
    boxions: Vec<Boxion>,
    boxions_erreur: Option<String>,
    /// La dernière progression reçue par boxion (événements `boxions.import`).
    imports: HashMap<String, ImportProgres>,
    form_nom: String,
    form_url: String,
    form_jeton: String,
    ajout_en_cours: bool,
    importer_fs: bool,
    importer_boxion: bool,
    retrait: Option<String>,
    // journal
    journal: VecDeque<Evenement>,
    bus_ok: bool,
    derniere_action: Option<String>,
    // bandeaux
    erreur: Option<String>,
    info: Option<(String, Instant)>,
    glyphes: Glyphes,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, args: Args) -> App {
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark);
        polices_avec_glyphes(&cc.egui_ctx);
        let client = Arc::new(Client::new(&args.xion, args.jeton.clone()));
        let (tx, rx) = mpsc::channel();
        let (tx_ops, rx_ops) = mpsc::channel();
        let (tx_sonde, rx_sonde) = mpsc::channel();
        lancer_sonde(client.clone(), tx.clone(), cc.egui_ctx.clone(), rx_sonde);
        lancer_ops(client.clone(), tx.clone(), cc.egui_ctx.clone(), rx_ops);
        lancer_bus(client.clone(), tx, cc.egui_ctx.clone());

        let mut p = Persist::default();
        if let Some(s) = cc.storage {
            if let Some(v) = eframe::get_value::<Persist>(s, "etat") {
                p = v;
            }
        }
        let racine = if RACINES.iter().any(|(r, _, _)| *r == p.racine) { p.racine.clone() } else { "xerion".to_string() };
        let onglet = if p.onglet == ONGLET_BOXIONS { ONGLET_BOXIONS } else { ONGLET_FICHIERS }.to_string();
        let dir = if p.dir.starts_with('/') { p.dir } else { "/".to_string() };
        let _ = tx_ops.send(Cmd::Lister { racine: racine.clone(), dir: dir.clone() });

        App {
            args,
            client,
            rx,
            tx_ops,
            tx_sonde,
            sante: None,
            sante_erreur: None,
            home_xion: None,
            snapshot: None,
            snapshot_erreur: None,
            filtre: p.filtre,
            racine,
            dir,
            entrees: Vec::new(),
            listing_erreur: None,
            selection: None,
            nouveau_dossier: None,
            renommage: None,
            suppression: None,
            survol: false,
            onglet,
            boxions: Vec::new(),
            boxions_erreur: None,
            imports: HashMap::new(),
            form_nom: String::new(),
            form_url: String::new(),
            form_jeton: String::new(),
            ajout_en_cours: false,
            importer_fs: p.importer_fs.unwrap_or(true),
            importer_boxion: p.importer_boxion.unwrap_or(true),
            retrait: None,
            journal: VecDeque::new(),
            bus_ok: false,
            derniere_action: None,
            erreur: None,
            info: None,
            glyphes: Glyphes::default(),
        }
    }

    fn home(&self) -> Option<PathBuf> {
        self.args.home.clone().or_else(|| self.home_xion.clone()).or_else(home_par_defaut)
    }

    fn envoyer(&mut self, c: Cmd) {
        if self.tx_ops.send(c).is_err() {
            self.erreur = Some("le thread des opérations est mort (relance l'application)".to_string());
        }
    }

    fn naviguer(&mut self, dir: String) {
        self.dir = if dir.starts_with('/') { dir } else { format!("/{dir}") };
        self.selection = None;
        self.listing_erreur = None;
        let c = Cmd::Lister { racine: self.racine.clone(), dir: self.dir.clone() };
        self.envoyer(c);
    }

    fn ouvrir(&mut self, e: &Entree) {
        let c = Cmd::Ouvrir { racine: self.racine.clone(), path: e.path.clone(), nom: e.name.clone() };
        self.info = Some((format!("téléchargement de {} …", e.name), Instant::now()));
        self.envoyer(c);
    }

    /// (boxions déclarés, fichiers dans les miroirs, octets téléchargés au dernier import) — d'après le
    /// `dernier_import` de chaque boxion : `fichiers` (téléchargés) + `sautes` (déjà à jour) = ce que le
    /// dernier passage a vu dans le miroir (un 2e import sans nouveauté ne fait pas tomber le compteur à 0).
    fn miroirs_compteur(&self) -> (usize, u64, u64) {
        let (mut f, mut o) = (0u64, 0u64);
        for d in self.boxions.iter().filter_map(|b| b.dernier_import.as_ref()) {
            f += d.fichiers + d.sautes;
            o += d.octets;
        }
        (self.boxions.len(), f, o)
    }

    fn emettre(&mut self, topic: String, payload: String) {
        self.derniere_action = Some(format!("{topic} … "));
        self.envoyer(Cmd::Emettre { topic, payload });
    }

    /// Vide la boîte aux lettres des threads de fond.
    fn recevoir(&mut self) {
        loop {
            let m = match self.rx.try_recv() {
                Ok(m) => m,
                Err(_) => break,
            };
            match m {
                Msg::Sante(Ok(s)) => {
                    if let Some(h) = s.home.as_deref().filter(|h| !h.is_empty()) {
                        self.home_xion = Some(PathBuf::from(h));
                    }
                    self.sante = Some(s);
                    self.sante_erreur = None;
                }
                Msg::Sante(Err(e)) => self.sante_erreur = Some(e),
                Msg::Snapshot(Ok(Some(s))) => {
                    self.snapshot = Some(Arc::new(s));
                    self.snapshot_erreur = None;
                }
                Msg::Snapshot(Ok(None)) => {
                    self.snapshot = None;
                    self.snapshot_erreur = None;
                }
                Msg::Snapshot(Err(e)) => self.snapshot_erreur = Some(e),
                Msg::Listing(Ok(l)) => {
                    if !l.dir.is_empty() {
                        self.dir = l.dir;
                    }
                    self.entrees = l.entries;
                    self.listing_erreur = None;
                }
                Msg::Listing(Err(e)) => {
                    self.listing_erreur = Some(e.clone());
                    self.erreur = Some(format!("fichiers : {e}"));
                }
                Msg::Info(t) => self.info = Some((t, Instant::now())),
                Msg::Action(t) => {
                    self.derniere_action = Some(t.clone());
                    self.info = Some((format!("action envoyée : {t}"), Instant::now()));
                }
                Msg::Erreur(e) => {
                    journal_fichier(&e);
                    self.erreur = Some(e);
                }
                Msg::Evenement(ev) => {
                    // la progression d'un import (topic `boxions.import`) : barre dans l'onglet Boxions ; à la fin,
                    // on relit /boxions (bilan) et, si la racine « miroirs » est affichée, son dossier courant
                    if let Some(p) = ImportProgres::depuis(&ev) {
                        let fini = p.termine();
                        self.imports.insert(p.nom.clone(), p);
                        if fini {
                            self.envoyer(Cmd::Boxions);
                            if racine_lecture_seule(&self.racine) {
                                let c = Cmd::Lister { racine: self.racine.clone(), dir: self.dir.clone() };
                                self.envoyer(c);
                            }
                        }
                    }
                    if ev.kind != "route" {
                        self.journal.push_back(ev);
                        while self.journal.len() > JOURNAL_MAX {
                            self.journal.pop_front();
                        }
                    }
                }
                Msg::Bus(b) => self.bus_ok = b,
                Msg::Boxions(Ok(b)) => {
                    // un boxion retiré emporte sa progression
                    self.imports.retain(|nom, _| b.iter().any(|x| &x.nom == nom));
                    self.boxions = b;
                    self.boxions_erreur = None;
                }
                Msg::Boxions(Err(e)) => self.boxions_erreur = Some(e),
                Msg::BoxionAjoute(Ok(nom)) => {
                    self.ajout_en_cours = false;
                    self.form_nom.clear();
                    self.form_url.clear();
                    self.form_jeton.clear();
                    self.onglet = ONGLET_BOXIONS.to_string();
                    self.info = Some((format!("boxion ajouté : {nom} — « Importer maintenant » pour tirer le miroir"), Instant::now()));
                }
                Msg::BoxionAjoute(Err(e)) => {
                    self.ajout_en_cours = false;
                    journal_fichier(&e);
                    self.erreur = Some(e);
                }
            }
        }
    }

    /// Le glisser-déposer natif : des fichiers lâchés sur la fenêtre → dépôt dans le dossier courant.
    fn deposer_si_lache(&mut self, ctx: &egui::Context) {
        let laches: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !laches.is_empty() {
            if racine_lecture_seule(&self.racine) {
                self.erreur = Some(format!(
                    "{LECTURE_SEULE} : dépôt refusé — choisis la racine « Mes fichiers » ou « Nexus » (les miroirs se remplissent par « Importer maintenant »)"
                ));
            } else {
                let n = laches.len();
                self.info = Some((format!("dépôt de {n} fichier(s) dans {} …", self.dir), Instant::now()));
                let c = Cmd::Deposer { racine: self.racine.clone(), dir: self.dir.clone(), fichiers: laches };
                self.envoyer(c);
            }
        }
        self.survol = ctx.input(|i| !i.raw.hovered_files.is_empty());
    }

    // ───── (1) HUD ─────

    fn hud_ui(&mut self, ctx: &egui::Context) {
        let home = self.home();
        let xion = self.args.xion.clone();
        let ecran = self.args.ecran;
        let snapshot = self.snapshot.clone();
        let mut rafraichir = false;
        let mut labo_erreur: Option<String> = None;
        egui::TopBottomPanel::top("hud").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading(format!("Xerboxion · écran {ecran}"));
                ui.label(RichText::new(format!("natif {VERSION}")).weak().small());
                ui.separator();
                let (couleur, etat) = match (&self.sante, &self.sante_erreur) {
                    (Some(s), None) => (
                        VERT,
                        format!(
                            "{} · {} · {} · {} ploxion(s) · {}",
                            s.mode.as_deref().unwrap_or("sans dossier"),
                            s.type_.as_deref().unwrap_or("?"),
                            s.xerion.as_deref().unwrap_or("?"),
                            s.ploxions,
                            s.commit
                        ),
                    ),
                    (Some(_), Some(e)) => (ORANGE, format!("xion perdu : {e}")),
                    (None, Some(e)) => (ROUGE, format!("xion : {e}")),
                    (None, None) => (GRIS, "xion : …".to_string()),
                };
                pastille(ui, couleur);
                ui.label(etat).on_hover_text(&xion);
                ui.separator();
                match &home {
                    Some(h) => {
                        if ui.button("Dossier xerboxion").on_hover_text(h.to_string_lossy()).clicked() {
                            ouvrir_externe(&h.to_string_lossy());
                        }
                    }
                    None => {
                        ui.add_enabled(false, egui::Button::new("Dossier xerboxion")).on_disabled_hover_text("--home P");
                    }
                }
                if ui.button("Rafraîchir").clicked() {
                    rafraichir = true;
                }
                ui.separator();
                if ui
                    .button("◈ Ouvrir le labo")
                    .on_hover_text(format!("le labo en natif ({LABO_URL}) : coord, ses images, les ploxions ; = xb labo"))
                    .clicked()
                {
                    if let Err(e) = ouvrir_labo() {
                        journal_fichier(&format!("ouvrir le labo : {e}"));
                        labo_erreur = Some(format!("ouvrir le labo : {e}"));
                    }
                }
                let (n_box, n_fich, octets) = self.miroirs_compteur();
                let compteur = format!("miroirs : {n_box} boxion(s), {n_fich} fichier(s)");
                let aide = match &self.boxions_erreur {
                    Some(e) => format!("/boxions : {e}"),
                    None => format!("{} téléchargés au dernier import (fichiers = téléchargés + déjà à jour) — clic : onglet Boxions", taille_lisible(octets)),
                };
                let r = ui.add(egui::Button::new(RichText::new(compteur).weak()).frame(false)).on_hover_text(aide);
                if r.clicked() {
                    self.onglet = ONGLET_BOXIONS.to_string();
                }
                if self.boxions_erreur.is_some() {
                    pastille(ui, ORANGE);
                }
            });
            if let Some(h) = snapshot.as_ref().and_then(|s| s.hud.as_ref()) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("HUD {}", if h.nom.is_empty() { &h.id } else { &h.nom })).weak());
                    for el in &h.elements {
                        let t = match self.glyphes.icone(ctx, &el.icone) {
                            Some(ic) => format!("{ic} {}", el.nom),
                            None => el.nom.clone(),
                        };
                        // filtre sur l'ID (= l'id du ploxion, sûr) : le nom du HUD (≤ 40) et celui du panneau (≤ 24)
                        // ne coïncident pas toujours
                        if ui.small_button(t).on_hover_text(format!("filtrer les panneaux : {}", el.id)).clicked() {
                            self.filtre = if self.filtre == el.id { String::new() } else { el.id.clone() };
                        }
                    }
                });
            }
            ui.add_space(4.0);
        });
        if let Some(e) = labo_erreur {
            self.erreur = Some(e);
        }
        if rafraichir {
            let _ = self.tx_sonde.send(());
            let c = Cmd::Lister { racine: self.racine.clone(), dir: self.dir.clone() };
            self.envoyer(c);
        }
    }

    fn bandeaux_ui(&mut self, ctx: &egui::Context) {
        if let Some(e) = self.erreur.clone() {
            egui::TopBottomPanel::top("erreur")
                .frame(egui::Frame::none().fill(Color32::from_rgb(110, 28, 28)).inner_margin(6.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(&e).color(Color32::WHITE)).wrap());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                self.erreur = None;
                            }
                        });
                    });
                });
        }
        if let Some((t, quand)) = self.info.clone() {
            if quand.elapsed() > INFO_DUREE {
                self.info = None;
            } else {
                egui::TopBottomPanel::top("info")
                    .frame(egui::Frame::none().fill(Color32::from_rgb(28, 70, 45)).inner_margin(6.0))
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(RichText::new(&t).color(Color32::WHITE)).wrap());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    self.info = None;
                                }
                            });
                        });
                    });
            }
        }
    }

    // ───── (4) journal du bus ─────

    fn journal_ui(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("journal").show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                pastille(ui, if self.bus_ok { VERT } else { GRIS });
                ui.weak(if self.bus_ok { "bus (/events)" } else { "bus : déconnecté" });
                if let Some(a) = &self.derniere_action {
                    ui.separator();
                    ui.weak(format!("dernière action : {a}"));
                }
            });
            if self.journal.is_empty() {
                ui.weak(RichText::new("(aucun événement encore)").small());
            }
            for ev in self.journal.iter().rev() {
                // un `boxions.import` se lit « import labo · fs 3/10 · 2.0 Kio · docs/a.txt » plutôt qu'en JSON brut
                let (ligne, couleur) = match ImportProgres::depuis(ev) {
                    Some(p) => (
                        format!("#{} {:<5} {} import {}", ev.seq, ev.kind, ev.from, apercu(&p.ligne(), 100)),
                        if p.phase == "erreur" { Some(ROUGE) } else { Some(VERT) },
                    ),
                    None => (
                        format!(
                            "#{} {:<5} {} {} {}",
                            ev.seq,
                            ev.kind,
                            ev.from,
                            ev.topic,
                            apercu(if ev.payload.is_empty() { &ev.note } else { &ev.payload }, 90)
                        ),
                        None,
                    ),
                };
                let mut t = RichText::new(ligne).monospace().small();
                if let Some(c) = couleur {
                    t = t.color(c);
                }
                ui.add(egui::Label::new(t).truncate());
            }
            ui.add_space(3.0);
        });
    }

    // ───── (2) fichiers ─────

    fn fichiers_ui(&mut self, ctx: &egui::Context) {
        let mut naviguer: Option<String> = None;
        let mut cmds: Vec<Cmd> = Vec::new();
        let mut ouvrir: Option<Entree> = None;
        let mut ouvrir_nav: Option<Entree> = None;
        let mut renommer: Option<Entree> = None;
        let mut supprimer: Option<Entree> = None;
        let ic_dossier = self.glyphes.icone(ctx, "📁").unwrap_or_else(|| "[+]".to_string());
        let ic_fichier = self.glyphes.icone(ctx, "📄").unwrap_or_else(|| "   ".to_string());
        let ic_parent = self.glyphes.icone(ctx, "↑").unwrap_or_else(|| "..".to_string());

        egui::SidePanel::left("fichiers")
            .resizable(true)
            .default_width(340.0)
            .min_width(240.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                // les deux onglets du panneau gauche : Fichiers (le dossier) · Boxions (les miroirs)
                ui.horizontal(|ui| {
                    if ui.selectable_label(self.onglet != ONGLET_BOXIONS, RichText::new("Fichiers").heading()).clicked() {
                        self.onglet = ONGLET_FICHIERS.to_string();
                    }
                    let t = if self.boxions.is_empty() { "Boxions".to_string() } else { format!("Boxions ({})", self.boxions.len()) };
                    if ui
                        .selectable_label(self.onglet == ONGLET_BOXIONS, RichText::new(t).heading())
                        .on_hover_text("les miroirs des autres boxions (<home>/boxions/<nom>/) : ajouter, importer, retirer")
                        .clicked()
                    {
                        self.onglet = ONGLET_BOXIONS.to_string();
                    }
                });
                if self.onglet == ONGLET_BOXIONS {
                    ui.separator();
                    self.boxions_contenu(ui, &mut cmds);
                    return;
                }
                // la racine : Mes fichiers (xerion) · Nexus · Boxions (miroirs, lecture seule)
                ui.horizontal_wrapped(|ui| {
                    for (r, libelle, aide) in RACINES {
                        if ui.selectable_label(self.racine == r, libelle).on_hover_text(aide).clicked() && self.racine != r {
                            self.racine = r.to_string();
                            naviguer = Some("/".to_string());
                        }
                    }
                });
                let lecture_seule = racine_lecture_seule(&self.racine);
                if lecture_seule {
                    ui.weak(RichText::new("lecture seule : un dossier par boxion, dedans fs/ et boxion/<catégorie>/ — se remplit par l'onglet Boxions").small());
                }
                // fil d'Ariane
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if ui.link(RichText::new(racine_libelle(&self.racine)).strong()).clicked() {
                        naviguer = Some("/".to_string());
                    }
                    let mut cumul = String::new();
                    for s in self.dir.split('/').filter(|s| !s.is_empty()) {
                        cumul.push('/');
                        cumul.push_str(s);
                        ui.label("›");
                        if ui.link(s).clicked() {
                            naviguer = Some(cumul.clone());
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.dir != "/", egui::Button::new(format!("{ic_parent} parent"))).clicked() {
                        naviguer = Some(parent(&self.dir));
                    }
                    if ui.add_enabled(!lecture_seule, egui::Button::new("Nouveau dossier")).on_disabled_hover_text(LECTURE_SEULE).clicked() {
                        self.nouveau_dossier = Some(String::new());
                    }
                    if ui.button("Rafraîchir").clicked() {
                        cmds.push(Cmd::Lister { racine: self.racine.clone(), dir: self.dir.clone() });
                    }
                });
                if let Some(nom) = &mut self.nouveau_dossier {
                    let mut fini = false;
                    let mut creer = false;
                    ui.horizontal(|ui| {
                        let r = ui.add(egui::TextEdit::singleline(nom).hint_text("nom du dossier").desired_width(150.0));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            creer = true;
                        }
                        if ui.button("Créer").clicked() {
                            creer = true;
                        }
                        if ui.button("Annuler").clicked() {
                            fini = true;
                        }
                    });
                    if creer {
                        let n = nom.trim().trim_matches('/').to_string();
                        if !n.is_empty() {
                            cmds.push(Cmd::Mkdir { racine: self.racine.clone(), dir: self.dir.clone(), path: joindre(&self.dir, &n) });
                        }
                        fini = true;
                    }
                    if fini {
                        self.nouveau_dossier = None;
                    }
                }
                if self.survol {
                    if lecture_seule {
                        ui.colored_label(ROUGE, format!("{LECTURE_SEULE} : dépôt refusé (choisis « Mes fichiers » ou « Nexus »)"));
                    } else {
                        ui.colored_label(VERT, format!("Déposer ici → {} {}", racine_libelle(&self.racine), self.dir));
                    }
                }
                if let Some(e) = &self.listing_erreur {
                    ui.colored_label(ROUGE, e);
                }
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.entrees.is_empty() {
                        ui.weak(if lecture_seule {
                            "(vide — aucun miroir importé : onglet Boxions → « Importer maintenant »)"
                        } else {
                            "(vide — glisse des fichiers ici depuis l'explorateur)"
                        });
                    }
                    for e in &self.entrees {
                        let sel = self.selection.as_deref() == Some(e.path.as_str());
                        let ic = if e.est_dossier() { &ic_dossier } else { &ic_fichier };
                        let details = if e.est_dossier() {
                            format!("{}\ndossier", e.path)
                        } else {
                            format!("{}\n{} · {}", e.path, e.taille_lisible(), e.mime)
                        };
                        let r = ui.selectable_label(sel, format!("{ic} {}", e.name)).on_hover_text(details);
                        if r.clicked() {
                            self.selection = Some(e.path.clone());
                        }
                        if r.double_clicked() {
                            if e.est_dossier() {
                                naviguer = Some(e.path.clone());
                            } else {
                                ouvrir = Some(e.clone());
                            }
                        }
                        r.context_menu(|ui| {
                            if e.est_dossier() {
                                if ui.button("Ouvrir").clicked() {
                                    naviguer = Some(e.path.clone());
                                    ui.close_menu();
                                }
                            } else {
                                if ui.button("Ouvrir").clicked() {
                                    ouvrir = Some(e.clone());
                                    ui.close_menu();
                                }
                                if ui.button("Ouvrir dans le navigateur").clicked() {
                                    ouvrir_nav = Some(e.clone());
                                    ui.close_menu();
                                }
                            }
                            if ui.add_enabled(!lecture_seule, egui::Button::new("Renommer")).on_disabled_hover_text(LECTURE_SEULE).clicked() {
                                renommer = Some(e.clone());
                                ui.close_menu();
                            }
                            if ui.add_enabled(!lecture_seule, egui::Button::new("Supprimer")).on_disabled_hover_text(LECTURE_SEULE).clicked() {
                                supprimer = Some(e.clone());
                                ui.close_menu();
                            }
                        });
                    }
                });
                // la sélection : ses actions, visibles sans clic droit
                if let Some(e) = self.selection.as_ref().and_then(|s| self.entrees.iter().find(|x| &x.path == s)).cloned() {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::Label::new(RichText::new(&e.name).weak()).truncate());
                        if ui.small_button("Ouvrir").clicked() {
                            if e.est_dossier() {
                                naviguer = Some(e.path.clone());
                            } else {
                                ouvrir = Some(e.clone());
                            }
                        }
                        if ui.add_enabled(!lecture_seule, egui::Button::new("Renommer").small()).on_disabled_hover_text(LECTURE_SEULE).clicked() {
                            renommer = Some(e.clone());
                        }
                        if ui.add_enabled(!lecture_seule, egui::Button::new("Supprimer").small()).on_disabled_hover_text(LECTURE_SEULE).clicked() {
                            supprimer = Some(e.clone());
                        }
                    });
                }
            });

        if let Some(d) = naviguer {
            self.naviguer(d);
        }
        for c in cmds {
            self.envoyer(c);
        }
        if let Some(e) = ouvrir {
            self.ouvrir(&e);
        }
        if let Some(e) = ouvrir_nav {
            ouvrir_externe(&self.client.url_lecture(&self.racine, &e.path));
        }
        if racine_lecture_seule(&self.racine) {
            // ceinture et bretelles : aucune écriture ne part vers un miroir
            self.renommage = None;
            self.suppression = None;
            self.nouveau_dossier = None;
        } else {
            if let Some(e) = renommer {
                self.renommage = Some((e.clone(), e.name.clone()));
            }
            if let Some(e) = supprimer {
                self.suppression = Some(e);
            }
        }
    }

    // ───── (2b) boxions : les miroirs des autres boxions ─────

    /// Le contenu de l'onglet Boxions : la liste (nom, url, dernier import, état, progression), les cases fs / silo,
    /// « Importer maintenant », « Retirer » (confirmation dans `dialogues_ui`), et le formulaire d'ajout.
    fn boxions_contenu(&mut self, ui: &mut egui::Ui, cmds: &mut Vec<Cmd>) {
        ui.add(egui::Label::new(RichText::new("les miroirs des autres boxions, tirés dans <home>/boxions/<nom>/ (redondance, données entre xerboxions)").weak().small()).wrap());
        ui.horizontal_wrapped(|ui| {
            ui.label("importer :");
            ui.checkbox(&mut self.importer_fs, "fs").on_hover_text("le dossier de fichiers du labo (/fs → boxions/<nom>/fs/)");
            ui.checkbox(&mut self.importer_boxion, "silo boxion").on_hover_text("les fichiers déposés dans le silo du labo (/px/boxion/files → boxions/<nom>/boxion/<catégorie>/)");
            if ui.small_button("Rafraîchir").clicked() {
                cmds.push(Cmd::Boxions);
            }
        });
        if let Some(e) = &self.boxions_erreur {
            ui.add(egui::Label::new(RichText::new(e).color(ROUGE)).wrap());
        }
        ui.separator();
        let boxions = self.boxions.clone();
        let hauteur_form = 150.0;
        egui::ScrollArea::vertical().id_salt("boxions").max_height((ui.available_height() - hauteur_form).max(80.0)).auto_shrink([false, false]).show(ui, |ui| {
            if boxions.is_empty() && self.boxions_erreur.is_none() {
                ui.weak("(aucun boxion déclaré — ajoute le labo ci-dessous)");
            }
            for b in &boxions {
                ui.push_id(&b.nom, |ui| {
                    egui::Frame::group(ui.style()).inner_margin(6.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&b.nom).strong().size(15.0));
                            if b.en_cours {
                                ui.colored_label(ORANGE, "import en cours");
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Retirer").on_hover_text("retire ce boxion des miroirs (confirmation)").clicked() {
                                    self.retrait = Some(b.nom.clone());
                                }
                                let peut = !b.en_cours && (self.importer_fs || self.importer_boxion);
                                let pourquoi = if b.en_cours { "un import est déjà en cours" } else { "coche fs et/ou silo boxion" };
                                if ui
                                    .add_enabled(peut, egui::Button::new("Importer maintenant").small())
                                    .on_hover_text("POST /boxions/<nom>/importer — le xion tire les fichiers en fond")
                                    .on_disabled_hover_text(pourquoi)
                                    .clicked()
                                {
                                    cmds.push(Cmd::BoxionImporter { nom: b.nom.clone(), fs: self.importer_fs, boxion: self.importer_boxion });
                                }
                            });
                        });
                        ui.add(egui::Label::new(RichText::new(&b.url).weak().small()).truncate());
                        match &b.dernier_import {
                            Some(d) => {
                                ui.add(egui::Label::new(format!("dernier import : {} · {}", d.quand_lisible(), d.bilan())).wrap());
                                for e in d.erreurs.iter().take(3) {
                                    ui.add(egui::Label::new(RichText::new(e).color(ROUGE).small()).truncate());
                                }
                                if d.erreurs.len() > 3 {
                                    ui.weak(RichText::new(format!("… +{} erreur(s)", d.erreurs.len() - 3)).small());
                                }
                            }
                            None => {
                                ui.weak("jamais importé");
                            }
                        }
                        // la progression reçue par le bus (fichier courant, fait/total, octets)
                        match self.imports.get(&b.nom) {
                            Some(p) if p.termine() && !b.en_cours => {
                                if p.phase == "erreur" {
                                    ui.add(egui::Label::new(RichText::new(p.ligne()).color(ROUGE).small()).wrap());
                                } else {
                                    ui.weak(RichText::new(p.ligne()).small());
                                }
                            }
                            Some(p) => {
                                ui.add(egui::ProgressBar::new(p.ratio().unwrap_or(0.0)).text(p.ligne()).animate(p.ratio().is_none()));
                            }
                            None if b.en_cours => {
                                ui.add(egui::ProgressBar::new(0.0).text("import en cours …").animate(true));
                            }
                            None => {}
                        }
                    });
                });
            }
        });
        ui.separator();
        // formulaire « Ajouter un boxion »
        ui.label(RichText::new("Ajouter un boxion").strong());
        egui::Grid::new("form-boxion").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
            ui.label("nom");
            ui.add(egui::TextEdit::singleline(&mut self.form_nom).hint_text("labo").desired_width(f32::INFINITY));
            ui.end_row();
            ui.label("URL");
            ui.add(egui::TextEdit::singleline(&mut self.form_url).hint_text(LABO_URL).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label("jeton");
            ui.add(egui::TextEdit::singleline(&mut self.form_jeton).password(true).hint_text("jeton d'accès par appareil").desired_width(f32::INFINITY));
            ui.end_row();
        });
        ui.add(egui::Label::new(RichText::new(JETON_AIDE).weak().small()).wrap());
        let nom = self.form_nom.trim().to_string();
        let url = self.form_url.trim().trim_end_matches('/').to_string();
        let jeton = self.form_jeton.trim().to_string();
        let url_ok = url.starts_with("https://") || url.starts_with("http://");
        let pourquoi = if !nom_boxion_ok(&nom) {
            "nom : 1 à 40 caractères, minuscules a-z, chiffres, _ - (la règle du cœur)"
        } else if !url_ok {
            "URL : https://… (le labo : https://labo.j0bot.ch)"
        } else if jeton.is_empty() {
            "jeton manquant"
        } else if self.ajout_en_cours {
            "ajout en cours …"
        } else {
            ""
        };
        ui.horizontal(|ui| {
            if ui.add_enabled(pourquoi.is_empty(), egui::Button::new("Ajouter")).on_disabled_hover_text(pourquoi).clicked() {
                self.ajout_en_cours = true;
                cmds.push(Cmd::BoxionAjouter { nom, url, jeton });
            }
            if ui.small_button("le labo").on_hover_text("pré-remplit nom et URL pour labo.j0bot.ch").clicked() {
                self.form_nom = "labo".to_string();
                self.form_url = LABO_URL.to_string();
            }
        });
    }

    /// Les boîtes de dialogue (renommer, supprimer, retirer un boxion — avec confirmation).
    fn dialogues_ui(&mut self, ctx: &egui::Context) {
        let mut cmd: Option<Cmd> = None;
        if let Some(nom) = self.retrait.clone() {
            let mut fermer = false;
            egui::Window::new("Retirer ce boxion ?")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("Retirer « {nom} » des miroirs ?\nLe xion ne l'importera plus."));
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Retirer").color(Color32::WHITE)).fill(Color32::from_rgb(150, 40, 40))).clicked() {
                            cmd = Some(Cmd::BoxionRetirer { nom: nom.clone() });
                            fermer = true;
                        }
                        if ui.button("Annuler").clicked() {
                            fermer = true;
                        }
                    });
                });
            if fermer {
                self.retrait = None;
            }
        }
        if let Some((e, nom)) = &mut self.renommage {
            let mut fermer = false;
            let mut valider = false;
            egui::Window::new("Renommer")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("Nouveau nom pour « {} »", e.name));
                    let r = ui.add(egui::TextEdit::singleline(nom).desired_width(280.0));
                    r.request_focus();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        valider = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Renommer").clicked() {
                            valider = true;
                        }
                        if ui.button("Annuler").clicked() {
                            fermer = true;
                        }
                    });
                });
            if valider {
                let n = nom.trim().to_string();
                if !n.is_empty() && n != e.name && !n.contains(['/', '\\']) {
                    cmd = Some(Cmd::Deplacer {
                        racine: self.racine.clone(),
                        dir: self.dir.clone(),
                        from: e.path.clone(),
                        to: joindre(&parent(&e.path), &n),
                    });
                }
                fermer = true;
            }
            if fermer {
                self.renommage = None;
            }
        }
        if let Some(e) = self.suppression.clone() {
            let mut fermer = false;
            egui::Window::new("Supprimer ?")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Supprimer {} « {} » ?{}",
                        if e.est_dossier() { "le dossier" } else { "le fichier" },
                        e.name,
                        if e.est_dossier() { "\nTout son contenu part avec." } else { "" }
                    ));
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Supprimer").color(Color32::WHITE)).fill(Color32::from_rgb(150, 40, 40))).clicked() {
                            cmd = Some(Cmd::Supprimer { racine: self.racine.clone(), dir: self.dir.clone(), path: e.path.clone() });
                            fermer = true;
                        }
                        if ui.button("Annuler").clicked() {
                            fermer = true;
                        }
                    });
                });
            if fermer {
                self.suppression = None;
                self.selection = None;
            }
        }
        if let Some(c) = cmd {
            self.envoyer(c);
        }
    }

    // ───── (3) panneaux XUI ─────

    fn panneaux_ui(&mut self, ctx: &egui::Context) {
        let snapshot = self.snapshot.clone();
        let base = self.client.base().to_string();
        let puce = self.glyphes.icone(ctx, "•").unwrap_or_else(|| "-".to_string());
        let mut actions: Vec<(String, String)> = Vec::new();
        let mut ouvrir: Option<String> = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading("Panneaux");
                ui.add(egui::TextEdit::singleline(&mut self.filtre).hint_text("filtrer…").desired_width(180.0));
                if !self.filtre.is_empty() && ui.small_button("×").clicked() {
                    self.filtre.clear();
                }
                if let Some(s) = &snapshot {
                    ui.weak(format!(
                        "instantané {} · {} ploxion(s){}",
                        if s.quand.is_empty() { "?" } else { &s.quand },
                        s.ploxions.len(),
                        if s.docs > 1 { format!(" · {} fenêtres publieuses", s.docs) } else { String::new() }
                    ))
                    .on_hover_text("un document par fenêtre web (courant, courant-ecranN, px-<id>) : fusionnés, le plus récent d'abord");
                }
                if let Some(e) = &self.snapshot_erreur {
                    ui.colored_label(ROUGE, format!("store : {e}"));
                }
            });
            ui.separator();
            match &snapshot {
                None => {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        // (05.12) plus de « Ouvrir le xer web » : le xer web est le labo, et il s'ouvre en natif (◈ Ouvrir le labo, en haut)
                        ui.label(RichText::new("◌ les panneaux des ploxions viendront du labo, en natif ; d'ici là : ◈ Ouvrir le labo, en haut").size(15.0));
                    });
                }
                Some(s) => {
                    let f = self.filtre.trim().to_lowercase();
                    let visibles: Vec<&Ploxion> = s
                        .ploxions
                        .iter()
                        .filter(|p| f.is_empty() || p.name.to_lowercase().contains(&f) || p.id.to_lowercase().contains(&f))
                        .collect();
                    if visibles.is_empty() {
                        ui.weak(if s.ploxions.is_empty() { "l'instantané ne contient aucun ploxion" } else { "rien ne correspond au filtre" });
                    }
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        ui.with_layout(Layout::left_to_right(Align::Min).with_main_wrap(true), |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            for p in &visibles {
                                ui.allocate_ui_with_layout(Vec2::new(LARGEUR_PANNEAU, 0.0), Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(LARGEUR_PANNEAU);
                                    panneau(ui, p, &mut self.glyphes, &puce, &base, &mut actions, &mut ouvrir);
                                });
                            }
                        });
                    });
                }
            }
        });
        for (topic, payload) in actions {
            self.emettre(topic, payload);
        }
        if let Some(u) = ouvrir {
            ouvrir_externe(&u);
        }
    }
}

/// Un panneau xerploxion = un ploxion décrit (XUI) : titre (icône + nom) + ses items p ≤ 3.
fn panneau(
    ui: &mut egui::Ui,
    p: &Ploxion,
    glyphes: &mut Glyphes,
    puce: &str,
    base: &str,
    actions: &mut Vec<(String, String)>,
    ouvrir: &mut Option<String>,
) {
    egui::Frame::group(ui.style()).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(LARGEUR_PANNEAU - 18.0);
        ui.horizontal(|ui| {
            let titre = match glyphes.icone(ui.ctx(), &p.icon) {
                Some(ic) => format!("{ic}  {}", p.name),
                None => p.name.clone(),
            };
            ui.add(egui::Label::new(RichText::new(titre).strong().size(15.0)).truncate()).on_hover_text(&p.id);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("web").on_hover_text("ouvrir en grand (page web du ploxion)").clicked() {
                    *ouvrir = Some(format!("{base}/px/{}/index.html", p.id)); // le cœur : TOUJOURS /px/<id>/index.html (le / seul → 404)
                }
            });
        });
        if p.items.is_empty() {
            ui.weak("(rien à afficher)");
        }
        for (i, it) in p.items.iter().enumerate() {
            ui.push_id(i, |ui| item(ui, it, puce, actions));
        }
    });
}

fn item(ui: &mut egui::Ui, it: &Item, puce: &str, actions: &mut Vec<(String, String)>) {
    let valeur_unite = || {
        let v = it.valeur();
        if it.unit.is_empty() { v } else { format!("{v} {}", it.unit) }
    };
    match it.kind.as_str() {
        "gauge" => {
            let texte = if it.label.is_empty() { valeur_unite() } else { format!("{} · {}", it.label, valeur_unite()) };
            match it.ratio() {
                Some(r) => {
                    ui.add(egui::ProgressBar::new(r).text(texte));
                }
                None => {
                    ui.label(texte);
                }
            }
        }
        "action" => {
            let lbl = it
                .act
                .as_ref()
                .and_then(|a| a.label.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| if it.label.is_empty() { "action".to_string() } else { it.label.clone() });
            let possible = it.act.as_ref().map(|a| !a.port.is_empty()).unwrap_or(false);
            let r = ui.add_enabled(possible, egui::Button::new(lbl));
            if let Some(a) = &it.act {
                if r.on_hover_text(&a.port).clicked() {
                    actions.push((a.port.clone(), a.payload_texte()));
                }
            }
        }
        "list" => {
            if !it.label.is_empty() {
                ui.weak(&it.label);
            }
            for x in it.items.iter().take(5) {
                ui.add(egui::Label::new(format!("{puce} {}", sous_item(x))).truncate());
            }
            if it.items.len() > 5 {
                ui.weak(format!("… +{}", it.items.len() - 5));
            }
            if it.items.is_empty() {
                let v = it.valeur();
                if !v.is_empty() {
                    ui.add(egui::Label::new(v).wrap());
                }
            }
        }
        "text" => {
            if !it.label.is_empty() {
                ui.weak(&it.label);
            }
            ui.add(egui::Label::new(it.valeur()).wrap());
        }
        _ => {
            ui.horizontal(|ui| {
                ui.weak(&it.label);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(valeur_unite()).strong()).truncate());
                });
            });
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.recevoir();
        self.deposer_si_lache(ctx);
        self.hud_ui(ctx);
        self.bandeaux_ui(ctx);
        self.journal_ui(ctx);
        self.fichiers_ui(ctx);
        self.panneaux_ui(ctx);
        self.dialogues_ui(ctx);
        // les bandeaux s'effacent d'eux-mêmes, le survol de dépôt change sans autre entrée : un tic par seconde suffit
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(
            storage,
            "etat",
            &Persist {
                racine: self.racine.clone(),
                dir: self.dir.clone(),
                filtre: self.filtre.clone(),
                onglet: self.onglet.clone(),
                importer_fs: Some(self.importer_fs),
                importer_boxion: Some(self.importer_boxion),
            },
        );
    }
}

/// `--sonde` : pas de fenêtre — le même client que l'UI, une passe, résultat sur stdout. C'est aussi le test
/// de bout en bout depuis le labo (aucun écran ici) contre un xion réel.
fn sonde(args: &Args) {
    let client = Arc::new(Client::new(&args.xion, args.jeton.clone()));
    println!("xion      : {}", client.base());
    match client.sante() {
        Ok(s) => println!(
            "healthz   : status={} mode={} type={} xerion={} ploxions={} commit={} node={} home={}",
            s.status,
            s.mode.as_deref().unwrap_or("-"),
            s.type_.as_deref().unwrap_or("-"),
            s.xerion.as_deref().unwrap_or("-"),
            s.ploxions,
            s.commit,
            s.node_id,
            s.home.as_deref().unwrap_or("-")
        ),
        Err(e) => println!("healthz   : ERREUR {e}"),
    }
    match client.snapshot() {
        Ok(Some(s)) => {
            println!(
                "snapshot  : {} ploxion(s) · quand={} · hud={}",
                s.ploxions.len(),
                if s.quand.is_empty() { "?" } else { &s.quand },
                s.hud.as_ref().map(|h| h.nom.as_str()).unwrap_or("-")
            );
            for p in s.ploxions.iter().take(8) {
                println!("            {} {} ({} item(s))", p.icon, p.name, p.items.len());
            }
        }
        Ok(None) => println!("snapshot  : aucun (collection xui/snapshot vide : les panneaux viendront du labo)"),
        Err(e) => println!("snapshot  : ERREUR {e}"),
    }
    for racine in ["xerion", "nexus", "boxions"] {
        match client.lister(racine, "/") {
            Ok(l) => println!("fichiers  : {racine}:{} → {} entrée(s)", l.dir, l.entries.len()),
            Err(e) => println!("fichiers  : {racine} ERREUR {e}"),
        }
    }
    match client.boxions() {
        Ok(bs) => {
            println!("boxions   : {} déclaré(s)", bs.len());
            for b in &bs {
                println!(
                    "            {} {} · {}{}",
                    b.nom,
                    b.url,
                    b.dernier_import.as_ref().map(|d| format!("dernier import {} · {}", d.quand_lisible(), d.bilan())).unwrap_or_else(|| "jamais importé".to_string()),
                    if b.en_cours { " · EN COURS" } else { "" }
                );
            }
        }
        Err(e) => println!("boxions   : ERREUR {e}"),
    }
    let (tx, rx) = mpsc::channel();
    let c2 = client.clone();
    thread::spawn(move || {
        let r = c2.evenements(
            || {
                let _ = tx.send(Ok(None));
            },
            |ev| {
                let _ = tx.send(Ok(Some(ev)));
            },
        );
        if let Err(e) = r {
            let _ = tx.send(Err(e));
        }
    });
    let fin = Instant::now() + Duration::from_secs(4);
    let mut n = 0usize;
    while let Ok(m) = rx.recv_timeout(fin.saturating_duration_since(Instant::now())) {
        match m {
            Ok(None) => println!("bus       : connecté (/events)"),
            Ok(Some(ev)) => {
                n += 1;
                println!("            #{} {} {} {} {}", ev.seq, ev.kind, ev.from, ev.topic, apercu(&ev.payload, 60));
                if n >= 5 {
                    break;
                }
            }
            Err(e) => {
                println!("bus       : ERREUR {e}");
                break;
            }
        }
    }
    println!("bus       : {n} événement(s) reçu(s) en 4 s");
}

fn main() {
    // (07.12, RS-7 : « aller à l'onglet rice fait crash le jeu ») : une panique s'écrit dans <home>/journal/xer-natif.log (le message, où, la
    // pile), au lieu de disparaître avec la fenêtre
    std::panic::set_hook(Box::new(|info| {
        let pile = std::backtrace::Backtrace::force_capture();
        let ligne = format!("{} · panique : {info}\n{pile}\n", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
        let d = xbench::home().join("journal");
        let _ = std::fs::create_dir_all(&d);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("xer-natif.log")) {
            use std::io::Write;
            let _ = f.write_all(ligne.as_bytes());
        }
        eprintln!("{ligne}");
    }));
    let args = match args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{AIDE}");
            std::process::exit(2);
        }
    };
    // Le mode labo (xb labo) : une autre fenêtre, une autre source (le labo en HTTPS) ; les jetons sortent de l'environnement ici
    if let Some(base) = args.labo.clone().filter(|_| !args.aide) {
        if args.sonde {
            #[cfg(all(windows, not(debug_assertions)))]
            attacher_console();
            labo::sonde(&base, args.dire.as_deref(), &args.pieces);
            return;
        }
        let _ = JOURNAL.set(args.home.clone().or_else(home_par_defaut).map(|h| h.join("journal").join("xer-natif.log")));
        if let Err(e) = labo::lancer(&base, args.glyphes, args.home.clone().or_else(home_par_defaut), args.taille) {
            journal_fichier(&format!("impossible d'ouvrir la fenêtre du labo (OpenGL / pilote graphique ?) : {e}"));
            std::process::exit(1);
        }
        return;
    }
    if args.aide || args.sonde {
        // Release = `windows_subsystem = "windows"` (pas de console derrière la fenêtre) : pour --aide/--sonde on se
        // rattache à la console du parent (cmd/PowerShell) sinon rien ne s'affiche.
        #[cfg(all(windows, not(debug_assertions)))]
        attacher_console();
        if args.aide {
            println!("{AIDE}");
        } else {
            sonde(&args);
        }
        return;
    }
    let _ = JOURNAL.set(args.home.clone().or_else(home_par_defaut).map(|h| h.join("journal").join("xer-natif.log")));
    let titre = format!("Xerboxion (natif) · écran {}", args.ecran);
    // Un exe par écran : un nom d'app (= fichier de persistance : position de fenêtre, racine, dossier, filtre)
    // par écran, sinon les deux fenêtres se restaurent au même endroit avec le même état.
    let app_id = if args.ecran == 1 { "xer-natif".to_string() } else { format!("xer-natif-ecran{}", args.ecran) };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&titre)
            .with_app_id(&app_id)
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([640.0, 420.0]),
        persist_window: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(&app_id, options, Box::new(move |cc| Ok(Box::new(App::new(cc, args))))) {
        journal_fichier(&format!("impossible d'ouvrir la fenêtre (OpenGL / pilote graphique ?) : {e}"));
        std::process::exit(1);
    }
}
