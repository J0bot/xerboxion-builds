//! ◈ le gardien dans xb labo (12.12.2026). RS-7 : « il faudrait que je voie dans xb labo tous les bails par rapport à ça » ;
//! « xb réseau : si ça s'éteint et se rallume, il faut que ça remarche tout seul ». Une face du cube, ◈ gardien : le même état que
//! `xb gardien` (etat/gardien-etat.json écrit par le gardien chaque fois qu'il change, etat/gardien.json la liste, etat/reseau.json le
//! réseau, etat/gardien.log son journal), relu toutes les 2 s tant que la face est ouverte. Et xb labo lance le gardien s'il ne tourne
//! pas : au démarrage, puis chaque minute (le gardien est seul par machine : son verrou, l'UDP 127.0.0.1:8756).
//! Le plan : docs/RESEAU-QUI-SE-REPARE.md (pas 2 et 3).

use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{GRIS, ORANGE, ROUGE, VERT};

const PORT: u16 = 8756;
const BLEU: Color32 = Color32::from_rgb(110, 180, 235);

fn etat_dir() -> PathBuf {
    xbench::home().join("etat")
}

fn ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn tourne() -> bool {
    std::net::UdpSocket::bind(("127.0.0.1", PORT)).is_err()
}

fn lire(f: &Path) -> Value {
    std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

/// Les dernières lignes du journal du gardien (ses départs, ses morts, ses relances, le réseau qui part et revient).
fn queue(f: &Path, n: usize) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut o) = std::fs::File::open(f) else { return vec![] };
    let t = o.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = o.seek(SeekFrom::Start(t.saturating_sub(8192)));
    let mut b = vec![];
    let _ = o.read_to_end(&mut b);
    let s = String::from_utf8_lossy(&b).to_string();
    let l: Vec<String> = s.lines().filter(|x| !x.trim().is_empty()).map(String::from).collect();
    l[l.len().saturating_sub(n)..].to_vec()
}

fn duree(ms: u64) -> String {
    let s = ms / 1000;
    if s < 90 {
        format!("{s} s")
    } else if s < 5400 {
        format!("{} min", s / 60)
    } else if s < 172_800 {
        format!("{} h {} min", s / 3600, (s % 3600) / 60)
    } else {
        format!("{} j", s / 86400)
    }
}

// ─────────────────────────────────────────── xb labo lance le gardien s'il ne tourne pas

fn lancer_gardien() {
    let mut c = crate::labo::xb_cmd_pub();
    c.args(["gardien", "lancer"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        // à part du terminal qui a lancé xb labo : un Ctrl+C là-bas ne l'emporte pas
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let _ = c.spawn();
}

/// Au démarrage de xb labo (une fois) : un fil qui regarde chaque minute si le gardien tourne, et le lance sinon. Un xb trop ancien
/// (sans « xb gardien ») : il n'insiste pas, un essai toutes les 30 min.
pub fn veiller() {
    static PARTI: AtomicBool = AtomicBool::new(false);
    if PARTI.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("gardien-veille".into()).spawn(|| {
        std::thread::sleep(Duration::from_secs(3));
        loop {
            let mut pause = Duration::from_secs(60);
            if !tourne() {
                lancer_gardien();
                std::thread::sleep(Duration::from_secs(5));
                if !tourne() {
                    pause = Duration::from_secs(1800);
                }
            }
            std::thread::sleep(pause);
        }
    });
}

// ─────────────────────────────────────────── la face ◈ gardien

#[derive(Default)]
struct Vue {
    lu: Option<Instant>,
    tourne: bool,
    etat: Value,
    liste: Value,
    reseau: Value,
    journal: Vec<String>,
    /// la sortie de la dernière commande (allumer, éteindre, installer), et si elle tourne encore
    sortie: String,
    en_cours: bool,
}

fn vue() -> &'static Mutex<Vue> {
    static V: OnceLock<Mutex<Vue>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(Vue::default()))
}

fn relire(v: &mut Vue) {
    let d = etat_dir();
    v.tourne = tourne();
    v.etat = lire(&d.join("gardien-etat.json"));
    v.liste = lire(&d.join("gardien.json"));
    v.reseau = lire(&d.join("reseau.json"));
    v.journal = queue(&d.join("gardien.log"), 8);
    v.lu = Some(Instant::now());
}

