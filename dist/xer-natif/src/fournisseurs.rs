//! ⌂ fournisseurs, en natif (07.12.2026). RS-7 : « il me faut un ploxion pour dire au fournisseur tout le matériel dont j'ai besoin et combien
//! je pense acheter : je demande 100 à chaque fournisseur, étudiez ma demande et dites-moi ce que vous en pensez. Dans la demande, le pack
//! initial géant avec lequel on fera les kits : calculer tout ce qu'on va vendre (dans le ploxion market). Je paramètre chaque fournisseur, je
//! les entre, et les réponses entrent dans le ploxion comme si c'était du tmux (plus tard un bot WhatsApp). »
//!
//! Le pack : N de chaque objet (cubion, xion, boxion, kion, cubion labo, xerboxion = le kit des quatre) + les bions qu'il faut pour le reste,
//! multiplié par la nomenclature de chaque objet (les prix : des estimations par lot, docs/budget-100-de-chaque-2026-12-07.md du labo).
//! Les fournisseurs et leurs fils vivent dans <xerboxion>/fournisseurs/fournisseurs.json : sur cette machine seulement.

use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

/// (composant, catégorie, prix estimé par lot en CHF, unité)
const COMPOSANTS: &[(&str, &str, f64, &str)] = &[
    ("ESP32-C3 SuperMini", "électronique", 2.5, "pièce"),
    ("Raspberry Pi Zero 2 W", "électronique", 19.0, "pièce"),
    ("ESP8266 D1 mini", "électronique", 3.0, "pièce"),
    ("carte microSD 256 Go", "stockage", 22.0, "pièce"),
    ("SSD NVMe 512 Go", "stockage", 40.0, "pièce"),
    ("mini-PC N100 16 Go (reconditionné)", "ordinateurs", 130.0, "pièce"),
    ("écran 7 pouces HDMI", "écrans", 35.0, "pièce"),
    ("écran OLED 1,3 pouce I2C", "écrans", 4.0, "pièce"),
    ("capteur de distance ToF VL53L4CX", "capteurs", 8.0, "pièce"),
    ("centrale inertielle MPU-6050", "capteurs", 2.0, "pièce"),
    ("cellule 18650", "énergie", 3.5, "pièce"),
    ("support 2 × 18650 + BMS", "énergie", 2.5, "pièce"),
    ("batterie LiFePO4 12 V 10 Ah", "énergie", 60.0, "pièce"),
    ("driver moteur TB6612", "moteurs", 2.0, "pièce"),
    ("moteur TT + roue", "moteurs", 2.5, "pièce"),
    ("motoréducteur 12 V + roue (base roulante)", "moteurs", 15.0, "pièce"),
    ("driver moteur BTS7960", "moteurs", 6.0, "pièce"),
    ("circuit imprimé du bion, assemblé", "circuits", 1.5, "pièce"),
    ("aimant carré 5 × 5 × 1,5 mm", "mécanique", 0.04, "pièce"),
    ("vis M3 × 8", "mécanique", 0.03, "pièce"),
    ("filament PLA", "impression", 15.0, "kg"),
];

