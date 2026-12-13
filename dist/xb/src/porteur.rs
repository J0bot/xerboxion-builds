//! ⧉ le porteur de Rosa (12.12.2026). RS-7 : « les 743 ploxions du labo, les réécrire tous en Rust ; mon moteur Qwen doit le faire
//! lui-même, quand je suis pas là, en offline » ; « ce sera la première mission de la vraie Rosa ». Rosa prend les ploxions du labo un par
//! un (les plus petits d'abord), demande à Qwen (xb qwen lancer : llama-server, 127.0.0.1:8088) le même ploxion en Rust natif (un fichier
//! src/p/<id>.rs de ploxions-natifs, le format de src/p/exemple.rs), le vérifie avec cargo check hors ligne, lui renvoie les erreurs, et
//! recommence (4 essais) ; ce qui compile est commité sur la branche rosa/portage d'un dépôt à elle (jamais main, jamais le tien) : on relit
//! et on fusionne le matin. Chaque essai est un tsoin (<xerboxion>/tsoins/rosa-<jour>.jsonl) : les portages réussis deviennent ensuite le
//! jeu d'entraînement de Rosa (le fine-tune).
//!   xb rosa preparer --depuis <rosa-paquet.tar.gz>   (sans réseau : depuis la clé USB ou le chaoxion)
//!   xb rosa preparer     (en ligne, une fois) : les deux dépôts dans <xerboxion>/rosa/, les crates téléchargées pour travailler hors ligne
//!   xb rosa porter [--n 50] [--essais 4] [--seulement <id>] [--qwen http://127.0.0.1:8088]   (hors ligne) : la boucle
//!   xb rosa bilan        ce qui est porté, ce qui a échoué
use crate::{conf, term};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::io::Read;
use std::time::{Duration, Instant};

fn racine() -> PathBuf { conf::home().join("rosa") }
fn depot() -> PathBuf { std::env::var("ROSA_DEPOT").map(PathBuf::from).unwrap_or_else(|_| racine().join("xerboxion-rt")) }
fn labo() -> PathBuf { std::env::var("ROSA_LABO").map(PathBuf::from).unwrap_or_else(|_| racine().join("my_website2")) }
fn etat_f() -> PathBuf { racine().join("porter-etat.json") }
fn natifs() -> PathBuf { depot().join("dist").join("ploxions-natifs") }

fn git(dans: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new("git").current_dir(dans).args(args).output().map_err(|e| format!("git : {e}"))?;
    if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).to_string()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