/// Une commande xb (allumer, éteindre, installer…) dans un fil ; sa sortie s'affiche sous la face.
fn faire(ctx: &egui::Context, args: Vec<String>) {
    if let Ok(mut v) = vue().lock() {
        if v.en_cours {
            return;
        }
        v.en_cours = true;
        v.sortie = format!("$ xb {}", args.join(" "));
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let o = crate::labo::xb_cmd_pub().args(&args).env("NO_COLOR", "1").output();
        let t = match o {
            Ok(o) => format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
            Err(e) => format!("xb ne se lance pas : {e}"),
        };
        let mut propre = String::new();
        let mut dans = false;
        for ch in t.chars() {
            if ch == '\u{1b}' {
                dans = true;
                continue;
            }
            if dans {
                if ch.is_ascii_alphabetic() {
                    dans = false;
                }
                continue;
            }
            propre.push(ch);
        }
        if let Ok(mut v) = vue().lock() {
            v.sortie = propre.lines().map(|l| l.trim_end()).filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
            v.en_cours = false;
            v.lu = None;
        }
        ctx.request_repaint();
    });
}

fn couleur(etat: &str) -> (&'static str, Color32) {
    match etat {
        "vivant" => ("●", VERT),
        "ailleurs" => ("●", BLEU),
        "mort" => ("✗", ORANGE),
        "eteint" => ("◌", GRIS),
        _ => ("◌", ORANGE),
    }
}

/// Ce qu'on dit d'un enfant (le même texte que `xb gardien`).
fn dit(e: &Value, maintenant: u64) -> String {
    let etat = e["etat"].as_str().unwrap_or("");
    let note = e["note"].as_str().unwrap_or("");
    let depuis = e["depuis"].as_u64().map(|d| duree(maintenant.saturating_sub(d)));
    let mut s = match etat {
        "vivant" if e["sorte"] == "maintien" => format!("allumé{}", e["allume_vu"].as_u64().map(|v| format!(" (vu il y a {})", duree(maintenant.saturating_sub(v)))).unwrap_or_default()),
        "vivant" => format!("vivant{}", depuis.map(|d| format!(" depuis {d}")).unwrap_or_default()),
        "ailleurs" => "tenu ailleurs (lancé à la main, ou un ancien démarrage)".to_string(),
        "mort" if e["sorte"] == "maintien" => format!("éteint{}", if note.is_empty() { String::new() } else { format!(" : {note}") }),
        "mort" => format!("mort, relancé {}", e["prochain"].as_u64().map(|p| if p > maintenant { format!("dans {}", duree(p - maintenant)) } else { "maintenant".into() }).unwrap_or_default()),
        "eteint" => "éteint".to_string(),
        _ => if note.is_empty() { "en attente".to_string() } else { note.to_string() },
    };
    let r = e["relances"].as_u64().unwrap_or(0);
    if r > 0 || etat == "vivant" {
        s.push_str(&format!(" · {r} relance{}", if r > 1 { "s" } else { "" }));
    }
    if etat == "mort" && e["sorte"] != "maintien" && !note.is_empty() {
        s.push_str(&format!(" · « {note} »"));
    }
    s
}

