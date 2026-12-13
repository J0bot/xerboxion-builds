//! ⌘ xb carte blocs (12.12.2026). RS-7 : « avoir une map de tous les blocs qui existent, de tout ce qui communique entre eux » ; puis porter les
//! 743 ploxions du labo en Rust. La carte se fait sans modèle de langage, en lisant le code : les crates Rust et leurs liens, les commandes
//! de xb, les ports (qui écoute, qui envoie), et les ploxions du labo triés en trois sortes (le tri dont Rosa a besoin) :
//!   ◇ petit (une page qui affiche, quelques Ko), ◈ données (lit des routes du labo et les montre), ⧉ programme (beaucoup de logique).
//!   xb blocs [--depot <xerboxion-rt>] [--labo <my_website2>] [--json]   la carte ; écrite aussi dans <xerboxion>/etat/carte.json
//! Par défaut, les dépôts de Rosa (<xerboxion>/rosa/), sinon ~/xerboxion-rt et ~/labo/my_website2.
use crate::{conf, term};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn premier_existant(c: &[PathBuf]) -> Option<PathBuf> { c.iter().find(|p| p.exists()).cloned() }

fn lire(p: &Path) -> String { std::fs::read_to_string(p).unwrap_or_default() }

fn fichiers_rs(d: &Path, v: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { if !matches!(p.file_name().and_then(|n| n.to_str()), Some("target" | "vendor" | ".git")) { fichiers_rs(&p, v); } }
        else if p.extension().map(|x| x == "rs").unwrap_or(false) { v.push(p); }
    }
}

/// les crates Rust : nom, dossier, lignes, dépendances locales (path = …)
fn crates(depot: &Path) -> Vec<Value> {
    let mut out = vec![];
    for parent in ["dist", "crates"] {
        for e in std::fs::read_dir(depot.join(parent)).into_iter().flatten().flatten() {
            let c = e.path().join("Cargo.toml");
            if !c.exists() { continue; }
            let t = lire(&c);
            let nom = t.lines().skip_while(|l| l.trim() != "[package]").find_map(|l| l.trim().strip_prefix("name").map(|r| r.trim_start_matches([' ', '=']).trim().trim_matches('"').to_string())).unwrap_or_default();
            let liens: Vec<String> = t.lines().filter(|l| l.contains("path =") && !l.trim_start().starts_with('#') && !l.trim_start().starts_with("path"))
                .filter_map(|l| l.split('=').next().map(|n| n.trim().to_string())).collect();
            let mut rs = vec![]; fichiers_rs(&e.path().join("src"), &mut rs);
            let lignes: usize = rs.iter().map(|f| lire(f).lines().count()).sum();
            out.push(json!({ "crate": nom, "dossier": format!("{parent}/{}", e.file_name().to_string_lossy()), "fichiers": rs.len(), "lignes": lignes, "depend": liens }));
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c["lignes"].as_u64().unwrap_or(0)));
    out
}

/// les ports 87xx : qui les écoute (bind), qui y envoie (send_to, connect, http://…:87xx)
fn ports(depot: &Path) -> BTreeMap<u16, (BTreeSet<String>, BTreeSet<String>)> {
    let mut m: BTreeMap<u16, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    let mut rs = vec![]; fichiers_rs(&depot.join("dist"), &mut rs);
    for f in rs {
        let nom = f.strip_prefix(depot).map(|p| p.display().to_string()).unwrap_or_default().replace('\\', "/");
        for l in lire(&f).lines() {
            let t = l.trim_start();
            if t.starts_with("//") { continue; }
            let mut i = 0;
            let b = l.as_bytes();
            while i + 4 <= b.len() {
                if b[i] == b'8' && b[i + 1] == b'7' && b[i + 2].is_ascii_digit() && b[i + 3].is_ascii_digit()
                    && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) && (i + 4 == b.len() || !b[i + 4].is_ascii_digit()) {
                    let p: u16 = l[i..i + 4].parse().unwrap_or(0);
                    let e = m.entry(p).or_default();
                    if l.contains("bind") || l.contains("Listener") || l.contains("serve") { e.0.insert(nom.clone()); }
                    if l.contains("send_to") || l.contains("connect") || l.contains("http://") || l.contains("get(") || l.contains("post(") { e.1.insert(nom.clone()); }
                }
                i += 1;
            }
        }
    }
    m
}

/// les commandes de xb : le premier mot du match de main.rs → le module appelé
fn commandes(depot: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let t = lire(&depot.join("dist/xb/src/main.rs"));
    let mut m: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for l in t.lines() {
        let l = l.trim();
        if !l.starts_with('"') || !l.contains("=>") { continue; }
        let mots: Vec<String> = l.split("=>").next().unwrap_or("").split(" if ").next().unwrap_or("").split('|').map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '-' || "éèàùç".contains(c))).collect();
        let suite = l.split("=>").nth(1).unwrap_or("");
        let module = suite.split("::").next().map(|s| s.trim().trim_start_matches('{').trim().to_string()).filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !s.is_empty()).unwrap_or_else(|| "·".into());
        if let Some(m0) = mots.first() { m.entry(module).or_default().insert(m0.clone()); }
    }
    m
}

