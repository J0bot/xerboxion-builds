//! xb new bion|ploxion <nom> · xb forge envoyer "<commit>" · xb vscode (07.12.2026).
//! RS-7 : « xb new bion ou xb new ploxion, que ça le crée automatiquement, que ça me donne l'endroit où je dois coder et la commande pour
//! tester, et les commandes xb pour envoyer le tsoin à la forge ». Les ploxions et les bions natifs vivent dans dist/ploxions-natifs du
//! dépôt xerboxion-rt ; xb labo les montre dans la face « ✎ ploxions » de son cube.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{conf, term};

/// Le dépôt xerboxion-rt : en remontant depuis ici, sinon la conf « depot », sinon les places habituelles.
pub fn depot() -> Option<PathBuf> {
    let bon = |p: &Path| p.join("dist").join("ploxions-natifs").join("Cargo.toml").is_file();
    if let Ok(mut d) = std::env::current_dir() {
        loop {
            if bon(&d) {
                return Some(d);
            }
            if !d.pop() {
                break;
            }
        }
    }
    if let Some(d) = conf::chaine(&conf::lire(), "depot").map(PathBuf::from).filter(|d| bon(d)) {
        return Some(d);
    }
    let h = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?);
    [h.join("xerboxion-rt"), h.join("xerboxion").join("xerboxion-rt"), conf::home().join("xerboxion-rt")].into_iter().find(|d| bon(d))
}

/// « Mon Super Ploxion » → (id « mon-super-ploxion », module « mon_super_ploxion »).
fn noms(brut: &str) -> Option<(String, String)> {
    let mut id = String::new();
    for c in brut.trim().to_lowercase().chars() {
        let c = match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('-') && !id.is_empty() {
            id.push('-');
        }
    }
    let id = id.trim_end_matches('-').to_string();
    if id.is_empty() || !id.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let module = id.replace('-', "_");
    // un mot réservé de Rust ne peut pas être un nom de module
    if matches!(module.as_str(), "mod" | "fn" | "use" | "type" | "match" | "loop" | "self" | "crate" | "super" | "struct" | "enum" | "impl" | "trait" | "async" | "await" | "move" | "ref" | "static" | "const" | "where" | "while" | "for" | "if" | "else" | "in" | "let" | "mut" | "pub" | "return" | "true" | "false" | "p" | "tests") {
        return None;
    }
    Some((id, module))
}

fn modele_ploxion(id: &str, nom: &str) -> String {
    format!(
        r#"//! Le ploxion « {nom} ». Son interface est en egui (la même que xb labo) ; il compose des bions (src/bions) par crate::<bion>::….
use egui::Ui;

pub const ID: &str = "{id}";
pub const NOM: &str = "{nom}";
pub const GLYPHE: &str = "◇";

pub fn ui(ui: &mut Ui) {{
    // l'état du ploxion vit dans la mémoire d'egui, sous une clé à lui
    let cle = egui::Id::new(("ploxion", ID, "etat"));
    let mut texte: String = ui.data_mut(|d| d.get_temp::<String>(cle)).unwrap_or_default();
    ui.label("{nom}");
    ui.text_edit_singleline(&mut texte);
    ui.data_mut(|d| d.insert_temp(cle, texte));
}}
"#
    )
}

fn modele_bion(id: &str, module: &str) -> String {
    format!(
        r#"//! @bion {id} : <son rôle, en une ligne> | api: faire
//! Un bion = une fonction pure, testée, sans interface ; un ploxion l'appelle par crate::{module}::faire(…).

pub fn faire(x: i64) -> i64 {{
    x
}}

#[cfg(test)]
mod tests {{
    #[test]
    fn faire() {{
        assert_eq!(super::faire(2), 2);
    }}
}}
"#
    )
}