/// La nomenclature de chaque objet : (objet, [(composant, quantité)]).
const OBJETS: &[(&str, &[(&str, f64)])] = &[
    ("cubion", &[("ESP32-C3 SuperMini", 1.0), ("écran OLED 1,3 pouce I2C", 1.0), ("capteur de distance ToF VL53L4CX", 1.0), ("cellule 18650", 2.0), ("support 2 × 18650 + BMS", 1.0), ("aimant carré 5 × 5 × 1,5 mm", 40.0), ("vis M3 × 8", 4.0), ("filament PLA", 0.15)]),
    ("xion", &[("Raspberry Pi Zero 2 W", 1.0), ("carte microSD 256 Go", 1.0), ("ESP8266 D1 mini", 1.0), ("ESP32-C3 SuperMini", 1.0), ("cellule 18650", 2.0), ("support 2 × 18650 + BMS", 1.0), ("aimant carré 5 × 5 × 1,5 mm", 40.0), ("filament PLA", 0.12)]),
    ("boxion", &[("mini-PC N100 16 Go (reconditionné)", 1.0), ("SSD NVMe 512 Go", 1.0), ("aimant carré 5 × 5 × 1,5 mm", 20.0), ("filament PLA", 0.3)]),
    ("kion", &[("ESP32-C3 SuperMini", 1.0), ("driver moteur TB6612", 1.0), ("moteur TT + roue", 2.0), ("centrale inertielle MPU-6050", 1.0), ("capteur de distance ToF VL53L4CX", 2.0), ("cellule 18650", 2.0), ("support 2 × 18650 + BMS", 1.0), ("aimant carré 5 × 5 × 1,5 mm", 40.0), ("vis M3 × 8", 8.0), ("filament PLA", 0.4)]),
    ("cubion labo", &[("mini-PC N100 16 Go (reconditionné)", 1.0), ("écran 7 pouces HDMI", 1.0), ("batterie LiFePO4 12 V 10 Ah", 1.0), ("motoréducteur 12 V + roue (base roulante)", 2.0), ("driver moteur BTS7960", 2.0), ("capteur de distance ToF VL53L4CX", 4.0), ("centrale inertielle MPU-6050", 1.0), ("ESP32-C3 SuperMini", 2.0), ("aimant carré 5 × 5 × 1,5 mm", 200.0), ("vis M3 × 8", 40.0), ("filament PLA", 2.0)]),
    ("bion", &[("ESP32-C3 SuperMini", 1.0), ("circuit imprimé du bion, assemblé", 1.0), ("aimant carré 5 × 5 × 1,5 mm", 4.0), ("filament PLA", 0.02)]),
];

/// Les bions dont chaque objet a besoin (les faces actives).
fn bions_par(objet: &str) -> f64 {
    match objet { "cubion" | "xion" | "kion" => 3.0, "boxion" => 2.0, "cubion labo" => 6.0, "xerboxion" => 11.0, _ => 0.0 }
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Fournisseur {
    pub nom: String,
    /// comment le joindre (WhatsApp, courriel, site) : du texte libre, ici seulement
    pub contact: String,
    pub langue: String,
    /// les catégories qu'on lui demande (vide = tout)
    pub categories: Vec<String>,
    /// le fil : (quand, qui, texte) ; « moi » = la demande envoyée, sinon sa réponse collée
    pub fil: Vec<(String, String, String)>,
}

#[derive(Serialize, Deserialize, Default)]
struct Donnees {
    quantites: BTreeMap<String, u32>,
    fournisseurs: Vec<Fournisseur>,
}

#[derive(Default)]
struct Etat {
    d: Donnees,
    charge: bool,
    choisi: usize,
    nouveau: String,
    reponse: String,
    note: String,
}

fn etat() -> &'static Mutex<Etat> {
    static E: OnceLock<Mutex<Etat>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(Etat::default()))
}

fn fichier() -> std::path::PathBuf {
    xbench::home().join("fournisseurs").join("fournisseurs.json")
}

fn charger(e: &mut Etat) {
    if e.charge { return; }
    e.charge = true;
    if let Ok(s) = std::fs::read_to_string(fichier()) {
        if let Ok(d) = serde_json::from_str(&s) { e.d = d; }
    }
    for o in ["cubion", "xion", "boxion", "kion", "cubion labo", "xerboxion"] {
        e.d.quantites.entry(o.into()).or_insert(100);
    }
}

fn garder(e: &mut Etat) {
    let f = fichier();
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    match serde_json::to_string_pretty(&e.d) {
        Ok(s) if std::fs::write(&f, &s).is_ok() => {}
        _ => e.note = format!("✗ impossible d'écrire {}", f.display()),
    }
}

