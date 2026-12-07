//! xb benchmark (06.12.2026). RS-7 : « je veux que tu fasses l'outil xb benchmark, pck l'idée c'est de voir à quel point on peut être
//! de plus en plus rapides avec mon système pck là c'est très lent ».
//!
//! Mesure, toujours de la même manière, pour pouvoir comparer d'une fois à l'autre :
//!   · les pages du labo, vues d'ici : le premier contact (DNS + TCP + TLS + réponse), puis à chaud (connexion gardée) :
//!     le temps jusqu'au premier octet, le temps total, le poids ;
//!   · le serveur lui-même (/px/bench/serveur.json) : ce que PHP met à démarrer, la base, le cache, le disque ;
//!     le réseau = ce qu'on attend en plus de ce que le serveur prend ;
//!   · la machine d'ici : calcul sur un cœur, écriture et lecture du disque dans le dossier xerboxion.
//! Chaque passage s'ajoute à <xerboxion>/etat/benchmark.jsonl et se compare au précédent sur la même cible (▼ plus rapide, ▲ plus lent).
//! --contre <url> : la même chose sur une deuxième cible (n1 sans Docker contre le labo avec Docker), côte à côte.

use crate::{conf, term};
use serde_json::{json, Value};
use xbench::{f, historique, passage as passage_lib, pistes, poids, precedent, garder};

pub struct Opts {
    pub cible: Option<String>,
    pub contre: Option<String>,
    pub fois: usize,
    pub sans_local: bool,
    pub json: bool,
}

/// « ▼ 12 % » en vert (plus rapide) ou « ▲ 8 % » en rouge (plus lent) : le même écart que le ploxion du xer natif, en couleurs de terminal.
fn ecart(avant: Option<f64>, maintenant: f64, plus_haut_mieux: bool) -> String {
    let (t, ton) = xbench::ecart(avant, maintenant, plus_haut_mieux);
    match ton {
        xbench::Ton::Mieux => term::vert(&t),
        xbench::Ton::Pire => term::rouge(&t),
        xbench::Ton::Pale => term::pale(&t),
        _ => t,
    }
}

fn passage(base: &str, fois: usize, local: bool) -> Value {
    let silencieux = crate::sortie::JSON.load(std::sync::atomic::Ordering::Relaxed);
    let r = passage_lib(base, fois, local, crate::VERSION, &|e: &str| {
        if !silencieux {
            eprint!("{}", term::pale(&format!("\r  ◇ {e} …                         ")));
        }
    });
    if !silencieux {
        eprint!("\r{}\r", " ".repeat(44));
    }
    r
}

