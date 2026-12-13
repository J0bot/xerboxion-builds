//! ⚿ xb cle · xb nexus · xb outils (12.12.2026), en Rust. Le portage de cmdCle, cmdNexus et cmdOutils du xb JS (xb.mjs), sans Node :
//! les mêmes routes du labo (/xb/appareil/forge, /xb/appareil/nexus, /data/repos.json), les mêmes clés de conf (profils, profil,
//! nexus, nexusPort), les mêmes fichiers (~/.ssh/xerboxion_forge, ~/.xb/bin/cloudflared, xb-nexus.service, xb-nexus.vbs).
//!   xb cle [--json]                     ta clé SSH pour la forge (git.j0bot.ch, port 2222) : née ici, le bloc « Host git.j0bot.ch »
//!                                       dans ~/.ssh/config ; au rang xerboxion le labo l'ajoute tout seul, sinon la clé publique à coller
//!   xb nexus [--json]                   les nexus de cet appareil (ceux où xb init a réussi)
//!   xb nexus j0bot|mysonied|https://…   l'appareil change de nexus (son compte, le code de xb, l'agent) ; jamais relié : le QR
//!   xb nexus <nom> [--port 8741]        le nom de cet appareil : https://<nom>.nexus.j0bot.ch, un tunnel Cloudflare annoncé au nexus
//!   xb nexus <nom> --service            le même, au démarrage (systemd utilisateur ; Windows : le dossier Démarrage)
//!   xb outils [docker|rust|tauri|depots|tout] [--json]   l'état de chaque outil, et la commande à copier pour ce qui manque
//! Pas porté : les installations elles-mêmes de xb outils (le xb JS lançait sudo, apt, get.docker.com, winget, git clone) ; ici xb dit
//! la commande, il ne la lance pas. La clé privée et les jetons ne s'affichent jamais ; aucun fichier n'est effacé.
use crate::{conf, connexion, term};
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const FORGE: &str = "https://git.j0bot.ch/admin_j0bot/";
const FORGE_SSH: &str = "git@git.j0bot.ch:admin_j0bot/";
const CLES_FORGE: &str = "https://git.j0bot.ch/user/settings/keys";
const NEXUS_CONNUS: [(&str, &str); 3] = [("j0bot", "https://labo.j0bot.ch"), ("mysonied", "https://labo.januscraft.com"), ("januscraft", "https://labo.januscraft.com")];
const APT_TAURI: &[&str] = &["build-essential", "curl", "git", "pkg-config", "libssl-dev", "libwebkit2gtk-4.1-dev", "libxdo-dev", "libayatana-appindicator3-dev", "librsvg2-dev"];
const PAC_TAURI: &[&str] = &["webkit2gtk-4.1", "base-devel", "curl", "wget", "file", "openssl", "appmenu-gtk-module", "libappindicator-gtk3", "librsvg", "xdotool"];
const PAQS: [(&str, &str); 3] = [("apt", "/usr/bin/apt-get"), ("pacman", "/usr/bin/pacman"), ("dnf", "/usr/bin/dnf")];
const DOCKER_DESKTOP_WSL: &str = "/mnt/c/Program Files/Docker/Docker/Docker Desktop.exe";
const MSVC_WINGET: &str = "winget install -e --id Microsoft.VisualStudio.2022.BuildTools --override \"--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended\"";
/// les options qui prennent une valeur (sautées quand on cherche les mots)
const AVEC_VALEUR: [&str; 3] = ["--port", "--url", "--nom"];

pub fn lancer(commande: &str, args: &[String], json_out: bool) -> i32 {
    match commande {
        "cle" | "clé" | "key" => cle(json_out),
        "nexus" => nexus(args, json_out),
        "outils" | "tools" => outils(args, json_out),
        x => {
            println!("  {} xb {x} : pas dans ce module (cle, nexus, outils)", term::rouge("✗"));
            2
        }
    }
}

// ---------------------------------------------------------------- les petits outils

/// toute la ligne de commande : les options s'y lisent, que main.rs passe les mots seuls (a.pos) ou la ligne brute
fn ligne() -> Vec<String> {
    std::env::args_os().skip(1).map(|a| a.to_string_lossy().to_string()).collect()
}

/// --nom valeur, ou --nom=valeur
fn option(nom: &str) -> Option<String> {
    let l = ligne();
    let cle = format!("--{nom}");
    let egal = format!("--{nom}=");
    for (i, a) in l.iter().enumerate() {
        if *a == cle {
            return l.get(i + 1).filter(|v| !v.starts_with("--")).cloned();
        }
        if let Some(v) = a.strip_prefix(egal.as_str()) {
            return Some(v.to_string());
        }
    }
    None
}

fn drapeau(nom: &str) -> bool {
    let cle = format!("--{nom}");
    ligne().iter().any(|a| *a == cle)
}

/// les mots (sans les options ni leurs valeurs)
fn mots(args: &[String]) -> Vec<String> {
    let mut o = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if AVEC_VALEUR.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if !a.starts_with("--") {
            o.push(a.clone());
        }
        i += 1;
    }
    o
}

/// (réussi, la sortie, les erreurs) d'un programme ; None : il n'existe pas ici
fn sortie<P: AsRef<std::ffi::OsStr>>(prog: P, args: &[&str]) -> Option<(bool, String, String)> {
    let o = Command::new(prog).args(args).stdin(Stdio::null()).output().ok()?;
    Some((o.status.success(), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string()))
}

fn marche<P: AsRef<std::ffi::OsStr>>(prog: P, args: &[&str]) -> bool {
    sortie(prog, args).map(|r| r.0).unwrap_or(false)
}

fn echec(json_out: bool, msg: &str) -> i32 {
    if json_out {
        println!("{}", json!({ "ok": false, "erreur": msg }));
    } else {
        println!("  {} {msg}", term::rouge("✗"));
    }
    1
}