/// xb rosa preparer : cloner (ou mettre à jour) les deux dépôts, la branche rosa/portage, les crates pour le hors ligne
pub fn preparer(depuis: Option<String>) -> i32 {
    let _ = std::fs::create_dir_all(racine());
    // (12.12, RS-7 « je suis hors ligne, ça doit marcher sans rien ») : depuis le paquet de Rosa (une clé USB, le chaoxion) : les sources des
    // ploxions, les crates de ploxions-natifs et leurs dépendances (vendor) ; aucun réseau
    if let Some(p) = depuis { return depuis_paquet(&p); }
    // (12.12, RS-7 « les dépôts sont téléchargés mais xb rosa porter dit qu'elle n'a pas ses dépôts ») : le labo fait 914 Mo et, sous Windows,
    // un chemin trop long ou un nom interdit fait échouer la sortie des fichiers en laissant un .git : on ne sort que ce dont Rosa a besoin
    // (sparse-checkout), en un seul niveau d'historique ; un clone cassé d'avant est réparé de la même façon
    let parties: [(PathBuf, &str, &[&str]); 2] = [
        (depot(), "git@git.j0bot.ch:admin_j0bot/xerboxion-rt.git", &["dist/ploxions-natifs", "dist/glyphes", "dist/arbre", "dist/fractal"]),
        (labo(), "git@git.j0bot.ch:admin_j0bot/my_website2.git", &["resources/views/ploxions", "docs/**/*.md"]),
    ];
    for (dossier, url, chemins) in parties {
        if !dossier.join(".git").exists() {
            println!("  ◌ {} : je le clone, seulement {} ({url})", dossier.display(), chemins.join(", "));
            let r = Command::new("git").args(["-c", "core.longpaths=true", "clone", "--depth", "1", "--filter=blob:none", "--sparse", url]).arg(&dossier).status();
            if !r.map(|s| s.success()).unwrap_or(false) && !dossier.join(".git").exists() {
                println!("  {} le clone a échoué : il faut ta clé SSH de la forge sur cette machine (ssh -T git@git.j0bot.ch)", term::rouge("✗"));
                return 1;
            }
        } else {
            println!("  ◌ {} : mise à jour", dossier.display());
            let _ = git(&dossier, &["fetch", "--depth", "1", "origin"]);
        }
        let _ = git(&dossier, &["config", "core.longpaths", "true"]);
        let mut a: Vec<&str> = vec!["sparse-checkout", "set", "--no-cone"];
        a.extend(chemins.iter().copied());
        if let Err(e) = git(&dossier, &a) { println!("  {} {} : sparse-checkout : {e}", term::jaune("◇"), dossier.display()); }
        let _ = git(&dossier, &["checkout", "-f", "-q"]);
        let manque: Vec<&&str> = chemins.iter().filter(|c| !c.contains('*') && !dossier.join(c).exists()).collect();
        if manque.is_empty() { println!("  {} {}", term::vert("✓"), dossier.display()); }
        else { println!("  {} {} : il manque encore {}", term::rouge("✗"), dossier.display(), manque.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")); return 1; }
    }
    // la branche de Rosa, partie de main
    let d = depot();
    if git(&d, &["rev-parse", "--verify", "rosa/portage"]).is_err() { let _ = git(&d, &["branch", "rosa/portage", "origin/main"]); }
    if let Err(e) = git(&d, &["checkout", "rosa/portage"]) { println!("  {} la branche rosa/portage : {e}", term::rouge("✗")); return 1; }
    // (12.12, RS-7 « il faut lui donner l'accès au xb RAG ») : l'index des docs, des braindumps et des sources des ploxions
    if let Some(r) = xbrag_telecharger() {
        println!("  ◌ le RAG de Rosa : l'index des docs, des braindumps et des ploxions…");
        let _ = Command::new(r).arg("index").arg(labo().join("docs")).arg(labo().join("resources").join("views").join("ploxions")).status();
    }
    // les crates en cache, puis un premier check (le hors ligne marchera ensuite)
    println!("  ◌ les crates de ploxions-natifs, pour travailler hors ligne (une fois, quelques minutes)…");
    let m = natifs().join("Cargo.toml");
    let _ = Command::new("cargo").args(["fetch", "--manifest-path"]).arg(&m).status();
    let ok = Command::new("cargo").current_dir(depot()).args(["check", "--offline", "--manifest-path"]).arg(&m).status().map(|s| s.success()).unwrap_or(false);
    println!("  {} Rosa est prête{} : xb qwen lancer, puis xb rosa porter", if ok { term::vert("✓") } else { term::jaune("◇") }, if ok { "" } else { " (le premier cargo check a échoué : regarde au-dessus)" });
    if ok { 0 } else { 1 }
}

fn lire_etat() -> serde_json::Map<String, Value> {
    std::fs::read_to_string(etat_f()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}
fn ecrire_etat(e: &serde_json::Map<String, Value>) { let _ = std::fs::write(etat_f(), serde_json::to_string_pretty(&Value::Object(e.clone())).unwrap_or_default()); }

/// le nom de module Rust d'un id de ploxion
fn module(id: &str) -> String {
    let m: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    if m.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true) { format!("p_{m}") } else { m }
}

/// la file : les ploxions du labo pas encore natifs ni déjà essayés, les plus petits d'abord
fn file(etat: &serde_json::Map<String, Value>) -> Vec<(String, PathBuf, u64)> {
    let dir = labo().join("resources").join("views").join("ploxions");
    let natifs_deja: Vec<String> = std::fs::read_dir(natifs().join("src").join("p")).into_iter().flatten().flatten()
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string())).collect();
    let mut v: Vec<(String, PathBuf, u64)> = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).filter_map(|e| {
        let id = e.file_name().to_string_lossy().to_string();
        let app = e.path().join("app.blade.php");
        let taille = std::fs::metadata(&app).ok()?.len();
        (!natifs_deja.contains(&module(&id)) && !etat.contains_key(&id)).then_some((id, app, taille))
    }).collect();
    v.sort_by_key(|x| x.2);
    v
}