fn afficher(r: &Value, avant: Option<&Value>) {
    let cible = r["cible"].as_str().unwrap_or("");
    println!();
    println!("  {} {}  {}", term::cyan("⧗ xb benchmark"), cible, term::pale(&format!("({} passages à chaud par page)", r["fois"])));
    match avant {
        Some(a) => println!("  {}", term::pale(&format!("comparé au passage du {}", a["t"].as_str().unwrap_or("?")))),
        None => println!("  {}", term::pale("premier passage sur cette cible : les prochains s'y compareront")),
    }
    println!();
    println!("  {}", term::pale(&format!("{:<24}{:>12}{:>14}{:>11}{:>11}", "page", "1er contact", "1er octet", "total", "poids")));
    if let Some(Value::Object(pages)) = r.get("pages") {
        for (p, v) in pages {
            if let Some(e) = v.get("erreur").and_then(|x| x.as_str()) {
                println!("  {:<24}{}", p, term::rouge(&format!("✗ {e}")));
                continue;
            }
            let av = avant.and_then(|a| a["pages"].get(p));
            let po = f(v, "premier_octet_ms").unwrap_or(0.0);
            let st = v["statut"].as_u64().unwrap_or(0);
            let statut = if st >= 400 { term::rouge(&format!(" HTTP {st}")) } else { String::new() };
            println!(
                "  {:<24}{:>9.0} ms{:>11.0} ms{:>8.0} ms{:>11}{}{}",
                p,
                f(v, "froid_ms").unwrap_or(0.0),
                po,
                f(v, "total_ms").unwrap_or(0.0),
                poids(v["octets"].as_u64().unwrap_or(0)),
                ecart(av.and_then(|a| f(a, "premier_octet_ms")), po, false),
                statut
            );
        }
    }
    let s = &r["serveur"];
    println!();
    if let Some(e) = s.get("erreur").and_then(|x| x.as_str()) {
        println!("  {} {}", term::jaune("◇ le serveur :"), e);
    } else {
        let sa = avant.map(|a| &a["serveur"]);
        let ligne = |nom: &str, k: &str| {
            if let Some(x) = f(s, k) {
                println!("  {:<30}{:>8.1} ms{}", nom, x, ecart(sa.and_then(|a| f(a, k)), x, false));
            }
        };
        println!("  {}", term::pale(&format!("le serveur ({}, PHP {})", s["hote"].as_str().unwrap_or("?"), s["php"].as_str().unwrap_or("?"))));
        ligne("PHP démarre (Laravel)", "boot_ms");
        ligne("la base (select 1)", "db_ms");
        ligne("le cache", "cache_ms");
        ligne("un fichier JSON du disque", "disque_json_ms");
        ligne("tout ce que prend le serveur", "total_serveur_ms");
        ligne("le réseau, TLS et le proxy", "reseau_et_proxy_ms");
    }
    let l = &r["local"];
    if l.is_object() {
        let la = avant.map(|a| &a["local"]);
        println!();
        println!("  {}", term::pale(&format!("cette machine ({}, {} cœurs)", l["os"].as_str().unwrap_or("?"), l["coeurs"])));
        if let Some(x) = f(l, "cpu_ms") {
            println!("  {:<30}{:>8.0} ms{}", "un cœur (50 M tours)", x, ecart(la.and_then(|a| f(a, "cpu_ms")), x, false));
        }
        for (nom, k) in [("disque, écriture", "disque_ecriture_mo_s"), ("disque, lecture", "disque_lecture_mo_s")] {
            if let Some(x) = f(l, k) {
                println!("  {:<30}{:>7.0} Mo/s{}", nom, x, ecart(la.and_then(|a| f(a, k)), x, true));
            }
        }
    }
    let i = f(r, "indice_ms").unwrap_or(0.0);
    println!();
    println!("  {} {:.0} ms{}  {}", term::cyan("⧗ indice"), i, ecart(avant.and_then(|a| f(a, "indice_ms")), i, false), term::pale("(la somme des 1ers octets : le chiffre à faire descendre)"));
    let p = pistes(r);
    if !p.is_empty() {
        println!();
        println!("  {}", term::pale("les pistes, de la plus grosse à la plus petite :"));
        for x in p {
            println!("  {} {}", term::jaune("→"), x);
        }
    }
    println!();
}

pub fn lancer(o: Opts) -> i32 {
    let k = conf::lire();
    let base = o.cible.clone().unwrap_or_else(|| conf::url(&k)).trim_end_matches('/').to_string();
    let fois = o.fois.clamp(1, 20);
    let avant = precedent(&base);
    let r = passage(&base, fois, !o.sans_local);
    garder(&r);
    let autre = o.contre.as_ref().map(|c| {
        let c = c.trim_end_matches('/').to_string();
        let av = precedent(&c);
        let x = passage(&c, fois, false);
        garder(&x);
        (x, av)
    });
    if o.json {
        let mut sortie = json!({ "passage": r });
        if let Some((x, _)) = &autre {
            sortie["contre"] = x.clone();
        }
        println!("{sortie}");
        return 0;
    }
    afficher(&r, avant.as_ref());
    if let Some((x, av)) = &autre {
        afficher(x, av.as_ref());
        let (a, b) = (f(&r, "indice_ms").unwrap_or(0.0), f(x, "indice_ms").unwrap_or(0.0));
        if a > 0.0 && b > 0.0 {
            let (vite, lent, va, vb) = if a <= b { (&r, x, a, b) } else { (x, &r, b, a) };
            println!(
                "  {} {} répond {:.1}× plus vite que {} ({:.0} ms contre {:.0} ms)",
                term::vert("◆"),
                vite["cible"].as_str().unwrap_or(""),
                vb / va,
                lent["cible"].as_str().unwrap_or(""),
                va,
                vb
            );
            println!();
        }
    }
    println!("  {}", term::pale(&format!("gardé dans {}", historique().display())));
    0
}

