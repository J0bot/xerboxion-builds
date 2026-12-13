//! xb cubion (07.12.2026). RS-7 : « il faut pouvoir utiliser les bails paramétriques avec xb : xb cubion face et la liste des faces, xb
//! cubion taille 128 et ça paramètre tout automatiquement ; c'est ça le vrai flowstate : choisir les faces et les tailles, où il y a des
//! trous, dire s'il y aura un Pi dessus, un Arduino, des boutons ».
//!
//! Le même générateur que le labo (cubion.scad, public sur labo.j0bot.ch), calculé ICI par OpenSCAD (installé s'il manque) :
//!   xb cubion faces                                   les pièces, les éléments, les tailles
//!   xb cubion piece <pièce> [--taille 96] [--vis] [--bion L,l,h] [--vers d]   une pièce à imprimer (STL)
//!   xb cubion laser [--taille 96] [--dessus xerkion] [--dessous pi-zero] [--avant esp8266] [--arriere connecteurs] [--gauche 18650]
//!                   [--droite grille] [--logo] [--vers d]          les six faces en bois (SVG, rouge couper, bleu graver), une planche
//! Les tailles : N × 16 mm (64, 80, 96, 112, 128, 160…).

use crate::{conf, term};
use std::path::PathBuf;
use std::process::Command;

pub const PIECES: &[&str] = &["armature", "face", "ecran", "veroboard", "breadboard", "boutons", "connecteurs", "kit-coin", "kit-arete", "bion", "caisson-hp", "caisson-event", "caisson-pleine"];

fn openscad() -> Option<PathBuf> {
    let nom = if cfg!(windows) { "openscad.exe" } else { "openscad" };
    if let Some(p) = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(nom)).find(|f| f.is_file())) {
        return Some(p);
    }
    let lieux: &[&str] = if cfg!(windows) { &[r"C:\Program Files\OpenSCAD\openscad.exe", r"C:\Program Files\OpenSCAD (Nightly)\openscad.exe"] } else { &["/usr/bin/openscad", "/usr/local/bin/openscad", "/Applications/OpenSCAD.app/Contents/MacOS/OpenSCAD"] };
    lieux.iter().map(PathBuf::from).find(|p| p.is_file())
}

fn assurer_openscad() -> Option<PathBuf> {
    if let Some(p) = openscad() {
        return Some(p);
    }
    println!("  ◌ OpenSCAD n'est pas là : je l'installe…");
    let _ = if cfg!(windows) {
        Command::new("winget").args(["install", "--id", "OpenSCAD.OpenSCAD", "-e", "--silent", "--accept-package-agreements", "--accept-source-agreements"]).status()
    } else if cfg!(target_os = "macos") {
        Command::new("brew").args(["install", "--cask", "openscad"]).status()
    } else {
        Command::new("sudo").args(["apt-get", "install", "-y", "openscad"]).status()
    };
    let p = openscad();
    if p.is_none() {
        println!("  ✗ OpenSCAD ne s'est pas installé (winget install OpenSCAD.OpenSCAD, ou openscad.org)");
    }
    p
}

/// cubion.scad, le générateur du labo (public) : gardé dans <xerboxion>/cubion, relu une fois par jour.
fn scad() -> Option<PathBuf> {
    let d = conf::home().join("cubion");
    let _ = std::fs::create_dir_all(&d);
    let f = d.join("cubion.scad");
    let vieux = std::fs::metadata(&f).and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e.as_secs() > 86400).unwrap_or(true)).unwrap_or(true);
    if vieux {
        let url = conf::url(&conf::lire()).trim_end_matches('/').to_string();
        if let Ok(r) = ureq::get(&format!("{url}/objets/cubion-chillout/cubion.scad")).timeout(std::time::Duration::from_secs(20)).call() {
            if let Ok(t) = r.into_string() {
                if t.contains("PIECE") {
                    let _ = std::fs::write(&f, t);
                }
            }
        }
    }
    f.is_file().then_some(f)
}

