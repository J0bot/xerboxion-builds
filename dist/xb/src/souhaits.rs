//! Les souhaits (07.12.2026). RS-7 a tapé des dizaines de commandes qui n'existent pas encore (xb plugion, xb kion drone, xb figcraft
//! trikion iphone, xb chill, xb film interstellar…) : « mec, là c'est un braindump parfait ». Règle : chaque mot est un ploxion.
//! Une commande inconnue n'est plus une erreur : c'est un souhait, gardé dans etat/souhaits.tsv (la date, la ligne entière), avec les
//! commandes proches qui existent déjà. xb souhaits les liste ; xb souhaits envoyer les pose dans coord (un seul message, le lot).

use crate::{conf, term};

fn fichier() -> std::path::PathBuf {
    conf::home().join("etat").join("souhaits.tsv")
}

/// Les commandes du xb JS (la table CMDS de xb.mjs).
pub fn commandes_js() -> Vec<String> {
    let Some(t) = crate::js::chemin_mjs().and_then(|p| std::fs::read_to_string(p).ok()) else { return vec![] };
    let Some(i) = t.find("const CMDS = {") else { return vec![] };
    let corps = t[i + 14..].split('}').next().unwrap_or("");
    corps.split(',').filter_map(|e| e.split(':').next()).map(|k| k.trim().trim_matches('\'').to_string()).filter(|k| !k.is_empty()).collect()
}

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut p: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut c = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            c[j] = (p[j] + 1).min(c[j - 1] + 1).min(p[j - 1] + usize::from(a[i - 1] != b[j - 1]));
        }
        p = c;
    }
    p[b.len()]
}

/// Une commande que ni le Rust ni le JS ne connaît : gardée comme souhait. Rend 0 (ce n'est pas une faute).
pub fn noter(args: &[String], rust: &[&str]) -> i32 {
    let ligne = args.join(" ");
    let mot = args.first().cloned().unwrap_or_default().to_lowercase();
    let mut toutes: Vec<String> = rust.iter().map(|s| s.to_string()).collect();
    toutes.extend(commandes_js());
    toutes.sort();
    toutes.dedup();
    let mut proches: Vec<(usize, String)> = toutes
        .iter()
        .filter(|c| c.len() > 1)
        .map(|c| (if c.starts_with(&mot) || mot.starts_with(c.as_str()) { 0 } else { distance(&mot, c) }, c.clone()))
        .filter(|(d, _)| *d <= 2)
        .collect();
    proches.sort();
    let f = fichier();
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let quand = conf::iso(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
        use std::io::Write;
        let _ = writeln!(o, "{quand}\t{}", ligne.replace(['\t', '\n'], " "));
    }
    let n = std::fs::read_to_string(&f).map(|t| t.lines().count()).unwrap_or(1);
    println!("  {} « xb {ligne} » n'existe pas encore : gardé comme souhait (le n° {n} ; xb souhaits)", term::cyan("◇"));
    if !proches.is_empty() {
        println!("    {}", term::pale(&format!("ce qui existe, tout près : {}", proches.iter().take(4).map(|p| format!("xb {}", p.1)).collect::<Vec<_>>().join(" · "))));
    }
    0
}

pub fn lancer(args: &[String]) -> i32 {
    let t = std::fs::read_to_string(fichier()).unwrap_or_default();
    match args.first().map(|s| s.as_str()) {
        Some("envoyer") => {
            if t.trim().is_empty() {
                println!("  ◌ aucun souhait");
                return 0;
            }
            let lignes: Vec<String> = t.lines().map(|l| format!("xb {}", l.split_once('\t').map(|x| x.1).unwrap_or(l))).collect();
            let msg = format!("◇ souhaits de commandes (xb souhaits, {}) :\n{}", lignes.len(), lignes.join("\n"));
            let c = crate::passer_ou_dire(&["coord".into(), msg]);
            if c == 0 {
                let _ = std::fs::rename(fichier(), fichier().with_extension("envoyes.tsv"));
            }
            c
        }
        Some("vider") => {
            let _ = std::fs::remove_file(fichier());
            println!("  ✓ vidés");
            0
        }
        _ => {
            if t.trim().is_empty() {
                println!("  ◌ aucun souhait : une commande que xb ne connaît pas s'y ajoute toute seule");
                return 0;
            }
            for l in t.lines() {
                let (q, c) = l.split_once('\t').unwrap_or(("", l));
                println!("  ◇ {}  xb {c}", term::pale(q));
            }
            println!("    {}", term::pale("xb souhaits envoyer : le lot dans coord · xb souhaits vider"));
            0
        }
    }
}
