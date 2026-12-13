//! xb audit (07.12.2026) : ce que montre le ploxion rs-1. RS-7 : « je veux un ploxion admin rs-1, pck c'est moi le vrai rs-1, on va voir
//! à quel point notre système est secure et à quel point il est écrit en rust et tout ce qu'il reste à faire niveau core, pck le but
//! c'est d'avoir tout le xerboxion en rust ».
//!
//! Trois mesures, toujours les mêmes pour pouvoir comparer :
//!   · rust     : les lignes de chaque dépôt (fichiers suivis par git), par langage ; la part de Rust, dépôt par dépôt et en tout ;
//!   · securite : des contrôles qui se lisent sur la machine (secrets en clair dans le code, ports ouverts, swap, earlyoom, la garde de
//!                l'image, fail2ban, les droits du jeton Infomaniak, l'âge du state-bundle) ; chaque contrôle dit ok / à faire ;
//!   · core     : où en est la sortie de Laravel (ploxions dans Laravel contre dans le core, routes PHP, conteneurs Docker).
//! Lecture seule : rien n'est modifié. `--vers <fichier>` écrit le JSON (le ploxion rs-1 le lit) ; sinon un résumé lisible.

use crate::term;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn home() -> PathBuf {
    crate::conf::dossier_perso()
}

fn sortie(cmd: &str, args: &[&str]) -> Option<String> {
    // Windows : jamais les outils de Linux (sudo, ss, systemctl) ; un .exe qui tente « sudo » ressemble à un logiciel douteux pour Defender
    if cfg!(windows) && matches!(cmd, "sudo" | "ss" | "systemctl") {
        return None;
    }
    let o = Command::new(cmd).args(args).output().ok()?;
    if !o.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Le langage d'un fichier, par son nom (un .blade.php est du PHP, compté à part : c'est ce qui doit disparaître en premier).
fn langage(f: &str) -> Option<&'static str> {
    if f.ends_with(".blade.php") {
        return Some("Blade");
    }
    let ext = f.rsplit('.').next()?;
    Some(match ext {
        "rs" => "Rust",
        "php" => "PHP",
        "js" | "mjs" | "cjs" | "ts" | "jsx" | "tsx" => "JavaScript",
        "html" | "htm" | "css" => "HTML/CSS",
        "py" => "Python",
        "c" | "cpp" | "cc" | "h" | "hpp" | "ino" => "C/C++",
        "swift" | "kt" | "java" => "Mobile (Swift/Kotlin/Java)",
        "sh" | "bash" => "Shell",
        _ => return None,
    })
}

const IGNORE: [&str; 6] = ["/vendor/", "/node_modules/", "/target/", "/public/build/", "/.wayback-stage/", "/dist/out/"];

fn compter_depot(racine: &Path) -> Option<Value> {
    let liste = sortie("git", &["-C", racine.to_str()?, "ls-files", "-z"])?;
    let mut lignes: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut fichiers: BTreeMap<&'static str, u64> = BTreeMap::new();
    for f in liste.split('\0').filter(|f| !f.is_empty()) {
        let slash = format!("/{f}");
        if IGNORE.iter().any(|i| slash.contains(i)) {
            continue;
        }
        let Some(l) = langage(f) else { continue };
        let p = racine.join(f);
        // les gros fichiers générés (> 2 Mo) ne sont pas du code écrit
        if p.metadata().map(|m| m.len() > 2 << 20).unwrap_or(true) {
            continue;
        }
        let n = std::fs::read(&p).map(|b| b.iter().filter(|c| **c == b'\n').count() as u64).unwrap_or(0);
        *lignes.entry(l).or_default() += n;
        *fichiers.entry(l).or_default() += 1;
    }
    let total: u64 = lignes.values().sum();
    let rust = *lignes.get("Rust").unwrap_or(&0);
    Some(json!({
        "chemin": racine.display().to_string(),
        "lignes": lignes, "fichiers": fichiers, "total": total,
        "part_rust": if total > 0 { (rust as f64 / total as f64 * 1000.0).round() / 10.0 } else { 0.0 },
    }))
}