/// xb new ploxion|bion <nom…>
pub fn nouveau(genre: &str, mots: &[String], depuis: Option<&str>) -> i32 {
    let json = crate::sortie::JSON.load(std::sync::atomic::Ordering::Relaxed);
    let brut = mots.join(" ");
    let Some((id, module)) = noms(&brut) else {
        println!("  ✗ xb new {genre} <nom> : un nom qui commence par une lettre (ex. xb new {genre} mon-{genre})");
        return 1;
    };
    let Some(d) = depot() else {
        println!("  ✗ je ne trouve pas le dépôt xerboxion-rt (dist/ploxions-natifs) : lance-moi dedans, ou xb config depot <chemin>");
        println!("    {}", term::pale("le cloner : git clone git@git.j0bot.ch:admin_j0bot/xerboxion-rt.git"));
        return 1;
    };
    let pn = d.join("dist").join("ploxions-natifs");
    let (f, contenu) = match genre {
        "bion" => {
            let mut c = modele_bion(&id, &module);
            if let Some(d) = depuis {
                match source_en_commentaire(d) {
                    Some(src) => c = src + &c,
                    None => { println!("  ✗ --depuis {d} : je ne trouve pas cette fonction (fichier:fonction)"); return 1; }
                }
            }
            (pn.join("src").join("bions").join(format!("{module}.rs")), c)
        }
        _ => (pn.join("src").join("p").join(format!("{module}.rs")), modele_ploxion(&id, brut.trim())),
    };
    if f.exists() {
        println!("  ✗ {} existe déjà : {}", id, f.display());
        return 1;
    }
    let autre = if genre == "bion" { pn.join("src").join("p").join(format!("{module}.rs")) } else { pn.join("src").join("bions").join(format!("{module}.rs")) };
    if autre.exists() {
        println!("  ✗ « {module} » est déjà pris (un {} du même nom) : un autre nom", if genre == "bion" { "ploxion" } else { "bion" });
        return 1;
    }
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    if let Err(e) = std::fs::write(&f, contenu) {
        println!("  ✗ {} : {e}", f.display());
        return 1;
    }
    let tester = format!("cargo test --manifest-path \"{}\"", pn.join("Cargo.toml").display());
    let voir = format!("cargo run --release --manifest-path \"{}\"", d.join("dist").join("xer-natif").join("Cargo.toml").display());
    let sig = if genre == "bion" { "rs-7" } else { "alien" };
    let envoyer = format!("xb forge envoyer \"{sig} {genre} add {id}\"");
    if json {
        println!("{}", serde_json::json!({ "ok": true, "genre": genre, "id": id, "fichier": f.display().to_string(), "tester": tester, "voir": voir, "envoyer": envoyer }));
        return 0;
    }
    println!("  {} {genre} « {id} » créé", term::vert("✓"));
    println!("    {:<10} {}", term::pale("code ici"), term::cyan(&f.display().to_string()));
    println!("    {:<10} {}", term::pale("tester"), tester);
    if genre != "bion" {
        println!("    {:<10} {}   {}", term::pale("le voir"), voir, term::pale("(xb labo, face « ✎ ploxions » du cube)"));
    } else {
        println!("    {:<10} {}", term::pale("l'utiliser"), format!("crate::{module}::faire(…) depuis un ploxion"));
        println!("    {:<10} xb bions xos {id}   {}", term::pale("son .xos"), term::pale(&format!("(le bion en un fichier : {id}.xos)")));
    }
    println!("    {:<10} {}", term::pale("l'envoyer"), envoyer);
    0
}

fn git(d: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(d);
    c
}