/// Le pack : (composant, catégorie, quantité totale, prix unitaire, unité), et le nombre de bions compté.
pub fn pack(q: &BTreeMap<String, u32>) -> (Vec<(String, String, f64, f64, String)>, u32) {
    let n = |o: &str| *q.get(o).unwrap_or(&0) as f64;
    // le xerboxion = le kit (boxion + xion + cubion + kion) : ses pièces s'ajoutent à celles des objets seuls
    let mut par_objet: BTreeMap<&str, f64> = BTreeMap::new();
    for o in ["cubion", "xion", "boxion", "kion", "cubion labo"] {
        *par_objet.entry(o).or_default() += n(o);
    }
    for o in ["cubion", "xion", "boxion", "kion"] {
        *par_objet.entry(o).or_default() += n("xerboxion");
    }
    let bions = ((["cubion", "xion", "boxion", "kion", "cubion labo", "xerboxion"].iter().map(|o| n(o) * bions_par(o)).sum::<f64>()) * 1.1 - 1e-9).ceil();
    par_objet.insert("bion", bions);
    let mut tot: BTreeMap<&str, f64> = BTreeMap::new();
    for (o, nom) in OBJETS {
        let k = *par_objet.get(o).unwrap_or(&0.0);
        for (c, x) in *nom {
            *tot.entry(c).or_default() += k * x;
        }
    }
    let lignes = COMPOSANTS.iter().filter_map(|(c, cat, p, u)| tot.get(c).filter(|x| **x > 0.0).map(|x| (c.to_string(), cat.to_string(), x.ceil(), *p, u.to_string()))).collect();
    (lignes, bions as u32)
}

/// La demande pour un fournisseur, prête à envoyer.
pub fn demande(f: &Fournisseur, q: &BTreeMap<String, u32>) -> String {
    let (lignes, bions) = pack(q);
    let en = f.langue == "en";
    let mut t = String::new();
    if en {
        t.push_str(&format!("Hello{},\n\nWe are building small modular devices (open source, made in Switzerland) and are preparing a first batch: {} each of our objects, plus {bions} modules. Here is everything we need. Could you study this request and tell us what you can supply: unit price at these quantities, minimum order, lead time, shipping to Switzerland? Partial offers are welcome.\n\n", if f.nom.is_empty() { String::new() } else { format!(" {}", f.nom) }, q.get("cubion").unwrap_or(&100)));
    } else {
        t.push_str(&format!("Bonjour{},\n\nNous construisons de petits appareils modulaires (libres, faits en Suisse) et préparons un premier lot : {} de chacun de nos objets, plus {bions} modules. Voici tout le matériel dont nous avons besoin. Pourriez-vous étudier cette demande et nous dire ce que vous pouvez fournir : le prix unitaire à ces quantités, le minimum de commande, le délai, la livraison en Suisse ? Une offre partielle nous intéresse aussi.\n\n", if f.nom.is_empty() { String::new() } else { format!(" {}", f.nom) }, q.get("cubion").unwrap_or(&100)));
    }
    let mut cat_prec = String::new();
    for (c, cat, x, _, u) in lignes.iter().filter(|l| f.categories.is_empty() || f.categories.contains(&l.1)) {
        if *cat != cat_prec {
            t.push_str(&format!("\n{}\n", cat.to_uppercase()));
            cat_prec = cat.clone();
        }
        let unite = if u == "kg" { " kg" } else { "" };
        t.push_str(&format!("  - {c} : {x}{unite}\n"));
    }
    t.push_str(if en { "\nThank you, we look forward to your answer.\n" } else { "\nMerci, au plaisir de vous lire.\n" });
    t
}

/// Les prix qu'une réponse donne : pour chaque composant nommé dans une ligne, le premier nombre qui suit (CHF, $, €).
pub fn prix_lus(texte: &str) -> Vec<(String, f64)> {
    let mut v = vec![];
    for l in texte.lines() {
        let bas = l.to_lowercase();
        for (c, ..) in COMPOSANTS {
            let nom = c.split('(').next().unwrap_or(c).trim().to_lowercase();
            let premier = nom.split(' ').next().unwrap_or("").to_string();
            let trouve = bas.find(&nom).map(|i| i + nom.len()).or_else(|| (premier.len() >= 4).then(|| bas.find(&premier).map(|i| i + premier.len())).flatten());
            let Some(fin) = trouve else { continue };
            // les nombres qui suivent, sauf ceux du nom lui-même (18650, 512, 7…)
            let dans_nom: Vec<String> = nom.split(|ch: char| !ch.is_ascii_digit()).filter(|x| !x.is_empty()).map(String::from).collect();
            let reste = &bas[fin.min(bas.len())..];
            let mut nb = String::new();
            let mut trouve_prix = None;
            for ch in reste.chars().chain(std::iter::once(' ')) {
                if ch.is_ascii_digit() || ((ch == '.' || ch == ',') && !nb.is_empty()) {
                    nb.push(ch);
                } else if !nb.is_empty() {
                    let n = nb.trim_end_matches(['.', ',']).replace(',', ".");
                    if !dans_nom.iter().any(|d| *d == n) {
                        if let Ok(p) = n.parse::<f64>() { trouve_prix = Some(p); break; }
                    }
                    nb.clear();
                }
            }
            if let Some(p) = trouve_prix {
                v.push((c.to_string(), p));
                break;
            }
        }
    }
    v
}

