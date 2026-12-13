//! Le banc de xb labo (07.12.2026). RS-7 : « c'est catastrophique le xb labo ; il faut un benchmark du système entier ».
//! Chaque trame est chronométrée partie par partie (recevoir, coord, ploxions, cube…). Une trame lente (plus de 50 ms) s'écrit dans
//! <xerboxion>/etat/xb-labo-lenteurs.log avec la partie fautive ; F3 ouvre le tableau : la moyenne, le pire, le nombre de trames lentes.

use eframe::egui;
use std::collections::HashMap;
use std::io::Write;
use std::sync::Mutex;

pub const SEUIL_MS: f32 = 50.0;

#[derive(Default)]
struct Etat {
    trames: u64,
    lentes: u64,
    total: f32,
    pire: f32,
    parts: HashMap<&'static str, (f32, f32)>, // (cumul, pire)
    voir: bool,
}

static ETAT: Mutex<Option<Etat>> = Mutex::new(None);

fn journal(ligne: &str) {
    let d = xbench::home().join("etat");
    let _ = std::fs::create_dir_all(&d);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("xb-labo-lenteurs.log")) {
        let _ = writeln!(f, "{ligne}");
    }
}

pub fn trame(ctx: &egui::Context, ms: f32, parts: &[(&'static str, f32)]) {
    let Ok(mut g) = ETAT.lock() else { return };
    let e = g.get_or_insert_with(Etat::default);
    e.trames += 1;
    e.total += ms;
    e.pire = e.pire.max(ms);
    for (n, t) in parts {
        let v = e.parts.entry(n).or_insert((0.0, 0.0));
        v.0 += t;
        v.1 = v.1.max(*t);
    }
    if ms > SEUIL_MS {
        e.lentes += 1;
        let mut p: Vec<&(&str, f32)> = parts.iter().collect();
        p.sort_by(|a, b| b.1.total_cmp(&a.1));
        let det: Vec<String> = p.iter().take(3).map(|(n, t)| format!("{n} {t:.0}")).collect();
        let quand = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        journal(&format!("{quand}\t{ms:.0} ms\t{}", det.join(" · ")));
    }
    if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
        e.voir = !e.voir;
    }
    if !e.voir {
        return;
    }
    let mut lignes: Vec<(&'static str, f32, f32)> = e.parts.iter().map(|(n, (c, p))| (*n, c / e.trames.max(1) as f32, *p)).collect();
    lignes.sort_by(|a, b| b.2.total_cmp(&a.2));
    let (trames, lentes, moy, pire) = (e.trames, e.lentes, e.total / e.trames.max(1) as f32, e.pire);
    let mut remettre = false;
    egui::Window::new("◈ banc · F3").default_pos([20.0, 80.0]).resizable(false).show(ctx, |ui| {
        ui.label(format!("{trames} trames · moyenne {moy:.1} ms · pire {pire:.0} ms · lentes (> {SEUIL_MS:.0} ms) {lentes}"));
        egui::Grid::new("banc").striped(true).show(ui, |ui| {
            ui.strong("partie");
            ui.strong("moy. ms");
            ui.strong("pire ms");
            ui.end_row();
            for (n, m, p) in &lignes {
                ui.label(*n);
                ui.label(format!("{m:.2}"));
                let t = format!("{p:.0}");
                if *p > SEUIL_MS { ui.colored_label(egui::Color32::from_rgb(230, 120, 90), t) } else { ui.label(t) };
                ui.end_row();
            }
        });
        ui.label(egui::RichText::new("les trames lentes : etat/xb-labo-lenteurs.log").small().weak());
        remettre = ui.small_button("↺ remettre à zéro").clicked();
    });
    if remettre {
        *e = Etat { voir: true, ..Etat::default() };
    }
}
