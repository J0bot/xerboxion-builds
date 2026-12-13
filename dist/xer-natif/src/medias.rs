//! ♫ musique et ▶ films, sur le cube de xb labo (07.12.2026). RS-7 : « le ploxion stremio, il faut l'avoir direct : je veux pouvoir voir mes
//! films ; et surtout le ploxion musique : c'est les trucs que j'utilise tout le temps ».
//!
//! musique : les sons téléchargés (jamais YouTube Music : toujours les fichiers) dans <xerboxion>/musique et le dossier Musique du système ;
//!           tes playlists (<Musique>/xerboxion/playlists/*.m3u, celles de xb musique telecharger), chercher, et le LECTEUR NATIF (rodio,
//!           07.12 : « il faut un vrai lecteur natif, pas le lecteur multimédia ») : jouer, pause, suivant, précédent, mélanger, le volume.
//! films   : Stremio, l'appli de ce PC (stremio://), ou sa version web.

use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const EXT: &[&str] = &["mp3", "flac", "m4a", "ogg", "opus", "wav", "aac"];

#[derive(Default)]
struct Etat {
    sons: Vec<PathBuf>,
    lu: bool,
    cherche: String,
    note: String,
    /// les playlists : (nom, ses sons), lues des .m3u
    listes: Vec<(String, Vec<PathBuf>)>,
    /// la playlist choisie (None : tous les sons)
    liste: Option<usize>,
    volume: f32,
}

// ---------- le lecteur natif : un fil qui tient la sortie son et la file ----------

enum Ordre {
    Jouer(Vec<PathBuf>, usize),
    PausePlay,
    Suivant,
    Precedent,
    Volume(f32),
}

#[derive(Default, Clone)]
struct Lecture {
    titre: String,
    pos: f32,
    duree: f32,
    pause: bool,
    i: usize,
    n: usize,
    erreur: String,
}

fn lecture() -> &'static Mutex<Lecture> {
    static L: OnceLock<Mutex<Lecture>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(Lecture::default()))
}

fn lecteur() -> &'static Mutex<std::sync::mpsc::Sender<Ordre>> {
    static T: OnceLock<Mutex<std::sync::mpsc::Sender<Ordre>>> = OnceLock::new();
    T.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Ordre>();
        std::thread::spawn(move || fil_du_lecteur(rx));
        Mutex::new(tx)
    })
}

fn ordre(o: Ordre) {
    if let Ok(t) = lecteur().lock() {
        let _ = t.send(o);
    }
}

/// (11.12, RS-7 « quand ça tourne je veux pouvoir voir ici, avec des animations ») : le son passe par ici ; toutes les 1024 valeurs,
/// son énergie (la racine de la moyenne des carrés, lissée) va au bion fractale, que le lapin du cadre et fractal-fractal lisent
struct Ecoute<S> { s: S, acc: f32, n: u32, lisse: f32 }

impl<S: rodio::Source> Iterator for Ecoute<S> {
    type Item = rodio::Sample;
    fn next(&mut self) -> Option<rodio::Sample> {
        let x = self.s.next()?;
        self.acc += x * x;
        self.n += 1;
        if self.n >= 1024 {
            let e = ((self.acc / self.n as f32).sqrt() * 3.0).min(1.0);
            self.lisse = if e > self.lisse { self.lisse * 0.4 + e * 0.6 } else { self.lisse * 0.85 + e * 0.15 };
            ploxions_natifs::fractale::poser_energie(self.lisse);
            self.acc = 0.0;
            self.n = 0;
        }
        Some(x)
    }
}

impl<S: rodio::Source> rodio::Source for Ecoute<S> {
    fn current_span_len(&self) -> Option<usize> { self.s.current_span_len() }
    fn channels(&self) -> rodio::ChannelCount { self.s.channels() }
    fn sample_rate(&self) -> rodio::SampleRate { self.s.sample_rate() }
    fn total_duration(&self) -> Option<std::time::Duration> { self.s.total_duration() }
    fn try_seek(&mut self, p: std::time::Duration) -> Result<(), rodio::source::SeekError> { self.s.try_seek(p) }
}

/// le son en cours, pour le cadre : (titre, position, durée, en pause) ; rien si rien n'a été lancé
pub fn en_cours() -> Option<(String, f32, f32, bool)> {
    let l = lecture().lock().ok()?;
    (!l.titre.is_empty()).then(|| (l.titre.clone(), l.pos, l.duree, l.pause))
}

/// pause / reprise depuis le cadre
pub fn pause_play() { ordre(Ordre::PausePlay) }

