//! ⧉ xb sync · xb publier · xb partager (12.12.2026), en Rust. Le partage du code et des appareils, le même que le xb JS (cmdSync,
//! cmdPublier, cmdPartager), sans Node : les mêmes dépôts (la carte du projet <labo>/data/repos.json, gardée pour le hors-ligne dans
//! <xerboxion>/etat/repos.json), les mêmes clones (<xerboxion>/<id>), la même route du labo (POST /xb/appareil/partager), les mêmes messages.
//!   xb sync                                         chaque dépôt cloné à jour (git pull --ff-only : jamais d'écrasement)
//!   xb publier "pourquoi" [--depot labo] [--message "…"]   tes modifs du clone → un commit → main de la forge (le labo se publie seul)
//!   xb partager [<pseudo>] [--retirer]              (aussi : xb share) cet appareil partagé avec un xeroction ; sans pseudo : avec qui
//! Le jeton ne s'affiche jamais. Rien n'est effacé : un pull qui ne s'emboîte pas est annulé (git rebase --abort), les modifs restent.
//! Les options (--depot, --message, --retirer) sont relues sur la ligne de commande entière : le routage de main.rs ne sait pas que
//! --depot et --message prennent une valeur.
use crate::{conf, term};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// les dépôts d'avant la carte (DEPOTS du xb JS), si la carte manque
const DEPOTS_DEFAUT: [&str; 4] = ["labo", "xerboxion-app", "xerboxion-rt", "bions-rust"];
/// les options qui prennent une valeur (comme parse() du xb JS)
const AVEC_VALEUR: [&str; 2] = ["depot", "message"];

#[derive(Default)]
struct Opts {
    pos: Vec<String>,
    depot: Option<String>,
    message: Option<String>,
    retirer: bool,
}

fn analyser(mots: &[String]) -> Opts {
    let mut o = Opts::default();
    let mut i = 0;
    while i < mots.len() {
        let s = &mots[i];
        if let Some(f) = s.strip_prefix("--").filter(|f| !f.is_empty()) {
            let (nom, val): (&str, Option<String>) = match f.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None if AVEC_VALEUR.contains(&f) && mots.get(i + 1).map(|x| !x.starts_with("--")).unwrap_or(false) => {
                    i += 1;
                    (f, Some(mots[i].clone()))
                }
                None => (f, None),
            };
            match nom {
                "depot" => o.depot = val.filter(|v| !v.trim().is_empty()),
                "message" => o.message = val,
                "retirer" => o.retirer = true,
                _ => {}
            }
        } else {
            o.pos.push(s.clone());
        }
        i += 1;
    }
    o
}

/// les mots après la commande, relus sur la ligne entière (avec leurs options) ; appelé d'ailleurs (xb babyfoot add …) : les mots donnés
fn options(alias: &[&str], args: &[String]) -> Opts {
    let brut: Vec<String> = std::env::args().skip(1).collect();
    match brut.iter().position(|x| alias.contains(&x.as_str())) {
        Some(i) => analyser(&brut[i + 1..]),
        None => {
            let mut o = analyser(&brut);
            o.pos = args.iter().filter(|x| !x.starts_with("--")).cloned().collect();
            o
        }
    }
}

fn echec(msg: &str, json_out: bool) -> i32 {
    if json_out {
        println!("{}", json!({ "ok": false, "erreur": msg }));
    } else {
        eprintln!("{} {msg}", term::rouge(term::sym("✗", "x")));
    }
    1
}