fn texte(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "?".into(),
        x => x.to_string(),
    }
}

/// un chemin à coller dans un terminal : entre guillemets s'il a des espaces
fn guillemets(p: &Path) -> String {
    let s = p.display().to_string();
    if s.contains(' ') { format!("\"{s}\"") } else { s }
}

// ---------------------------------------------------------------- xb cle : ta clé SSH pour la forge

fn ssh_dir() -> PathBuf {
    conf::dossier_perso().join(".ssh")
}

fn cle_privee() -> PathBuf {
    ssh_dir().join("xerboxion_forge")
}

/// la clé est là, et ~/.ssh/config sait que git.j0bot.ch passe par le port 2222 (comme cleOk du xb JS)
fn cle_ok() -> bool {
    cle_privee().is_file() && std::fs::read_to_string(ssh_dir().join("config")).map(|t| t.contains("Host git.j0bot.ch")).unwrap_or(false)
}

#[cfg(unix)]
fn creer_dossier_prive(d: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if d.is_dir() {
        return Ok(());
    }
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(d)
}

#[cfg(not(unix))]
fn creer_dossier_prive(d: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(d)
}

/// ajouter à la fin d'un fichier (créé en 600 s'il n'existait pas) ; rien n'est réécrit
fn ajouter_prive(f: &Path, t: &str) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(f)?.write_all(t.as_bytes())
}

/// la forge reconnaît-elle cette clé ? (ssh -T, sans jamais rien demander)
fn forge_reconnait() -> bool {
    match sortie("ssh", &["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new", "-o", "ConnectTimeout=8", "-T", "git.j0bot.ch"]) {
        Some((_, o, e)) => {
            let t = format!("{o}{e}").to_lowercase();
            t.contains("successfully authenticated") || t.contains("hi there")
        }
        None => false,
    }
}

fn cle(json_out: bool) -> i32 {
    let ssh = ssh_dir();
    let cle = cle_privee();
    if let Err(e) = creer_dossier_prive(&ssh) {
        return echec(json_out, &format!("{} : {e}", ssh.display()));
    }
    if !cle.is_file() {
        let commentaire = format!("xerboxion {}", connexion::nom_machine());
        let ok = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", commentaire.as_str(), "-f"])
            .arg(&cle)
            .stdin(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok || !cle.is_file() {
            return echec(json_out, if cfg!(windows) { "ssh-keygen manque : installe Git pour Windows (il l'apporte), ou le client OpenSSH de Windows" } else { "ssh-keygen manque : sudo apt-get install -y openssh-client" });
        }
    }
    let conf_ssh = ssh.join("config");
    let t = std::fs::read_to_string(&conf_ssh).unwrap_or_default();
    if !t.contains("Host git.j0bot.ch") {
        let chemin = cle.display().to_string().replace('\\', "/");
        let chemin = if chemin.contains(' ') { format!("\"{chemin}\"") } else { chemin };
        let bloc = format!("\n# xerboxion (xb cle) : la forge en SSH\nHost git.j0bot.ch\n  Port 2222\n  User git\n  IdentityFile {chemin}\n  IdentitiesOnly yes\n");
        if let Err(e) = ajouter_prive(&conf_ssh, &bloc) {
            return echec(json_out, &format!("{} : {e}", conf_ssh.display()));
        }
    }
    // la clé PUBLIQUE seulement (la privée ne s'affiche jamais)
    let publique = match std::fs::read_to_string(cle.with_extension("pub")) {
        Ok(p) => p.trim().to_string(),
        Err(e) => return echec(json_out, &format!("la clé publique ({}.pub) : {e}", cle.display())),
    };
    // déjà acceptée ?
    if forge_reconnait() {
        if json_out {
            println!("{}", json!({ "ok": true, "pret": true, "pub": publique }));
        } else {
            println!("{} la forge te reconnaît : git push / pull sans mot de passe", term::vert("✓"));
        }
        return 0;
    }
    // (1.12.4 du JS) le rang xerboxion : le labo ouvre la forge tout seul (son compte, cette clé, la lecture des dépôts)
    let k = conf::lire();
    let url = conf::url(&k);
    if let Some(jeton) = conf::chaine(&k, "jeton").filter(|_| conf::url_sure(&url)) {
        let corps = json!({ "cle": publique, "machine": connexion::nom_machine() });
        match connexion::requete(connexion::agent_jeton(20).post(&format!("{url}/xb/appareil/forge")).set("X-Xer-Jeton", jeton), Some(&corps)) {
            Ok((200, j)) if j["ok"].as_bool() == Some(true) => {
                if !json_out {
                    println!(
                        "{} la forge t'ouvre ses portes : compte « {} », ta clé ajoutée, {} dépôts de la carte en lecture ({})",
                        term::vert("✓"),
                        texte(&j["login"]),
                        texte(&j["carte"]),
                        texte(&j["tout"])
                    );
                }
                std::thread::sleep(Duration::from_millis(1500));
                if forge_reconnait() {
                    if json_out {
                        println!("{}", json!({ "ok": true, "pret": true, "pub": publique }));
                    } else {
                        println!("{} la forge te reconnaît. Puis : {} (les commandes pour cloner tout le xerboxion)", term::vert("✓"), term::cyan("xb outils depots"));
                    }
                    return 0;
                }
            }
            Ok((403, _)) => {
                if !json_out {
                    println!("  {}", term::pale("(la forge s'ouvre toute seule au rang xerboxion ; ici, colle ta clé à la main)"));
                }
            }
            _ => {}
        }
    }
    if json_out {
        println!("{}", json!({ "ok": true, "pret": false, "pub": publique, "url": CLES_FORGE }));
        return 0;
    }
    println!("{} ta clé publique (rien de secret) :", term::cyan("◇"));
    println!("  {publique}");
    println!();
    println!("  ajoute-la UNE fois : {} › Ajouter une clé › colle-la", term::cyan(CLES_FORGE));
    println!("  {}", term::pale("(au rang xerboxion, le labo l'ajoute tout seul)"));
    println!("  puis : {} pour vérifier, et {} pour tout récupérer", term::cyan("xb cle"), term::cyan("xb outils depots"));
    0
}

// ---------------------------------------------------------------- xb nexus : les nexus de cet appareil, son nom dans le nexus

struct Profil {
    nom: String,
    url: String,
    jeton: Option<String>,
    miroir: Option<Value>,
    neuf: bool,
}

fn url_de(x: &Value) -> String {
    x.get("url").and_then(Value::as_str).unwrap_or("").trim_end_matches('/').to_string()
}

fn profil_depuis(nom: &str, x: &Value) -> Profil {
    Profil {
        nom: nom.to_string(),
        url: url_de(x),
        jeton: x.get("jeton").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from),
        miroir: x.get("miroir").filter(|m| !m.is_null()).cloned(),
        neuf: false,
    }
}