fn titre_de(p: &std::path::Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

fn fil_du_lecteur(rx: std::sync::mpsc::Receiver<Ordre>) {
    use rodio::Source;
    let sortie = match rodio::DeviceSinkBuilder::open_default_sink() {
        Ok(s) => s,
        Err(e) => {
            if let Ok(mut l) = lecture().lock() {
                l.erreur = format!("pas de sortie son : {e}");
            }
            return;
        }
    };
    let joueur = rodio::Player::connect_new(sortie.mixer());
    let mut liste: Vec<PathBuf> = vec![];
    let mut i = 0usize;
    let mut charge = false;
    let charger = |joueur: &rodio::Player, p: &std::path::Path| -> Result<f32, String> {
        let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
        let d = rodio::Decoder::try_from(f).map_err(|e| e.to_string())?;
        let duree = d.total_duration().map(|x| x.as_secs_f32()).unwrap_or(0.0);
        joueur.clear();
        joueur.append(Ecoute { s: d, acc: 0.0, n: 0, lisse: 0.0 });
        joueur.play();
        Ok(duree)
    };
    loop {
        let o = rx.recv_timeout(std::time::Duration::from_millis(250));
        let mut aller: Option<usize> = None;
        match o {
            Ok(Ordre::Jouer(l, k)) => {
                liste = l;
                aller = Some(k);
            }
            Ok(Ordre::PausePlay) => {
                if joueur.is_paused() { joueur.play() } else { joueur.pause() }
            }
            Ok(Ordre::Suivant) => aller = Some(i + 1),
            Ok(Ordre::Precedent) => aller = Some(if joueur.get_pos().as_secs() > 3 { i } else { i.saturating_sub(1) }),
            Ok(Ordre::Volume(v)) => joueur.set_volume(v),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        // la fin d'un son : le suivant
        if aller.is_none() && charge && joueur.empty() && !joueur.is_paused() {
            aller = Some(i + 1);
        }
        if let Some(mut k) = aller {
            charge = false;
            // un fichier illisible est sauté (au plus toute la liste)
            for _ in 0..liste.len() {
                if k >= liste.len() {
                    break;
                }
                match charger(&joueur, &liste[k]) {
                    Ok(d) => {
                        i = k;
                        charge = true;
                        if let Ok(mut l) = lecture().lock() {
                            l.titre = titre_de(&liste[k]);
                            l.duree = d;
                            l.erreur.clear();
                        }
                        break;
                    }
                    Err(e) => {
                        if let Ok(mut l) = lecture().lock() {
                            l.erreur = format!("{} : {e}", titre_de(&liste[k]));
                        }
                        k += 1;
                    }
                }
            }
            if !charge {
                joueur.clear();
                if let Ok(mut l) = lecture().lock() {
                    l.titre.clear();
                }
            }
        }
        if let Ok(mut l) = lecture().lock() {
            l.pos = joueur.get_pos().as_secs_f32();
            l.pause = joueur.is_paused();
            l.i = i;
            l.n = liste.len();
        }
    }
}

fn mmss(s: f32) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Les playlists : chaque .m3u de <Musique>/xerboxion/playlists et de <xerboxion>/musique/playlists.
fn lire_listes() -> Vec<(String, Vec<PathBuf>)> {
    let mut d = vec![xbench::home().join("musique").join("playlists")];
    if let Some(h) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) {
        d.push(h.join("Music").join("xerboxion").join("playlists"));
        d.push(h.join("Musique").join("xerboxion").join("playlists"));
    }
    let mut v: Vec<(String, Vec<PathBuf>)> = vec![];
    for dir in d {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("m3u") || x.eq_ignore_ascii_case("m3u8")).unwrap_or(false) {
                let t = std::fs::read_to_string(&p).unwrap_or_default();
                let base = p.parent().map(|x| x.to_path_buf()).unwrap_or_default();
                let sons: Vec<PathBuf> = t
                    .lines()
                    .map(|l| l.trim().trim_start_matches('\u{feff}'))
                    .filter(|l| !l.is_empty() && !l.starts_with('#'))
                    .map(|l| { let q = PathBuf::from(l); if q.is_absolute() { q } else if base.join(&q).is_file() { base.join(q) } else { base.parent().map(|b| b.join(&q)).unwrap_or(q) } })
                    .filter(|q| q.is_file())
                    .collect();
                let nom = titre_de(&p);
                if !sons.is_empty() && !v.iter().any(|x| x.0 == nom) {
                    v.push((nom, sons));
                }
            }
        }
    }
    v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    v
}

fn etat() -> &'static Mutex<Etat> {
    static E: OnceLock<Mutex<Etat>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(Etat::default()))
}

fn dossiers() -> Vec<PathBuf> {
    let mut v = vec![xbench::home().join("musique")];
    if let Some(h) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) {
        v.push(h.join("Music"));
        v.push(h.join("Musique"));
    }
    v
}