/// les ploxions du labo et leur sorte (le tri pour Rosa)
fn ploxions(labo: &Path) -> Vec<Value> {
    let dir = labo.join("resources/views/ploxions");
    let mut v = vec![];
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if !e.path().is_dir() { continue; }
        let id = e.file_name().to_string_lossy().to_string();
        let mut texte = String::new();
        for f in std::fs::read_dir(e.path()).into_iter().flatten().flatten() { texte.push_str(&lire(&f.path())); }
        let octets = texte.len();
        let routes: BTreeSet<String> = texte.split("fetch(").skip(1).filter_map(|s| { let s = s.trim_start_matches(['\'', '"', '`']); let fin = s.find(['\'', '"', '`', '?', '$']).unwrap_or(0); (fin > 1 && s.starts_with('/')).then(|| s[..fin].to_string()) }).collect();
        let bions: BTreeSet<String> = texte.match_indices("jOS").filter_map(|(i, _)| { let r: String = texte[i + 3..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect(); (!r.is_empty()).then(|| r) }).collect();
        let fonctions = texte.matches("function ").count() + texte.matches("=> {").count();
        let sorte = if octets < 6_000 && fonctions < 8 { "petit" } else if fonctions < 40 && !routes.is_empty() { "données" } else if fonctions < 25 { "petit" } else { "programme" };
        v.push(json!({ "id": id, "octets": octets, "fonctions": fonctions, "routes": routes, "bions": bions, "sorte": sorte }));
    }
    v.sort_by_key(|p| p["octets"].as_u64().unwrap_or(0));
    v
}

pub fn lancer(args: &[String], json_out: bool) -> i32 {
    let v = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let h = conf::home();
    let maison = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    let depot = v("--depot").or_else(|| premier_existant(&[h.join("rosa/xerboxion-rt"), maison.join("xerboxion-rt")]));
    let labo = v("--labo").or_else(|| premier_existant(&[h.join("rosa/my_website2"), maison.join("labo/my_website2")]));
    let Some(depot) = depot else { println!("  ◇ pas de dépôt xerboxion-rt ici : xb rosa preparer, ou --depot <dossier>"); return 1 };
    let cr = crates(&depot);
    let po = ports(&depot);
    let co = commandes(&depot);
    let pl = labo.as_ref().map(|l| ploxions(l)).unwrap_or_default();
    let natifs: BTreeSet<String> = std::fs::read_dir(depot.join("dist/ploxions-natifs/src/p")).into_iter().flatten().flatten().filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string())).collect();
    let compte = |s: &str| pl.iter().filter(|p| p["sorte"] == s).count();
    let carte = json!({
        "le": conf::maintenant(),
        "crates": cr,
        "ports": po.iter().map(|(p, (e, s))| json!({ "port": p, "ecoutent": e, "envoient": s })).collect::<Vec<_>>(),
        "commandes_xb": co.iter().map(|(m, c)| json!({ "module": m, "commandes": c })).collect::<Vec<_>>(),
        "ploxions_natifs": natifs,
        "ploxions_labo": pl,
        "tri": { "petit": compte("petit"), "données": compte("données"), "programme": compte("programme") },
    });
    let e = h.join("etat"); let _ = std::fs::create_dir_all(&e);
    let _ = std::fs::write(e.join("carte.json"), serde_json::to_string_pretty(&carte).unwrap_or_default());
    if json_out { println!("{}", serde_json::to_string_pretty(&carte).unwrap_or_default()); return 0; }
    let lignes: u64 = cr.iter().map(|c| c["lignes"].as_u64().unwrap_or(0)).sum();
    println!("  {} la carte du xerboxion ({})", term::vert("⌘"), depot.display());
    println!("    {} crates Rust, {} lignes ; les plus grosses :", cr.len(), lignes);
    for c in cr.iter().take(8) { println!("      {:<22} {:>6} lignes  {}", c["crate"].as_str().unwrap_or(""), c["lignes"], c["depend"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()); }
    println!("    {} commandes de xb, en {} modules", co.values().map(|s| s.len()).sum::<usize>(), co.len());
    println!("    les ports (qui écoute ← → qui envoie) :");
    for (p, (ec, en)) in &po {
        let court = |s: &BTreeSet<String>| s.iter().map(|x| x.rsplit('/').next().unwrap_or(x).to_string()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ");
        println!("      {p}  ← {}  → {}", court(ec), court(en));
    }
    if !pl.is_empty() {
        println!("    les ploxions du labo : {} ({} déjà natifs ici) · ◇ petits {} · ◈ données {} · ⧉ programmes {}", pl.len(), natifs.len(), compte("petit"), compte("données"), compte("programme"));
    }
    println!("    {}", term::pale(&format!("tout : {}", e.join("carte.json").display())));
    0
}