fn maintenant() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (j, h) = (s / 86400, s % 86400);
    // la date civile (UTC) depuis les jours : l'algorithme de Howard Hinnant
    let z = j as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{d:02}.{m:02}.{y} {:02}:{:02} UTC", h / 3600, h % 3600 / 60)
}

pub fn ui(ui: &mut egui::Ui) {
    let Ok(mut e) = etat().lock() else { return };
    charger(&mut e);
    let mut change = false;
    ui.label(RichText::new("le pack initial : combien de chaque objet").strong());
    ui.horizontal_wrapped(|ui| {
        let cles: Vec<String> = e.d.quantites.keys().cloned().collect();
        for k in cles {
            let v = e.d.quantites.get_mut(&k).unwrap();
            ui.label(k.as_str());
            if ui.add(egui::DragValue::new(v).range(0..=100_000).speed(1.0)).changed() { change = true; }
        }
    });
    let (lignes, bions) = pack(&e.d.quantites);
    let total: f64 = lignes.iter().map(|l| l.2 * l.3).sum();
    ui.label(RichText::new(format!("+ {bions} bions (les faces actives de chaque objet, +10 %) · {} composants · ≈ {:.0} CHF estimés (prix par lot)", lignes.len(), total)).small());
    egui::ScrollArea::vertical().id_salt("pack").max_height(170.0).show(ui, |ui| {
        egui::Grid::new("pack-g").striped(true).num_columns(4).show(ui, |ui| {
            for (c, cat, x, p, u) in &lignes {
                ui.label(RichText::new(cat).small().weak());
                ui.label(c);
                ui.label(RichText::new(format!("{x} {}", if u == "kg" { "kg" } else { "" })).monospace());
                ui.label(RichText::new(format!("≈ {:.0} CHF", x * p)).monospace().weak());
                ui.end_row();
            }
        });
    });
    ui.separator();
    ui.label(RichText::new("les fournisseurs").strong());
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut e.nouveau).hint_text("nom du fournisseur").desired_width(200.0));
        if ui.button("+ ajouter").clicked() && !e.nouveau.trim().is_empty() {
            let nom = e.nouveau.trim().to_string();
            e.d.fournisseurs.push(Fournisseur { nom, langue: "fr".into(), ..Default::default() });
            e.choisi = e.d.fournisseurs.len() - 1;
            e.nouveau.clear();
            change = true;
        }
    });
    if e.d.fournisseurs.is_empty() {
        ui.label(RichText::new("aucun fournisseur pour l'instant : ajoute-les ici (ils restent sur cette machine)").small().weak());
    } else {
        ui.horizontal_wrapped(|ui| {
            for i in 0..e.d.fournisseurs.len() {
                let f = &e.d.fournisseurs[i];
                let rep = f.fil.iter().filter(|m| m.1 != "moi").count();
                let lab = format!("{}{}", f.nom, if rep > 0 { format!(" · {rep}") } else { String::new() });
                if ui.selectable_label(e.choisi == i, lab).clicked() { e.choisi = i; }
            }
        });
        let i = e.choisi.min(e.d.fournisseurs.len() - 1);
        let q = e.d.quantites.clone();
        let cats: Vec<String> = { let mut c: Vec<String> = lignes.iter().map(|l| l.1.clone()).collect(); c.dedup(); c.sort(); c.dedup(); c };
        let mut note = None;
        let mut reponse = std::mem::take(&mut e.reponse);
        {
            let f = &mut e.d.fournisseurs[i];
            ui.horizontal(|ui| {
                ui.label("contact");
                if ui.add(egui::TextEdit::singleline(&mut f.contact).hint_text("WhatsApp, courriel, site").desired_width(220.0)).changed() { change = true; }
                if ui.selectable_label(f.langue != "en", "fr").clicked() { f.langue = "fr".into(); change = true; }
                if ui.selectable_label(f.langue == "en", "en").clicked() { f.langue = "en".into(); change = true; }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("on lui demande :").small());
                for c in &cats {
                    let mut oui = f.categories.is_empty() || f.categories.contains(c);
                    if ui.checkbox(&mut oui, RichText::new(c).small()).changed() {
                        if f.categories.is_empty() { f.categories = cats.clone(); }
                        if oui { f.categories.push(c.clone()); } else { f.categories.retain(|x| x != c); }
                        f.categories.sort();
                        f.categories.dedup();
                        if f.categories.len() == cats.len() { f.categories.clear(); }
                        change = true;
                    }
                }
            });
            let texte = demande(f, &q);
            ui.horizontal(|ui| {
                if ui.button("⧉ copier la demande").clicked() {
                    ui.ctx().copy_text(texte.clone());
                    note = Some("la demande est copiée : colle-la dans WhatsApp ou un courriel".to_string());
                }
                if ui.button("✓ envoyée").on_hover_text("la noter dans son fil").clicked() {
                    f.fil.push((maintenant(), "moi".into(), texte.clone()));
                    change = true;
                }
                if ui.button("↓ en .txt").clicked() {
                    let p = xbench::home().join("fournisseurs").join(format!("demande-{}.txt", f.nom.replace(['/', '\\', ' '], "-")));
                    let _ = std::fs::create_dir_all(p.parent().unwrap());
                    note = Some(match std::fs::write(&p, &texte) { Ok(_) => format!("écrite : {}", p.display()), Err(err) => format!("✗ {err}") });
                }
            });
            egui::CollapsingHeader::new("la demande").id_salt("demande").show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| { ui.label(RichText::new(&texte).monospace().size(11.0)); });
            });
            ui.label(RichText::new("son fil (colle sa réponse : elle entre comme dans tmux)").small());
            egui::ScrollArea::vertical().id_salt("fil").max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
                for (quand, qui, t) in &f.fil {
                    let c = if qui == "moi" { Color32::from_rgb(170, 190, 185) } else { Color32::from_rgb(225, 235, 230) };
                    let court: String = if qui == "moi" { "(la demande)".into() } else { t.clone() };
                    ui.label(RichText::new(format!("{quand} · {qui} : {court}")).size(11.5).color(c));
                    if qui != "moi" {
                        for (comp, p) in prix_lus(t) {
                            ui.label(RichText::new(format!("    → {comp} : {p}")).monospace().size(11.0).color(Color32::from_rgb(140, 220, 170)));
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::multiline(&mut reponse).hint_text("sa réponse").desired_rows(2).desired_width(360.0));
                if ui.button("▸ entrer").clicked() && !reponse.trim().is_empty() {
                    f.fil.push((maintenant(), f.nom.clone(), reponse.trim().to_string()));
                    reponse.clear();
                    change = true;
                }
            });
        }
        e.reponse = reponse;
        if let Some(n) = note { e.note = n; }
    }
    if !e.note.is_empty() { ui.label(RichText::new(&e.note).small().color(Color32::from_rgb(140, 220, 170))); }
    ui.label(RichText::new("◇ bientôt : les réponses par un bot WhatsApp, et les kits du ploxion market calculés depuis ce pack").small().weak());
    if change { garder(&mut e); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pack_100() {
        let mut q = BTreeMap::new();
        for o in ["cubion", "xion", "boxion", "kion", "cubion labo", "xerboxion"] { q.insert(o.to_string(), 100); }
        let (l, b) = pack(&q);
        assert_eq!(b, 3080); // (300 + 300 + 200 + 300 + 600 + 1100) × 1,1
        let pc = l.iter().find(|x| x.0.starts_with("mini-PC")).unwrap().2;
        assert_eq!(pc, 300.0); // 100 boxions + 100 cubions labo + 100 xerboxions
    }
    #[test]
    fn lire_un_prix() {
        let v = prix_lus("ESP32-C3 SuperMini: 1.85 USD each\nfilament PLA 14,50 CHF/kg\ncellule 18650 : 2.9");
        assert!(v.contains(&("ESP32-C3 SuperMini".to_string(), 1.85)));
        assert!(v.contains(&("filament PLA".to_string(), 14.5)));
        assert!(v.contains(&("cellule 18650".to_string(), 2.9)));
    }
}