fn parcourir(d: &std::path::Path, v: &mut Vec<PathBuf>, prof: u32) {
    if prof > 6 || v.len() > 20000 {
        return;
    }
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            parcourir(&p, v, prof + 1);
        } else if p.extension().and_then(|x| x.to_str()).map(|x| EXT.contains(&x.to_lowercase().as_str())).unwrap_or(false) {
            v.push(p);
        }
    }
}

/// Ouvre un fichier ou une adresse avec ce que le système a pour ça.
pub fn ouvrir(cible: &str) -> bool {
    let r = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/C", "start", "", cible]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(cible).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(cible).spawn()
    };
    r.is_ok()
}

pub fn musique_ui(ui: &mut egui::Ui) {
    let Ok(mut e) = etat().lock() else { return };
    // (07.12) parcourir des milliers de sons prend des secondes : dans un fil à part, jamais dans le fil de la fenêtre
    static SCAN: Mutex<Option<(Vec<PathBuf>, Vec<(String, Vec<PathBuf>)>)>> = Mutex::new(None);
    if let Some((sons, listes)) = SCAN.lock().ok().and_then(|mut x| x.take()) {
        e.sons = sons;
        e.listes = listes;
    }
    if !e.lu {
        e.lu = true;
        if e.volume == 0.0 {
            e.volume = 0.8;
        }
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            let mut v = vec![];
            for d in dossiers() {
                parcourir(&d, &mut v, 0);
            }
            v.sort();
            v.dedup();
            let l = lire_listes();
            if let Ok(mut x) = SCAN.lock() {
                *x = Some((v, l));
            }
            ctx.request_repaint();
        });
    }
    // le lecteur : ce qui joue, et ses boutons
    let l = lecture().lock().map(|x| x.clone()).unwrap_or_default();
    ui.horizontal(|ui| {
        if ui.button("⏮").on_hover_text("le précédent (ou le début)").clicked() {
            ordre(Ordre::Precedent);
        }
        if ui.button(if l.pause || l.titre.is_empty() { "▶" } else { "⏸" }).clicked() {
            ordre(Ordre::PausePlay);
        }
        if ui.button("⏭").on_hover_text("le suivant").clicked() {
            ordre(Ordre::Suivant);
        }
        let mut v = e.volume;
        if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).on_hover_text("le volume").changed() {
            e.volume = v;
            ordre(Ordre::Volume(v));
        }
        if !l.titre.is_empty() {
            ui.label(RichText::new(format!("♫ {}  {} / {}  ({}/{})", l.titre, mmss(l.pos), mmss(l.duree), l.i + 1, l.n)).strong());
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    });
    if !l.erreur.is_empty() {
        ui.label(RichText::new(format!("✗ {}", l.erreur)).small());
    }
    // les playlists
    let mut choisie = e.liste;
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(choisie.is_none(), format!("♫ tous ({})", e.sons.len())).clicked() {
            choisie = None;
        }
        for (k, (nom, sons)) in e.listes.iter().enumerate() {
            if ui.selectable_label(choisie == Some(k), format!("▤ {nom} ({})", sons.len())).clicked() {
                choisie = Some(k);
            }
        }
    });
    e.liste = choisie;
    manquants_ui(ui);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut e.cherche).hint_text("chercher un son, un artiste").desired_width(260.0));
        if ui.small_button("↻").on_hover_text("relire les dossiers et les playlists").clicked() {
            e.lu = false;
        }
    });
    let q = e.cherche.to_lowercase();
    let source: Vec<PathBuf> = match e.liste.and_then(|k| e.listes.get(k)) {
        Some((_, s)) => s.clone(),
        None => e.sons.clone(),
    };
    let liste: Vec<PathBuf> = source.into_iter().filter(|p| q.is_empty() || p.to_string_lossy().to_lowercase().contains(&q)).collect();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} sons", liste.len())).small().weak());
        if !liste.is_empty() && ui.button("▶ tout").clicked() {
            ordre(Ordre::Jouer(liste.clone(), 0));
        }
        if liste.len() > 1 && ui.button("⤮ mélanger").clicked() {
            let mut m = liste.clone();
            // mélange sans dépendance : un générateur simple, graine = l'heure
            let mut g = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1;
            for k in (1..m.len()).rev() {
                g ^= g << 13;
                g ^= g >> 7;
                g ^= g << 17;
                m.swap(k, (g % (k as u64 + 1)) as usize);
            }
            ordre(Ordre::Jouer(m, 0));
        }
    });
    if e.sons.is_empty() {
        ui.label(RichText::new(format!("aucun son ici : xb musique telecharger <playlist>, ou pose tes fichiers dans {}", xbench::home().join("musique").display())).small());
    }
    let mut jouer = None;
    egui::ScrollArea::vertical().id_salt("sons").max_height(300.0).show(ui, |ui| {
        for (k, p) in liste.iter().enumerate().take(2000) {
            let nom = titre_de(p);
            let actif = nom == l.titre;
            if ui.selectable_label(actif, format!("♫ {nom}")).clicked() {
                jouer = Some(k);
            }
        }
    });
    if let Some(k) = jouer {
        // la liste affichée devient la file : le son cliqué, puis la suite
        ordre(Ordre::Jouer(liste.clone(), k));
        ordre(Ordre::Volume(e.volume));
    }
    if !e.note.is_empty() {
        ui.label(RichText::new(&e.note).small());
    }
}

