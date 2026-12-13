//! xb xion ir (07.12.2026). L'infrarouge du xion, sur le cœur Rust de Mysonied (dist/infrarouge : NEC, Samsung, Sony, RC5, RC6, Panasonic,
//! le brut ; Pronto, Flipper). RS-7 : « Mysonied a cracké la partie IR du xion : l'incorporer à xb ».
//!   xb xion ir                         l'état : les récepteurs et émetteurs de cette machine, les boutons appris
//!   xb xion ir lire                    écouter une touche de télécommande : le protocole, l'adresse, la commande
//!   xb xion ir apprendre <nom>         écouter, puis garder le bouton sous ce nom (<xerboxion>/etat/ir.json)
//!   xb xion ir <nom>                   rejouer un bouton appris
//!   xb xion ir envoyer NEC 0x04 0x08   émettre un code
//! Sur le Pi (xion-2), l'image de xb active gpio-ir (réception, broche 17) et gpio-ir-tx (émission, broche 18) : /dev/lirc*. xb passe par
//! ir-ctl (v4l-utils : sudo apt install v4l-utils). Ailleurs (Windows, une ESP32 en USB) : le ploxion ◉ Infrarouge du labo.

use crate::{conf, term};
use serde_json::Value;
use std::process::Command;

fn fichier() -> std::path::PathBuf {
    conf::home().join("etat").join("ir.json")
}

fn boutons() -> serde_json::Map<String, Value> {
    std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn appareils() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/dev").into_iter().flatten().flatten().map(|e| e.path().display().to_string()).filter(|p| p.starts_with("/dev/lirc")).collect();
    v.sort();
    v
}

fn ir_ctl() -> bool {
    Command::new("ir-ctl").arg("--help").output().map(|o| o.status.success() || !o.stdout.is_empty()).unwrap_or(false)
}

/// « +9000 -4500 +560 … » (ir-ctl -r) → les durées en µs, marque d'abord.
pub fn durees_ir_ctl(t: &str) -> Vec<u32> {
    let mut v = vec![];
    for m in t.split_whitespace() {
        let (signe, n) = m.split_at(m.len().min(1));
        if (signe == "+" || signe == "-") && !n.is_empty() {
            if let Ok(x) = n.parse::<u32>() {
                if v.is_empty() && signe == "-" {
                    continue;
                }
                v.push(x);
            }
        } else if m.starts_with("timeout") {
            break;
        }
    }
    v
}

fn lire_une() -> Result<Vec<u32>, String> {
    if !cfg!(target_os = "linux") {
        return Err("ici pas de /dev/lirc : sous Windows, le ploxion ◉ Infrarouge du labo (une ESP32 en USB)".into());
    }
    let ap = appareils();
    let Some(rx) = ap.first() else { return Err("pas de récepteur IR (/dev/lirc0) : sur le Pi, dtoverlay=gpio-ir,gpio_pin=17 (l'image de xb le met)".into()) };
    if !ir_ctl() {
        return Err("ir-ctl manque : sudo apt install v4l-utils".into());
    }
    println!("  ◌ pointe la télécommande vers le récepteur et appuie sur une touche (10 s)…");
    let o = Command::new("timeout").args(["10", "ir-ctl", "-d", rx, "-r", "--one-shot"]).output().map_err(|e| e.to_string())?;
    let t = String::from_utf8_lossy(&o.stdout).to_string();
    let d = durees_ir_ctl(&t);
    if d.len() < 3 {
        return Err("rien reçu (la touche, la distance, le récepteur sur la broche 17 ?)".into());
    }
    Ok(d)
}

fn emettre(d: &[u32]) -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("ici pas de /dev/lirc : le ploxion ◉ Infrarouge du labo".into());
    }
    let ap = appareils();
    // l'émetteur : le dernier /dev/lirc (gpio-ir-tx vient après le récepteur)
    let Some(tx) = ap.last() else { return Err("pas d'émetteur IR : dtoverlay=gpio-ir-tx,gpio_pin=18".into()) };
    if !ir_ctl() {
        return Err("ir-ctl manque : sudo apt install v4l-utils".into());
    }
    let mut t = String::new();
    for (i, x) in d.iter().enumerate() {
        t.push_str(&format!("{}{}\n", if i % 2 == 0 { "+" } else { "-" }, x));
    }
    let f = conf::home().join("etat").join("ir-envoi.txt");
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    std::fs::write(&f, t).map_err(|e| e.to_string())?;
    let ok = Command::new("ir-ctl").args(["-d", tx]).arg(format!("--send={}", f.display())).status().map(|s| s.success()).unwrap_or(false);
    if ok { Ok(()) } else { Err(format!("ir-ctl a refusé d'émettre sur {tx}")) }
}