fn rendre(piece: &str, taille: u32, vis: bool, bion: Option<&str>, sortie: &std::path::Path) -> bool {
    let (Some(o), Some(s)) = (assurer_openscad(), scad()) else { return false };
    let mut c = Command::new(o);
    c.arg("-q").arg("-o").arg(sortie).arg("-D").arg(format!("PIECE=\"{piece}\"")).arg("-D").arg(format!("COTE={taille}")).arg("-D").arg("AIM_ARM=\"bloc\"");
    if vis {
        c.arg("-D").arg("VIS=true");
    }
    if let Some(b) = bion {
        c.arg("-D").arg(format!("BION=[{b}]"));
    }
    c.arg(&s);
    c.status().map(|x| x.success()).unwrap_or(false) && sortie.is_file()
}

pub fn faces() -> i32 {
    println!();
    println!("  {} les pièces (xb cubion piece <pièce> --taille N) : {}", term::cyan("▣"), PIECES.join(", "));
    println!("  {} ce qu'on pose sur une face en bois (xb cubion laser --dessus … --dessous …) : {}", term::cyan("◈"), crate::fab::elements().join(", "));
    println!("  {} les faces : dessus (glyphe portion), dessous (wormion), avant (losange), arriere (le tsoin), gauche (koin), droite (kion)", term::cyan("◇"));
    println!("  {} les tailles : N × 16 mm ; 64 (rien de plus grand qu'un ESP), 96 (un Pi Zero, une 18650), 128 (un Pi 3/4, le xerkion son couché)", term::cyan("◱"));
    println!();
    0
}

pub fn piece(nom: Option<&str>, taille: Option<&str>, vis: bool, bion: Option<&str>, vers: Option<&str>) -> i32 {
    let Some(nom) = nom.filter(|n| PIECES.contains(n)) else {
        println!("  ✗ xb cubion piece <pièce> : {}", PIECES.join(", "));
        return 1;
    };
    let t: u32 = taille.and_then(|x| x.parse().ok()).unwrap_or(96);
    let d = PathBuf::from(vers.unwrap_or("."));
    let _ = std::fs::create_dir_all(&d);
    let f = d.join(format!("cubion-{t}mm-{nom}{}.stl", if vis { "-vis" } else { "" }));
    let att = term::Attente::new(&format!("OpenSCAD calcule {nom} en {t} mm…"));
    let ok = rendre(nom, t, vis, bion, &f);
    drop(att);
    if ok {
        println!("  {} {}", term::vert("✓"), f.display());
        0
    } else {
        println!("  ✗ OpenSCAD n'a pas rendu {nom}");
        1
    }
}

pub fn laser(taille: Option<&str>, choix: Vec<(String, String)>, logo: bool, vers: Option<&str>) -> i32 {
    let t: u32 = taille.and_then(|x| x.parse().ok()).unwrap_or(96);
    let bases = conf::home().join("cubion").join(format!("{t}"));
    let _ = std::fs::create_dir_all(&bases);
    let besoin = |p: &str| choix.iter().any(|(_, e)| e == p);
    let mut a_rendre = vec![("face", "face-vissee.stl")];
    if besoin("grille") || besoin("veroboard") {
        a_rendre.push(("veroboard", "face-veroboard.stl"));
    }
    if besoin("connecteurs") {
        a_rendre.push(("connecteurs", "face-connecteurs.stl"));
    }
    for (piece, fichier) in a_rendre {
        let f = bases.join(fichier);
        if f.is_file() {
            continue;
        }
        let att = term::Attente::new(&format!("OpenSCAD calcule la face « {piece} » en {t} mm (la première fois : une minute)…"));
        let ok = rendre(piece, t, true, None, &f);
        drop(att);
        if !ok {
            println!("  ✗ OpenSCAD n'a pas rendu {piece}");
            return 1;
        }
    }
    let sortie = PathBuf::from(vers.map(String::from).unwrap_or_else(|| format!("cubion-{t}-laser")));
    crate::fab::faces_cubion(&bases, &choix, logo, &sortie, &format!("planche-cubion-{t}"))
}

