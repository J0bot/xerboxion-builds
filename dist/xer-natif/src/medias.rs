//! ♫ musique et ▶ films, sur le cube de xb labo (07.12.2026). RS-7 : « le ploxion stremio, il faut l'avoir direct : je veux pouvoir voir mes
//! films ; et surtout le ploxion musique : c'est les trucs que j'utilise tout le temps ».
//!
//! musique : les sons téléchargés (jamais YouTube Music : toujours les fichiers) dans <xerboxion>/musique et le dossier Musique du système ;
//!           chercher, jouer un son ou tout (une liste .m3u) avec le lecteur du système. Le lecteur natif en Rust (rodio) est la suite.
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
    if !e.lu {
        e.lu = true;
        let mut v = vec![];
        for d in dossiers() {
            parcourir(&d, &mut v, 0);
        }
        v.sort();
        v.dedup();
        e.sons = v;
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut e.cherche).hint_text("chercher un son, un artiste").desired_width(260.0));
        if ui.small_button("↻").on_hover_text("relire les dossiers").clicked() {
            e.lu = false;
        }
    });
    let q = e.cherche.to_lowercase();
    let liste: Vec<PathBuf> = e.sons.iter().filter(|p| q.is_empty() || p.to_string_lossy().to_lowercase().contains(&q)).cloned().collect();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} sons", liste.len())).small().weak());
        if !liste.is_empty() && ui.button("▶ tout").clicked() {
            let m3u = xbench::home().join("etat").join("musique.m3u");
            let _ = std::fs::create_dir_all(m3u.parent().unwrap());
            let t: String = std::iter::once("#EXTM3U".to_string()).chain(liste.iter().map(|p| p.display().to_string())).collect::<Vec<_>>().join("\n");
            e.note = if std::fs::write(&m3u, t).is_ok() && ouvrir(&m3u.display().to_string()) { format!("▶ {} sons", liste.len()) } else { "✗ le lecteur ne s'ouvre pas".into() };
        }
    });
    if e.sons.is_empty() {
        ui.label(RichText::new(format!("aucun son ici : pose tes fichiers dans {}", xbench::home().join("musique").display())).small());
    }
    let mut jouer = None;
    egui::ScrollArea::vertical().id_salt("sons").max_height(300.0).show(ui, |ui| {
        for p in liste.iter().take(400) {
            let nom = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if ui.selectable_label(false, format!("♫ {nom}")).clicked() {
                jouer = Some(p.clone());
            }
        }
    });
    if let Some(p) = jouer {
        e.note = if ouvrir(&p.display().to_string()) { format!("▶ {}", p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()) } else { "✗ le lecteur ne s'ouvre pas".into() };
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
                    if let Ok(mut v) = VUS.lock() {
                        let ip = de.ip().to_string();
                        v.retain(|x| x.0 != ip);
                        v.push((ip, t));
                    }
                    ctx.request_repaint();
                }
            }
        });
    }
    let v = VUS.lock().map(|v| v.clone()).unwrap_or_default();
    ui.label(RichText::new(format!("{} autour de toi (le même réseau)", v.len())).small().weak());
    if v.is_empty() {
        ui.label(RichText::new("aucun pour l'instant : un xion dit bonjour toutes les 5 s (xb xerbot flasher, xb xerbot wifi)").small());
    }
    for (ip, t) in v {
        let j: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
        ui.horizontal(|ui| {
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
    }
}