/// Un fichier .ir (Flipper) → les boutons, rangés sous « <télécommande>/<bouton> » dans ir.json. Rend le nombre importé.
fn importer_fichier(f: &std::path::Path, b: &mut serde_json::Map<String, Value>) -> usize {
    let Ok(t) = std::fs::read_to_string(f) else { return 0 };
    let tele = f.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "tele".into());
    let (boutons, _) = xerboxion_infrarouge::formats::flipper_lire(&t);
    let mut n = 0;
    for bt in boutons {
        let (nom, d, libelle) = match bt {
            xerboxion_infrarouge::formats::Bouton::Code { nom, code } => {
                let d = xerboxion_infrarouge::proto::ecrire(&code, false);
                let l = format!("{} {:X} · {:X}", code.proto.nom(), code.adresse, code.commande);
                (nom, d, l)
            }
            xerboxion_infrarouge::formats::Bouton::Brut { nom, d, .. } => {
                let l = format!("brut {} durées", d.len());
                (nom, d, l)
            }
        };
        b.insert(format!("{tele}/{nom}"), serde_json::json!({ "nom": libelle, "d": d, "source": f.file_name().map(|x| x.to_string_lossy().to_string()) }));
        n += 1;
    }
    n
}

fn importer(chemins: &[String]) -> i32 {
    if chemins.is_empty() {
        println!("  ✗ xb xion ir importer <fichier.ir | dossier>   (les fichiers .ir de Flipper, ceux du ploxion ◉ Infrarouge)");
        return 1;
    }
    let mut b = boutons();
    let mut n = 0;
    let mut fichiers = 0;
    for c in chemins {
        let p = std::path::PathBuf::from(c);
        let liste: Vec<std::path::PathBuf> = if p.is_dir() {
            std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|x| x.extension().map(|e| e == "ir").unwrap_or(false)).collect()
        } else {
            vec![p]
        };
        for f in liste {
            let k = importer_fichier(&f, &mut b);
            if k > 0 {
                fichiers += 1;
                println!("    ▸ {} : {k} bouton(s)", f.display());
            }
            n += k;
        }
    }
    let _ = std::fs::create_dir_all(fichier().parent().unwrap());
    let _ = std::fs::write(fichier(), serde_json::to_string_pretty(&Value::Object(b)).unwrap_or_default());
    println!("  {} {n} bouton(s) de {fichiers} télécommande(s) ; les rejouer : xb xion ir <télécommande>/<bouton>", term::vert("✓"));
    if n > 0 { 0 } else { 1 }
}

/// La base commune du xion (07.12, RS-7 : « importer ses .ir, les poser dans le chaoxion et dans le xion comme base commune : j'ai étiqueté
/// la télécommande pour le screen1 et le screen2 ») : le dossier xion/ir du chaoxion, pris ici puis importé ; xb xion ir partager <f.ir> l'y dépose.
fn base() -> i32 {
    let d = conf::home().join("chaoxion");
    let _ = crate::passer_ou_dire(&["chaoxion".into(), "prendre".into(), "xion/ir".into()]);
    let ici = d.join("xion").join("ir");
    if !ici.is_dir() {
        println!("  ◌ pas encore de base dans le chaoxion (xion/ir) : xb xion ir partager <fichier.ir>");
        return 1;
    }
    importer(&[ici.display().to_string()])
}