/// xb forge envoyer "<commit>" : ce que xb new a créé (ploxions et bions natifs, cubions, plugions, xerbots) part à la forge, sur la branche tsoins/<machine>
/// (jamais sur main : RS-7 les fusionne). Seulement les fichiers de dist/ploxions-natifs, nommés un par un (jamais git add .).
pub fn envoyer(message: Option<&str>) -> i32 {
    let Some(msg) = message.map(str::trim).filter(|m| !m.is_empty()) else {
        println!("  ✗ xb forge envoyer \"<commit>\" : une ligne, une commande signée (ex. \"alien ploxion add meteo\")");
        return 1;
    };
    let Some(d) = depot() else {
        // (07.12, RS-7 : « Mysonied : xb forge envoyer ne trouve pas le dépôt ; il faut sa commande pour envoyer des tsoins à mon labo, depuis
        // son labo ») : xerboxion-rt est privé ; un contributeur a un clone du LABO : le tsoin part dans la file de relecture (xb proposer)
        let dans_le_labo = std::env::current_dir().ok().map(|mut d| loop {
            if d.join("artisan").is_file() && d.join("routes").join("web.php").is_file() {
                break true;
            }
            if !d.pop() {
                break false;
            }
        }).unwrap_or(false);
        if dans_le_labo {
            println!("  {} pas de clone de xerboxion-rt ici : ton tsoin part dans la file de relecture du labo (xb proposer)", term::cyan("⧗"));
            return crate::passer_ou_dire(&["proposer".to_string(), msg.to_string()]);
        }
        println!("  ✗ je ne trouve ni xerboxion-rt ni un clone du labo ici.");
        println!("    {}", term::pale("contribuer : va dans ton clone du labo (cd ~/labo), puis xb forge envoyer \"rs-1 xb xion add ir\" (ou xb proposer \"…\") : le tsoin arrive dans la file de RS-7"));
        return 1;
    };
    // tout ce que xb new crée : les ploxions et bions natifs, les cubions, les plugions, les xerbots (jamais le reste du dépôt)
    let o = git(&d).args(["status", "--porcelain", "--untracked-files=all", "--", "dist/ploxions-natifs/src", "cubions", "plugions", "xerbots"]).output();
    let fichiers: Vec<String> = o.map(|o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.len() > 3).map(|l| l[3..].trim().trim_matches('"').to_string()).collect()).unwrap_or_default();
    if fichiers.is_empty() {
        println!("  ◌ rien de neuf (ploxions, bions, cubions, plugions, xerbots) : rien à envoyer");
        return 0;
    }
    for f in &fichiers {
        println!("    + {f}");
    }
    let mut a = git(&d);
    a.arg("add").arg("--");
    for f in &fichiers {
        a.arg(f);
    }
    if !a.status().map(|s| s.success()).unwrap_or(false) {
        println!("  ✗ git add a refusé");
        return 1;
    }
    let signe = msg.split_whitespace().next().unwrap_or("").to_string();
    let mut c = git(&d);
    if matches!(signe.as_str(), "rs-1" | "rs-4" | "rs-7" | "rs-a" | "alien") {
        c.arg("-c").arg(format!("user.name={signe}"));
    }
    if !c.args(["commit", "-q", "-m", msg]).status().map(|s| s.success()).unwrap_or(false) {
        println!("  ✗ git commit a refusé");
        return 1;
    }
    let remote = if git(&d).args(["remote", "get-url", "forge"]).output().map(|o| o.status.success()).unwrap_or(false) { "forge" } else { "origin" };
    let branche = format!("tsoins/{}", crate::presence::nom_machine().to_lowercase());
    let att = term::Attente::new(&format!("j'envoie à la forge ({branche})…"));
    let ok = git(&d).args(["push", "-q", remote, &format!("HEAD:refs/heads/{branche}")]).status().map(|s| s.success()).unwrap_or(false);
    drop(att);
    if !ok {
        println!("  ✗ le push a échoué (ta clé SSH sur la forge ?) ; le commit est fait ici, relance xb forge envoyer plus tard");
        return 1;
    }
    let sha = git(&d).args(["rev-parse", "--short", "HEAD"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    println!("  {} tsoin {sha} envoyé à la forge, branche {branche}", term::vert("✓"));
    println!("    {}", term::pale("RS-7 le relit et le fusionne ; tu peux continuer à coder, xb forge envoyer l'ajoute à la même branche"));
    0
}

/// xb vscode : installe l'extension « xb » dans VS Code (et VS Code Server), depuis les fichiers embarqués dans xb.
pub fn vscode() -> i32 {
    const PAQUET: &str = include_str!("../../vscode-xb/package.json");
    const EXT: &str = include_str!("../../vscode-xb/extension.js");
    let Some(h) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) else { return 1 };
    let mut faits = vec![];
    for base in [".vscode", ".vscode-server", ".vscode-oss", ".cursor"] {
        let racine = h.join(base);
        if !racine.is_dir() && base != ".vscode" {
            continue;
        }
        let d = racine.join("extensions").join("xerboxion.xb-0.1.0");
        if std::fs::create_dir_all(&d).and_then(|_| std::fs::write(d.join("package.json"), PAQUET)).and_then(|_| std::fs::write(d.join("extension.js"), EXT)).is_ok() {
            faits.push(d.display().to_string());
        }
    }
    if faits.is_empty() {
        println!("  ✗ pas de dossier d'extensions VS Code ici");
        return 1;
    }
    for f in &faits {
        println!("  {} l'extension xb : {f}", term::vert("✓"));
    }
    println!("    {}", term::pale("recharge VS Code (Ctrl+Shift+P › Reload Window), puis Ctrl+Shift+P › « xb : … »"));
    0
}

#[cfg(test)]
mod tests {
    #[test]
    fn noms() {
        assert_eq!(super::noms("Mon Super Ploxion").unwrap(), ("mon-super-ploxion".into(), "mon_super_ploxion".into()));
        assert_eq!(super::noms("météo").unwrap().0, "meteo");
        assert!(super::noms("9lives").is_none());
        assert!(super::noms("fn").is_none());
        assert!(super::noms("  ").is_none());
    }
}

/// Une fonction trouvée dans du JavaScript, du PHP ou une Blade.
pub struct Fonction {
    pub nom: String,
    pub fichier: PathBuf,
    pub ligne: usize,
    pub lignes: usize,
    pub source: String,
}