/// un nexus par son nom (un profil gardé, un nom connu, une adresse https) ; None : ce n'est pas un nexus (le nom de l'appareil)
fn profil_de(k: &Map<String, Value>, nom: &str) -> Option<Profil> {
    let p = k.get("profils").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    if let Some(x) = p.get(nom) {
        return Some(profil_depuis(nom, x));
    }
    let url = NEXUS_CONNUS
        .iter()
        .find(|(n, _)| *n == nom)
        .map(|(_, u)| u.to_string())
        .or_else(|| nom.starts_with("https://").then(|| nom.trim_end_matches('/').to_string()))?;
    if let Some((n, x)) = p.iter().find(|(_, x)| url_de(x) == url) {
        return Some(profil_depuis(n, x));
    }
    Some(Profil { nom: conf::nom_nexus(&url), url, jeton: None, miroir: None, neuf: true })
}

/// xb nexus : les nexus de cet appareil
fn lister(k: &Map<String, Value>, json_out: bool) -> i32 {
    let actif = conf::chaine(k, "url").map(|u| u.trim_end_matches('/').to_string());
    let p = k.get("profils").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    if json_out {
        let l: Vec<Value> = p.iter().map(|(n, x)| json!({ "nom": n, "url": url_de(x), "actif": Some(url_de(x)) == actif })).collect();
        println!("{}", json!({ "ok": true, "actif": actif.as_deref().map(conf::nom_nexus), "url": actif, "nexus": l }));
        return 0;
    }
    println!("{} les nexus de cet appareil{}", term::cyan("◇"), actif.as_ref().map(|u| format!(" (actif : {}, {u})", term::cyan(&conf::nom_nexus(u)))).unwrap_or_default());
    if p.is_empty() {
        println!("  {}", term::pale("rien d'autre ; xb nexus mysonied ou xb nexus j0bot pour en relier un"));
    }
    for (n, x) in &p {
        let u = url_de(x);
        let point = if Some(&u) == actif.as_ref() { term::vert("●") } else { "○".to_string() };
        println!("  {point} {n}  {}", term::pale(&u));
    }
    0
}

