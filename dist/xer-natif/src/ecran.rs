//! Le plein écran et le menu d'Échap de xb labo (07.12.2026). RS-7 : « il faut le plein écran pour xb xer, avoir l'Échap pour faire pause
//! ou changer de session ou changer de xer, à la base de la base ; on doit pouvoir utiliser les 3 écrans de mon ordi : soit 3 fenêtres,
//! soit le plein écran complet de tous les écrans ; techniquement c'est le début d'une VM ».
//!   F11          plein écran sur cet écran (encore : la fenêtre)
//!   Maj+F11      une seule fenêtre sans bord sur TOUS les écrans (Windows ; ailleurs : le plein écran de cet écran)
//!   F2           le xerminal (ouvert au démarrage)
//!   Échap        quand il n'y a plus rien à fermer : le menu (pause, plein écran, changer de xer, les sessions, quitter)
//!   XB_PLEIN_ECRAN=1 | tous   au démarrage (xb xer --plein 1, xb xer --tous)

use eframe::egui::{self, Key, RichText, ViewportCommand};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Fenetre,
    Plein,
    Tous,
}

pub struct Ecran {
    pub mode: Mode,
    pub menu: bool,
    depart: bool,
}

pub static ECRAN: Mutex<Ecran> = Mutex::new(Ecran { mode: Mode::Fenetre, menu: false, depart: false });

/// Le bureau virtuel (tous les écrans) en pixels : (x, y, largeur, hauteur).
#[cfg(windows)]
fn bureau_virtuel() -> Option<(i32, i32, i32, i32)> {
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(n: i32) -> i32;
    }
    // SM_XVIRTUALSCREEN 76, SM_YVIRTUALSCREEN 77, SM_CXVIRTUALSCREEN 78, SM_CYVIRTUALSCREEN 79
    let v = unsafe { (GetSystemMetrics(76), GetSystemMetrics(77), GetSystemMetrics(78), GetSystemMetrics(79)) };
    (v.2 > 0 && v.3 > 0).then_some(v)
}

#[cfg(not(windows))]
fn bureau_virtuel() -> Option<(i32, i32, i32, i32)> {
    None
}

pub fn appliquer(ctx: &egui::Context, m: Mode) {
    match m {
        Mode::Fenetre => {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        Mode::Plein => {
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        }
        Mode::Tous => match bureau_virtuel() {
            Some((x, y, w, h)) => {
                let ppp = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0);
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x as f32 / ppp, y as f32 / ppp)));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(w as f32 / ppp, h as f32 / ppp)));
            }
            None => ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true)),
        },
    }
}

/// Les touches d'écran, à chaque image (avant le reste).
pub fn touches(ctx: &egui::Context) {
    let Ok(mut e) = ECRAN.lock() else { return };
    if !e.depart {
        e.depart = true;
        let m = match std::env::var("XB_PLEIN_ECRAN").unwrap_or_default().as_str() {
            "tous" => Mode::Tous,
            "1" | "oui" | "plein" => Mode::Plein,
            _ => Mode::Fenetre,
        };
        if m != Mode::Fenetre {
            e.mode = m;
            appliquer(ctx, m);
        }
    }
    let (f11, maj) = ctx.input(|i| (i.key_pressed(Key::F11), i.modifiers.shift));
    if f11 {
        let m = if maj { if e.mode == Mode::Tous { Mode::Fenetre } else { Mode::Tous } } else if e.mode == Mode::Fenetre { Mode::Plein } else { Mode::Fenetre };
        e.mode = m;
        appliquer(ctx, m);
    }
}

pub fn ouvrir_menu() {
    if let Ok(mut e) = ECRAN.lock() {
        e.menu = !e.menu;
    }
}


/// Relance xb labo avec d'autres arguments (changer de xer), puis ferme celui-ci.
fn relancer(ctx: &egui::Context, args: &[&str]) {
    if let Ok(exe) = std::env::current_exe() {
        let mut garde: Vec<String> = vec![];
        let mut it = std::env::args().skip(1);
        while let Some(a) = it.next() {
            match a.as_str() {
                "--glyphes" => {}
                "--cadre" => {
                    it.next();
                }
                _ => garde.push(a),
            }
        }
        if std::process::Command::new(exe).args(&garde).args(args).spawn().is_ok() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

/// Le menu d'Échap ; rend vrai s'il demande d'ouvrir la face tmux du cube (les sessions).
pub fn menu_ui(ctx: &egui::Context) -> bool {
    let Ok(mut e) = ECRAN.lock() else { return false };
    if !e.menu {
        return false;
    }
    let mut sessions = false;
    let mut fermer = false;
    let mut m = None;
    egui::Window::new("◈ pause").id(egui::Id::new("menu-echap")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.set_min_width(300.0);
        ui.label(RichText::new("l'écran").small().weak());
        ui.horizontal(|ui| {
            if ui.selectable_label(e.mode == Mode::Fenetre, "▭ fenêtre").clicked() { m = Some(Mode::Fenetre); }
            if ui.selectable_label(e.mode == Mode::Plein, "▣ plein écran").on_hover_text("F11").clicked() { m = Some(Mode::Plein); }
            if ui.selectable_label(e.mode == Mode::Tous, "▤ tous les écrans").on_hover_text("Maj+F11").clicked() { m = Some(Mode::Tous); }
        });
        ui.separator();
        ui.label(RichText::new("le xer").small().weak());
        ui.horizontal_wrapped(|ui| {
            for (nom, args) in [("◬ rice", &["--glyphes"][..]), ("▯ téléphone 1", &["--glyphes", "--cadre", "telephone-1"][..]), ("▯ téléphone 2", &["--glyphes", "--cadre", "telephone-2"][..]), ("▭ classique", &[][..])] {
                if ui.button(nom).clicked() {
                    relancer(ctx, args);
                }
            }
        });
        ui.separator();
        ui.label(RichText::new("la machine à tsoins").small().weak());
        let (xer, nom, n) = crate::tsoin::MACHINE.lock().map(|m| (m.xerboxion, m.nom.clone(), m.n)).unwrap_or((false, String::new(), 0));
        ui.horizontal(|ui| {
            if ui.selectable_label(xer, "◉ mode xerboxion (tout s'enregistre)").clicked() && !xer { crate::tsoin::basculer(); }
            if ui.selectable_label(!xer, "◇ chill-tekk (rien)").clicked() && xer { crate::tsoin::basculer(); }
        });
        if xer && !nom.is_empty() {
            ui.label(RichText::new(format!("en cours : {nom} · {n} évènements")).small());
        }
        egui::CollapsingHeader::new("▶ rejouer un tsoin").id_salt("tsoins").show(ui, |ui| {
            for (p, n, d) in crate::tsoin::liste() {
                let nom = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                if ui.button(format!("▶ {nom} · {n} évènements · {d:.0} s")).clicked() {
                    let _ = crate::tsoin::rejouer(&p);
                    fermer = true;
                }
            }
        });
        ui.separator();
        if ui.button("⧉ les sessions (tmux)").clicked() {
            sessions = true;
            fermer = true;
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("▶ reprendre").on_hover_text("Échap").clicked() { fermer = true; }
            if ui.button("✕ quitter xb labo").clicked() { ctx.send_viewport_cmd(ViewportCommand::Close); }
        });
    });
    if let Some(m) = m {
        e.mode = m;
        appliquer(ctx, m);
    }
    if fermer {
        e.menu = false;
    }
    sessions
}