/// Le nom d'une fonction déclarée sur cette ligne (function x(, const x = (…) =>, const x = function, méthode PHP).
fn nom_declare(l: &str) -> Option<String> {
    let t = l.trim_start();
    let ident = |s: &str| -> Option<String> {
        let n: String = s.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$').collect();
        (!n.is_empty() && !n.starts_with(|c: char| c.is_ascii_digit())).then_some(n)
    };
    for m in ["public static function ", "private static function ", "protected static function ", "public function ", "private function ", "protected function ", "static function ", "export async function ", "export function ", "async function ", "function "] {
        if let Some(r) = t.strip_prefix(m) {
            return ident(r.trim_start_matches('&')).filter(|n| r[n.len()..].trim_start().starts_with('(') || r.trim_start_matches('&')[n.len()..].trim_start().starts_with('('));
        }
    }
    for m in ["export const ", "const ", "let ", "var "] {
        if let Some(r) = t.strip_prefix(m) {
            let n = ident(r)?;
            let apres = r[n.len()..].trim_start().strip_prefix('=')?.trim_start();
            if apres.starts_with("function") || apres.starts_with("async (") || apres.starts_with("async function") || (apres.starts_with('(') && apres.contains("=>")) || (apres.split_whitespace().next().map(|w| w.ends_with("=>") || w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).unwrap_or(false) && apres.contains("=>")) {
                return Some(n);
            }
        }
    }
    None
}

/// Les fonctions d'un fichier, avec leur corps (les accolades comptées depuis la déclaration).
pub fn fonctions_de(f: &Path) -> Vec<Fonction> {
    let Ok(t) = std::fs::read_to_string(f) else { return vec![] };
    let lignes: Vec<&str> = t.lines().collect();
    let mut v = vec![];
    let mut i = 0;
    while i < lignes.len() {
        if let Some(nom) = nom_declare(lignes[i]) {
            let (mut prof, mut vu, mut fin) = (0i32, false, i);
            for (j, l) in lignes.iter().enumerate().skip(i).take(2000) {
                for c in l.chars() {
                    if c == '{' { prof += 1; vu = true; }
                    if c == '}' { prof -= 1; }
                }
                fin = j;
                if vu && prof <= 0 { break; }
                if !vu && j > i + 3 { break; }
            }
            let n = fin - i + 1;
            v.push(Fonction { nom, fichier: f.to_path_buf(), ligne: i + 1, lignes: n, source: lignes[i..=fin].join("\n") });
            i = if n > 1 { fin } else { i } + 1;
            continue;
        }
        i += 1;
    }
    v
}

fn fichiers_sources(d: &Path, v: &mut Vec<PathBuf>) {
    let Ok(l) = std::fs::read_dir(d) else { return };
    for e in l.flatten() {
        let p = e.path();
        let n = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if !matches!(n.as_str(), "node_modules" | "vendor" | "target" | ".git" | "storage" | "dist" | "build" | ".pio") {
                fichiers_sources(&p, v);
            }
        } else if (n.ends_with(".js") || n.ends_with(".mjs") || n.ends_with(".php")) && !n.ends_with(".min.js") {
            v.push(p);
        }
    }
}