const CONSIGNE: &str = "Tu es Rosa, la porteuse du xerboxion. Tu réécris un ploxion du labo (une page Blade, HTML et JavaScript) en un ploxion natif Rust pour xb labo. Règles :
1. Un seul fichier Rust complet, dans un bloc ```rust, et rien d'autre après.
2. Le format exact de l'exemple donné : `pub const ID: &str`, `pub const NOM: &str`, `pub const GLYPHE: &str` (un glyphe Unicode, jamais un emoji), `pub fn ui(ui: &mut egui::Ui)`. Seulement `egui` (version 0.29) et la bibliothèque standard ; pas d'autre crate.
3. L'état vit dans `ui.data_mut` sous une clé à toi (comme l'exemple). Pas de réseau, pas de fichier, pas de fil : si la page appelle une API du labo, affiche « ◇ à brancher : <la route> » à la place.
4. Garde l'essentiel de ce que fait la page (ses calculs, son interface), en plus simple s'il le faut. Le texte de l'interface en français, court ; pas de tiret long.
5. Il doit compiler du premier coup : types explicites, pas de méthode inventée.";

fn demander(qwen: &str, messages: &[Value]) -> Result<String, String> {
    let r = ureq::post(&format!("{qwen}/v1/chat/completions")).timeout(Duration::from_secs(1800))
        .set("Content-Type", "application/json")
        // (12.12, RS-7 « il tourne en local, on s'en fout s'il gaspille des jetons ») : la réflexion de Qwen3 gardée (le code est meilleur),
        // et assez de place pour qu'elle ne mange pas le code : 20 000 jetons (le contexte est de 32 768, la source en prend au plus ~5 000)
        .send_string(&json!({ "model": "qwen", "messages": messages, "temperature": 0.2, "max_tokens": 20000 }).to_string())
        .map_err(|e| format!("qwen : {e} (xb qwen lancer ?)"))?;
    let v: Value = serde_json::from_str(&r.into_string().map_err(|e| format!("qwen : {e}"))?).map_err(|e| format!("qwen : {e}"))?;
    Ok(v["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string())
}

/// le code du dernier bloc ```rust (sans la réflexion de Qwen)
fn extraire(texte: &str) -> Option<String> {
    let t = texte.rsplit_once("</think>").map(|x| x.1).unwrap_or(texte);
    let debut = t.find("```rust").map(|i| i + 7).or_else(|| t.find("```").map(|i| i + 3))?;
    let reste = &t[debut..];
    let fin = reste.find("```").unwrap_or(reste.len());
    Some(reste[..fin].trim().to_string()).filter(|c| c.contains("pub fn ui"))
}

/// (12.12, RS-7 « dès que je suis pas là, il faut que ça tourne avec 100 % de la puissance de l'ordinateur ») : absent = personne n'a
/// touché le clavier ni la souris depuis 10 minutes (inconnu : absent). Présent : Rosa se fait discrète (priorité basse, que cargo hérite,
/// et la moitié des cœurs) ; absent : priorité normale, tous les cœurs.
fn absent() -> bool { crate::tsoin_ordion::inactif_ms().map(|ms| ms > 600_000).unwrap_or(true) }

fn regler_puissance(absent: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS};
        SetPriorityClass(GetCurrentProcess(), if absent { NORMAL_PRIORITY_CLASS } else { BELOW_NORMAL_PRIORITY_CLASS });
    }
    let _ = absent;
}

/// l'état en direct, pour le panneau ⧗ de xb labo : <xerboxion>/rosa/porter-direct.json
fn direct(v: Value) { let _ = std::fs::write(racine().join("porter-direct.json"), v.to_string()); }

/// cargo check hors ligne : None si ça compile, sinon les erreurs (courtes)
fn verifier() -> Option<String> {
    let coeurs = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let j = if absent() { coeurs } else { (coeurs / 2).max(1) };
    let o = Command::new("cargo").current_dir(depot()).args(["check", "--offline", "--message-format", "short", "-j", &j.to_string(), "--manifest-path"]).arg(natifs().join("Cargo.toml")).output().ok()?;
    if o.status.success() { return None; }
    let e = String::from_utf8_lossy(&o.stderr);
    Some(e.lines().filter(|l| l.contains("error") || l.contains("-->")).take(40).collect::<Vec<_>>().join("\n"))
}

fn tsoin(ligne: Value) {
    let d = conf::home().join("tsoins"); let _ = std::fs::create_dir_all(&d);
    let jour = conf::maintenant().chars().take(10).collect::<String>().replace('-', "");
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join(format!("rosa-{jour}.jsonl"))) { let _ = writeln!(f, "{ligne}"); }
}

