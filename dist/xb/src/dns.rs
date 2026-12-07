//! xb dns : la zone DNS, en mode xeroction (07.12.2026). RS-7 : « tu peux gérer le DNS maintenant ? il faut le ploxion dns pour que je gère
//! la zone en mode xeroction ». Par l'API d'Infomaniak (v2), avec le jeton de ~/.config/infomaniak/jeton : seule une machine qui l'a peut.
//!
//!   xb dns [zone]                                 les enregistrements (A, AAAA, CNAME, TXT, MX…) ; zone par défaut j0bot.ch
//!   xb dns ajouter <nom> <type> <cible> [--ttl 300]   ex. xb dns ajouter f02444.j0bot.ch A 179.237.85.58
//!   xb dns retirer <nom> [type]                  demande confirmation, montre ce qui part
//!   xb dns moi <nom>                              <nom> → les adresses publiques de CETTE machine (A et AAAA), puis xb xion adresse <nom>

use crate::term;
use serde_json::{json, Value};
use std::time::Duration;

const API: &str = "https://api.infomaniak.com/2/zones";

fn jeton() -> Option<String> {
    let f = crate::conf::dossier_perso().join(".config/infomaniak/jeton");
    std::fs::read_to_string(&f).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn decouper(nom: &str) -> (String, String) {
    let parts: Vec<&str> = nom.trim_end_matches('.').split('.').collect();
    if parts.len() <= 2 {
        return (parts.join("."), String::new());
    }
    (parts[parts.len() - 2..].join("."), parts[..parts.len() - 2].join("."))
}

fn lire(j: &str, zone: &str) -> Result<Vec<Value>, String> {
    let r = ureq::get(&format!("{API}/{zone}/records?per_page=500")).set("Authorization", &format!("Bearer {j}")).timeout(Duration::from_secs(20)).call().map_err(|e| format!("API Infomaniak : {e}"))?;
    let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or("réponse illisible")?;
    if v["result"] != json!("success") {
        return Err(format!("API Infomaniak : {}", v["error"]));
    }
    Ok(v["data"].as_array().cloned().unwrap_or_default())
}

fn src(r: &Value) -> String {
    r["source"].as_str().map(|s| if s.is_empty() || s == "." { "@".to_string() } else { s.to_string() }).unwrap_or("@".into())
}

pub fn lancer(args: &[String], ttl: u32) -> i32 {
    let Some(j) = jeton() else {
        println!("  ✗ pas de jeton Infomaniak sur cette machine (~/.config/infomaniak/jeton) : la zone se gère d'une machine du xeroction qui l'a");
        return 1;
    };
    match args.first().map(|s| s.as_str()) {
        None | Some("liste") => liste(&j, args.get(1).map(|s| s.as_str()).unwrap_or("j0bot.ch")),
        Some(z) if z.contains('.') && args.len() == 1 => liste(&j, z),
        Some("ajouter" | "add") if args.len() >= 4 => ajouter(&j, &args[1], &args[2].to_uppercase(), &args[3], ttl),
        Some("retirer" | "rm") if args.len() >= 2 => retirer(&j, &args[1], args.get(2).map(|s| s.to_uppercase())),
        Some("moi") if args.len() >= 2 => moi(&j, &args[1], ttl),
        _ => {
            println!("  xb dns [zone] · xb dns ajouter <nom> <type> <cible> · xb dns retirer <nom> [type] · xb dns moi <nom>");
            1
        }
    }
}

fn liste(j: &str, zone: &str) -> i32 {
    let att = term::Attente::new(&format!("je lis la zone {zone}…"));
    let r = lire(j, zone);
    drop(att);
    match r {
        Err(e) => { println!("  ✗ {e}"); 1 }
        Ok(mut v) => {
            v.sort_by_key(|r| (src(r), r["type"].as_str().unwrap_or("").to_string()));
            println!("\n  {} {zone} · {} enregistrements\n", term::cyan("◈"), v.len());
            for r in &v {
                let t = r["type"].as_str().unwrap_or("");
                if matches!(t, "NS" | "SOA") { continue; }
                let cible = r["target"].as_str().unwrap_or("");
                println!("    {:<34} {:<6} {}", src(r), t, term::pale(&cible.chars().take(70).collect::<String>()));
            }
            println!();
            0
        }
    }
}

fn ajouter(j: &str, nom: &str, typ: &str, cible: &str, ttl: u32) -> i32 {
    let (zone, source) = decouper(nom);
    let r = ureq::post(&format!("{API}/{zone}/records")).set("Authorization", &format!("Bearer {j}")).set("Content-Type", "application/json").timeout(Duration::from_secs(20))
        .send_string(&json!({ "source": if source.is_empty() { "." } else { source.as_str() }, "type": typ, "target": cible, "ttl": ttl }).to_string());
    let v: Value = match r {
        Ok(r) => r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null),
        Err(ureq::Error::Status(_, r)) => r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null),
        Err(e) => { println!("  ✗ {e}"); return 1; }
    };
    if v["result"] == json!("success") {
        println!("  {} {nom} {typ} → {cible} (TTL {ttl} s)", term::vert("✓"));
        crate::historique::ajouter("dns ajouter", &format!("{nom} {typ} {cible}"));
        0
    } else {
        println!("  ✗ {nom} {typ} {cible} : {}", v["error"]);
        1
    }
}