/// un id de dépôt sûr comme nom de dossier (la carte vient du réseau : jamais « .. » ni de chemin)
fn id_sur(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id != "." && id != ".." && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

/// le clone d'un dépôt : <xerboxion>/labo pour le labo, <xerboxion>/<id> pour les autres (dossierDepot du xb JS)
fn dossier_depot(id: &str) -> PathBuf {
    conf::home().join(id)
}

/// la clé de la forge posée par xb cle (~/.ssh/xerboxion_forge et son Host dans ~/.ssh/config), comme cleOk du xb JS
fn cle_ok() -> bool {
    let ssh = conf::dossier_perso().join(".ssh");
    ssh.join("xerboxion_forge").exists() && std::fs::read_to_string(ssh.join("config")).map(|t| t.contains("Host git.j0bot.ch")).unwrap_or(false)
}

/// la carte du projet (<labo>/data/repos.json), gardée pour le hors-ligne ; comme chargerCarte du xb JS
fn carte() -> Option<Value> {
    let k = conf::lire();
    let cache = conf::home().join("etat").join("repos.json");
    if let Ok(r) = crate::connexion::agent(8).get(&format!("{}/data/repos.json", conf::url(&k))).call() {
        if let Ok(t) = r.into_string() {
            let bonne = serde_json::from_str::<Value>(&t).map(|v| v["repos"].is_array()).unwrap_or(false);
            if bonne {
                let _ = std::fs::create_dir_all(cache.parent().unwrap_or(Path::new(".")));
                let _ = std::fs::write(&cache, &t);
            }
        }
    }
    std::fs::read_to_string(&cache).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
}

fn ids_depots() -> Vec<String> {
    let c = carte().unwrap_or(Value::Null);
    let mut l: Vec<String> = vec![];
    if let Some(a) = c["repos"].as_array() {
        for r in a {
            if let Some(id) = r["id"].as_str() {
                if id_sur(id) && !l.iter().any(|x| x == id) {
                    l.push(id.to_string());
                }
            }
        }
    }
    if l.is_empty() { DEPOTS_DEFAUT.iter().map(|s| s.to_string()).collect() } else { l }
}

struct Sortie {
    code: i32,
    o: String,
    e: String,
}

/// git dans un clone, sa sortie gardée (sortieDe du xb JS)
fn git(d: &Path, argv: &[&str], invite: Option<&str>) -> Sortie {
    let mut c = Command::new("git");
    c.arg("-C").arg(d).args(argv).stdin(Stdio::null());
    if let Some(p) = invite {
        c.env("GIT_TERMINAL_PROMPT", p);
    }
    match c.output() {
        Ok(o) => Sortie { code: o.status.code().unwrap_or(1), o: String::from_utf8_lossy(&o.stdout).to_string(), e: String::from_utf8_lossy(&o.stderr).to_string() },
        Err(x) => Sortie { code: 127, o: String::new(), e: x.to_string() },
    }
}

/// git avec sa sortie à l'écran (lancer du xb JS : git add, commit, push) ; en --json, gardée pour elle (une seule ligne JSON sur stdout)
fn git_vu(d: &Path, argv: &[&str], invite: Option<&str>, json_out: bool) -> i32 {
    if json_out {
        return git(d, argv, invite).code;
    }
    let mut c = Command::new("git");
    c.arg("-C").arg(d).args(argv);
    if let Some(p) = invite {
        c.env("GIT_TERMINAL_PROMPT", p);
    }
    c.status().map(|s| s.code().unwrap_or(1)).unwrap_or(127)
}

fn git_la() -> bool {
    Command::new("git").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn sans_git(json_out: bool) -> i32 {
    echec(if cfg!(windows) { "git introuvable : winget install -e --id Git.Git --source winget" } else { "git introuvable : sudo apt install git" }, json_out)
}

/// (0.6 du xb JS) xb sync : chaque dépôt de l'espace à jour (git pull --ff-only ; jamais d'écrasement), le premier pas de la réplication du code
fn sync(json_out: bool) -> i32 {
    if !git_la() {
        return sans_git(json_out);
    }
    let (mut ok, mut rien) = (0, 0);
    let mut l: Vec<Value> = vec![];
    for id in ids_depots() {
        let d = dossier_depot(&id);
        if !d.join(".git").exists() {
            continue;
        }
        let st = git(&d, &["status", "--porcelain", "--untracked-files=no"], None);
        let modifs = !st.o.trim().is_empty();
        let r = git(&d, &["pull", "--ff-only", "-q"], Some("0"));
        if r.code == 0 {
            ok += 1;
            if !json_out {
                println!("{} {id}{}", term::vert("✓"), if modifs { term::pale(" (tes modifs en cours sont gardées)") } else { String::new() });
            }
            l.push(json!({ "id": id, "ok": true, "modifs": modifs }));
        } else {
            rien += 1;
            let pourquoi = r.e.trim().lines().last().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "pas mis à jour".to_string());
            if !json_out {
                println!("{} {id} : {pourquoi}{}", term::jaune("△"), term::pale(" : des commits à toi pas encore publiés ? xb publier"));
            }
            l.push(json!({ "id": id, "ok": false, "erreur": pourquoi }));
        }
    }
    if json_out {
        println!("{}", json!({ "ok": rien == 0, "a_jour": ok, "a_regarder": rien, "depots": l }));
        return if rien == 0 { 0 } else { 1 };
    }
    if ok + rien == 0 {
        println!("{} aucun clone dans {}{}", term::cyan("◌"), conf::home().display(), term::pale("  (xb espace --cloner)"));
        return 0;
    }
    println!("{ok} à jour{}", if rien > 0 { format!(", {rien} à regarder") } else { String::new() });
    if rien == 0 { 0 } else { 1 }
}

/// (0.6 du xb JS) xb publier "pourquoi" [--depot labo] : tes modifs du clone → un commit → main de la forge → le labo se publie tout seul (webhook)
fn publier(o: &Opts, json_out: bool) -> i32 {
    let id = o.depot.clone().unwrap_or_else(|| "labo".to_string());
    if !id_sur(&id) {
        return echec(&format!("dépôt inconnu « {id} »"), json_out);
    }
    let d = dossier_depot(&id);
    if !d.join(".git").exists() {
        return echec(&format!("{} : pas de clone (xb espace)", d.display()), json_out);
    }
    let msg = if o.pos.is_empty() { o.message.clone().unwrap_or_default() } else { o.pos.join(" ") };
    let msg = msg.trim().to_string();
    if msg.chars().count() < 3 {
        return echec("dis pourquoi : xb publier \"la carte : un zoom plus doux\"", json_out);
    }
    if !git_la() {
        return sans_git(json_out);
    }
    let st = git(&d, &["status", "--porcelain"], None);
    if !st.o.trim().is_empty() {
        if git_vu(&d, &["add", "-A"], None, json_out) != 0 {
            return echec("git add a échoué", json_out);
        }
        if git_vu(&d, &["commit", "-q", "-m", msg.as_str()], None, json_out) != 0 {
            return echec("git commit a échoué (ton nom git : git config --global user.name …)", json_out);
        }
    }
    let pull = git(&d, &["pull", "--rebase", "-q", "origin", "main"], Some("0"));
    if pull.code != 0 {
        let _ = git(&d, &["rebase", "--abort"], None);
        return echec(&format!("la forge a bougé et ça ne s'emboîte pas tout seul : règle-le à la main (git -C {} pull), puis relance ; ton commit est gardé", d.display()), json_out);
    }
    let cle = cle_ok();
    if git_vu(&d, &["push", "-q", "origin", "HEAD:main"], Some(if cle { "0" } else { "1" }), json_out) != 0 {
        return echec(&format!("le push a échoué{}", if cle { "" } else { " : xb cle" }), json_out);
    }
    let log = git(&d, &["log", "-1", "--format=%h %s"], None).o.trim().to_string();
    if json_out {
        println!("{}", json!({ "ok": true, "depot": id, "commit": log }));
        return 0;
    }
    println!("{} publié sur la forge : {log}", term::vert("✓"));
    if id == "labo" {
        println!("  le labo se met à jour tout seul (2-4 min), avec son entrée au changelog ; le suivi : /coord, sujet « forge »");
    }
    0
}

/// xb partager [<pseudo>] [--retirer] : cet appareil partagé avec un xeroction (POST /xb/appareil/partager) ; sans pseudo : avec qui il l'est
fn partager(o: &Opts, json_out: bool) -> i32 {
    let k = conf::lire();
    let Some(jeton) = conf::chaine(&k, "jeton").map(String::from) else {
        if json_out {
            println!("{}", json!({ "ok": false, "erreur": "cet appareil n'est pas relié : xb init" }));
        } else {
            println!("{} cet appareil n'est pas relié : {}", term::jaune("△"), term::cyan("xb init"));
        }
        return 1;
    };
    let pseudo = o.pos.first().map(|s| s.trim().to_string()).unwrap_or_default();
    let url = conf::url(&k);
    if !conf::url_sure(&url) {
        return echec(&format!("{url} : le jeton ne part que vers une adresse https"), json_out);
    }
    let corps = json!({ "pseudo": pseudo, "retirer": o.retirer });
    let requete = crate::connexion::agent_jeton(15).post(&format!("{url}/xb/appareil/partager")).set("X-Xer-Jeton", &jeton);
    let (code, j) = match crate::connexion::requete(requete, Some(&corps)) {
        Ok(x) => x,
        Err(e) => return echec(&format!("réseau : {e} ({url})"), json_out),
    };
    let erreur: Option<String> = j["erreur"].as_str().filter(|s| !s.is_empty()).map(String::from);
    if code == 404 && erreur.is_none() {
        return echec(
            &format!(
                "le labo de cet appareil ({url}) ne connaît pas encore le partage  (xb nexus j0bot : relier la table à labo.j0bot.ch, puis xb partager {})",
                if pseudo.is_empty() { "<pseudo>" } else { pseudo.as_str() }
            ),
            json_out,
        );
    }
    if !j["ok"].as_bool().unwrap_or(false) {
        let m = erreur.unwrap_or_else(|| format!("HTTP {code} sur {url}"));
        let m = if code == 401 { format!("{m} : xb init") } else { m };
        return echec(&m, json_out);
    }
    let avec: Vec<String> = j["avec"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<String>>()).unwrap_or_default();
    let nom = crate::connexion::nom_machine();
    if json_out {
        println!("{}", json!({ "ok": true, "appareil": nom, "avec": avec, "nexus": url }));
        return 0;
    }
    let tete = if pseudo.is_empty() { term::cyan("◇") } else { term::vert("✓") };
    let liste = if avec.is_empty() { "personne".to_string() } else { avec.join(", ") };
    println!("{tete} cet appareil ({nom}) est partagé avec : {liste}{}", term::pale(&format!("  (sur {url})")));
    if !pseudo.is_empty() && !o.retirer {
        println!("  {}", term::pale(&format!("le retirer : xb partager {pseudo} --retirer")));
    }
    0
}

pub fn lancer(commande: &str, args: &[String], json_out: bool) -> i32 {
    match commande {
        "sync" => sync(json_out),
        "publier" => publier(&options(&["publier"], args), json_out),
        "partager" | "share" => partager(&options(&["partager", "share"], args), json_out),
        x => {
            println!("{} pas encore en Rust : xb {x}", term::jaune("△"));
            2
        }
    }
}