/// l'appareil passe sur un autre nexus : le compte d'avant est gardé dans les profils (comme basculerNexus du xb JS)
fn basculer(k: Map<String, Value>, cible: Profil) -> i32 {
    let Some(jeton) = cible.jeton.clone().filter(|_| !cible.neuf) else {
        println!("{} cet appareil n'est pas encore relié à {} : on le relie (un code à approuver par le compte qui le gardera)", term::cyan("◇"), cible.url);
        return match connexion::init(connexion::Init { url: Some(cible.url.clone()), nom: None, jeton: None }) {
            Ok(()) => 0,
            Err(e) => {
                println!("  {} {e}", term::rouge("✗"));
                1
            }
        };
    };
    let ici = conf::chaine(&k, "url").map(|u| u.trim_end_matches('/') == cible.url).unwrap_or(false);
    if ici && conf::chaine(&k, "jeton") == Some(jeton.as_str()) {
        println!("{} déjà sur le nexus {} ({})", term::vert("✓"), term::cyan(&cible.nom), cible.url);
        return 0;
    }
    if !conf::url_sure(&cible.url) {
        println!("  {} {} : https://… seulement (le jeton passerait en clair)", term::rouge("✗"), cible.url);
        return 1;
    }
    let mut profils = k.get("profils").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    if let (Some(au), Some(aj)) = (conf::chaine(&k, "url"), conf::chaine(&k, "jeton")) {
        let mut p = json!({ "url": au, "jeton": aj });
        if let Some(m) = k.get("miroir").filter(|m| !m.is_null()) {
            p["miroir"] = m.clone();
        }
        profils.insert(conf::nom_nexus(au), p);
    }
    let mut n = k.clone();
    n.insert("url".into(), json!(cible.url));
    n.insert("jeton".into(), json!(jeton));
    n.insert("profils".into(), Value::Object(profils));
    n.insert("profil".into(), json!(cible.nom));
    n.remove("majDepuis");
    match cible.miroir.clone() {
        Some(m) => {
            n.insert("miroir".into(), m);
        }
        None => {
            n.remove("miroir");
        }
    }
    if let Err(e) = conf::ecrire(&n) {
        println!("  {} la conf : {e}", term::rouge("✗"));
        return 1;
    }
    println!("{} cet appareil est sur le nexus {} ({}) : son compte, le code de xb (xb maj), l'agent", term::vert("✓"), term::cyan(&cible.nom), cible.url);
    // « inactive » contient « active » : c'est le code de retour qui compte
    let agent_actif = !cfg!(windows)
        && Command::new("sh")
            .args(["-c", "systemctl is-active --quiet xb-agent || systemctl --user is-active --quiet xb-agent"])
            .stdin(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    if agent_actif {
        let _ = Command::new("sh")
            .args(["-c", "sudo -n systemctl restart xb-agent 2>/dev/null || systemctl --user restart xb-agent"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        println!("{} l'agent repart sur ce nexus", term::cyan("⟳"));
    } else {
        println!("  {}", term::pale("l'agent : xb agent --service (il ira sur ce nexus)"));
    }
    0
}

/// 3 à 30 lettres minuscules, chiffres, tirets ; ni au début ni à la fin un tiret
fn nom_valide(n: &str) -> bool {
    let b = n.as_bytes();
    (3..=30).contains(&b.len()) && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-') && b[0] != b'-' && b[b.len() - 1] != b'-'
}

fn onion_valide(h: &str) -> bool {
    h.is_ascii() && h.len() == 62 && h.ends_with(".onion") && h[..56].bytes().all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c))
}

/// l'onion de cette machine (Tor installé), annoncé à côté du tunnel, en secours
fn onion_ici() -> String {
    let h = conf::dossier_perso();
    let l = [
        PathBuf::from("/var/lib/tor/xerboxion/hostname"),
        PathBuf::from("/var/lib/tor/hidden_service/hostname"),
        h.join(".xb").join("tor").join("xerboxion").join("hostname"),
        h.join(".xb").join("tor").join("hostname"),
    ];
    for f in l {
        if let Ok(t) = std::fs::read_to_string(&f) {
            let t = t.trim();
            if onion_valide(t) {
                return t.to_string();
            }
        }
    }
    String::new()
}

/// cloudflared : ~/.xb/bin, sinon celui du système, sinon téléchargé une fois (les versions de Cloudflare sur GitHub)
fn cloudflared() -> Result<PathBuf, String> {
    let ex = std::env::consts::EXE_SUFFIX;
    let dir = conf::dossier_perso().join(".xb").join("bin");
    let bin = dir.join(format!("cloudflared{ex}"));
    if bin.is_file() {
        return Ok(bin);
    }
    if marche("cloudflared", &["--version"]) {
        return Ok(PathBuf::from("cloudflared"));
    }
    if cfg!(target_os = "macos") {
        return Err("sur un Mac : brew install cloudflared, puis relance".into());
    }
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "arm" => "arm",
        _ => "amd64",
    };
    let fichier = if cfg!(windows) { format!("windows-{arch}.exe") } else { format!("linux-{arch}") };
    let url = format!("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-{fichier}");
    println!("  {}", term::pale(&format!("▶ cloudflared (une fois) : {url}")));
    let attente = term::Attente::new("cloudflared arrive");
    let r = connexion::agent(600).get(&url).call().map_err(|e| format!("cloudflared : {e}"))?;
    let mut octets = Vec::new();
    r.into_reader().take(300_000_000).read_to_end(&mut octets).map_err(|e| format!("cloudflared : {e}"))?;
    drop(attente);
    if octets.len() < 1_000_000 {
        return Err(format!("cloudflared : un fichier trop petit ({} octets) ; relance", octets.len()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{} : {e}", dir.display()))?;
    let neuf = dir.join(format!("cloudflared{ex}.neuf"));
    std::fs::write(&neuf, &octets).map_err(|e| format!("{} : {e}", neuf.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&neuf, std::fs::Permissions::from_mode(0o755));
    }
    std::fs::rename(&neuf, &bin).map_err(|e| format!("{} : {e}", bin.display()))?;
    Ok(bin)
}

/// l'adresse au hasard du tunnel (https://<mots>.trycloudflare.com), dans une ligne de cloudflared ; jamais api.trycloudflare.com
fn adresse_tunnel(l: &str) -> Option<String> {
    let mut reste = l;
    while let Some(i) = reste.find("https://") {
        let apres = &reste[i + 8..];
        let n = apres.bytes().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-').count();
        if n > 0 && apres[n..].starts_with(".trycloudflare.com") && &apres[..n] != "api" {
            return Some(format!("https://{}.trycloudflare.com", &apres[..n]));
        }
        reste = apres;
    }
    None
}

/// lit tout ce que cloudflared écrit (sinon il se bloquerait), et passe chaque adresse vue
fn lire_tunnel<R: Read>(r: R, tx: std::sync::mpsc::Sender<String>) {
    let mut b = BufReader::new(r);
    let mut l = Vec::new();
    loop {
        l.clear();
        match b.read_until(b'\n', &mut l) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if let Some(t) = adresse_tunnel(&String::from_utf8_lossy(&l)) {
            let _ = tx.send(t);
        }
    }
}

/// le nexus route <nom>.nexus.j0bot.ch vers ce tunnel (POST /xb/appareil/nexus)
fn annoncer(url: &str, jeton: &str, nom: &str, tunnel: &str, onion: &str) {
    let corps = json!({ "nom": nom, "tunnel": tunnel, "onion": onion });
    match connexion::requete(connexion::agent_jeton(20).post(&format!("{url}/xb/appareil/nexus")).set("X-Xer-Jeton", jeton), Some(&corps)) {
        Ok((_, j)) if j["ok"].as_bool() == Some(true) => {
            let adresse = j["adresse"].as_str().map(String::from).unwrap_or_else(|| format!("https://{nom}.nexus.j0bot.ch"));
            let o = j["onion"].as_str().filter(|s| !s.is_empty()).map(|o| format!(" ; onion {o}")).unwrap_or_default();
            println!("{} {adresse}{}", term::vert("✓"), term::pale(&format!("  (le nexus route vers {tunnel}{o} ; la route arrive en ~20 s)")));
        }
        Ok((c, j)) => println!("{} le nexus refuse : {}", term::jaune("△"), j["erreur"].as_str().map(String::from).unwrap_or_else(|| format!("{c}"))),
        Err(e) => println!("{} le nexus ne répond pas : {e}", term::jaune("△")),
    }
}

/// xb nexus <nom> [--port P] : le tunnel, qui renaît s'il tombe ; chaque nouvelle adresse est réannoncée
fn tunnel(k: Map<String, Value>, nom: &str, port: Option<u16>) -> i32 {
    let mut n = k.clone();
    n.insert("nexus".into(), json!(nom));
    if let Some(p) = port {
        n.insert("nexusPort".into(), json!(p));
    }
    if let Err(e) = conf::ecrire(&n) {
        println!("  {} la conf : {e}", term::rouge("✗"));
        return 1;
    }
    let port = port
        .or_else(|| k.get("nexusPort").and_then(Value::as_u64).and_then(|v| u16::try_from(v).ok()))
        .or_else(|| k.get("local").and_then(|l| l.get("port")).and_then(Value::as_u64).and_then(|v| u16::try_from(v).ok()))
        .unwrap_or(8000);
    let cible = format!("http://localhost:{port}");
    let url = conf::url(&k);
    if !conf::url_sure(&url) {
        println!("  {} {url} : https://… seulement (le jeton passerait en clair)", term::rouge("✗"));
        return 1;
    }
    let jeton = conf::chaine(&k, "jeton").unwrap_or("").to_string();
    let bin = match cloudflared() {
        Ok(b) => b,
        Err(e) => {
            println!("  {} {e}", term::rouge("✗"));
            return 1;
        }
    };
    println!("{}{}", term::cyan(&format!("◇ xb nexus {nom}")), term::pale(&format!("  → {cible} (tunnel Cloudflare, comme homeboard)")));
    let onion = onion_ici();
    loop {
        match Command::new(&bin).args(["tunnel", "--no-autoupdate", "--url", cible.as_str()]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Err(e) => println!("{} cloudflared ne démarre pas : {e}", term::jaune("△")),
            Ok(mut enfant) => {
                let (tx, rx) = std::sync::mpsc::channel::<String>();
                let mut fils = vec![];
                if let Some(o) = enfant.stdout.take() {
                    let tx = tx.clone();
                    fils.push(std::thread::spawn(move || lire_tunnel(o, tx)));
                }
                if let Some(e) = enfant.stderr.take() {
                    let tx = tx.clone();
                    fils.push(std::thread::spawn(move || lire_tunnel(e, tx)));
                }
                drop(tx);
                let mut vu = String::new();
                for t in rx {
                    if t != vu {
                        annoncer(&url, &jeton, nom, &t, &onion);
                        vu = t;
                    }
                }
                let _ = enfant.wait();
                for f in fils {
                    let _ = f.join();
                }
            }
        }
        println!("{} le tunnel est tombé : il renaît dans 10 s", term::jaune("△"));
        std::thread::sleep(Duration::from_secs(10));
    }
}

/// xb nexus <nom> --service : le même tunnel au démarrage (le binaire xb en Rust, plus Node)
fn service_nexus(k: Map<String, Value>, nom: &str, port: Option<u16>) -> i32 {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "xb".into());
    let mut args_xb = format!("nexus {nom}");
    if let Some(p) = port {
        args_xb += &format!(" --port {p}");
    }
    if cfg!(windows) {
        let mut n = k.clone();
        n.insert("nexus".into(), json!(nom));
        if let Some(p) = port {
            n.insert("nexusPort".into(), json!(p));
        }
        if let Err(e) = conf::ecrire(&n) {
            println!("  {} la conf : {e}", term::rouge("✗"));
            return 1;
        }
        let Some(appdata) = std::env::var_os("APPDATA") else {
            println!("  {} le dossier Démarrage est introuvable (APPDATA)", term::rouge("✗"));
            return 1;
        };
        let dem = PathBuf::from(appdata).join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup");
        if !dem.is_dir() {
            println!("  {} le dossier Démarrage est introuvable ({})", term::rouge("✗"), dem.display());
            return 1;
        }
        let vbs = dem.join("xb-nexus.vbs");
        let l = format!("\"\"{exe}\"\" {args_xb}");
        let contenu = format!("' xb-nexus (xerboxion) : lancé à l'ouverture de ta session, sans fenêtre. Supprimer ce fichier = l'arrêter au prochain démarrage.\r\nCreateObject(\"WScript.Shell\").Run \"{l}\", 0, False\r\n");
        if let Err(e) = std::fs::write(&vbs, contenu) {
            println!("  {} {} : {e}", term::rouge("✗"), vbs.display());
            return 1;
        }
        let _ = Command::new("wscript.exe").arg(&vbs).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        println!("{} xb nexus {nom} démarre avec ta session Windows : https://{nom}.nexus.j0bot.ch{}", term::vert("✓"), term::pale(&format!("  ({})", vbs.display())));
        return 0;
    }
    if !cfg!(target_os = "linux") {
        println!("  {} --service : sur Linux ou Windows", term::rouge("✗"));
        return 1;
    }
    let ex = if exe.contains(' ') { format!("\"{exe}\"") } else { exe };
    let unite = format!("[Unit]\nDescription=xb nexus {nom}\nWants=network-online.target\nAfter=network-online.target\n[Service]\nExecStart={ex} {args_xb}\nRestart=always\nRestartSec=15\n[Install]\nWantedBy=default.target\n");
    let d = conf::dossier_perso().join(".config").join("systemd").join("user");
    if let Err(e) = std::fs::create_dir_all(&d).and_then(|_| std::fs::write(d.join("xb-nexus.service"), unite)) {
        println!("  {} {} : {e}", term::rouge("✗"), d.display());
        return 1;
    }
    let s = |a: &[&str]| Command::new("systemctl").arg("--user").args(a).stdin(Stdio::null()).status().map(|x| x.success()).unwrap_or(false);
    let ok = s(&["daemon-reload"]) && s(&["enable", "--now", "xb-nexus"]);
    let moi = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).unwrap_or_default();
    if !moi.is_empty() {
        let _ = Command::new("loginctl").args(["enable-linger", moi.as_str()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    if ok {
        println!("{} xb nexus {nom} en service : https://{nom}.nexus.j0bot.ch", term::vert("✓"));
        0
    } else {
        println!("  {} le service ne démarre pas : systemctl --user status xb-nexus", term::rouge("✗"));
        1
    }
}

fn nexus(args: &[String], json_out: bool) -> i32 {
    let k0 = conf::lire();
    let m = mots(args);
    let a0 = m.first().map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let service = drapeau("service");
    let port: Option<u16> = match option("port") {
        Some(p) => match p.parse::<u16>() {
            Ok(n) if n > 0 => Some(n),
            _ => {
                println!("  {} --port : un numéro de port (ex. --port 8741)", term::rouge("✗"));
                return 1;
            }
        },
        None => None,
    };
    // xb nexus : les nexus de cet appareil
    if a0.is_empty() && !service && conf::chaine(&k0, "nexus").is_none() {
        return lister(&k0, json_out);
    }
    // xb nexus j0bot | mysonied | https://… : changer de nexus
    if !a0.is_empty() && !service && port.is_none() {
        if let Some(c) = profil_de(&k0, &a0) {
            return basculer(k0, c);
        }
    }
    // sinon : le nom de cet appareil dans le nexus (<nom>.nexus.j0bot.ch)
    if conf::chaine(&k0, "jeton").is_none() {
        println!("  {} connecte d'abord cette machine : xb init", term::rouge("✗"));
        return 1;
    }
    let nom = if a0.is_empty() { conf::chaine(&k0, "nexus").unwrap_or("").trim().to_lowercase() } else { a0 };
    if !nom_valide(&nom) {
        println!("  xb nexus <nom>   (3 à 30 lettres, chiffres, tirets) → https://<nom>.nexus.j0bot.ch");
        return 1;
    }
    if service {
        return service_nexus(k0, &nom, port);
    }
    tunnel(k0, &nom, port)
}

// ---------------------------------------------------------------- xb outils : l'état, et la commande pour ce qui manque

struct Ck {
    groupe: &'static str,
    id: String,
    ok: bool,
    label: String,
    fix: String,
}

fn ck(groupe: &'static str, id: &str, ok: bool, label: impl Into<String>, fix: impl Into<String>) -> Ck {
    Ck { groupe, id: id.to_string(), ok, label: label.into(), fix: if ok { String::new() } else { fix.into() } }
}

/// le gestionnaire de paquets de ce Linux (apt, pacman, dnf)
fn paquets() -> Option<&'static str> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    PAQS.iter().find(|(_, b)| Path::new(b).exists()).map(|(n, _)| *n)
}

fn installer_git() -> &'static str {
    if cfg!(windows) {
        "winget install -e --id Git.Git --source winget"
    } else if cfg!(target_os = "macos") {
        "xcode-select --install"
    } else {
        match paquets() {
            Some("pacman") => "sudo pacman -S --needed git",
            Some("dnf") => "sudo dnf install git",
            _ => "sudo apt install git",
        }
    }
}

/// les Build Tools MSVC (le lieur de Windows), vus par vswhere
fn msvc() -> bool {
    let pf = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into());
    let vw = PathBuf::from(pf).join("Microsoft Visual Studio").join("Installer").join("vswhere.exe");
    vw.is_file()
        && sortie(&vw, &["-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationPath"])
            .map(|(ok, o, _)| ok && !o.trim().is_empty())
            .unwrap_or(false)
}

fn groupe_docker(l: &mut Vec<Ck>) {
    let desktop_wsl = term::wsl() && Path::new(DOCKER_DESKTOP_WSL).is_file();
    match sortie("docker", &["info", "--format", "{{.ServerVersion}}"]) {
        Some((true, o, _)) => l.push(ck("docker", "docker", true, format!("Docker {} répond{}", o.trim(), if desktop_wsl { " (Docker Desktop, sous Windows)" } else { "" }), "")),
        Some((false, _, e)) if e.to_lowercase().contains("permission denied") => {
            l.push(ck("docker", "docker", false, "Docker : pas le droit (le groupe docker)", "sudo usermod -aG docker $USER && newgrp docker"))
        }
        r => {
            let installe = r.is_some();
            if cfg!(windows) {
                if installe {
                    l.push(ck("docker", "docker", false, "Docker est installé mais arrêté : lance Docker Desktop", "Docker Desktop (le menu Démarrer)"));
                } else {
                    l.push(ck("docker", "docker", false, "Docker Desktop : pas là (l'admin une fois à l'installation, puis une nouvelle session)", "winget install -e --id Docker.DockerDesktop --accept-source-agreements --accept-package-agreements"));
                }
            } else if desktop_wsl {
                // jamais un deuxième Docker dans WSL quand Docker Desktop est sous Windows (ils se disputeraient docker.sock)
                let distro = std::env::var("WSL_DISTRO_NAME").unwrap_or_else(|_| "ta distribution".into());
                l.push(ck(
                    "docker",
                    "docker",
                    false,
                    format!("Docker Desktop (sous Windows) ne répond pas ici : lance-le ; sinon Settings › Resources › WSL integration : coche « {distro} », Apply & restart, puis rouvre ce terminal"),
                    "cmd.exe /c start \"\" \"C:\\Program Files\\Docker\\Docker\\Docker Desktop.exe\"",
                ));
            } else if cfg!(target_os = "macos") {
                l.push(ck("docker", "docker", false, "Docker : pas là", "brew install --cask docker"));
            } else if installe {
                l.push(ck("docker", "docker", false, "Docker est installé, le démon ne répond pas", "sudo systemctl start docker"));
            } else if paquets() == Some("pacman") {
                l.push(ck("docker", "docker", false, "Docker : pas là (puis ferme et rouvre ce terminal, ou : newgrp docker)", "sudo pacman -S --needed docker docker-compose docker-buildx && sudo systemctl enable --now docker && sudo usermod -aG docker $USER"));
            } else {
                l.push(ck("docker", "docker", false, "Docker Engine : pas là (puis ferme et rouvre ce terminal, ou : newgrp docker)", "curl -fsSL https://get.docker.com | sudo sh && sudo usermod -aG docker $USER"));
            }
        }
    }
}

fn groupe_rust(l: &mut Vec<Ck>, tauri: bool) {
    let ex = std::env::consts::EXE_SUFFIX;
    let bin = conf::dossier_perso().join(".cargo").join("bin");
    let cargo = [PathBuf::from("cargo"), bin.join(format!("cargo{ex}"))].into_iter().find_map(|p| match sortie(&p, &["--version"]) {
        Some((true, o, _)) => Some(o.trim().to_string()),
        _ => None,
    });
    let installer = if cfg!(windows) { "winget install -e --id Rustlang.Rustup" } else { "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal" };
    l.push(ck("rust", "rust", cargo.is_some(), cargo.clone().unwrap_or_else(|| "Rust : pas là (rustup, sans sudo, dans ~/.cargo)".into()), installer));
    if cargo.is_some() {
        let rustup = {
            let p = bin.join(format!("rustup{ex}"));
            if p.is_file() { p } else { PathBuf::from("rustup") }
        };
        let cibles = sortie(&rustup, &["target", "list", "--installed"]).map(|r| r.1).unwrap_or_default();
        l.push(ck("rust", "wasm", cibles.contains("wasm32-unknown-unknown"), "cible wasm32 (les bions wasm)", "rustup target add wasm32-unknown-unknown"));
        let comp = sortie(&rustup, &["component", "list", "--installed"]).map(|r| r.1).unwrap_or_default();
        l.push(ck("rust", "rustfmt-clippy", comp.contains("rustfmt") && comp.contains("clippy"), "rustfmt et clippy", "rustup component add rustfmt clippy"));
        if cfg!(windows) && !msvc() && !tauri {
            // sans MSVC : la chaîne GNU de rustup, autonome, sans admin
            let defaut = sortie(&rustup, &["default"]).map(|r| r.1).unwrap_or_default();
            l.push(ck(
                "rust",
                "lieur",
                defaut.contains("windows-gnu"),
                "le lieur : la chaîne Rust GNU (pas de Build Tools MSVC ici)",
                "rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal; rustup default stable-x86_64-pc-windows-gnu",
            ));
        }
    }
    if cfg!(windows) && (tauri || (cargo.is_some() && msvc())) {
        let m = msvc();
        l.push(ck("rust", "msvc", m, if m { "Build Tools MSVC (le lieur de Windows)" } else { "Tauri veut les Build Tools MSVC (une fois, avec l'admin)" }, MSVC_WINGET));
    }
}

fn groupe_tauri(l: &mut Vec<Ck>) {
    if cfg!(windows) {
        l.push(ck("tauri", "webview2", true, "WebView2 : déjà dans Windows 10/11", ""));
        return;
    }
    if cfg!(target_os = "macos") {
        let ok = marche("xcode-select", &["-p"]);
        l.push(ck("tauri", "xcode", ok, if ok { "les outils de Xcode" } else { "les outils de Xcode : pas là" }, "xcode-select --install"));
        return;
    }
    match paquets() {
        Some("apt") if Path::new("/usr/bin/dpkg").exists() => {
            let manque: Vec<&str> = APT_TAURI.iter().copied().filter(|p| !marche("dpkg", &["-s", *p])).collect();
            let ok = manque.is_empty();
            l.push(ck("tauri", "tauri-deps", ok, if ok { "Tauri : les bibliothèques du système".to_string() } else { format!("Tauri : il manque {}", manque.join(" ")) }, format!("sudo apt-get install -y {}", manque.join(" "))));
        }
        Some("pacman") => {
            let manque: Vec<&str> = PAC_TAURI.iter().copied().filter(|p| !marche("pacman", &["-Q", *p])).collect();
            let ok = manque.is_empty();
            l.push(ck("tauri", "tauri-deps", ok, if ok { "Tauri : les bibliothèques du système".to_string() } else { format!("Tauri : il manque {}", manque.join(" ")) }, format!("sudo pacman -S --needed {}", manque.join(" "))));
        }
        _ => l.push(ck("tauri", "tauri-deps", true, "Tauri : les bibliothèques du système, pas vérifiées ici (https://v2.tauri.app/start/prerequisites/)", "")),
    }
}

/// la carte du projet (/data/repos.json du labo) : gardée dans <xerboxion>/etat/repos.json ; hors ligne, la dernière
fn charger_carte() -> Option<Vec<Value>> {
    let k = conf::lire();
    let cache = conf::home().join("etat").join("repos.json");
    if let Ok(r) = connexion::agent(10).get(&format!("{}/data/repos.json", conf::url(&k))).call() {
        if let Ok(t) = r.into_string() {
            if serde_json::from_str::<Value>(&t).map(|v| v["repos"].is_array()).unwrap_or(false) {
                let _ = std::fs::create_dir_all(conf::home().join("etat"));
                let _ = std::fs::write(&cache, &t);
            }
        }
    }
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&cache).ok()?).ok()?;
    v["repos"].as_array().cloned()
}

