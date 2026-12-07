//! ⊕ jeux : le lanceur de tout (07.12.2026). RS-7 : « ouvrir Watch Dogs depuis le xer, ouvrir Minecraft ; détecter les jeux Steam et les jeux
//! de toutes les plateformes ; un launcher de tout et n'importe quoi ».
//!   Steam   : ses bibliothèques (libraryfolders.vdf), chaque appmanifest_<id>.acf → steam://rungameid/<id>
//!   Epic    : ses manifestes (ProgramData\Epic\…\Manifests\*.item) → com.epicgames.launcher://apps/…?action=launch
//!   Minecraft : le lanceur (minecraft: sous Windows, minecraft-launcher sous Linux)
//!   à la main : n'importe quel programme (« + ajouter »), gardé dans <xerboxion>/jeux.json

use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Clone)]
struct Jeu {
    nom: String,
    source: &'static str,
    lancer: String,
}

#[derive(Default)]
struct Etat {
    jeux: Vec<Jeu>,
    lu: bool,
    cherche: String,
    ajout: String,
    note: String,
}

fn etat() -> &'static Mutex<Etat> {
    static E: OnceLock<Mutex<Etat>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(Etat::default()))
}

/// Les valeurs "clé" "valeur" d'un fichier VDF/ACF de Steam (une ligne à la fois suffit ici).
fn vdf(t: &str, cle: &str) -> Vec<String> {
    t.lines().filter_map(|l| {
        let p: Vec<&str> = l.split('"').collect();
        (p.len() >= 4 && p[1].eq_ignore_ascii_case(cle)).then(|| p[3].replace("\\\\", "\\"))
    }).collect()
}

fn steam() -> Vec<Jeu> {
    let mut racines: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for p in [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"] {
            racines.push(PathBuf::from(p));
        }
    } else if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        racines.push(h.join(".steam/steam"));
        racines.push(h.join(".local/share/Steam"));
    }
    let mut libs: Vec<PathBuf> = vec![];
    for r in &racines {
        if let Ok(t) = std::fs::read_to_string(r.join("steamapps").join("libraryfolders.vdf")) {
            for p in vdf(&t, "path") {
                libs.push(PathBuf::from(p));
            }
        }
        libs.push(r.clone());
    }
    // les bibliothèques sur d'autres disques (ex. Y:\SteamLibrary), même sans Steam installé à l'endroit habituel
    if cfg!(windows) {
        for l in b'C'..=b'Z' {
            libs.push(PathBuf::from(format!("{}:\\SteamLibrary", l as char)));
        }
    }
    libs.sort();
    libs.dedup();
    let mut v = vec![];
    for l in libs {
        for e in std::fs::read_dir(l.join("steamapps")).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("appmanifest_") && n.ends_with(".acf") {
                if let Ok(t) = std::fs::read_to_string(e.path()) {
                    let (id, nom) = (vdf(&t, "appid").into_iter().next(), vdf(&t, "name").into_iter().next());
                    if let (Some(id), Some(nom)) = (id, nom) {
                        if nom.contains("Redistributable") || nom.starts_with("Proton") || nom.starts_with("Steam Linux Runtime") || nom.contains("Steamworks") {
                            continue;
                        }
                        if !v.iter().any(|j: &Jeu| j.lancer.ends_with(&format!("/{id}"))) {
                            v.push(Jeu { nom, source: "Steam", lancer: format!("steam://rungameid/{id}") });
                        }
                    }
                }
            }
        }
    }
    v
}

fn epic() -> Vec<Jeu> {
    let d = PathBuf::from(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests");
    let mut v = vec![];
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if e.path().extension().map(|x| x == "item").unwrap_or(false) {
            if let Ok(j) = std::fs::read_to_string(e.path()).map(|t| serde_json::from_str::<serde_json::Value>(&t).unwrap_or_default()) {
                let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
                if !s("DisplayName").is_empty() {
                    v.push(Jeu { nom: s("DisplayName"), source: "Epic", lancer: format!("com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true", s("CatalogNamespace"), s("CatalogItemId"), s("AppName")) });
                }
            }
        }
    }
    v
}