/// xb cubion verifier [--cote 96] (08.12.2026). RS-7 : « il faut double checker si ça fonctionne vraiment : on a les modèles 3D de chaque
/// composant, il faut tout checker ; les casings le plus optimisés et petits possible, jamais prendre de la place pour rien ».
/// Pour chaque carte de papier/composants.json (les cotes officielles), posée au centre de la face, à plat : est-ce qu'elle tient dans
/// l'ouverture sans toucher les goussets des coins ; où tombent ses trous de vis par rapport à la grille de 10 ; ses prises : le câble a-t-il
/// la place de sortir avant l'arête, sinon par quel bord (la fente, le passage de prise) ; et la marge perdue autour (la place pour rien).
const COMPOSANTS: &str = include_str!("../../../papier/composants.json");

pub fn verifier(cote: Option<&str>) -> i32 {
    let c: f64 = cote.and_then(|s| s.parse().ok()).unwrap_or(96.0);
    let bord = 8.0;
    let gousset = 11.0;
    let ouv = c - 2.0 * bord;          // l'ouverture d'un côté (80 pour 96)
    let demi = ouv / 2.0;
    let coin = demi - gousset;         // au-delà, en x ET en y : le gousset
    let Ok(j) = serde_json::from_str::<serde_json::Value>(COMPOSANTS) else { println!("  ✗ composants.json illisible"); return 1 };
    println!("  le cubion de {c} : ouverture {ouv} × {ouv}, goussets de {gousset} aux coins ; chaque carte au centre de sa face, à plat");
    let mut ko = 0;
    for (nom, k) in j["cartes"].as_object().into_iter().flatten() {
        let l = k["l"].as_f64().unwrap_or(0.0);
        let w = k["w"].as_f64().unwrap_or(0.0);
        let off = if k["officiel"].as_bool().unwrap_or(false) { "✓ officiel" } else { "◇ à mesurer" };
        // les deux sens : couchée (l en x) ou tournée (l en y) ; on garde celui qui tient avec le plus de marge
        let tient = |a: f64, b: f64| a / 2.0 <= demi && b / 2.0 <= demi && !(a / 2.0 > coin && b / 2.0 > coin);
        let ok = tient(l, w);
        let marge_x = demi - l / 2.0;
        let marge_y = demi - w / 2.0;
        println!();
        println!("  {} {nom} ({l} × {w}, {off})", if ok { term::vert("✓") } else { "✗".into() });
        if !ok {
            ko += 1;
            if l / 2.0 > demi || w / 2.0 > demi { println!("    ✗ plus grande que l'ouverture ({ouv})"); }
            else { println!("    ✗ ses coins touchent les goussets : il faudrait {:.1} mm de moins sur un côté", (l / 2.0 - coin).min(w / 2.0 - coin)); }
        } else {
            println!("    marges : {marge_x:.1} mm à gauche et à droite, {marge_y:.1} mm en haut et en bas");
        }
        // les trous de vis : sur la grille de 10 (centrée), ou à percer en plus
        let trous: Vec<(f64, f64)> = k["trous"].as_array().map(|a| a.iter().filter_map(|p| Some((p[0].as_f64()? - l / 2.0, p[1].as_f64()? - w / 2.0))).collect()).unwrap_or_default();
        if trous.is_empty() {
            println!("    ◇ {}", k["vis"].as_str().unwrap_or("aucun trou"));
        } else {
            let sur = trous.iter().filter(|(x, y)| ((x / 10.0).round() * 10.0 - x).abs() < 0.3 && ((y / 10.0).round() * 10.0 - y).abs() < 0.3).count();
            let proche = trous.iter().map(|(x, y)| {
                let dx = (x / 10.0).round() * 10.0 - x;
                let dy = (y / 10.0).round() * 10.0 - y;
                (dx * dx + dy * dy).sqrt()
            }).fold(f64::MAX, f64::min);
            let (x0, x1) = trous.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
            let (y0, y1) = trous.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
            let ent = format!("{:.2} × {:.2}", x1 - x0, y1 - y0);
            if sur == trous.len() {
                println!("    ✓ ses {} trous ({}) tombent sur la grille de 10", trous.len(), k["vis"].as_str().unwrap_or(""));
            } else {
                let gene = proche < (3.5 / 2.0 + k["d_trou"].as_f64().unwrap_or(2.5) / 2.0 + 0.8);
                println!("    ◈ ses {} trous ({}, entraxe {ent}) ne tombent pas sur la grille : la face les porte en plus{}", trous.len(), k["vis"].as_str().unwrap_or(""), if gene { format!(" ; ⚠ à {proche:.1} mm d'un trou de la grille : enlever ce trou-là de la grille") } else { String::new() });
            }
        }
        // les prises : la place du câble jusqu'à l'arête
        for p in k["prises"].as_array().into_iter().flatten() {
            let pn = p["nom"].as_str().unwrap_or("?");
            let deg = p["degagement"].as_f64().unwrap_or(0.0);
            let (dist, sens) = match p["cote"].as_str().unwrap_or("") {
                "bas" | "haut" => (marge_y, "en haut ou en bas"),
                "gauche" | "droite" => (marge_x, "à gauche ou à droite"),
                _ => (f64::MAX, ""),
            };
            if dist == f64::MAX {
                println!("    · {pn} : sur la carte, {deg} mm au-dessus");
            } else if deg <= dist {
                println!("    ✓ {pn} : le câble a {dist:.1} mm avant l'arête ({deg} demandés)");
            } else {
                println!("    ◈ {pn} : le câble demande {deg} mm, il n'y en a que {dist:.1} : il sort par le passage de prise du bord ({sens}), le câble coudé vers dehors");
            }
        }
    }
    println!();
    if ko == 0 { println!("  {} toutes les cartes tiennent", term::vert("✓")); } else { println!("  ✗ {ko} carte(s) ne tiennent pas"); }
    if ko == 0 { 0 } else { 1 }
}

