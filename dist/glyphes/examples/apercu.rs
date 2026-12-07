//! L'aperçu d'un cadre en SVG, sans fenêtre : `cargo run --example apercu -- [cadre.glyphes] [largeur] [hauteur] [focus] > x.svg`
//! (focus : haut, bas, gauche, droite, centre). Le trait pâle sur le brun de ses dessins, les panneaux en pointillé.
use glyphes::cadre::{disposer, Cadre, Etat, Zone};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let c = match a.first().filter(|f| !f.is_empty() && *f != "-") {
        Some(f) => Cadre::lire(&std::fs::read_to_string(f).expect("le fichier")).expect("le cadre"),
        None => Cadre::defaut(),
    };
    let w: f64 = a.get(1).and_then(|v| v.parse().ok()).unwrap_or(1440.0);
    let h: f64 = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(900.0);
    let focus = match a.get(3).map(|s| s.as_str()) {
        Some("haut") => Some(Zone::Haut),
        Some("bas") => Some(Zone::Bas),
        Some("gauche") => Some(Zone::Gauche),
        Some("droite") => Some(Zone::Droite),
        Some("centre") => Some(Zone::Centre),
        _ => None,
    };
    let p = disposer(&c, w, h, &Etat { focus, curseur: Some(0.3), ..Default::default() });
    println!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"100%\" height=\"100%\" fill=\"#0d0000\"/>");
    for l in &p.lignes {
        let pts = l.pts.iter().map(|q| format!("{:.2},{:.2}", q[0], q[1])).collect::<Vec<_>>().join(" ");
        let tag = if l.ferme { "polygon" } else { "polyline" };
        println!("<{tag} points=\"{pts}\" fill=\"none\" stroke=\"#fbf1f6\" stroke-opacity=\"{:.3}\" stroke-width=\"1\"/>", l.eclat);
    }
    for q in &p.panneaux {
        let d = q.dedans;
        println!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#3fe0d0\" stroke-opacity=\"0.35\" stroke-dasharray=\"3 3\"/><text x=\"{:.1}\" y=\"{:.1}\" fill=\"#3fe0d0\" fill-opacity=\"0.6\" font-size=\"11\" font-family=\"monospace\">{}</text>",
            d.x0, d.y0, d.w(), d.h(), d.x0 + 3.0, d.y0 + 12.0, q.nom
        );
    }
    println!("</svg>");
    eprintln!("{} lignes, {} panneaux, bonus {}", p.lignes.len(), p.panneaux.len(), p.bonus);
}