fn id_sur(id: &str) -> bool {
    !id.is_empty() && id.len() <= 60 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

fn groupe_depots(l: &mut Vec<Ck>) {
    let git = sortie("git", &["--version"]).filter(|r| r.0).map(|r| r.1.trim().to_string());
    l.push(ck("depots", "git", git.is_some(), git.unwrap_or_else(|| "git : pas là".into()), installer_git()));
    let cle = cle_ok();
    l.push(ck("depots", "cle", cle, if cle { format!("clé SSH de la forge : {}", cle_privee().display()) } else { "pas de clé SSH pour la forge (sinon : un jeton à chaque push)".into() }, "xb cle"));
    let base = if cle { FORGE_SSH } else { FORGE };
    let liste: Vec<(String, String, String)> = match charger_carte() {
        Some(repos) => repos
            .iter()
            .filter_map(|r| {
                let id = r["id"].as_str().filter(|i| id_sur(i))?;
                let depot = r["depot"].as_str().filter(|d| id_sur(d)).unwrap_or(id);
                Some((id.to_string(), format!("{base}{depot}.git"), r["role"].as_str().unwrap_or("").chars().take(70).collect::<String>()))
            })
            .collect(),
        None => vec![
            ("xerboxion-app".to_string(), format!("{base}xerboxion-app.git"), "l'app native (Tauri 2)".to_string()),
            ("xerboxion-rt".to_string(), format!("{base}xerboxion-rt.git"), "le cœur Rust (boxion-kv, le bus, le runtime)".to_string()),
            ("bions-rust".to_string(), format!("{base}bions-rust.git"), "les bions en Rust (bion-kv…)".to_string()),
        ],
    };
    for (id, url, quoi) in liste {
        // le labo (le Laravel, Docker) : le monde d'avant, pas ici
        if id == "labo" {
            continue;
        }
        let d = conf::home().join(&id);
        let present = d.join(".git").exists();
        l.push(ck("depots", &format!("depot-{id}"), present, if present { format!("{id} : {}", d.display()) } else { format!("{id} : {quoi}") }, format!("git clone {url} {}", guillemets(&d))));
    }
}

fn outils(args: &[String], json_out: bool) -> i32 {
    let m = mots(args);
    let quoi = m.first().map(|s| s.to_lowercase()).unwrap_or_else(|| "tout".into());
    let aide = || println!("  xb outils [docker | rust | tauri | depots | tout] [--json]   l'état, et la commande à copier pour ce qui manque");
    let groupes: &[&str] = match quoi.as_str() {
        "tout" | "etat" | "état" => &["docker", "rust", "tauri", "depots"],
        "docker" => &["docker"],
        "rust" => &["rust"],
        "tauri" => &["tauri"],
        "depots" | "dépôts" | "depot" => &["depots"],
        "aide" | "help" => {
            aide();
            return 0;
        }
        x => {
            println!("  {} xb outils {x} : inconnu", term::rouge("✗"));
            aide();
            return 2;
        }
    };
    let mut l: Vec<Ck> = vec![];
    for g in groupes {
        match *g {
            "docker" => groupe_docker(&mut l),
            "rust" => groupe_rust(&mut l, groupes.contains(&"tauri")),
            "tauri" => {
                if !groupes.contains(&"rust") {
                    groupe_rust(&mut l, true);
                }
                groupe_tauri(&mut l);
            }
            _ => groupe_depots(&mut l),
        }
    }
    if json_out {
        let checks: Vec<Value> = l.iter().map(|c| json!({ "id": c.id, "groupe": c.groupe, "ok": c.ok, "label": c.label, "fix": c.fix })).collect();
        println!("{}", json!({ "ok": true, "checks": checks }));
        return 0;
    }
    let mut g0 = "";
    for c in &l {
        if c.groupe != g0 {
            g0 = c.groupe;
            println!("{}", term::cyan(&format!("◇ {g0}")));
        }
        if c.ok {
            println!("  {} {}", term::vert("✓"), c.label);
        } else {
            println!("  {} {}", term::jaune("△"), c.label);
            if !c.fix.is_empty() {
                println!("      {} {}", term::pale("→"), term::cyan(&c.fix));
            }
        }
    }
    let n = l.iter().filter(|c| !c.ok).count();
    if n == 0 {
        println!("{}", term::vert("✓ tout est prêt"));
    } else {
        println!("{}", term::jaune(&format!("△ {n} chose(s) à régler : la commande est sous chacune (xb outils ne lance rien lui-même)")));
    }
    println!("  {} pour revoir tout l'état de la machine", term::cyan("xb sante"));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_du_tunnel() {
        assert_eq!(adresse_tunnel("INF |  https://abc-def-12.trycloudflare.com  |").as_deref(), Some("https://abc-def-12.trycloudflare.com"));
        assert_eq!(adresse_tunnel("Post \"https://api.trycloudflare.com/tunnel\": dial tcp"), None);
        assert_eq!(adresse_tunnel("rien ici"), None);
    }

    #[test]
    fn noms_du_nexus() {
        assert!(nom_valide("babyfoot"));
        assert!(nom_valide("a-1"));
        assert!(!nom_valide("ab"));
        assert!(!nom_valide("-abc"));
        assert!(!nom_valide("abc-"));
        assert!(!nom_valide("Abc"));
        assert!(!nom_valide(&"a".repeat(31)));
    }

    #[test]
    fn onions() {
        assert!(onion_valide(&format!("{}.onion", "a".repeat(56))));
        assert!(!onion_valide("abc.onion"));
        assert!(!onion_valide(&format!("{}.onion", "1".repeat(56))));
    }

    #[test]
    fn les_mots() {
        let a: Vec<String> = ["babyfoot", "--port", "8741", "--service"].iter().map(|s| s.to_string()).collect();
        assert_eq!(mots(&a), vec!["babyfoot".to_string()]);
    }

    #[test]
    fn profils() {
        let k: Map<String, Value> = serde_json::from_value(json!({ "profils": { "j0bot": { "url": "https://labo.j0bot.ch", "jeton": "x" } } })).unwrap();
        let p = profil_de(&k, "j0bot").unwrap();
        assert!(!p.neuf);
        assert_eq!(p.jeton.as_deref(), Some("x"));
        let m = profil_de(&k, "mysonied").unwrap();
        assert!(m.neuf);
        assert_eq!(m.url, "https://labo.januscraft.com");
        assert_eq!(m.nom, "januscraft");
        let u = profil_de(&k, "https://labo.j0bot.ch/").unwrap();
        assert_eq!(u.nom, "j0bot");
        assert!(profil_de(&k, "babyfoot").is_none());
    }
}