pub fn films_ui(ui: &mut egui::Ui, base: &str) {
    ui.label(RichText::new("tes films et tes séries, par Stremio").small().weak());
    ui.horizontal(|ui| {
        if ui.button("◇ le ploxion stremio").on_hover_text("le ploxion du labo").clicked() {
            ouvrir(&format!("{base}/px/stremio"));
        }
        if ui.button("▶ ouvrir Stremio").on_hover_text("l'appli Stremio de ce PC").clicked() && !ouvrir("stremio:///") {
            ouvrir("https://web.stremio.com/");
        }
        if ui.button("◇ Stremio web").clicked() {
            ouvrir("https://web.stremio.com/");
        }
    });
}

/// ⬡ xerbots : les xions et xerbots autour (ceux qui disent bonjour sur le réseau, UDP 8731), écoutés en fond.
pub fn xerbots_ui(ui: &mut egui::Ui) {
    static VUS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    static ECOUTE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering;
    if !ECOUTE.swap(true, Ordering::Relaxed) {
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:8731") else { return };
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(1)));
            let mut b = [0u8; 2048];
            loop {
                if let Ok((n, de)) = s.recv_from(&mut b) {
                    let t = String::from_utf8_lossy(&b[..n]).to_string();
                    // (12.12, RS-7 : « quelqu'un a envoyé du texte sur mon écran pendant que j'utilisais xb labo » ; « tous les trucs qui
                    // sont pas de xb, c'est dans le pot ») : avant, n'importe quel appareil du Wi-Fi faisait afficher ici le texte de son
                    // choix (son « nom »). Seul un bonjour de xion passe (un JSON, un nom d'appareil, d'ici ou du VPN) ; le reste est noté
                    // dans le pot (tsoins/pot-<machine>.jsonl) et ne s'affiche jamais.
                    if !bonjour_de_xion(&t, de.ip()) { au_pot(de.ip(), 8731, &b[..n]); continue; }
                    // (11.12, RS-7 « ça bouge constamment, j'arrive pas à cliquer ») : mis à jour sur place, jamais renvoyé à la fin
                    if let Ok(mut v) = VUS.lock() {
                        let ip = de.ip().to_string();
                        match v.iter_mut().find(|x| x.0 == ip) { Some(x) => x.1 = t, None => v.push((ip, t)) }
                    }
                    ctx.request_repaint();
                }
            }
        });
    }
    let mut v = VUS.lock().map(|v| v.clone()).unwrap_or_default();
    // l'ordre fixe, en arbre : ici d'abord, puis les machines xb, puis les xions (ESP) ; chacun par son nom
    let ici = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default().to_lowercase();
    let rang = |t: &str| -> (u8, String) { let j: serde_json::Value = serde_json::from_str(t).unwrap_or_default(); let n = j["nom"].as_str().unwrap_or("").to_lowercase(); (if n == ici { 0 } else if j["type"] == "xb" { 1 } else { 2 }, n) };
    v.sort_by(|a, b| rang(&a.1).cmp(&rang(&b.1)));
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("◈ le réseau · {} autour de toi", v.len())).small().weak());
        // (11.12) flasher d'ici : xb xerbot flasher dans une console qu'on voit (la carte branchée en USB)
        if ui.small_button("⚡ flasher une carte").on_hover_text("xb xerbot flasher : la carte branchée en USB reçoit le xion (une console s'ouvre)").clicked() { console(&["xerbot", "flasher"]); }
        if ui.small_button("⚡ … pour Rosa").on_hover_text("xb rosa flasher : la carte devient un élément de Rosa").clicked() { console(&["rosa", "flasher"]); }
    });
    if v.is_empty() {
        ui.label(RichText::new("aucun pour l'instant : un xion dit bonjour toutes les 5 s (xb xerbot flasher, xb xerbot wifi)").small());
    }
    let mut groupe = 9u8;
    for (ip, t) in v {
        let j: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
        let g = rang(&t).0;
        if g != groupe { groupe = g; ui.label(RichText::new(match g { 0 => "├ ici", 1 => "├ les machines xb", _ => "└ les xions (ESP)" }).small().color(egui::Color32::from_rgb(155, 107, 255))); }
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            if ui.small_button("⧉").on_hover_text("ouvrir dans sa fenêtre : ses infos, son écran").clicked() { if let Ok(mut f) = FENETRES.lock() { if !f.contains(&ip) { f.push(ip.clone()); } } }
            ui.label(RichText::new(format!("⬡ {}", j["nom"].as_str().unwrap_or("?"))).strong());
            ui.label(RichText::new(format!("{ip} · {} · π {} · {} s", j["puce"].as_str().unwrap_or(""), j["cubionlink"]["pi_depth"], j["uptime"])).small().weak());
            // un xion ESP a sa page (HTTP) ; une machine xb n'en a pas : son état est ici, et ses consoles dans tmux
            if j["type"] != "xb" {
                if ui.small_button("◇ ouvrir").clicked() {
                    ouvrir(&format!("http://{ip}/"));
                }
            } else {
                let t = j["tmux"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                ui.label(RichText::new(format!("{} {}", j["role"].as_str().unwrap_or(""), if t.is_empty() { String::new() } else { format!("⧉ {t}") })).small());
            }
        });
        // (11.12) le maillage : les voisins ESP-NOW de ce xion
        for n in j["voisins"].as_array().cloned().unwrap_or_default() {
            ui.horizontal(|ui| { ui.add_space(34.0); ui.label(RichText::new(format!("└ ⇄ {} (π {})", n["mac"].as_str().unwrap_or("?"), n["pi_depth"])).small().weak()); });
        }
        // (09.12) ◈ rosa : si la machine fait tourner « rosa serveur » (:8766), son écran en miroir, ses capteurs, et la piloter
        if j["type"] == "xb" {
            egui::CollapsingHeader::new(RichText::new("◈ rosa : l'écran, les capteurs, piloter").small()).id_salt(format!("rosa-{ip}")).show(ui, |ui| rosa_ui(ui, &ip));
        }
    }
}

