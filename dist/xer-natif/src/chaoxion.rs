//! ⌬ le chaoxion, un vrai explorateur (08.12.2026). RS-7 : « l'onglet chaoxion du xerboxion, pour drag and drop des trucs du chaoxion ou
//! vers le chaoxion, un vrai filesystem ».
//! On navigue dans la copie locale (<xerboxion>/chaoxion, tenue à jour par xb chaoxion repliquer) : les dossiers, les fichiers, leur taille.
//! Glisser des fichiers sur la fenêtre quand cet onglet est ouvert : ils partent dans le dossier affiché (xb chaoxion deposer --dans).
//! Un fichier se double-clique : il s'ouvre avec son app ; « ⌂ dans l'explorateur » montre le dossier, d'où on glisse vers n'importe où.
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

#[derive(Default)]
struct Etat {
    ici: String,          // le dossier affiché, relatif au chaoxion (« xion/2.0 »)
    sortie: String,       // ce que xb a dit (synchro, dépôt)
    en_cours: bool,
}

static ETAT: OnceLock<Arc<Mutex<Etat>>> = OnceLock::new();
fn etat() -> Arc<Mutex<Etat>> { ETAT.get_or_init(|| Arc::new(Mutex::new(Etat::default()))).clone() }

fn racine() -> PathBuf { xbench::home().join("chaoxion") }

fn taille(n: u64) -> String {
    if n >= 1 << 30 { format!("{:.1} Go", n as f64 / 1073741824.0) } else if n >= 1 << 20 { format!("{:.1} Mo", n as f64 / 1048576.0) } else if n >= 1024 { format!("{} Ko", n / 1024) } else { format!("{n} o") }
}

/// Lance xb (dans un fil) et range sa sortie ; à la fin, on relit le dossier (la liste est lue à chaque image : rien à rafraîchir).
fn xb(args: Vec<String>, ctx: &egui::Context) {
    let c = etat();
    if let Ok(mut e) = c.lock() {
        if e.en_cours { return; }
        e.en_cours = true;
        e.sortie = format!("$ xb {}\n", args.join(" "));
    }
    let ctx2 = ctx.clone();
    thread::spawn(move || {
        let o = crate::labo::xb_cmd_pub().args(&args).env("NO_COLOR", "1").output();
        let t = o.map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or_else(|e| e.to_string());
        let propre: String = t.replace('\r', "\n").chars().filter(|c| *c != '\u{1b}').collect::<String>().replace("[K", "");
        if let Ok(mut e) = c.lock() { e.sortie.push_str(&propre); e.en_cours = false; }
        ctx2.request_repaint();
    });
}

pub fn ui(ui: &mut egui::Ui, ctx: &egui::Context) {
    let c = etat();
    let (ici, en_cours, sortie) = { let e = c.lock().unwrap(); (e.ici.clone(), e.en_cours, e.sortie.clone()) };
    let dossier = racine().join(&ici);

    // les fichiers lâchés sur la fenêtre : vers le dossier affiché
    let laches: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    if !laches.is_empty() {
        let mut a = vec!["chaoxion".to_string(), "deposer".to_string()];
        a.extend(laches.iter().map(|p| p.to_string_lossy().to_string()));
        if !ici.is_empty() { a.push("--dans".into()); a.push(ici.clone()); }
        xb(a, ctx);
    }
    let survol = ctx.input(|i| !i.raw.hovered_files.is_empty());

    // le chemin : chaque morceau se clique
    ui.horizontal_wrapped(|ui| {
        if ui.link(RichText::new("⌬ chaoxion").strong()).clicked() { c.lock().unwrap().ici.clear(); }
        let mut acc = String::new();
        for m in ici.split('/').filter(|s| !s.is_empty()) {
            ui.label("›");
            if !acc.is_empty() { acc.push('/'); }
            acc.push_str(m);
            let cible = acc.clone();
            if ui.link(m).clicked() { c.lock().unwrap().ici = cible; }
        }
    });
    ui.horizontal(|ui| {
        if ui.add_enabled(!ici.is_empty(), egui::Button::new("↑")).on_hover_text("le dossier parent").clicked() {
            let mut e = c.lock().unwrap();
            e.ici = e.ici.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default();
        }
        if ui.add_enabled(!en_cours, egui::Button::new("↻ synchro")).on_hover_text("xb chaoxion repliquer : ce dossier, du labo vers ici").clicked() {
            let mut a = vec!["chaoxion".to_string(), "repliquer".to_string()];
            if !ici.is_empty() { a.push(ici.clone()); }
            xb(a, ctx);
        }
        if ui.button("⌂ dans l'explorateur").on_hover_text("le dossier dans l'explorateur : de là, glisse vers n'importe où").clicked() {
            let _ = std::fs::create_dir_all(&dossier);
            crate::medias::ouvrir(&dossier.to_string_lossy());
        }
        if en_cours { ui.label(RichText::new("◐ …").weak()); }
    });

    // la zone de dépôt
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
    let coul = if survol { egui::Color32::from_rgb(232, 118, 58) } else { egui::Color32::from_gray(90) };
    ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(if survol { 2.0 } else { 1.0 }, coul));
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, if survol { format!("lâche : vers chaoxion/{ici}") } else { format!("◇ glisse des fichiers ici : ils partent dans chaoxion/{ici}") }, egui::FontId::proportional(13.0), coul);

    // les dossiers d'abord, puis les fichiers
    let mut dossiers: Vec<String> = vec![];
    let mut fichiers: Vec<(String, u64)> = vec![];
    if let Ok(rd) = std::fs::read_dir(&dossier) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with('.') { continue; }
            match e.metadata() {
                Ok(m) if m.is_dir() => dossiers.push(n),
                Ok(m) => fichiers.push((n, m.len())),
                Err(_) => {}
            }
        }
    }
    dossiers.sort_by_key(|s| s.to_lowercase());
    fichiers.sort_by_key(|s| s.0.to_lowercase());
    egui::ScrollArea::vertical().id_salt("chaoxion-liste").max_height(420.0).show(ui, |ui| {
        if dossiers.is_empty() && fichiers.is_empty() {
            ui.label(RichText::new("◌ rien ici dans la copie locale : ↻ synchro").weak());
        }
        for d in &dossiers {
            if ui.selectable_label(false, format!("▸ {d}")).double_clicked() || ui.ctx().input(|_| false) {
                let mut e = c.lock().unwrap();
                e.ici = if e.ici.is_empty() { d.clone() } else { format!("{}/{d}", e.ici) };
            }
        }
        for (f, t) in &fichiers {
            ui.horizontal(|ui| {
                let rep = ui.selectable_label(false, format!("▫ {f}"));
                if rep.double_clicked() { crate::medias::ouvrir(&dossier.join(f).to_string_lossy()); }
                rep.on_hover_text("double-clic : l'ouvrir");
                ui.label(RichText::new(taille(*t)).weak().size(11.0));
            });
        }
    });
    if !sortie.is_empty() {
        ui.separator();
        egui::ScrollArea::vertical().id_salt("chaoxion-sortie").max_height(120.0).stick_to_bottom(true).show(ui, |ui| {
            ui.label(RichText::new(&sortie).monospace().size(11.5));
        });
    }
}