/// xb bions trouver <dossier> [--json] : l'inventaire des fonctions à porter ; « ✓ portée » si un bion du même nom existe.
pub fn bions_trouver(dossier: Option<&str>) -> i32 {
    let json = crate::sortie::JSON.load(std::sync::atomic::Ordering::Relaxed);
    let racine = PathBuf::from(dossier.unwrap_or("."));
    let mut fs = vec![];
    fichiers_sources(&racine, &mut fs);
    let att = term::Attente::new(&format!("je lis {} fichiers…", fs.len()));
    let mut toutes: Vec<Fonction> = fs.iter().flat_map(|f| fonctions_de(f)).collect();
    drop(att);
    toutes.sort_by(|a, b| a.lignes.cmp(&b.lignes).then(a.nom.cmp(&b.nom)));
    let portes: Vec<String> = depot().map(|d| d.join("dist").join("ploxions-natifs").join("src").join("bions")).and_then(|d| std::fs::read_dir(d).ok())
        .map(|l| l.flatten().filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string())).collect()).unwrap_or_default();
    // (07.12) plus de préfixe jOS : jOSCompteur compte comme le bion « compteur »
    let en_snake = |n: &str| { let n = n.strip_prefix("jOS").unwrap_or(n); let mut s = String::new(); for (i, c) in n.chars().enumerate() { if c.is_ascii_uppercase() && i > 0 { s.push('_'); } s.push(c.to_ascii_lowercase()); } s };
    let liste: Vec<serde_json::Value> = toutes.iter().map(|f| serde_json::json!({
        "nom": f.nom, "fichier": f.fichier.display().to_string(), "ligne": f.ligne, "lignes": f.lignes, "portee": portes.contains(&en_snake(&f.nom)),
    })).collect();
    let etat = conf::home().join("etat");
    let _ = std::fs::create_dir_all(&etat);
    let _ = std::fs::write(etat.join("bions-inventaire.json"), serde_json::to_string_pretty(&liste).unwrap_or_default());
    if json {
        println!("{}", serde_json::Value::Array(liste));
        return 0;
    }
    let petites = toutes.iter().filter(|f| f.lignes <= 40).count();
    let nb_portees = liste.iter().filter(|x| x["portee"].as_bool().unwrap_or(false)).count();
    println!("  {} {} fonctions dans {} fichiers · {} petites (≤ 40 lignes, à porter d'abord) · {} déjà portées", term::cyan("◈"), toutes.len(), fs.len(), petites, nb_portees);
    for f in toutes.iter().filter(|f| (5..=40).contains(&f.lignes)).take(25) {
        let rel = f.fichier.strip_prefix(&racine).unwrap_or(&f.fichier).display().to_string();
        println!("    {:<32} {:>4} l.  {}", f.nom, f.lignes, term::pale(&format!("{rel}:{}", f.ligne)));
    }
    if petites > 25 {
        println!("    {}", term::pale(&format!("… et {} autres petites", petites - 25)));
    }
    println!("    {}", term::pale(&format!("tout : {} · en porter une : xb new bion <nom> --depuis <fichier>:<fonction>", etat.join("bions-inventaire.json").display())));
    0
}

/// La source d'une fonction (« fichier:fonction ») en commentaire Rust, pour xb new bion --depuis.
pub fn source_en_commentaire(depuis: &str) -> Option<String> {
    let (f, nom) = depuis.rsplit_once(':')?;
    let trouvee = fonctions_de(Path::new(f)).into_iter().find(|x| x.nom == nom)?;
    let mut t = format!("//! Porté depuis {}:{} ({} lignes). L'original, à porter en pur (les entrées → la sortie ; la colle reste dans le ploxion) :\n//!\n", f, trouvee.ligne, trouvee.lignes);
    for l in trouvee.source.lines().take(200) {
        t.push_str(&format!("//!     {l}\n"));
    }
    t.push_str("//!\n");
    Some(t)
}

#[cfg(test)]
mod tests_bions {
    #[test]
    fn declarations() {
        assert_eq!(super::nom_declare("function calc(a, b) {").as_deref(), Some("calc"));
        assert_eq!(super::nom_declare("  const somme = (a, b) => a + b;").as_deref(), Some("somme"));
        assert_eq!(super::nom_declare("    public function show(Request $r): View").as_deref(), Some("show"));
        assert_eq!(super::nom_declare("async function charger() {").as_deref(), Some("charger"));
        assert_eq!(super::nom_declare("const x = 3;"), None);
        assert_eq!(super::nom_declare("if (function_exists('x')) {"), None);
    }
}