fn retirer(j: &str, nom: &str, typ: Option<String>) -> i32 {
    let (zone, source) = decouper(nom);
    let source = if source.is_empty() { "@".to_string() } else { source };
    let v = match lire(j, &zone) { Ok(v) => v, Err(e) => { println!("  ✗ {e}"); return 1; } };
    let cibles: Vec<&Value> = v.iter().filter(|r| src(r) == source && typ.as_deref().map(|t| r["type"].as_str() == Some(t)).unwrap_or(true) && !matches!(r["type"].as_str(), Some("NS" | "SOA"))).collect();
    if cibles.is_empty() {
        println!("  ◌ rien à retirer pour {nom}{}", typ.map(|t| format!(" {t}")).unwrap_or_default());
        return 0;
    }
    for r in &cibles {
        println!("    {} {:<6} {}", term::rouge("-"), r["type"].as_str().unwrap_or(""), r["target"].as_str().unwrap_or(""));
    }
    print!("  retirer ces {} enregistrement(s) de {nom} ? [o/N] ", cibles.len());
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let mut l = String::new();
    let _ = std::io::stdin().read_line(&mut l);
    if !l.trim().to_lowercase().starts_with('o') && !l.trim().to_lowercase().starts_with('y') {
        println!("  ◌ rien n'est retiré");
        return 0;
    }
    let mut code = 0;
    for r in cibles {
        let id = r["id"].as_u64().unwrap_or(0);
        let ok = ureq::delete(&format!("{API}/{zone}/records/{id}")).set("Authorization", &format!("Bearer {j}")).timeout(Duration::from_secs(20)).call().is_ok();
        println!("  {} {} {}", if ok { term::vert("✓") } else { term::rouge("✗") }, r["type"].as_str().unwrap_or(""), r["target"].as_str().unwrap_or(""));
        if !ok { code = 1; }
    }
    crate::historique::ajouter("dns retirer", nom);
    code
}

fn moi(j: &str, nom: &str, ttl: u32) -> i32 {
    let ips = crate::presence::ips_publiques();
    let v4 = ips.iter().find(|i| i.contains('.') && !i.starts_with("10.") && !i.starts_with("192.168.") && !i.starts_with("172.")).cloned();
    let v6 = ips.iter().find(|i| i.contains(':') && !i.starts_with("fe80")).cloned();
    let mut code = 0;
    if let Some(a) = &v4 { code |= ajouter(j, nom, "A", a, ttl); }
    if let Some(a) = &v6 { code |= ajouter(j, nom, "AAAA", a, ttl); }
    if v4.is_none() && v6.is_none() {
        println!("  ✗ pas d'adresse publique trouvée pour cette machine");
        return 1;
    }
    println!("    {}", term::pale(&format!("puis, sur la machine elle-même : xb xion adresse {nom} (le DNS met quelques minutes à suivre)")));
    code
}