/// (11.12) les appareils ouverts dans leur fenêtre (⧉) : leurs IP
static FENETRES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// à chaque image : la fenêtre de chaque appareil ouvert (ses infos, l'écran et les capteurs de Rosa s'il la fait tourner)
pub fn fenetres_xerbots(ctx: &egui::Context) {
    let ips = FENETRES.lock().map(|f| f.clone()).unwrap_or_default();
    for ip in ips {
        let mut ouvert = true;
        egui::Window::new(format!("⬡ {ip}")).id(egui::Id::new(("xerbot-fenetre", ip.clone()))).open(&mut ouvert).default_size([560.0, 420.0]).show(ctx, |ui| {
            ui.horizontal(|ui| { if ui.small_button("◇ sa page").clicked() { ouvrir(&format!("http://{ip}/")); } });
            egui::CollapsingHeader::new(RichText::new("◈ rosa : l'écran, les capteurs, piloter").small()).id_salt(format!("rosa-f-{ip}")).default_open(true).show(ui, |ui| rosa_ui(ui, &ip));
        });
        if !ouvert { if let Ok(mut f) = FENETRES.lock() { f.retain(|x| x != &ip); } }
    }
}

/// xb <args> dans une console qu'on voit (Windows : une nouvelle fenêtre de commande)
pub fn console(args: &[&str]) {
    #[cfg(windows)] { let mut c = std::process::Command::new("cmd"); c.args(["/c", "start", "xb console", "cmd", "/k", "xb"]).args(args);   /* le titre de start entre guillemets : « xb console » (l'espace les fait mettre) */ let _ = c.spawn(); }
    #[cfg(not(windows))] { let _ = std::process::Command::new("xb").args(args).spawn(); }
}

// ---------- ◈ rosa (09.12.2026) : RS-7 « voir ce que le xerbot voit et pouvoir écrire dessus ; ses capteurs, ses servos, ses moteurs » ----------
#[derive(Default, Clone)]
struct RosaVue { etat: serde_json::Value, age: Option<std::time::Instant>, code: String, texte: String, voie: u8, angle: f32, note: String }
fn rosa_etats() -> &'static Mutex<std::collections::HashMap<String, RosaVue>> {
    static M: std::sync::OnceLock<Mutex<std::collections::HashMap<String, RosaVue>>> = std::sync::OnceLock::new();
    M.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}