/// xb new cubion|plugion|xerbot <nom> : le dossier dans le dépôt (cubions/, plugions/, xerbots/), ses fichiers de départ, l'endroit où
/// coder et la suite. Le xerbot demande d'abord sa plateforme (--carte) et prépare le flash (PlatformIO compile tout de suite).
pub fn nouveau_objet(genre: &str, mots: &[String], carte: Option<&str>) -> i32 {
    let Some((id, _module)) = noms(&mots.join(" ")) else {
        println!("  ✗ xb new {genre} <nom> : un nom qui commence par une lettre");
        return 1;
    };
    let Some(d) = depot() else {
        println!("  ✗ je ne trouve pas le dépôt xerboxion-rt : lance-moi dedans, ou xb config depot <chemin>");
        return 1;
    };
    let dossier = d.join(format!("{genre}s")).join(&id);
    if dossier.exists() {
        println!("  ✗ {} existe déjà : {}", id, dossier.display());
        return 1;
    }
    let _ = std::fs::create_dir_all(&dossier);
    let ecrire = |n: &str, t: &str| { let f = dossier.join(n); if let Some(p) = f.parent() { let _ = std::fs::create_dir_all(p); } let _ = std::fs::write(f, t); };
    let code_ici: PathBuf;
    let mut tester = String::new();
    let mut flasher = String::new();
    match genre {
        "cubion" => {
            let n: u32 = term::demander("sa taille, en N × 16 mm (N ?)", "4").parse().unwrap_or(4).max(1);
            let faces = term::demander("ses faces (6, séparées par des virgules : vide, écran, capteur, bion, aimant, solaire, haut-parleur…)", "écran,capteur,bion,bion,aimant,aimant");
            let faces: Vec<String> = faces.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(6).collect();
            let j = serde_json::json!({ "id": id, "genre": "cubion", "n": n, "taille_mm": n * 16, "faces": faces, "bions": [], "cubionlink": "v0.2" });
            ecrire("cubion.json", &serde_json::to_string_pretty(&j).unwrap_or_default());
            ecrire("README.md", &format!("# Le cubion « {id} »\n\n{n} × 16 mm = {} mm de côté. Ses faces : {}.\n\n- `cubion.json` : sa description (la source).\n- La 3D : SolidCraft (`.sc`, puis `.step` et `.stl` à côté), les glyphes sur chaque face imprimée.\n- Ses bions : `xb new bion <nom>` ; son xerbot s'il bouge : `xb new xerbot <nom>`.\n", n * 16, faces.join(", ")));
            code_ici = dossier.join("cubion.json");
        }
        "plugion" => {
            let dispo: Vec<String> = std::fs::read_dir(d.join("cubions")).map(|l| l.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
            if !dispo.is_empty() {
                println!("    {}", term::pale(&format!("tes cubions : {}", dispo.join(", "))));
            }
            let c = term::demander("les cubions qu'il assemble (séparés par des virgules)", &dispo.iter().take(2).cloned().collect::<Vec<_>>().join(","));
            let cs: Vec<String> = c.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            let j = serde_json::json!({ "id": id, "genre": "plugion", "cubions": cs, "liens": [] });
            ecrire("plugion.json", &serde_json::to_string_pretty(&j).unwrap_or_default());
            ecrire("README.md", &format!("# Le plugion « {id} »\n\nCUBION + CUBION = PLUGION. Il assemble : {}.\n\n- `plugion.json` : les cubions et leurs liens (quelle face contre quelle face, le bus, l'énergie).\n", cs.join(", ")));
            code_ici = dossier.join("plugion.json");
        }
        _ => {
            // le xerbot : sa plateforme d'abord ; une ESP branchée est proposée d'elle-même
            let branchee = crate::cartes::lister()["ports"].as_array().map(|a| a.iter().any(|p| matches!(p["famille"].as_str().unwrap_or(""), "CH340" | "CH9102" | "CP210x" | "FTDI" | "Espressif"))).unwrap_or(false);
            let choix = match carte {
                Some(c) => c.to_lowercase(),
                None => {
                    println!("    {}", term::pale("plateformes : esp8266 (D1 mini, C++) · esp32 (C++) · esp32c3 (Rust, la carte des bions) · pi (Raspberry Pi, Rust) · avr (Arduino Uno/Nano)"));
                    if branchee { println!("    {}", term::pale("une ESP est branchée en USB")); }
                    term::demander("sa plateforme", if branchee { "esp8266" } else { "esp32c3" }).to_lowercase()
                }
            };
            let nom_xion = term::demander("son nom sur le réseau", &id);
            match choix.as_str() {
                "esp8266" | "d1" | "d1mini" => {
                    // le xion de l'ESP8266 comme base : il parle déjà CubionLink, le Wi-Fi par le port série, l'écran
                    ecrire("platformio.ini", include_str!("../../xion-esp8266/platformio.ini"));
                    ecrire("src/main.cpp", include_str!("../../xion-esp8266/src/main.cpp"));
                    ecrire("src/pi_chiffres.h", include_str!("../../xion-esp8266/src/pi_chiffres.h"));
                    code_ici = dossier.join("src").join("main.cpp");
                    tester = format!("pio run   (dans {})", dossier.display());
                    flasher = format!("XION_NOM={nom_xion} pio run -t upload   (dans {}) ; ou xb xerbot flasher --nom {nom_xion}", dossier.display());
                }
                "esp32" | "avr" | "uno" | "nano" => {
                    let (env, board, plat) = if choix == "esp32" { ("esp32", "esp32dev", "espressif32") } else { ("uno", if choix == "nano" { "nanoatmega328" } else { "uno" }, "atmelavr") };
                    ecrire("platformio.ini", &format!("; le xerbot « {id} » ({choix})\n[env:{env}]\nplatform = {plat}\nboard = {board}\nframework = arduino\nmonitor_speed = 115200\n"));
                    ecrire("src/main.cpp", &format!("// le xerbot « {id} » : le contrat xerbot v1 (une ligne JSON par message, dans les deux sens)\n#include <Arduino.h>\n\nvoid setup() {{\n  Serial.begin(115200);\n}}\n\nvoid loop() {{\n  Serial.println(\"{{\\\"xerbot\\\":\\\"{nom_xion}\\\",\\\"t\\\":\" + String(millis()) + \"}}\");\n  delay(1000);\n}}\n"));
                    code_ici = dossier.join("src").join("main.cpp");
                    tester = format!("pio run   (dans {})", dossier.display());
                    flasher = format!("pio run -t upload   (dans {})", dossier.display());
                }
                "pi" | "raspberry" => {
                    ecrire("Cargo.toml", &format!("# une crate à elle (hors de l'espace de travail du dépôt)\n[workspace]\n\n[package]\nname = \"{id}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nserde_json = \"1\"\nrppal = {{ version = \"0.22\", optional = true }}\n\n[features]\n# pi : le vrai matériel (I2C, GPIO, PWM) ; sans : la simulation sur le PC\npi = [\"rppal\"]\n"));
                    ecrire("src/main.rs", &format!("//! Le xerboxbot « {id} » sur un Raspberry Pi : il dit bonjour en JSON ; le vrai matériel derrière --features pi.\nfn main() {{\n    println!(\"{{}}\", serde_json::json!({{ \"xerbot\": \"{nom_xion}\", \"plateforme\": \"pi\" }}));\n}}\n").replace("xerboxbot", "xerbot"));
                    code_ici = dossier.join("src").join("main.rs");
                    tester = format!("cargo run   (dans {}) : la simulation sur ce PC", dossier.display());
                    flasher = format!("cargo build --release --features pi --target aarch64-unknown-linux-gnu, puis copier sur le Pi (dans {})", dossier.display());
                }
                _ => {
                    // l'ESP32-C3 en Rust : le gabarit officiel d'esp-rs (esp-generate) fait la chaîne complète ; on prépare le dossier et la marche
                    ecrire("README.md", &format!("# Le xerbot « {id} » (ESP32-C3, Rust)\n\nLa carte des bions. Pour créer le projet (une fois) :\n\n```\ncargo install esp-generate espflash\nesp-generate --chip esp32c3 {id}\n```\n\nPuis `cargo run --release` flashe et ouvre le moniteur (espflash).\n"));
                    code_ici = dossier.join("README.md");
                    tester = "cargo build --release (après esp-generate)".into();
                    flasher = "cargo run --release (espflash : flashe et ouvre le moniteur)".into();
                }
            }
            ecrire("xerbot.json", &serde_json::to_string_pretty(&serde_json::json!({ "id": id, "genre": "xerbot", "plateforme": choix, "nom": nom_xion })).unwrap_or_default());
            // préparer le flash : PlatformIO compile tout de suite (il télécharge sa chaîne une fois, le flash d'après est immédiat)
            if dossier.join("platformio.ini").is_file() {
                if let Some(pio) = crate::xerbot::pio_public() {
                    let att = term::Attente::new("je prépare le flash (PlatformIO compile une première fois)…");
                    let ok = std::process::Command::new(pio).arg("run").current_dir(&dossier).env("XION_NOM", &nom_xion).output().map(|o| o.status.success()).unwrap_or(false);
                    drop(att);
                    println!("    {}", if ok { term::vert("✓ compilé : le flash est prêt") } else { "◌ la première compilation a échoué : pio run dans le dossier pour voir".to_string() });
                } else {
                    println!("    {}", term::pale("◌ PlatformIO n'est pas là : pip install platformio (ou l'extension de VS Code), puis pio run"));
                }
            }
        }
    }
    println!("  {} {genre} « {id} » créé", term::vert("✓"));
    println!("    {:<10} {}", term::pale("le dossier"), dossier.display());
    println!("    {:<10} {}", term::pale("code ici"), term::cyan(&code_ici.display().to_string()));
    if !tester.is_empty() { println!("    {:<10} {}", term::pale("tester"), tester); }
    if !flasher.is_empty() { println!("    {:<10} {}", term::pale("flasher"), flasher); }
    let sig = "rs-4";   // le matériel : rs-4
    println!("    {:<10} xb forge envoyer \"{sig} {genre} add {id}\"", term::pale("l'envoyer"));
    0
}

/// xb cmd : tes propres commandes réutilisables (« au lieu de les recréer à chaque fois »), gardées dans ta conf ; `xb <nom>` les lance.
/// Chacune est un pas vers une commande native : quand elle mûrit, elle devient une vraie commande de xb en Rust.
pub fn cmd(args: &[String]) -> i32 {
    let mut k = conf::lire();
    let mut m = k.get("commandes").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    match args {
        [] => {
            if m.is_empty() {
                println!("  ◌ aucune commande à toi : xb cmd add <nom> \"<la commande>\"");
            }
            for (n, v) in &m {
                println!("  ⌘ {:<20} {}", n, term::pale(v.as_str().unwrap_or("")));
            }
            0
        }
        [a, n, ligne] if a == "add" || a == "ajouter" => {
            m.insert(n.clone(), serde_json::Value::String(ligne.clone()));
            k.insert("commandes".into(), serde_json::Value::Object(m));
            let _ = conf::ecrire(&k);
            println!("  {} xb {n} → {ligne}", term::vert("✓"));
            0
        }
        [a, n] if a == "rm" || a == "retirer" => {
            let ok = m.remove(n).is_some();
            k.insert("commandes".into(), serde_json::Value::Object(m));
            let _ = conf::ecrire(&k);
            println!("  {}", if ok { format!("✓ {n} retirée") } else { format!("✗ pas de commande « {n} »") });
            i32::from(!ok)
        }
        _ => {
            println!("  xb cmd                         tes commandes");
            println!("  xb cmd add <nom> \"<commande>\"  en ajouter une (puis : xb <nom> [arguments])");
            println!("  xb cmd rm <nom>                la retirer");
            1
        }
    }
}

/// La commande à toi de ce nom (xb <nom>), lancée avec ses arguments ; None si elle n'existe pas.
pub fn lancer_cmd(nom: &str, reste: &[String]) -> Option<i32> {
    let ligne = conf::lire().get("commandes")?.get(nom)?.as_str()?.to_string();
    let complet = std::iter::once(ligne).chain(reste.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() })).collect::<Vec<_>>().join(" ");
    let st = if cfg!(windows) { Command::new("cmd").args(["/C", &complet]).status() } else { Command::new("sh").args(["-c", &complet]).status() };
    Some(st.map(|s| s.code().unwrap_or(1)).unwrap_or(1))
}

