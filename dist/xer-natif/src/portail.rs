//! ◇ le mode portail dans xb labo (12.12.2026). RS-7 : « le mode portail, je veux que ça marche aussi avec xb labo : avoir le labo en 3D,
//! c'est le but ». La v0 : le parallaxe des calques. La tête vue par la webcam (xb mains → 8746, `tete_img`) donne la place des yeux devant
//! l'écran ; chaque calque a sa profondeur : le X du centre loin derrière l'écran (il glisse avec la tête et rapetisse en s'éloignant), le
//! cadre au plan de l'écran (le bord de la fenêtre, fixe), le cube, les kions et la fenêtre du xerboxion devant (ils glissent à l'inverse).
//! Les yeux lisent ça comme de la profondeur. F9 l'allume ou l'éteint (XB_PORTAIL=1 : allumé au départ). ◇ Ensuite : le labo en 3D dans
//! le sablier de xbxr.
use eframe::egui::{self, emath::TSTransform, Id, LayerId, Order, Vec2};

pub const CALQUE_PROFOND: &str = "xer-profond";

/// (le calque, sa profondeur en mètres : + derrière l'écran, - devant)
fn calques() -> [(LayerId, f32); 5] {
    [
        (LayerId::new(Order::Background, Id::new(CALQUE_PROFOND)), 0.6),
        (LayerId::new(Order::Foreground, Id::new("le-cube")), -0.08),
        (LayerId::new(Order::Foreground, Id::new("kion-rosa")), -0.1),
        (LayerId::new(Order::Foreground, Id::new("kion-bion")), -0.12),
        (LayerId::new(Order::Middle, Id::new("cube-koins")), -0.03),
    ]
}

pub fn appliquer(ctx: &egui::Context) {
    let id = Id::new("portail-actif");
    let mut actif: bool = ctx.data_mut(|d| d.get_temp(id)).unwrap_or_else(|| std::env::var("XB_PORTAIL").map(|v| v == "1").unwrap_or(false));
    if ctx.input(|i| i.key_pressed(egui::Key::F9)) { actif = !actif; }
    ctx.data_mut(|d| d.insert_temp(id, actif));
    let yeux = if actif { ploxions_natifs::mains::yeux() } else { None };
    let ecr = ctx.screen_rect();
    let c = ecr.center().to_vec2();
    let Some(e) = yeux else {
        for (l, _) in calques() { ctx.set_transform_layer(l, TSTransform::IDENTITY); }
        return;
    };
    let (l_m, _) = ploxions_natifs::mains::ecran_m();
    let ppm = ecr.width() / l_m.max(0.1);   // des points d'écran par mètre (xb labo en plein écran)
    let ez0 = 0.6f32;
    for (l, d) in calques() {
        let ez = e[2].max(0.15);
        // la taille : un calque loin derrière rapetisse quand on recule (normalisée à 60 cm)
        let s = ((ez / (ez + d)) / (ez0 / (ez0 + d))).clamp(0.7, 1.4);
        // le glissement : avec la tête derrière l'écran, à l'inverse devant
        let k = d / (ez + d);
        let max = ecr.width() * 0.15;
        let dx = (e[0] * k * ppm).clamp(-max, max);
        let dy = (-(e[1] - 0.0) * k * ppm).clamp(-max, max);
        ctx.set_transform_layer(l, TSTransform::new(c - c * s + Vec2::new(dx, dy), s));
    }
    // le témoin
    ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("portail-temoin"))).text(egui::pos2(ecr.min.x + 8.0, ecr.max.y - 8.0), egui::Align2::LEFT_BOTTOM, format!("◇ portail  {:+.0} {:+.0} cm, {:.0} cm · F9", e[0] * 100.0, e[1] * 100.0, e[2] * 100.0), egui::FontId::monospace(10.0), egui::Color32::from_gray(150));
    ctx.request_repaint_after(std::time::Duration::from_millis(16));
}