fn rosa_ecouter(ip: &str, ctx: egui::Context) {
    static SUIVIS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    if let Ok(mut s) = SUIVIS.lock() { if s.contains(&ip.to_string()) { return; } s.push(ip.to_string()); }
    let ip = ip.to_string();
    std::thread::spawn(move || loop {
        let r = ureq::get(&format!("http://{ip}:8766/etat")).timeout(std::time::Duration::from_millis(1500)).call().ok().and_then(|r| r.into_string().ok()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        if let Some(v) = r { if let Ok(mut m) = rosa_etats().lock() { let e = m.entry(ip.clone()).or_default(); e.etat = v; e.age = Some(std::time::Instant::now()); } ctx.request_repaint(); }
        std::thread::sleep(std::time::Duration::from_millis(if ctx.input(|i| i.focused) { 400 } else { 2000 }));
    });
}
fn rosa_poster(ip: &str, chemin: &str, code: &str, corps: &str) -> String {
    match ureq::post(&format!("http://{ip}:8766{chemin}")).set("X-Rosa-Code", code).timeout(std::time::Duration::from_secs(3)).send_string(corps) {
        Ok(_) => "✓".into(),
        Err(ureq::Error::Status(403, _)) => "✗ le code : celui affiché sur l'écran du xerbot (rosa serveur)".into(),
        Err(e) => format!("✗ {e}"),
    }
}
fn rosa_ui(ui: &mut egui::Ui, ip: &str) {
    rosa_ecouter(ip, ui.ctx().clone());
    let mut v = rosa_etats().lock().ok().and_then(|m| m.get(ip).cloned()).unwrap_or_default();
    let frais = v.age.map(|a| a.elapsed().as_secs() < 5).unwrap_or(false);
    if !frais {
        ui.label(RichText::new("◌ rosa ne répond pas sur :8766 : sur le xerbot, « xb rosa serveur »").small().weak());
        return;
    }
    let e = v.etat.clone();
    ui.label(RichText::new(format!("{} · allumé {} · cpu {} °C · mém {}/{} Mo · carte {} Mo libres / {}", e["nom"].as_str().unwrap_or("?"), e["allume"].as_str().unwrap_or(""),
        e["cpu"].as_f64().map(|c| format!("{c:.0}")).unwrap_or("?".into()), e["mem"][0], e["mem"][1], e["carte"][0], e["carte"][1])).small());
    ui.horizontal(|ui| {
        // l'écran, en miroir (128 × 64, ×3)
        if let Some(h) = e["ecran"]["tampon"].as_str() {
            let b: Vec<u8> = (0..h.len() / 2).filter_map(|k| u8::from_str_radix(&h[2 * k..2 * k + 2], 16).ok()).collect();
            let s = 3.0;
            let (r, _) = ui.allocate_exact_size(egui::vec2(128.0 * s + 4.0, 64.0 * s + 4.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 2.0, egui::Color32::BLACK);
            p.rect_stroke(r, 2.0, egui::Stroke::new(1.0, egui::Color32::from_gray(70)));
            for (k, octet) in b.iter().enumerate().take(1024) {
                if *octet == 0 { continue; }
                let (page, x) = (k / 128, k % 128);
                for bit in 0..8 { if octet & (1 << bit) != 0 {
                    let y = page * 8 + bit;
                    p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(2.0 + x as f32 * s, 2.0 + y as f32 * s), egui::vec2(s, s)), 0.0, egui::Color32::from_rgb(220, 235, 255));
                } }
            }
        } else {
            ui.label(RichText::new("pas d'écran I2C sur ce xerbot").small().weak());
        }
        ui.vertical(|ui| {
            if let Some(a) = e["tof"].as_array() { for t in a { ui.label(RichText::new(format!("◎ ToF {} : {}", t["ou"].as_str().unwrap_or(""), t["mm"].as_i64().map(|d| format!("{d} mm")).unwrap_or("·".into()))).monospace()); } }
            if let Some(a) = e["imu"].as_array() { for m in a { ui.label(RichText::new(format!("⊕ IMU {} {} : roulis {:+.1}° tangage {:+.1}° · gyro {} {} {}", m["ou"].as_str().unwrap_or(""), m["adr"].as_str().unwrap_or(""),
                m["roulis"].as_f64().unwrap_or(0.0), m["tangage"].as_f64().unwrap_or(0.0), m["gyro"][0], m["gyro"][1], m["gyro"][2])).monospace()); } }
            if let Some(a) = e["env"].as_array() { for x in a { ui.label(RichText::new(format!("◇ {} {} : {} °C{}{}", x["nom"].as_str().unwrap_or(""), x["ou"].as_str().unwrap_or(""), x["temp"],
                x.get("hum").map(|h| format!(" · {h} %HR")).unwrap_or_default(), x.get("hpa").map(|h| format!(" · {h} hPa")).unwrap_or_default())).monospace()); } }
            if let Some(a) = e["servos"].as_array() { if !a.is_empty() { ui.label(RichText::new(format!("⌁ servos : {}", a.iter().map(|s| format!("{}→{}°", s["voie"], s["angle"])).collect::<Vec<_>>().join("  "))).monospace()); } }
            if e["secousses"].as_u64().unwrap_or(0) > 0 { ui.label(RichText::new(format!("✸ secoué {} fois", e["secousses"])).monospace()); }
            if e["derive"].as_bool().unwrap_or(false) { ui.label(RichText::new("△ les deux gyroscopes ne disent pas la même chose : l'un dérive").small()); }
            ui.label(RichText::new(format!("bus : {}", e["bus"].as_array().map(|a| a.iter().map(|x| format!("{} {}", x["ou"].as_str().unwrap_or(""), x["adr"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(" · ")).unwrap_or_default())).small().weak());
        });
    });
    // écrire, piloter (le code est celui de l'écran du xerbot)
    ui.horizontal(|ui| {
        ui.label("code");
        ui.add(egui::TextEdit::singleline(&mut v.code).desired_width(70.0).password(true));
        ui.add(egui::TextEdit::singleline(&mut v.texte).desired_width(220.0).hint_text("écrire sur l'écran (| = ligne)"));
        if ui.button("✎ écrire").on_hover_text("le texte reste 30 s sur l'écran du xerbot").clicked() { v.note = rosa_poster(ip, "/ecran", &v.code, &v.texte); }
    });
    ui.horizontal(|ui| {
        ui.label("servo");
        ui.add(egui::DragValue::new(&mut v.voie).range(0..=15).prefix("voie "));
        let r = ui.add(egui::Slider::new(&mut v.angle, 0.0..=180.0).suffix("°"));
        if r.drag_stopped() || ui.button("⌁ envoyer").clicked() { v.note = rosa_poster(ip, &format!("/servo?voie={}&angle={:.0}", v.voie, v.angle), &v.code, ""); }
    });
    // son visage (les « designs » du 5 novembre 2020 : la bouche = sa voix, les yeux = l'émotion)
    ui.horizontal_wrapped(|ui| {
        ui.label("visage");
        for em in ["gentil", "x", "perdu", "nrv", "serieux", "ennui", "choc", "ok", "curieux", "doigt"] {
            if ui.small_button(em).clicked() { v.note = rosa_poster(ip, &format!("/visage?e={em}"), &v.code, ""); }
        }
    });
    ui.label(RichText::new("◇ les moteurs (TB6612) : bientôt (les GPIO en Rust)").small().weak());
    if !v.note.is_empty() { ui.label(RichText::new(&v.note).small()); }
    if let Ok(mut m) = rosa_etats().lock() { if let Some(x) = m.get_mut(ip) { x.code = v.code; x.texte = v.texte; x.voie = v.voie; x.angle = v.angle; x.note = v.note; } }
}


/// (11.12.2026, RS-7 « j'ai pas toute ma musique dans xb labo : des playlists où il manque des sons ; je dois pouvoir changer le lien du son
/// dans xb labo ») : les sons de tes playlists du labo sans fichier ici (xb musique manque --json), et pour chacun un champ : le nouveau lien
/// YouTube, ✓ l'envoie au labo et retélécharge (xb musique lien <id> <lien>)
struct Manquant { id: i64, titre: String, playlist: String, lien: String, saisi: String, envoye: bool }
static MANQUANTS: std::sync::Mutex<(bool, Option<Result<Vec<Manquant>, String>>)> = std::sync::Mutex::new((false, None));

fn xb_exe() -> PathBuf { let x = if cfg!(windows) { "xb.exe" } else { "xb" }; let b = xbench::home().join("bin").join(x); if b.is_file() { b } else { PathBuf::from(x) } }

fn manquants_ui(ui: &mut egui::Ui) {
    let mut g = match MANQUANTS.lock() { Ok(g) => g, Err(_) => return };
    let (charge, ref mut r) = *g;
    let _ = charge;
    egui::CollapsingHeader::new("◌ les sons manquants (les playlists du labo)").id_salt("musique-manquants").show(ui, |ui| {
        if ui.small_button(if r.is_some() { "↻ revérifier" } else { "◌ vérifier" }).on_hover_text("xb musique manque : les sons de tes playlists sans fichier ici").clicked() {
            *r = None;
            std::thread::spawn(|| {
                let o = std::process::Command::new(xb_exe()).args(["musique", "manque", "--json"]).output();
                let res = match o {
                    Ok(o) => serde_json::from_slice::<serde_json::Value>(&o.stdout).map_err(|e| format!("{e}")).map(|j| j["manquent"].as_array().cloned().unwrap_or_default().iter().map(|m| Manquant {
                        id: m["id"].as_i64().unwrap_or(0), titre: format!("{} · {}", m["titre"].as_str().unwrap_or(""), m["artistes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()),
                        playlist: m["playlist"].as_str().unwrap_or("").into(), lien: m["lien"].as_str().unwrap_or("").into(), saisi: String::new(), envoye: false }).collect()),
                    Err(e) => Err(format!("xb : {e}")),
                };
                if let Ok(mut g) = MANQUANTS.lock() { g.1 = Some(res); }
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        match r {
            None => { ui.label(RichText::new("◌ ◌ vérifier : la liste vient du labo (quelques secondes)").small()); ui.ctx().request_repaint_after(std::time::Duration::from_millis(500)); }
            Some(Err(e)) => { ui.label(RichText::new(format!("✗ {e}")).small()); }
            Some(Ok(v)) if v.is_empty() => { ui.label(RichText::new("✓ tous tes sons sont ici").small()); }
            Some(Ok(v)) => {
                ui.label(RichText::new(format!("{} sons sans fichier ici : colle un lien YouTube juste, ✓ l'envoie et retélécharge", v.len())).small());
                egui::ScrollArea::vertical().id_salt("musique-manquants-liste").max_height(260.0).show(ui, |ui| {
                    for m in v.iter_mut() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&m.titre).strong());
                            ui.label(RichText::new(&m.playlist).small().color(egui::Color32::GRAY));
                        });
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut m.saisi).hint_text(if m.lien.is_empty() { "pas de lien : colle-le ici" } else { m.lien.as_str() }).desired_width(320.0));
                            let pret = !m.saisi.trim().is_empty() && !m.envoye;
                            if ui.add_enabled(pret, egui::Button::new(if m.envoye { "✓ envoyé" } else { "✓ lien" })).on_hover_text("xb musique lien : le nouveau lien au labo, puis le téléchargement").clicked() {
                                let (id, l) = (m.id.to_string(), m.saisi.trim().to_string());
                                let _ = std::process::Command::new(xb_exe()).args(["musique", "lien", &id, &l]).spawn();
                                m.envoye = true;
                            }
                        });
                    }
                });
            }
        }
    });
}