pub fn lancer(args: &[String]) -> i32 {
    match args.first().map(|s| s.as_str()) {
        Some("importer" | "import") => importer(&args[1..]),
        Some("base" | "sync") => base(),
        Some("partager") => {
            if args.len() < 2 {
                println!("  ✗ xb xion ir partager <fichier.ir…> : dans le chaoxion, xion/ir (la base commune)");
                return 1;
            }
            let mut v: Vec<String> = vec!["chaoxion".into(), "deposer".into()];
            v.extend(args[1..].iter().cloned());
            v.push("--dans".into());
            v.push("xion/ir".into());
            let c = crate::passer_ou_dire(&v);
            let _ = importer(&args[1..]);
            c
        }
        None | Some("etat") => {
            let ap = appareils();
            println!("  {} l'infrarouge ici : {}", term::cyan("◉"), if ap.is_empty() { "aucun /dev/lirc".to_string() } else { ap.join(", ") });
            println!("    ir-ctl : {}", if ir_ctl() { "✓" } else { "◌ manque (sudo apt install v4l-utils)" });
            let b = boutons();
            if b.is_empty() {
                println!("    ◌ aucun bouton appris : xb xion ir apprendre <nom>");
            }
            for (n, v) in &b {
                println!("    ▸ {n:<16} {}", v["nom"].as_str().unwrap_or(""));
            }
            0
        }
        Some("lire") => match lire_une() {
            Ok(d) => {
                let j: Value = serde_json::from_str(&xerboxion_infrarouge::decoder(&d)).unwrap_or_default();
                println!("  {} {}  {}", term::vert("✓"), j["nom"].as_str().unwrap_or("?"), term::pale(&format!("{} kHz", j["freq"].as_u64().unwrap_or(38000) / 1000)));
                0
            }
            Err(e) => {
                println!("  ✗ {e}");
                1
            }
        },
        Some("apprendre") => {
            let Some(nom) = args.get(1) else {
                println!("  ✗ xb xion ir apprendre <nom>   (ex. tele-marche)");
                return 1;
            };
            match lire_une() {
                Ok(d) => {
                    let j: Value = serde_json::from_str(&xerboxion_infrarouge::decoder(&d)).unwrap_or_default();
                    let mut b = boutons();
                    b.insert(nom.clone(), j.clone());
                    let _ = std::fs::create_dir_all(fichier().parent().unwrap());
                    let _ = std::fs::write(fichier(), serde_json::to_string_pretty(&Value::Object(b)).unwrap_or_default());
                    println!("  {} « {nom} » appris : {} ; le rejouer : xb xion ir {nom}", term::vert("✓"), j["nom"].as_str().unwrap_or("?"));
                    0
                }
                Err(e) => {
                    println!("  ✗ {e}");
                    1
                }
            }
        }
        Some("envoyer") => {
            let demande = args[1..].join(" ");
            let j: Value = serde_json::from_str(&xerboxion_infrarouge::encoder(&demande)).unwrap_or_default();
            if j["ok"] != true {
                println!("  ✗ {}", j["erreur"].as_str().unwrap_or("xb xion ir envoyer NEC 0x04 0x08"));
                return 1;
            }
            let d: Vec<u32> = j["d"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|v| v as u32)).collect()).unwrap_or_default();
            match emettre(&d) {
                Ok(()) => {
                    println!("  {} {}", term::vert("✓"), j["nom"].as_str().unwrap_or(""));
                    0
                }
                Err(e) => {
                    println!("  ✗ {e}");
                    1
                }
            }
        }
        Some(nom) => {
            let b = boutons();
            let Some(v) = b.get(nom) else {
                println!("  ✗ « {nom} » : pas appris (xb xion ir : la liste ; xb xion ir apprendre {nom})");
                return 1;
            };
            let d: Vec<u32> = v["d"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|v| v as u32)).collect()).unwrap_or_default();
            match emettre(&d) {
                Ok(()) => {
                    println!("  {} « {nom} » ({})", term::vert("✓"), v["nom"].as_str().unwrap_or(""));
                    crate::historique::ajouter("ir", nom);
                    0
                }
                Err(e) => {
                    println!("  ✗ {e}");
                    1
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lire_la_sortie_d_ir_ctl_puis_reconnaitre() {
        // une trame NEC (adresse 0x04, commande 0x08) écrite par le cœur, relue comme ir-ctl la donnerait
        let j: serde_json::Value = serde_json::from_str(&xerboxion_infrarouge::encoder("NEC 0x04 0x08")).unwrap();
        let d: Vec<u32> = j["d"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect();
        let texte: String = d.iter().enumerate().map(|(i, x)| format!("{}{} ", if i % 2 == 0 { "+" } else { "-" }, x)).collect::<String>() + "timeout 125000";
        let relu = super::durees_ir_ctl(&texte);
        assert_eq!(relu, d);
        let r: serde_json::Value = serde_json::from_str(&xerboxion_infrarouge::decoder(&relu)).unwrap();
        assert_eq!(r["proto"], "NEC");
        assert_eq!(r["adresse"], 4);
        assert_eq!(r["commande"], 8);
    }
}
