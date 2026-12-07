//! Les tsoins natifs (07.12.2026). RS-7 : « il faut implémenter la machine à tsoins et le tsoin engine : le xer de base est en mode chill-tekk,
//! mais on le met en mode xerboxion pour que chaque action, chaque bouton pressé, chaque mouvement de la souris, la molette, tout soit
//! précisément enregistré, pour pouvoir rejouer un tsoin : on commence à enregistrer de vrais tsoins, des tsoins natifs ».
//!
//! Le mode xerboxion (par défaut) : chaque évènement d'entrée qu'egui reçoit (touches, texte, souris, clics, molette, fichiers déposés…)
//! est écrit, à la milliseconde, dans <xerboxion>/tsoins/<début>.tsoin.jsonl :
//!   1re ligne {"tsoin":1,"debut":…,"machine":…,"ecran":[l,h]} ; puis {"t":<ms depuis le début>,"e":<l'évènement egui>} par évènement.
//! Le mode chill-tekk : rien n'est enregistré. Rejouer : les évènements du tsoin sont réinjectés à leur instant, comme s'ils arrivaient.
//! Ces fichiers restent sur cette machine (ils contiennent ce que tu tapes).

use eframe::egui;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

pub struct Machine {
    pub xerboxion: bool,
    debut: Option<Instant>,
    fichier: Option<std::io::BufWriter<std::fs::File>>,
    pub nom: String,
    pub n: u64,
    rejeu: Option<(Vec<(f64, egui::Event)>, Instant, usize)>,
}

pub static MACHINE: Mutex<Machine> = Mutex::new(Machine { xerboxion: true, debut: None, fichier: None, nom: String::new(), n: 0, rejeu: None });

pub fn dossier() -> PathBuf {
    xbench::home().join("tsoins")
}

fn ouvrir(m: &mut Machine, ecran: egui::Vec2) {
    let d = dossier();
    let _ = std::fs::create_dir_all(&d);
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|x| x.as_secs()).unwrap_or(0);
    let f = d.join(format!("{s}.tsoin.jsonl"));
    if let Ok(h) = std::fs::File::create(&f) {
        let mut w = std::io::BufWriter::new(h);
        let machine = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
        let _ = writeln!(w, "{}", serde_json::json!({"tsoin": 1, "debut": s, "machine": machine, "ecran": [ecran.x, ecran.y]}));
        m.fichier = Some(w);
        m.debut = Some(Instant::now());
        m.nom = f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        m.n = 0;
    }
}

/// Appelé par eframe avant chaque image, avec les évènements bruts : le rejeu les complète, l'enregistrement les écrit.
pub fn crochet(raw: &mut egui::RawInput) {
    let Ok(mut m) = MACHINE.lock() else { return };
    // le rejeu : les évènements dont l'instant est venu
    let mut fini = false;
    if let Some((evs, t0, i)) = m.rejeu.as_mut() {
        let maintenant = t0.elapsed().as_secs_f64() * 1000.0;
        while *i < evs.len() && evs[*i].0 <= maintenant {
            raw.events.push(evs[*i].1.clone());
            *i += 1;
        }
        fini = *i >= evs.len();
    }
    if fini {
        m.rejeu = None;
    }
    if !m.xerboxion || raw.events.is_empty() {
        return;
    }
    if m.fichier.is_none() {
        let ecran = raw.screen_rect.map(|r| r.size()).unwrap_or_default();
        ouvrir(&mut m, ecran);
    }
    let t = m.debut.map(|d| d.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0);
    let evs: Vec<egui::Event> = raw.events.clone();
    let mut n = 0;
    if let Some(w) = m.fichier.as_mut() {
        for e in &evs {
            if let Ok(j) = serde_json::to_string(e) {
                let _ = writeln!(w, "{{\"t\":{t:.1},\"e\":{j}}}");
                n += 1;
            }
        }
        let _ = w.flush();
    }
    m.n += n;
}

pub fn basculer() {
    if let Ok(mut m) = MACHINE.lock() {
        m.xerboxion = !m.xerboxion;
        if !m.xerboxion {
            m.fichier = None;
            m.debut = None;
        }
    }
}

/// Les tsoins enregistrés ici, du plus récent au plus ancien : (fichier, nombre d'évènements, durée en s).
pub fn liste() -> Vec<(PathBuf, usize, f64)> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dossier()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".tsoin.jsonl")).collect();
    v.sort();
    v.reverse();
    v.into_iter().take(30).map(|p| {
        let (mut n, mut fin) = (0usize, 0f64);
        if let Ok(f) = std::fs::File::open(&p) {
            for l in std::io::BufReader::new(f).lines().map_while(Result::ok).skip(1) {
                n += 1;
                if let Some(t) = serde_json::from_str::<serde_json::Value>(&l).ok().and_then(|j| j["t"].as_f64()) {
                    fin = t;
                }
            }
        }
        (p, n, fin / 1000.0)
    }).collect()
}

/// Rejoue un tsoin (ses évènements, à leurs instants). Pendant le rejeu, l'enregistrement s'arrête (sinon le tsoin s'enregistrerait lui-même).
pub fn rejouer(p: &PathBuf) -> Result<usize, String> {
    let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut evs = vec![];
    for l in std::io::BufReader::new(f).lines().map_while(Result::ok).skip(1) {
        let j: serde_json::Value = serde_json::from_str(&l).map_err(|e| e.to_string())?;
        if let (Some(t), Ok(e)) = (j["t"].as_f64(), serde_json::from_value::<egui::Event>(j["e"].clone())) {
            evs.push((t, e));
        }
    }
    let n = evs.len();
    let mut m = MACHINE.lock().map_err(|_| "verrou")?;
    m.xerboxion = false;
    m.fichier = None;
    m.rejeu = Some((evs, Instant::now(), 0));
    Ok(n)
}

pub fn en_rejeu() -> bool {
    MACHINE.lock().map(|m| m.rejeu.is_some()).unwrap_or(false)
}