/// L'assemblage en 3D (08.12.2026, RS-7 : « calcule la taille des entretoises, des vis, des boulons, de tout, pour que ça s'emboîte
/// parfaitement et que je build juste »). Chaque face porte un volume : son empreinte (u × v, centrée) et sa profondeur vers l'intérieur
/// (l'entretoise + la veroboard + la barrette femelle + la carte + ses composants). Deux faces voisines se touchent dans le coin si
/// chacune entre plus loin que l'autre ne laisse de place. On essaie plusieurs façons de monter, et on dit laquelle tient.
struct Volume { nom: &'static str, axe: usize, signe: f64, u: f64, v: f64, prof: f64 }

fn boite(f: &Volume, p: f64) -> [(f64, f64); 3] {
    // les deux autres axes : pour une face de côté (axe x ou y), u = l'horizontale, v = z ; pour dessus et dessous (axe z), u = x, v = y
    let mut b = [(0.0, 0.0); 3];
    let (au, av) = match f.axe { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
    b[f.axe] = if f.signe > 0.0 { (p - f.prof, p) } else { (-p, -p + f.prof) };
    b[au] = (-f.u / 2.0, f.u / 2.0);
    b[av] = (-f.v / 2.0, f.v / 2.0);
    b
}

fn chevauche(a: &[(f64, f64); 3], b: &[(f64, f64); 3]) -> Option<f64> {
    let mut m = f64::MAX;
    for k in 0..3 {
        let o = a[k].1.min(b[k].1) - a[k].0.max(b[k].0);
        if o <= 0.0 { return None; }
        m = m.min(o);
    }
    Some(m)
}

pub fn assemblage(cote: Option<&str>) -> i32 {
    let c: f64 = cote.and_then(|s| s.parse().ok()).unwrap_or(96.0);
    let p = c / 2.0 - 3.0;   // le dedans d'une face (sa feuillure : 3 mm)
    // la quincaillerie (des cotes courantes) : barrette femelle 2,54 standard 8,5 ou basse 5 ; veroboard 1,6 ; carte 1,6
    let (barrette, barrette_basse, plaque) = (8.5, 5.0, 1.6);
    let essais: Vec<(&str, f64, f64, Vec<(&'static str, &'static str, f64, f64, f64)>)> = vec![
        // (nom, entretoise, barrette, faces : (face, ce qu'elle porte, empreinte u, v, hauteur des composants))
        ("A · tout sur veroboard 5 × 7, barrettes standard", 6.0, barrette, vec![
            ("avant", "Pi Zero 2 W", 70.0, 50.0, 3.0), ("droite", "D1 mini", 70.0, 50.0, 4.0), ("arriere", "MKR WiFi 1010", 70.0, 50.0, 3.0),
            ("gauche", "Pico (IR)", 70.0, 50.0, 3.0), ("dessus", "écran I2C", 27.0, 27.0, 4.0), ("dessous", "la base vissée", 60.0, 40.0, 10.0)]),
        ("B · veroboard coupée à 5 × 5, barrettes basses, le Pi debout sans veroboard", 6.0, barrette_basse, vec![
            ("avant", "Pi Zero 2 W (vertical, sur entretoises)", 30.0, 65.0, -1.0), ("droite", "D1 mini", 50.0, 50.0, 4.0), ("arriere", "MKR WiFi 1010", 50.0, 50.0, 3.0),
            ("gauche", "Pico (IR)", 50.0, 50.0, 3.0), ("dessus", "écran I2C", 27.0, 27.0, 4.0), ("dessous", "la base vissée", 60.0, 40.0, 10.0)]),
        ("C · chaque carte vissée directe sur la face, sans veroboard", 4.0, 0.0, vec![
            ("avant", "Pi Zero 2 W", 65.0, 30.0, 3.0), ("droite", "D1 mini", 34.2, 25.6, 4.0), ("arriere", "MKR WiFi 1010", 61.5, 25.0, 3.0),
            ("gauche", "Pico (IR)", 51.0, 21.0, 3.0), ("dessus", "écran I2C", 27.0, 27.0, 4.0), ("dessous", "la base vissée", 60.0, 40.0, 10.0)]),
    ];
    let place = |n: &str| -> (usize, f64) { match n { "avant" => (1, -1.0), "arriere" => (1, 1.0), "gauche" => (0, -1.0), "droite" => (0, 1.0), "dessus" => (2, 1.0), _ => (2, -1.0) } };
    println!("  le cubion de {c} : le dedans des faces à ±{p} ; chaque face, son volume vers l'intérieur ; les voisines ne doivent pas se toucher");
    let mut bon = None;
    for (nom, entretoise, barr, faces) in &essais {
        let vols: Vec<Volume> = faces.iter().map(|(f, _, u, v, h)| {
            let (axe, signe) = place(f);
            // la profondeur : l'entretoise, la veroboard et la barrette s'il y en a, la carte, ses composants ; h < 0 : la carte seule sur ses entretoises
            let prof = if *h < 0.0 { entretoise + plaque + 2.0 } else if *barr > 0.0 && *f != "dessus" && *f != "dessous" { entretoise + plaque + barr + plaque + h } else { entretoise + plaque + h };
            Volume { nom: f, axe, signe, u: *u, v: *v, prof }
        }).collect();
        let mut chocs = vec![];
        for i in 0..vols.len() { for j in i + 1..vols.len() {
            if vols[i].axe == vols[j].axe { continue; }
            if let Some(m) = chevauche(&boite(&vols[i], p), &boite(&vols[j], p)) { chocs.push(format!("{} et {} ({m:.1} mm)", vols[i].nom, vols[j].nom)); }
        } }
        println!();
        println!("  {} {nom}", if chocs.is_empty() { term::vert("✓") } else { "✗".to_string() });
        for (k, v) in vols.iter().enumerate() { println!("    {:<8} {:<40} {:>5.1} × {:<5.1} profondeur {:>4.1} mm", v.nom, faces[k].1, v.u, v.v, v.prof); }
        for ch in &chocs { println!("    ✗ se touchent : {ch}"); }
        if chocs.is_empty() && bon.is_none() { bon = Some(*nom); }
    }
    println!();
    match bon {
        Some(n) => { println!("  {} à monter : {n}", term::vert("✓")); 0 }
        None => { println!("  ✗ aucun montage ne tient : réduire une profondeur ou une empreinte"); 1 }
    }
}