fn mesurer_rust() -> Value {
    let h = home();
    let depots = [
        ("labo (Laravel)", h.join("labo/my_website2")),
        ("xerboxion-rt (le core)", h.join("xerboxion-rt")),
        ("xerboxion-core (bare-metal)", h.join("xerboxion-core")),
        ("ploxi0n (iOS + bions)", h.join("ploxi0n")),
    ];
    let mut out = serde_json::Map::new();
    let mut tout: BTreeMap<String, u64> = BTreeMap::new();
    for (nom, p) in depots {
        if let Some(v) = compter_depot(&p) {
            if let Some(Value::Object(l)) = v.get("lignes") {
                for (k, n) in l {
                    *tout.entry(k.clone()).or_default() += n.as_u64().unwrap_or(0);
                }
            }
            out.insert(nom.to_string(), v);
        }
    }
    let total: u64 = tout.values().sum();
    let rust = *tout.get("Rust").unwrap_or(&0);
    json!({ "depots": out, "tout": tout, "total": total, "part_rust": if total > 0 { (rust as f64 / total as f64 * 1000.0).round() / 10.0 } else { 0.0 } })
}

fn controle(nom: &str, ok: Option<bool>, detail: String, gravite: &str) -> Value {
    // ok : Some(true) bon, Some(false) à faire, None impossible à vérifier ici
    json!({ "nom": nom, "ok": ok, "detail": detail, "gravite": gravite })
}

fn actif(unite: &str, user: bool) -> Option<bool> {
    let mut a = vec![];
    if user {
        a.push("--user");
    }
    if cfg!(windows) {
        return None;
    }
    a.extend(["is-active", unite]);
    let o = Command::new("systemctl").args(&a).output().ok()?;
    // sans systemd (WSL sans systemd, un conteneur) : rien sur la sortie standard → impossible à vérifier, pas « inactif »
    let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
    if t.is_empty() { None } else { Some(t == "active") }
}

/// Les motifs de secrets reconnaissables (jamais la valeur dans le rapport : seulement le fichier).
fn secret_dans(ligne: &str) -> Option<&'static str> {
    let motifs: [(&str, &str); 7] = [
        ("fablab-", "jeton du store du core"),
        ("sk_live_", "clé Stripe"),
        ("ghp_", "jeton GitHub"),
        ("github_pat_", "jeton GitHub"),
        ("glpat-", "jeton GitLab"),
        ("AKIA", "clé AWS"),
        ("-----BEGIN PRIVATE KEY", "clé privée"),
    ];
    for (m, quoi) in motifs {
        if let Some(i) = ligne.find(m) {
            // une vraie clé privée commence la ligne (pas un texte qui en parle, ex. une validation)
            if m.starts_with("-----") {
                if ligne.trim_start().trim_start_matches(['"', '\'']).starts_with(m) {
                    return Some(quoi);
                }
                continue;
            }
            let suite: String = ligne[i + m.len()..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            // une clé AWS : AKIA + exactement 16 majuscules ou chiffres (sinon c'est du base64 qui commence par hasard ainsi)
            let ok = if m == "AKIA" { suite.len() == 16 && suite.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) } else { suite.len() >= 12 };
            if ok {
                return Some(quoi);
            }
        }
    }
    None
}