/// Prism Launcher : ses instances Minecraft (instances/<id>/instance.cfg, « name= »), lancées par « prismlauncher -l <id> ».
fn prism() -> Vec<Jeu> {
    let (donnees, exes): (Option<PathBuf>, Vec<PathBuf>) = if cfg!(windows) {
        let app = std::env::var_os("APPDATA").map(PathBuf::from);
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        (app.map(|a| a.join("PrismLauncher")), local.map(|l| vec![l.join("Programs").join("PrismLauncher").join("prismlauncher.exe")]).unwrap_or_default())
    } else {
        let h = std::env::var_os("HOME").map(PathBuf::from);
        (h.as_ref().map(|h| h.join(".local/share/PrismLauncher")), vec![PathBuf::from("/usr/bin/prismlauncher"), PathBuf::from("/usr/local/bin/prismlauncher")])
    };
    let Some(d) = donnees else { return vec![] };
    let exe = exes.into_iter().find(|e| e.is_file()).or_else(|| { let p = d.join(if cfg!(windows) { "prismlauncher.exe" } else { "prismlauncher" }); p.is_file().then_some(p) }).map(|p| p.display().to_string()).unwrap_or_else(|| "prismlauncher".into());
    let mut v = vec![Jeu { nom: "Prism Launcher".into(), source: "Minecraft", lancer: format!("exe:{exe}") }];
    for e in std::fs::read_dir(d.join("instances")).into_iter().flatten().flatten() {
        let cfg = std::fs::read_to_string(e.path().join("instance.cfg")).unwrap_or_default();
        let Some(nom) = cfg.lines().find_map(|l| l.strip_prefix("name=")).map(|s| s.trim().to_string()) else { continue };
        let id = e.file_name().to_string_lossy().to_string();
        v.push(Jeu { nom: format!("Minecraft · {nom}"), source: "Prism", lancer: format!("exe:{exe}\t-l\t{id}") });
    }
    v
}

fn fichier() -> PathBuf {
    xbench::home().join("jeux.json")
}

fn a_la_main() -> Vec<Jeu> {
    std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str::<Vec<(String, String)>>(&t).ok()).unwrap_or_default().into_iter().map(|(nom, lancer)| Jeu { nom, source: "à toi", lancer }).collect()
}

fn lire() -> Vec<Jeu> {
    let mut v = vec![];
    v.extend(a_la_main());
    v.extend(steam());
    v.extend(epic());
    v.extend(prism());
    v.push(Jeu { nom: "Minecraft".into(), source: "Minecraft", lancer: if cfg!(windows) { "minecraft:".into() } else { "minecraft-launcher".into() } });
    v
}

pub fn ui(ui: &mut egui::Ui) {
    let Ok(mut e) = etat().lock() else { return };
    if !e.lu {
        e.lu = true;
        e.jeux = lire();
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut e.cherche).hint_text("chercher un jeu").desired_width(220.0));
        if ui.small_button("↻").on_hover_text("relire Steam, Epic…").clicked() {
            e.lu = false;
        }
        ui.label(RichText::new(format!("{} jeux", e.jeux.len())).small().weak());
    });
    let q = e.cherche.to_lowercase();
    let mut lancer = None;
    egui::ScrollArea::vertical().id_salt("jeux").max_height(320.0).show(ui, |ui| {
        for j in e.jeux.iter().filter(|j| q.is_empty() || j.nom.to_lowercase().contains(&q)) {
            ui.horizontal(|ui| {
                if ui.button(format!("▶ {}", j.nom)).clicked() {
                    lancer = Some(j.clone());
                }
                ui.label(RichText::new(j.source).small().weak());
            });
        }
    });
    if let Some(j) = lancer {
        let ok = if let Some(r) = j.lancer.strip_prefix("exe:") {
            let mut p = r.split('\t');
            let exe = p.next().unwrap_or("");
            std::process::Command::new(exe).args(p).spawn().is_ok()
        } else if j.lancer.contains("://") || j.lancer.ends_with(':') {
            crate::medias::ouvrir(&j.lancer)
        } else {
            std::process::Command::new(&j.lancer).spawn().is_ok()
        };
        e.note = if ok { format!("▶ {}", j.nom) } else { format!("✗ {} ne se lance pas", j.nom) };
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut e.ajout).hint_text("un programme : son chemin (.exe), ou une adresse").desired_width(320.0));
        if ui.button("+ ajouter").clicked() && !e.ajout.trim().is_empty() {
            let chemin = e.ajout.trim().trim_matches('"').to_string();
            let nom = std::path::Path::new(&chemin).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or(chemin.clone());
            let mut l: Vec<(String, String)> = a_la_main().into_iter().map(|j| (j.nom, j.lancer)).collect();
            l.push((nom, chemin));
            let _ = std::fs::write(fichier(), serde_json::to_string_pretty(&l).unwrap_or_default());
            e.ajout.clear();
            e.lu = false;
        }
    });
    if !e.note.is_empty() {
        ui.label(RichText::new(&e.note).small());
    }
}