/// (12.12) un vrai bonjour de xion : un JSON dont le nom (et le rôle, les consoles) ressemblent à des noms d'appareils, venu du réseau local
/// ou du VPN du xion. Une phrase, un lien, du code : refusé.
pub fn bonjour_de_xion(t: &str, de: std::net::IpAddr) -> bool {
    let local = match de { std::net::IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(), std::net::IpAddr::V6(a) => a.is_loopback() || (a.segments()[0] & 0xfe00) == 0xfc00 || (a.segments()[0] & 0xffc0) == 0xfe80 };
    let mot = |s: &str, max: usize| !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '(' | ')' | ' ')) && !s.contains("  ");
    let Ok(j) = serde_json::from_str::<serde_json::Value>(t) else { return false };
    let Some(nom) = j["nom"].as_str() else { return false };
    local && mot(nom, 40) && nom.split(' ').count() <= 3
        && j["role"].as_str().map(|r| r.is_empty() || mot(r, 24)).unwrap_or(true)
        && j["tmux"].as_array().map(|a| a.iter().all(|x| x.as_str().map(|s| mot(s, 32)).unwrap_or(false))).unwrap_or(true)
}

/// une visite qui n'est pas de xb : notée dans le pot, comme xb pot (même tsoin)
fn au_pot(de: std::net::IpAddr, port: u16, recu: &[u8]) {
    let Some(h) = std::env::var_os("XERBOXION_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join("xerboxion"))) else { return };
    let machine = std::env::var("COMPUTERNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into());
    let lisible: String = recu.iter().take(160).map(|&c| if (0x20..0x7f).contains(&c) { (c as char).to_string() } else if c >= 0x80 { "·".into() } else { format!("\\x{c:02x}") }).collect();
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let v = serde_json::json!({ "t": t, "quoi": "pot", "machine": machine, "de": de.to_string(), "port": port, "par": "xb labo", "recu": lisible, "texte": String::from_utf8_lossy(recu).chars().take(200).collect::<String>() });
    let d = h.join("tsoins"); let _ = std::fs::create_dir_all(&d);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join(format!("pot-{machine}.jsonl"))) {
        let _ = std::io::Write::write_all(&mut f, format!("{v}\n").as_bytes());
    }
}

#[cfg(test)]
mod tests_pot {
    #[test]
    fn seul_un_bonjour_de_xion_s_affiche() {
        let ici: std::net::IpAddr = "192.168.1.30".parse().unwrap();
        assert!(super::bonjour_de_xion(r#"{"nom":"xion-2","type":"xb","role":"xion","tmux":["xion","xerb"],"uptime":40}"#, ici));
        assert!(super::bonjour_de_xion(r#"{"nom":"RINCAX04 (WSL)","type":"xb"}"#, ici));
        assert!(!super::bonjour_de_xion(r#"{"nom":"c'est vrai que t'es un peu fou toi"}"#, ici), "une phrase : au pot");
        assert!(!super::bonjour_de_xion("c'est vrai que t'es un peu fou toi", ici), "du texte brut : au pot");
        assert!(!super::bonjour_de_xion(r#"{"nom":"xion-2","role":"ouvre http://x.y/z"}"#, ici), "un rôle louche : au pot");
        assert!(!super::bonjour_de_xion(r#"{"nom":"xion-2"}"#, "8.8.8.8".parse().unwrap()), "d'Internet : au pot");
    }
}