pub fn ui(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let Ok(mut v) = vue().lock() else { return };
    if v.lu.map(|t| t.elapsed() > Duration::from_secs(2)).unwrap_or(true) {
        relire(&mut v);
    }
    ctx.request_repaint_after(Duration::from_secs(2));
    let maintenant = ms();
    let e = v.etat.clone();
    let frais = e.is_object() && e["arrete"].is_null();
    let mut action: Option<Vec<String>> = None;

    // le gardien lui-même
    ui.horizontal_wrapped(|ui| {
        if v.tourne && frais {
            ui.label(RichText::new("◈ le gardien").color(VERT).strong());
            ui.label(RichText::new(format!(
                "de {} : tourne depuis {}",
                e["machine"].as_str().unwrap_or(""),
                duree(maintenant.saturating_sub(e["depuis"].as_u64().unwrap_or(maintenant)))
            )));
            ui.label(RichText::new(format!("pid {} · xb {} · mode {}", e["pid"], e["xb"].as_str().unwrap_or("?"), e["mode"].as_str().unwrap_or("?"))).small().weak());
        } else if v.tourne {
            ui.label(RichText::new("◈ un gardien tourne ici (pas encore d'état écrit)").color(VERT));
        } else {
            ui.label(RichText::new("◌ le gardien ne tourne pas").color(ORANGE).strong());
            if ui.button("▸ lancer").on_hover_text("i : xb gardien lancer (xb labo le relance aussi chaque minute)").clicked() {
                lancer_gardien();
                v.lu = None;
            }
        }
    });

    // le réseau
    let r = if v.tourne && frais { e["reseau"].clone() } else { v.reseau.clone() };
    if r.is_object() {
        let (g, c) = match r["etat"].as_str().unwrap_or("") {
            "internet" => ("●", VERT),
            "local" => ("◐", ORANGE),
            _ => ("◌", ROUGE),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("⬡ réseau").strong());
            ui.label(RichText::new(g).color(c));
            ui.label(RichText::new(format!("{} depuis {}", r["mot"].as_str().unwrap_or(""), duree(maintenant.saturating_sub(r["depuis"].as_u64().unwrap_or(maintenant))))).color(c));
            let adr = match (r["ip_locale"].as_str(), r["passerelle"].as_str()) {
                (Some(i), Some(p)) => format!("{i} → passerelle {p}"),
                (Some(i), None) => i.to_string(),
                _ => String::new(),
            };
            if !adr.is_empty() {
                ui.label(RichText::new(adr).small().weak());
            }
            let n = r["retours"].as_u64().unwrap_or(0);
            if n > 0 {
                ui.label(RichText::new(format!("· {n} retour{} d'Internet", if n > 1 { "s" } else { "" })).small().weak());
            }
        });
    }
    ui.separator();

    // les enfants : ce qui tourne, depuis quand, les relances ; un bouton pour allumer ou éteindre
    let enfants: Vec<Value> = if v.tourne && frais {
        e["enfants"].as_array().cloned().unwrap_or_default()
    } else {
        v.liste["enfants"].as_array().cloned().unwrap_or_default().into_iter().map(|mut x| {
            let actif = x["actif"].as_bool().unwrap_or(false);
            x["etat"] = Value::from(if actif { "attente" } else { "eteint" });
            x["note"] = Value::from(if actif { "retenu (le gardien le lancera)" } else { "" });
            if x["commande"].is_null() {
                let a: Vec<String> = x["args"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default();
                x["commande"] = Value::from(format!("xb {}", a.join(" ")));
            }
            x
        }).collect()
    };
    egui::Grid::new("gardien-enfants").num_columns(4).spacing([10.0, 6.0]).striped(true).show(ui, |ui| {
        for x in &enfants {
            let etat = x["etat"].as_str().unwrap_or("");
            let (g, c) = couleur(etat);
            ui.label(RichText::new(g).color(c));
            ui.vertical(|ui| {
                ui.label(RichText::new(x["titre"].as_str().unwrap_or("")).strong());
                ui.label(RichText::new(x["commande"].as_str().unwrap_or("")).monospace().small().weak());
            });
            ui.add(egui::Label::new(RichText::new(dit(x, maintenant)).color(c)).wrap());
            let nom = x["nom"].as_str().unwrap_or("").to_string();
            let actif = x["actif"].as_bool().unwrap_or(false);
            if actif {
                if ui.small_button("◼ éteindre").on_hover_text(format!("i : xb gardien eteindre {nom} (le gardien l'arrête et ne le relance plus)")).clicked() {
                    action = Some(vec!["gardien".into(), "eteindre".into(), nom]);
                }
            } else if ui.small_button("▸ allumer").on_hover_text(format!("i : xb gardien allumer {nom} (le gardien le lance, et le relance s'il meurt)")).clicked() {
                action = Some(vec!["gardien".into(), "allumer".into(), nom]);
            }
            ui.end_row();
        }
    });
    ui.separator();

    // le démarrage avec la machine, et ce qui démarre par ailleurs
    let dem = &e["demarrage"];
    ui.horizontal_wrapped(|ui| {
        if dem["installe"].as_bool().unwrap_or(false) {
            ui.label(RichText::new("✓ au démarrage :").color(VERT));
            ui.label(RichText::new(dem["comment"].as_str().unwrap_or("")).small());
        } else {
            ui.label(RichText::new("◌ pas encore au démarrage de la machine").color(ORANGE));
            if ui.button("▣ installer").on_hover_text("i : xb gardien installer (sans droits d'administrateur : Windows, le dossier Démarrage et une tâche toutes les 5 min ; Linux, systemd --user)").clicked() {
                action = Some(vec!["gardien".into(), "installer".into()]);
            }
        }
    });
    if let Some(a) = e["ailleurs"].as_array().filter(|a| !a.is_empty()) {
        let t: Vec<String> = a.iter().map(|x| format!("{} ({})", x["nom"].as_str().unwrap_or(""), x["etat"].as_str().unwrap_or(""))).collect();
        ui.label(RichText::new(format!("démarre aussi par ailleurs : {}", t.join(" · "))).small().weak());
    }

    // le journal : les derniers départs, morts, relances, et le réseau qui part et revient
    if !v.journal.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new("le journal (etat/gardien.log)").small().weak());
        egui::ScrollArea::vertical().id_salt("gardien-journal").max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
            for l in &v.journal {
                // l'heure ISO raccourcie (UTC) : 2026-12-12T10:04:05.000Z ▸ … → 10:04:05 ▸ …
                let (h, reste) = l.split_once(' ').unwrap_or(("", l));
                let h = h.get(11..19).unwrap_or(h);
                ui.label(RichText::new(format!("{h}  {reste}")).monospace().size(11.0));
            }
        });
    }
    if !v.sortie.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(&v.sortie).monospace().size(11.0).color(GRIS));
    }
    if v.en_cours {
        ui.label(RichText::new("⧗ …").weak());
    }
    drop(v);
    if let Some(a) = action {
        faire(&ctx, a);
    }
}