fn secrets_en_clair() -> Vec<String> {
    let h = home();
    let mut trouves = vec![];
    for depot in ["labo/my_website2", "xerboxion-rt", "ploxi0n", "xerboxion-core"] {
        let r = h.join(depot);
        let Some(liste) = sortie("git", &["-C", r.to_str().unwrap_or("."), "ls-files", "-z"]) else { continue };
        for f in liste.split('\0').filter(|f| !f.is_empty()) {
            let slash = format!("/{f}");
            if IGNORE.iter().any(|i| slash.contains(i)) || f.ends_with(".md") || f.ends_with(".lock") {
                continue;
            }
            let p = r.join(f);
            if p.metadata().map(|m| m.len() > 1 << 20).unwrap_or(true) {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(&p) else { continue };
            if let Some(quoi) = t.lines().find_map(secret_dans) {
                trouves.push(format!("{depot}/{f} ({quoi})"));
            }
        }
    }
    trouves
}

fn ports_publics() -> Option<Vec<String>> {
    let t = sortie("ss", &["-tlnH"])?;
    let mut v: Vec<String> = t
        .lines()
        .filter_map(|l| l.split_whitespace().nth(3).map(|s| s.to_string()))
        .filter(|a| a.starts_with("0.0.0.0:") || a.starts_with("*:") || a.starts_with("[::]:"))
        .map(|a| a.rsplit(':').next().unwrap_or("").to_string())
        .collect();
    v.sort_by_key(|p| p.parse::<u32>().unwrap_or(0));
    v.dedup();
    Some(v)
}

/// Les ports que DOCKER-USER jette depuis Internet (règles « --ctorigdstport N … -j DROP »), si on peut lire le pare-feu.
fn ports_bloques() -> Vec<String> {
    let Some(t) = sortie("sudo", &["-n", "iptables", "-S", "DOCKER-USER"]) else { return vec![] };
    let mut v: Vec<String> = t
        .lines()
        .filter(|l| l.contains("-j DROP"))
        .filter_map(|l| l.split("--ctorigdstport ").nth(1).and_then(|r| r.split_whitespace().next()).map(|s| s.to_string()))
        .collect();
    v.sort_by_key(|p| p.parse::<u32>().unwrap_or(0));
    v.dedup();
    v
}

fn mesurer_securite() -> Value {
    let mut c = vec![];
    let s = secrets_en_clair();
    c.push(controle(
        "Aucun secret en clair dans le code",
        Some(s.is_empty()),
        if s.is_empty() { "aucun motif de secret dans les fichiers suivis par git".into() } else { format!("{} fichier(s) : {}", s.len(), s.join(" · ")) },
        "haute",
    ));
    // (07.12, RS-7 : xb audit sous Windows montrait des « ? ») : les ports, le swap, earlyoom et fail2ban sont des contrôles de serveur
    // Linux ; sous Windows, ils ne concernent pas cette machine
    if !cfg!(windows) {
        let attendus = ["22", "80", "443", "25", "2222", "22000"]; // 22000 = Syncthing, ouvert exprès (la synchro)
        let p = ports_publics().unwrap_or_default();
        let mesurable = !p.is_empty();
        // un port publié par Docker mais bloqué dans DOCKER-USER (xb-ports-fermes.sh) n'est pas ouvert sur Internet
        let bloques = ports_bloques();
        let en_trop: Vec<&String> = p.iter().filter(|x| !attendus.contains(&x.as_str()) && !bloques.contains(*x)).collect();
        c.push(controle(
            "Seuls les ports prévus écoutent sur Internet",
            if mesurable { Some(en_trop.is_empty()) } else { None },
            format!("à l'écoute : {} ; bloqués par le pare-feu (DOCKER-USER) : {} ; ouverts en plus des prévus (22, 80, 443, 25, 2222, 22000 Syncthing) : {}", p.join(", "), if bloques.is_empty() { "aucun".to_string() } else { bloques.join(", ") }, if en_trop.is_empty() { "aucun".into() } else { en_trop.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ") }),
            "haute",
        ));
        let swap = std::fs::read_to_string("/proc/swaps").map(|t| t.lines().count() > 1).ok();
        c.push(controle("Swap actif (anti-gel)", swap, "/proc/swaps".into(), "moyenne"));
        c.push(controle("earlyoom actif (anti-gel)", actif("earlyoom", false), "tue le plus gros avant que la machine gèle".into(), "moyenne"));
        c.push(controle("fail2ban actif", actif("fail2ban", false), "bloque les essais de mots de passe SSH".into(), "moyenne"));
    }
    // la garde de l'image n'existe que là où tourne le labo (le VPS) ; ailleurs, le contrôle ne s'applique pas
    let labo_ici = home().join("labo/my_website2/ops/garde-image.sh").is_file();
    if labo_ici { c.push(controle("La garde de l'image tourne", actif("xerboxion-garde-image.timer", true), "l'image du labo jamais en retard sur le code (incident du 06.12)".into(), "moyenne")); }
    if !labo_ici {
        // ni le labo, ni le jeton DNS, ni la sauvegarde signée sur cette machine : ces trois contrôles ne la concernent pas
        return finir(c);
    }
    let jeton = home().join(".config/infomaniak/jeton");
    #[cfg(unix)]
    let droits = std::fs::metadata(&jeton).ok().map(|m| {
        use std::os::unix::fs::PermissionsExt;
        m.permissions().mode() & 0o077 == 0
    });
    #[cfg(not(unix))]
    let droits: Option<bool> = { let _ = &jeton; None }; // Windows : pas de mode Unix, le contrôle ne se lit pas ici
    c.push(controle("Le jeton Infomaniak n'est lisible que par toi", droits, "~/.config/infomaniak/jeton en 600".into(), "haute"));
    let bundle = home().join("fleet/state-out/state-bundle.tar.gz.gpg");
    let age_h = std::fs::metadata(&bundle).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() / 3600);
    c.push(controle(
        "La sauvegarde signée (state-bundle) a moins de 26 h",
        age_h.map(|h| h < 26),
        age_h.map(|h| format!("{h} h")).unwrap_or_else(|| "introuvable".into()),
        "moyenne",
    ));
    finir(c)
}

fn finir(mut c: Vec<Value>) -> Value {
    // ce qui se sait mais ne se mesure pas encore : la liste vivante, tenue à la main (sécurité connue, pas encore corrigée)
    let connus = [
        ("POST /load du core sans garde propre", "il compte sur l'écoute en loopback ; à signer avant d'ouvrir le hotplug au réseau"),
        ("Seuls le coffre et bother sont chiffrés de bout en bout", "les données des autres doivent devenir invisibles (réplication chiffrée)"),
        ("La connexion dépend du labo (IdP en PHP)", "l'auth en Rust dans le core : étape 2 de la sortie de Laravel"),
    ];
    for (n, d) in connus {
        c.push(controle(n, None, d.into(), "connu")); // le système, pas cette machine : hors de la note
    }
    let faits = c.iter().filter(|x| x["ok"] == json!(true)).count();
    let mesurables = c.iter().filter(|x| !x["ok"].is_null() && x["gravite"] != json!("connu")).count();
    json!({ "controles": c, "ok": faits, "sur": mesurables })
}

fn mesurer_core() -> Value {
    let h = home();
    let compter = |dir: PathBuf, f: &dyn Fn(&str) -> bool| -> u64 {
        std::fs::read_dir(dir).map(|r| r.filter_map(|e| e.ok()).filter(|e| f(&e.file_name().to_string_lossy())).count() as u64).unwrap_or(0)
    };
    let laravel = std::fs::read_dir(h.join("labo/my_website2/resources/views/ploxions"))
        .map(|r| r.filter_map(|e| e.ok()).filter(|e| e.path().join("app.blade.php").is_file()).count() as u64)
        .unwrap_or(0);
    let core_web = compter(h.join("xerboxion-rt"), &|n| n.starts_with("web-"));
    let core_wasm = compter(PathBuf::from("/opt/xion/ploxions"), &|n| n.ends_with(".wasm"));
    let routes = std::fs::read_to_string(h.join("labo/my_website2/routes/web.php")).map(|t| t.matches("Route::").count() as u64).unwrap_or(0);
    let conteneurs = sortie("sudo", &["-n", "docker", "ps", "-q"]).map(|t| t.lines().count() as u64);
    let part = if laravel + core_web > 0 { (core_web as f64 / (laravel + core_web) as f64 * 1000.0).round() / 10.0 } else { 0.0 };
    let etapes = [
        ("Gel de Laravel : plus aucun ploxion neuf en PHP", "fait"),
        ("xb en Rust (init, qr, glyphes, mode, dossier, xos, benchmark, audit)", "en cours"),
        ("Le core sur n1 : binaire + releases/<sha>, sans Docker", "en cours"),
        ("Le xerminal comme page d'accueil (24 Ko)", "à faire"),
        ("Hotplug signé : xb plug / unplug", "à faire"),
        ("La connexion (sessions, passkeys) en Rust", "à faire"),
        ("coord en Rust", "à faire"),
        ("Les ploxions sans serveur, par lots", "à faire"),
        ("Les ploxions avec données (base)", "à faire"),
        ("Laravel et Docker éteints", "à faire"),
        ("CubionLink (crates clp + coeur, no_std) et le pilote nina", "à faire"),
        ("Le xerbot et les bions embarqués en Rust (fini le C/C++)", "à faire"),
    ];
    json!({
        "ploxions_laravel": laravel, "ploxions_core_web": core_web, "ploxions_core_wasm": core_wasm, "part_core": part,
        "routes_php": routes, "conteneurs_docker": conteneurs,
        "etapes": etapes.iter().map(|(n, s)| json!({ "nom": n, "statut": s })).collect::<Vec<_>>(),
    })
}

pub fn lancer(vers: Option<String>, json_out: bool) -> i32 {
    let r = json!({ "t": crate::conf::maintenant(), "xb": crate::VERSION, "rust": mesurer_rust(), "securite": mesurer_securite(), "core": mesurer_core() });
    if let Some(f) = vers {
        let p = PathBuf::from(&f);
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = p.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(&r).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &p)).is_err() {
            crate::sortie::stop(&format!("{f} : écriture impossible"));
        }
        if !json_out {
            println!("{}", term::pale(&format!("  écrit dans {f}")));
        }
    }
    if json_out {
        println!("{r}");
        return 0;
    }
    println!();
    if r["rust"]["total"].as_u64().unwrap_or(0) == 0 {
        println!("  {} {}", term::cyan("◆ rust"), term::pale("aucun dépôt du xerboxion sur cette machine (mesuré là où vit le code : le labo, ton PC)"));
    } else {
        println!("  {} {:.1} % du code est en Rust", term::cyan("◆ rust"), r["rust"]["part_rust"].as_f64().unwrap_or(0.0));
    }
    if let Some(Value::Object(d)) = r["rust"].get("depots") {
        for (n, v) in d {
            println!("    {:<30}{:>6.1} %  {}", n, v["part_rust"].as_f64().unwrap_or(0.0), term::pale(&format!("({} lignes)", v["total"])));
        }
    }
    let s = &r["securite"];
    println!();
    println!("  {} {}/{} contrôles bons sur cette machine  {}", term::cyan("⚿ sécurité"), s["ok"], s["sur"], term::pale("(◇ = le système entier, pas cette machine)"));
    if let Some(Value::Array(c)) = s.get("controles") {
        for x in c {
            let g = if x["gravite"] == json!("connu") {
                term::jaune("◇")
            } else {
                match x["ok"].as_bool() {
                    Some(true) => term::vert("✓"),
                    Some(false) => term::rouge("✗"),
                    None => term::jaune("?"),
                }
            };
            println!("    {} {}  {}", g, x["nom"].as_str().unwrap_or(""), term::pale(x["detail"].as_str().unwrap_or("")));
        }
    }
    let c = &r["core"];
    println!();
    if c["ploxions_laravel"].as_u64().unwrap_or(0) == 0 && c["ploxions_core_web"].as_u64().unwrap_or(0) == 0 {
        println!("  {} {}", term::cyan("▣ core"), term::pale("ni le labo ni le core ici : l'avancement se lit là où ils vivent (xb audit sur le labo)"));
        println!();
        return 0;
    }
    println!(
        "  {} {} ploxions dans le core, {} dans Laravel ({} %) · {} routes PHP · {} conteneurs Docker",
        term::cyan("▣ core"),
        c["ploxions_core_web"],
        c["ploxions_laravel"],
        c["part_core"],
        c["routes_php"],
        c["conteneurs_docker"]
    );
    println!();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langages() {
        assert_eq!(langage("a/b/app.blade.php"), Some("Blade"));
        assert_eq!(langage("src/main.rs"), Some("Rust"));
        assert_eq!(langage("x.mjs"), Some("JavaScript"));
        assert_eq!(langage("README.md"), None);
    }

    #[test]
    fn secrets_reconnus_sans_faux_positif() {
        assert_eq!(secret_dans(&format!("const T = 'fablab-{}';", "0123456789abcdef")), Some("jeton du store du core"));
        assert_eq!(secret_dans("le mot fablab-x dans une phrase"), None);
        assert_eq!(secret_dans("ghp_abc"), None);
        assert_eq!(secret_dans("-----BEGIN PRIVATE KEY-----"), Some("clé privée"));
        assert_eq!(secret_dans("if (! str_contains($p8, 'BEGIN PRIVATE KEY') || x) { '(il commence par -----BEGIN PRIVATE KEY-----)'"), None);
        assert_eq!(secret_dans(&format!("AKIA{}", "IOSFODNN7EXAMPLE")), Some("clé AWS"));
        assert_eq!(secret_dans("data:AKIAUQiIabcdefghijklmnop"), None);
    }
}