pub fn porter(args: &[String]) -> i32 {
    let v = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let n: usize = v("--n").and_then(|s| s.parse().ok()).unwrap_or(50);
    let essais: usize = v("--essais").and_then(|s| s.parse().ok()).unwrap_or(4);
    let qwen = v("--qwen").unwrap_or_else(|| "http://127.0.0.1:8088".into());
    // ce qui manque, précisément (et où on l'a cherché)
    let manque: Vec<PathBuf> = [natifs().join("Cargo.toml"), labo().join("resources").join("views").join("ploxions")].into_iter().filter(|p| !p.exists()).collect();
    if !manque.is_empty() {
        println!("  ◇ Rosa n'a pas encore ses dépôts : il manque {}", manque.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "));
        println!("    xb rosa preparer (en ligne, il répare aussi un clone cassé) · ou xb rosa preparer --depuis rosa-paquet-20261212.tar.gz (sans réseau)");
        return 1;
    }
    let _ = git(&depot(), &["checkout", "rosa/portage"]);
    let exemple = std::fs::read_to_string(natifs().join("src/p/exemple.rs")).unwrap_or_default();
    let mut etat = lire_etat();
    let mut liste = file(&etat);
    if let Some(s) = v("--seulement") { liste.retain(|x| x.0 == s); }
    liste.truncate(n);
    println!("  {} Rosa porte {} ploxions (les plus petits d'abord ; {essais} essais chacun ; Qwen : {qwen})", term::vert("⧉"), liste.len());
    let (mut reussis, mut rates) = (0, 0);
    for (id, app, taille) in liste {
        let t0 = Instant::now();
        let source: String = std::fs::read_to_string(&app).unwrap_or_default().chars().take(14000).collect();
        let fichier = natifs().join("src/p").join(format!("{}.rs", module(&id)));
        let contexte = rag(&id);
        let mut messages = vec![
            json!({ "role": "system", "content": CONSIGNE }),
            json!({ "role": "user", "content": format!("L'exemple (le format exact) :\n```rust\n{exemple}\n```\n\n{contexte}Le ploxion « {id} » du labo (ID = \"{id}\") :\n```html\n{source}\n```") }),
        ];
        let mut ok = false;
        for essai in 1..=essais {
            let a = absent();
            regler_puissance(a);
            direct(json!({ "pid": std::process::id(), "ploxion": id, "essai": essai, "essais": essais, "reussis": reussis, "rates": rates, "absent": a, "le": conf::maintenant() }));
            print!("  ◌ {id} ({} Ko), essai {essai}{}… ", taille / 1024, if a { " ⚡" } else { "" });
            let _ = std::io::Write::flush(&mut std::io::stdout());
            // (12.12, RS-7 « je pars deux jours, il faut que ça tourne tout seul ») : Qwen qui tombe n'arrête jamais Rosa : elle attend une
            // minute, le relance (xb qwen lancer), et reprend le même essai
            let rep = loop {
                match demander(&qwen, &messages) {
                    Ok(r) => break r,
                    Err(e) => {
                        println!("{} ; je relance Qwen et je réessaie dans 60 s", term::jaune(&e));
                        tsoin(json!({ "t": conf::maintenant(), "quoi": "rosa.qwen", "erreur": e }));
                        if let Ok(moi) = std::env::current_exe() { let _ = Command::new(moi).args(["qwen", "lancer"]).status(); }
                        std::thread::sleep(Duration::from_secs(60));
                    }
                }
            };
            let Some(code) = extraire(&rep) else { println!("pas de code"); messages.push(json!({ "role": "assistant", "content": rep })); messages.push(json!({ "role": "user", "content": "Rends le fichier Rust complet dans un bloc ```rust." })); continue };
            let _ = std::fs::write(&fichier, &code);
            match verifier() {
                None => { println!("{}", term::vert("✓ compile")); ok = true; tsoin(json!({ "t": conf::maintenant(), "quoi": "rosa.porter", "ploxion": id, "essai": essai, "ok": true, "ms": t0.elapsed().as_millis() as u64, "octets": taille })); break; }
                Some(err) => {
                    println!("{} erreurs", err.lines().filter(|l| l.contains("error")).count());
                    tsoin(json!({ "t": conf::maintenant(), "quoi": "rosa.porter", "ploxion": id, "essai": essai, "ok": false, "erreurs": err.chars().take(1500).collect::<String>() }));
                    messages.push(json!({ "role": "assistant", "content": format!("```rust\n{code}\n```") }));
                    messages.push(json!({ "role": "user", "content": format!("cargo check refuse :\n{err}\nCorrige et rends le fichier complet.") }));
                }
            }
        }
        if ok {
            let rel = format!("dist/ploxions-natifs/src/p/{}.rs", module(&id));
            let _ = git(&depot(), &["add", &rel]);
            let _ = git(&depot(), &["-c", "user.name=rosa", "-c", "user.email=rosa@xerboxion", "commit", "-q", "-m", &format!("rosa ploxion add {id}")]);
            reussis += 1;
            etat.insert(id.clone(), json!({ "ok": true, "le": conf::maintenant() }));
        } else {
            let _ = std::fs::remove_file(&fichier);
            rates += 1;
            etat.insert(id.clone(), json!({ "ok": false, "le": conf::maintenant() }));
        }
        ecrire_etat(&etat);
    }
    direct(json!({ "pid": 0, "fini": true, "reussis": reussis, "rates": rates, "le": conf::maintenant() }));
    println!("  {} {reussis} portés, {rates} ratés · la branche rosa/portage de {} · xb rosa bilan", term::vert("◈"), depot().display());
    0
}

pub fn bilan() -> i32 {
    let e = lire_etat();
    let ok: Vec<&String> = e.iter().filter(|(_, v)| v["ok"].as_bool() == Some(true)).map(|(k, _)| k).collect();
    let ko = e.len() - ok.len();
    println!("  {} Rosa : {} portés, {ko} ratés", term::vert("◈"), ok.len());
    for k in ok.iter().take(40) { println!("    ✓ {k}"); }
    0
}


/// xb rosa preparer --depuis <rosa-paquet.tar.gz> : tout poser hors ligne (le tar de Windows 10+ et de Linux), un dépôt git neuf, la branche
pub fn depuis_paquet(p: &str) -> i32 {
    let base = conf::home();
    println!("  ◌ le paquet de Rosa : {p} → {}", racine().display());
    let ok = Command::new("tar").arg("-xzf").arg(p).arg("-C").arg(&base).status().map(|s| s.success()).unwrap_or(false);
    if !ok || !natifs().join("Cargo.toml").exists() { println!("  {} le paquet ne s'ouvre pas (tar -xzf)", term::rouge("✗")); return 1; }
    let d = depot();
    if !d.join(".git").exists() {
        let _ = git(&d, &["init", "-q"]);
        let _ = git(&d, &["add", "dist"]);
        let _ = git(&d, &["-c", "user.name=rosa", "-c", "user.email=rosa@xerboxion", "commit", "-q", "-m", "rosa depart depuis le paquet"]);
    }
    if git(&d, &["rev-parse", "--verify", "rosa/portage"]).is_err() { let _ = git(&d, &["branch", "rosa/portage"]); }
    let _ = git(&d, &["checkout", "-q", "rosa/portage"]);
    println!("  ◌ le premier cargo check hors ligne (quelques minutes)…");
    let ok = Command::new("cargo").current_dir(&d).args(["check", "--offline", "--manifest-path"]).arg(natifs().join("Cargo.toml")).status().map(|s| s.success()).unwrap_or(false);
    println!("  {} Rosa est prête, sans réseau : xb qwen lancer, puis xb rosa porter", if ok { term::vert("✓") } else { term::jaune("◇") });
    if ok { 0 } else { 1 }
}


/// xbrag : à côté de xb, dans <xerboxion>/bin, sinon téléchargé du labo (l'empreinte vérifiée) ; None hors ligne s'il n'est pas déjà là
pub fn xbrag_telecharger() -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    let nom = format!("xbrag{}", std::env::consts::EXE_SUFFIX);
    if let Some(p) = std::env::current_exe().ok().and_then(|m| m.parent().map(|d| d.join(&nom))).filter(|p| p.exists()) { return Some(p); }
    let cible = conf::home().join("bin").join(&nom);
    if cible.exists() { return Some(cible); }
    if !cfg!(windows) { return None; }
    let base = format!("{}/downloads/xb-rust/xbrag-windows-x86_64.exe", crate::conf::url(&crate::conf::lire()));
    let attendu = ureq::get(&format!("{base}.sha256")).timeout(Duration::from_secs(20)).call().ok()?.into_string().ok()?.split_whitespace().next()?.to_string();
    let mut b = vec![];
    ureq::get(&base).timeout(Duration::from_secs(600)).call().ok()?.into_reader().read_to_end(&mut b).ok()?;
    let vu: String = Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
    if vu != attendu { return None; }
    let _ = std::fs::create_dir_all(cible.parent()?);
    std::fs::write(&cible, &b).ok()?;
    Some(cible)
}

/// ce que le RAG sait de ce ploxion (les docs, les braindumps, ses voisins), pour Qwen ; vide si xbrag n'est pas là
fn rag(id: &str) -> String {
    let Some(r) = xbrag_telecharger() else { return String::new() };
    let Ok(o) = Command::new(r).args(["cherche", &id.replace('-', " "), "-n", "4"]).output() else { return String::new() };
    let t: String = String::from_utf8_lossy(&o.stdout).chars().take(3000).collect();
    if t.trim().is_empty() { String::new() } else { format!("Ce que les docs et les braindumps disent de « {id} » (le RAG) :\n{t}\n\n") }
}