/// xb bions xos [<nom>] (07.12, RS-7 : « pour les bions, c'est plus jOS-je-sais-pas-quoi, maintenant c'est .xos ») : un bion voyage
/// en un fichier <nom>.xos (le format de xb xos : texte, une ligne par chose ; genre bion), dans <xerboxion>/bions/. Sans nom : tous.
pub fn bions_xos(nom: Option<&str>) -> i32 {
    let Some(d) = depot() else {
        println!("  ✗ je ne trouve pas le dépôt xerboxion-rt");
        return 1;
    };
    let src = d.join("dist").join("ploxions-natifs").join("src").join("bions");
    let mut fs: Vec<PathBuf> = std::fs::read_dir(&src).map(|l| l.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "rs").unwrap_or(false)).collect()).unwrap_or_default();
    fs.sort();
    if let Some(n) = nom {
        let m = n.replace('-', "_");
        fs.retain(|p| p.file_stem().map(|s| s == m.as_str()).unwrap_or(false));
        if fs.is_empty() {
            println!("  ✗ pas de bion « {n} » dans {}", src.display());
            return 1;
        }
    }
    let sortie = conf::home().join("bions");
    let _ = std::fs::create_dir_all(&sortie);
    for f in &fs {
        let module = f.file_stem().unwrap().to_string_lossy().to_string();
        let id = module.replace('_', "-");
        let b = std::fs::read(f).unwrap_or_default();
        // le rôle : la ligne « @bion <nom> : <rôle> | api: … » en tête du fichier
        let role = String::from_utf8_lossy(&b).lines().find(|l| l.contains("@bion")).map(|l| l.trim_start_matches("//!").trim().to_string()).unwrap_or_default();
        let t = format!(
            "xos.new {}\nxos.meta genre bion\nxos.meta format 2\nxos.meta bion {id}\nxos.meta role {}\nxos.meta langue rust\nxos.fichier {}.rs {} {} {}\nxos.fin 1\n",
            id.to_uppercase(), role.replace('\n', " "), crate::xos::coder(&module), b.len(), crate::xos::sha256(&b), crate::xos::b64(&b)
        );
        let x = sortie.join(format!("{id}.xos"));
        if std::fs::write(&x, t).is_ok() {
            println!("  {} {id}.xos  {}", term::vert("✓"), term::pale(&x.display().to_string()));
        }
    }
    println!("    {}", term::pale("le relire : xb xos lire <fichier> ; le recréer ailleurs : xb xos <fichier>"));
    0
}
