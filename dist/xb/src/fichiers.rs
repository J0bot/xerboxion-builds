//! ◇ xb fs · xb verifier · xb envoyer (12.12.2026), en Rust. RS-7 (#5330) : « que toutes les commandes marchent direct sans devoir tout
//! installer ». Le même que le xb JS (cmdFs et FS_INTERDIT, cmdVerifier, cmdEnvoyer, verifier, afficherChecks) : les mêmes routes du labo
//! (POST /atelier/draft/<id>, POST /atelier/tsoin/<id>), la même conf (url, jeton), le même atelier (<xerboxion>/atelier/<id>/app.blade.php),
//! sans Node :
//!   xb fs liste [chemin]                          le dossier de cet appareil, en lecture, en une ligne JSON (pour le panneau du labo)
//!   xb fs lire <fichier>                          le fichier (256 Ko au plus), en une ligne JSON
//!   xb verifier [id|chemin] [--json]              les checks d'un ploxion, hors ligne (aussi : xb vérifier)
//!   xb envoyer <id> "pourquoi" [--force] [--json] les checks, le brouillon poussé, puis le tsoin dans la file de l'atelier
//! Ce qui demandait Node : la compilation du JS (vm.Script) devient ici une vérification d'équilibre (parenthèses, crochets, accolades,
//! chaînes, gabarits, commentaires, expressions régulières) ; la compilation complète, l'atelier la refait de son côté.
//! Jamais tes secrets par xb fs : ~/.ssh, ~/.gnupg, l'état de xb (<xerboxion>/etat : le jeton, les clés du xion), les .env, les clés
//! (.key .pem .p12 .pfx), les mots de passe du système ; un lien symbolique vers eux non plus. Le jeton ne s'affiche jamais.
use crate::{conf, connexion, sortie, term};
use serde_json::{json, Map, Value};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX: usize = 524288;
const LIRE_MAX: u64 = 262144;
const LISTE_MAX: usize = 500;

// ---------------------------------------------------------------- les petits outils

fn ko(n: usize) -> String {
    if n < 1024 { format!("{n} o") } else { format!("{:.1} Ko", n as f64 / 1024.0) }
}

/// un drapeau de la ligne de commande (main ne passe que les mots) : --force, --force=…
fn drapeau(nom: &str) -> bool {
    let long = format!("--{nom}");
    let egal = format!("{long}=");
    std::env::args().skip(1).any(|a| a == long || a.starts_with(egal.as_str()))
}

/// --note=texte, ou --note texte
fn note_option() -> Option<String> {
    let egal = "--note=";
    if let Some(v) = std::env::args().skip(1).find_map(|a| a.strip_prefix(egal).map(|s| s.to_string())) {
        return Some(v).filter(|s| !s.trim().is_empty());
    }
    let v: Vec<String> = std::env::args().skip(1).collect();
    let i = v.iter().position(|a| a == "--note")?;
    v.get(i + 1).filter(|s| !s.starts_with("--")).cloned()
}

/// le chemin sans . ni .. (comme path.resolve, sans suivre les liens)
fn normaliser(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => out.push(c.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(x) => out.push(x),
        }
    }
    out
}

fn absolu(p: &Path) -> PathBuf {
    if p.is_absolute() { normaliser(p) } else { normaliser(&std::env::current_dir().unwrap_or_default().join(p)) }
}

/// le code d'une erreur du système, comme Node le dit (ENOENT, EACCES…)
fn code_err(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "ENOENT".into(),
        std::io::ErrorKind::PermissionDenied => "EACCES".into(),
        k => match (cfg!(unix), e.raw_os_error()) {
            (true, Some(1)) => "EPERM".into(),
            (true, Some(20)) => "ENOTDIR".into(),
            (true, Some(21)) => "EISDIR".into(),
            _ => format!("{k:?}"),
        },
    }
}

// ---------------------------------------------------------------- xb fs (en lecture, une ligne JSON)

/// FS_INTERDIT du xb JS, plus ce que le xb Rust garde depuis (l'état entier : les clés du xion, du makelab, de GPG).
fn interdit(p: &Path) -> bool {
    let bas = |s: String| if cfg!(windows) { s.to_lowercase() } else { s };
    let s = bas(p.to_string_lossy().replace('\\', "/"));
    let etat = bas(normaliser(&absolu(&conf::home().join("etat"))).to_string_lossy().replace('\\', "/"));
    let dossier = |nom: &str| s.contains(format!("/{nom}/").as_str()) || s.ends_with(format!("/{nom}").as_str());
    dossier(".ssh")
        || dossier(".gnupg")
        || s.ends_with("xerboxion/etat/xb.json")
        || s.starts_with(format!("{}/", etat.trim_end_matches('/')).as_str())
        || ["/etc/shadow", "/etc/gshadow", "/etc/sudoers", "/etc/wireguard"].iter().any(|x| s.contains(*x))
        || s.ends_with("/xerboxion-premier.env")
        || s.contains(".env.")
        || s.ends_with(".env")
        || [".key", ".pem", ".p12", ".pfx", "/.git-credentials", "/.netrc"].iter().any(|x| s.ends_with(*x))
}

fn fs_chemin(c0: Option<&str>) -> PathBuf {
    let h = conf::dossier_perso();
    let brut = c0.filter(|s| !s.is_empty()).unwrap_or("~");
    let p = if brut == "~" {
        h.clone()
    } else if let Some(r) = brut.strip_prefix("~/").or_else(|| brut.strip_prefix("~\\")) {
        h.join(r)
    } else {
        PathBuf::from(brut)
    };
    // relatif : depuis ton dossier perso (comme path.resolve(homedir, …) du xb JS)
    let p = normaliser(&if p.is_absolute() { p } else { h.join(p) });
    let prive = "ce chemin reste privé (clés, jetons, mots de passe)";
    if interdit(&p) {
        sortie::stop(prive);
    }
    // et là où il mène vraiment (un lien symbolique vers ~/.ssh reste privé)
    if let Ok(vrai) = std::fs::canonicalize(&p) {
        if interdit(&vrai) {
            sortie::stop(prive);
        }
    }
    p
}

fn ms(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| (d.as_secs_f64() * 1000.0).round() as i64).unwrap_or(0)
}

fn cmd_fs(args: &[String]) -> i32 {
    let quoi = args.first().map(|s| s.as_str()).unwrap_or("");
    let c = fs_chemin(args.get(1).map(|s| s.as_str()));
    match quoi {
        "liste" => {
            let rd = match std::fs::read_dir(&c) {
                Ok(r) => r,
                Err(e) => sortie::stop(&format!("{} : {}", c.display(), code_err(&e))),
            };
            let mut total = 0usize;
            let mut l: Vec<(bool, String, u64, i64)> = Vec::new();
            for e in rd {
                total += 1;
                if l.len() >= LISTE_MAX {
                    continue;
                }
                let Ok(e) = e else { continue };
                let nom = e.file_name().to_string_lossy().to_string();
                let dossier = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let (taille, maj) = match std::fs::metadata(e.path()) {
                    Ok(m) => (m.len(), ms(&m)),
                    Err(_) => (0, 0),
                };
                l.push((dossier, nom, taille, maj));
            }
            l.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())).then_with(|| a.1.cmp(&b.1)));
            let items: Vec<Value> = l.into_iter().map(|(dossier, nom, taille, maj)| json!({ "nom": nom, "dossier": dossier, "taille": taille, "maj": maj })).collect();
            println!("{}", json!({ "fs": { "chemin": c.to_string_lossy(), "items": items, "plus": total > LISTE_MAX } }));
            0
        }
        "lire" => {
            let st = match std::fs::metadata(&c) {
                Ok(m) => m,
                Err(e) => sortie::stop(&format!("{} : {}", c.display(), code_err(&e))),
            };
            if st.is_dir() {
                sortie::stop(&format!("{} est un dossier : xb fs liste", c.display()));
            }
            let mut b: Vec<u8> = Vec::new();
            let lu = std::fs::File::open(&c).and_then(|f| f.take(st.len().min(LIRE_MAX)).read_to_end(&mut b));
            if let Err(e) = lu {
                sortie::stop(&format!("{} : {}", c.display(), code_err(&e)));
            }
            let binaire = b.contains(&0);
            let texte = if binaire { String::new() } else { String::from_utf8_lossy(&b).into_owned() };
            let coupe = st.len() > b.len() as u64;
            println!("{}", json!({ "fs": { "chemin": c.to_string_lossy(), "taille": st.len(), "binaire": binaire, "texte": texte, "coupe": coupe } }));
            0
        }
        _ => sortie::stop("xb fs liste [chemin] · xb fs lire <fichier>"),
    }
}

// ---------------------------------------------------------------- l'atelier : les ploxions de <xerboxion>/atelier

fn fichier_de(id: &str) -> PathBuf {
    conf::home().join("atelier").join(id).join("app.blade.php")
}

/// kebab-case strict : [a-z0-9][a-z0-9-]{1,39}
fn id_valide(id: &str) -> bool {
    let b = id.as_bytes();
    (2..=40).contains(&b.len()) && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit()) && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

fn id_ok(id: Option<&str>) -> String {
    let Some(id) = id.filter(|s| !s.is_empty()) else { sortie::stop("il manque l'id du ploxion (kebab-case : minuscules, chiffres, tirets)") };
    let id = id.trim().to_lowercase();
    if !id_valide(&id) {
        sortie::stop(&format!("id « {id} » : kebab-case strict, [a-z0-9-], 2 à 40 caractères"));
    }
    id
}

/// « xb verifier » dans le dossier d'un ploxion, ou un chemin de fichier (la tâche VS Code passe ${file}), ou l'id
fn id_depuis_arg(arg: Option<&str>) -> String {
    let Some(a) = arg.filter(|s| !s.is_empty()) else {
        if let Ok(ici) = std::env::current_dir() {
            if let Some(b) = ici.file_name().and_then(|n| n.to_str()) {
                if id_valide(b) && ici.join("app.blade.php").exists() {
                    return b.to_string();
                }
            }
        }
        return id_ok(None);
    };
    if a.contains('/') || a.contains('\\') {
        let p = absolu(Path::new(a));
        let d = if p.is_dir() { p.clone() } else { p.parent().map(Path::to_path_buf).unwrap_or_default() };
        let nom = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        return id_ok(Some(&nom));
    }
    id_ok(Some(a))
}

fn lire_texte(f: &Path) -> Option<String> {
    let b = std::fs::read(f).ok()?;
    let t = String::from_utf8_lossy(&b).into_owned();
    Some(if t.starts_with('\u{feff}') { t['\u{feff}'.len_utf8()..].to_string() } else { t })
}

fn lire_source(id: &str) -> String {
    let f = fichier_de(id);
    if !f.exists() {
        sortie::stop(&format!("pas de {} : xb nouveau {id} ou xb prendre {id}", f.display()));
    }
    lire_texte(&f).unwrap_or_else(|| sortie::stop(&format!("{} : illisible", f.display())))
}

// ---------------------------------------------------------------- vérifier (le verify-lite de l'atelier, en local)

struct Check {
    niveau: &'static str,
    ok: bool,
    label: String,
    aide: String,
}

fn ck(out: &mut Vec<Check>, niveau: &'static str, ok: bool, label: impl Into<String>, aide: impl Into<String>) {
    out.push(Check { niveau, ok, label: label.into(), aide: if ok { String::new() } else { aide.into() } });
}

/// « mot » suivi (après des blancs) d'un des caractères donnés ; borne_avant : comme \b devant (pas une lettre, un chiffre, un _)
fn mot_puis(src: &str, mot: &str, apres: &[char], borne_avant: bool) -> bool {
    let mot_car = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut i = 0;
    while let Some(p) = src[i..].find(mot) {
        let debut = i + p;
        let fin = debut + mot.len();
        i = fin;
        if borne_avant && src[..debut].chars().next_back().map(mot_car).unwrap_or(false) {
            continue;
        }
        if src[fin..].trim_start().chars().next().map(|c| apres.contains(&c)).unwrap_or(false) {
            return true;
        }
    }
    false
}

fn borne_apres(s: &str, i: usize) -> bool {
    s[i..].chars().next().map(|c| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(true)
}

/// les <script\b (bas = la source en minuscules ASCII : mêmes positions)
fn compter_script(bas: &str) -> usize {
    let mut n = 0;
    let mut i = 0;
    while let Some(p) = bas[i..].find("<script") {
        let apres = i + p + 7;
        if borne_apres(bas, apres) {
            n += 1;
        }
        i = apres;
    }
    n
}

/// le contenu de chaque <script …>…</script>
fn blocs(src: &str) -> Vec<&str> {
    let bas = src.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = bas[i..].find("<script") {
        let apres = i + p + 7;
        if !borne_apres(&bas, apres) {
            i = apres;
            continue;
        }
        let Some(g) = bas[apres..].find('>') else { break };
        let contenu = apres + g + 1;
        let Some(f) = bas[contenu..].find("</script>") else { break };
        out.push(&src[contenu..contenu + f]);
        i = contenu + f + 9;
    }
    out
}

fn fin_json(s: &str) -> Option<usize> {
    let mut prof = 0i32;
    for (k, ch) in s.char_indices() {
        match ch {
            '(' => {
                prof += 1;
                if prof > 2 {
                    return None;
                }
            }
            ')' => {
                prof -= 1;
                if prof == 0 {
                    return Some(k + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Blade → du JS neutre : {{-- --}} retirés, {{ }} {!! !!} @json(…) → null, les lignes @directive vidées (les numéros de ligne restent)
fn neutraliser(js: &str) -> String {
    let mut s = String::with_capacity(js.len());
    let mut reste = js;
    while let Some(p) = reste.find("{{--") {
        match reste[p + 4..].find("--}}") {
            Some(q) => {
                s.push_str(&reste[..p]);
                reste = &reste[p + 4 + q + 4..];
            }
            None => break,
        }
    }
    s.push_str(reste);
    let mut t = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let r = &s[i..];
        if r.starts_with("{!!") {
            if let Some(q) = r[3..].find("!!}") {
                t.push_str("null");
                i += 3 + q + 3;
                continue;
            }
        }
        if r.starts_with("{{") {
            if let Some(q) = r[2..].find("}}") {
                t.push_str("null");
                i += 2 + q + 2;
                continue;
            }
        }
        let ch = r.chars().next().unwrap_or(' ');
        t.push(ch);
        i += ch.len_utf8();
    }
    let mut u = String::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        let r = &t[i..];
        if r.starts_with("@json(") {
            if let Some(fin) = fin_json(&r[5..]) {
                u.push_str("null");
                i += 5 + fin;
                continue;
            }
        }
        let ch = r.chars().next().unwrap_or(' ');
        u.push(ch);
        i += ch.len_utf8();
    }
    u.split('\n')
        .map(|l| {
            let mut c = l.trim_start().chars();
            if c.next() == Some('@') && c.next().map(|x| x.is_ascii_alphanumeric() || x == '_').unwrap_or(false) { "" } else { l }
        })
        .collect::<Vec<&str>>()
        .join("\n")
}

#[derive(Clone, Copy, PartialEq)]
enum Ouvre {
    Paren,
    Crochet,
    Accolade,
    Gabarit,
}

const MOTS_AVANT_REGEX: [&str; 14] = ["return", "typeof", "instanceof", "in", "of", "new", "delete", "void", "throw", "case", "do", "else", "yield", "await"];

/// le texte d'un gabarit `…` depuis i : (après la fin, false) à la ` fermante, (après le ${, true) à un ${ ; None : jamais fermé
fn gabarit(c: &[char], mut i: usize) -> Option<(usize, bool)> {
    while i < c.len() {
        match c[i] {
            '\\' => i += 2,
            '`' => return Some((i + 1, false)),
            '$' if c.get(i + 1) == Some(&'{') => return Some((i + 2, true)),
            _ => i += 1,
        }
    }
    None
}

/// Le JS s'équilibre-t-il ? (à la place de vm.Script du xb JS, sans Node) Err : ce qui ne va pas, avec sa ligne.
fn equilibre(js: &str) -> Result<(), String> {
    let c: Vec<char> = js.chars().collect();
    let n = c.len();
    let ligne = |i: usize| c[..i.min(n)].iter().filter(|&&x| x == '\n').count() + 1;
    let nom = |o: Ouvre| match o {
        Ouvre::Paren => "(",
        Ouvre::Crochet => "[",
        Ouvre::Accolade => "{",
        Ouvre::Gabarit => "${",
    };
    let mut pile: Vec<(Ouvre, usize)> = Vec::new();
    let mut regex_ok = true;
    let mut i = 0;
    while i < n {
        let x = c[i];
        if x.is_whitespace() {
            i += 1;
            continue;
        }
        match x {
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < n && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                let debut = i;
                i += 2;
                loop {
                    if i + 1 >= n {
                        return Err(format!("un commentaire /* jamais fermé (ligne {})", ligne(debut)));
                    }
                    if c[i] == '*' && c[i + 1] == '/' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
            }
            '/' if regex_ok => {
                let debut = i;
                i += 1;
                let mut classe = false;
                loop {
                    if i >= n || c[i] == '\n' {
                        return Err(format!("une expression /régulière/ jamais fermée (ligne {})", ligne(debut)));
                    }
                    match c[i] {
                        '\\' => i += 1,
                        '[' => classe = true,
                        ']' => classe = false,
                        '/' if !classe => break,
                        _ => {}
                    }
                    i += 1;
                }
                i += 1;
                regex_ok = false;
            }
            '/' => {
                i += 1;
                regex_ok = true;
            }
            '\'' | '"' => {
                let debut = i;
                i += 1;
                loop {
                    if i >= n || c[i] == '\n' {
                        return Err(format!("une chaîne {x}…{x} jamais fermée (ligne {})", ligne(debut)));
                    }
                    if c[i] == '\\' {
                        i += if c.get(i + 1) == Some(&'\r') && c.get(i + 2) == Some(&'\n') { 3 } else { 2 };
                        continue;
                    }
                    if c[i] == x {
                        break;
                    }
                    i += 1;
                }
                i += 1;
                regex_ok = false;
            }
            '`' => match gabarit(&c, i + 1) {
                Some((j, false)) => {
                    i = j;
                    regex_ok = false;
                }
                Some((j, true)) => {
                    pile.push((Ouvre::Gabarit, i));
                    i = j;
                    regex_ok = true;
                }
                None => return Err(format!("un gabarit `…` jamais fermé (ligne {})", ligne(i))),
            },
            '(' | '[' | '{' => {
                let o = match x {
                    '(' => Ouvre::Paren,
                    '[' => Ouvre::Crochet,
                    _ => Ouvre::Accolade,
                };
                pile.push((o, i));
                i += 1;
                regex_ok = true;
            }
            ')' | ']' | '}' => {
                let attendu = match x {
                    ')' => Ouvre::Paren,
                    ']' => Ouvre::Crochet,
                    _ => Ouvre::Accolade,
                };
                match pile.pop() {
                    None => return Err(format!("« {x} » en trop (ligne {})", ligne(i))),
                    Some((Ouvre::Gabarit, p)) if x == '}' => match gabarit(&c, i + 1) {
                        Some((j, false)) => {
                            i = j;
                            regex_ok = false;
                        }
                        Some((j, true)) => {
                            pile.push((Ouvre::Gabarit, p));
                            i = j;
                            regex_ok = true;
                        }
                        None => return Err(format!("un gabarit `…` jamais fermé (ligne {})", ligne(p))),
                    },
                    Some((o, _)) if o == attendu => {
                        i += 1;
                        regex_ok = x == '}';
                    }
                    Some((o, p)) => return Err(format!("« {x} » (ligne {}) ferme un « {} » ouvert ligne {}", ligne(i), nom(o), ligne(p))),
                }
            }
            _ if x.is_alphanumeric() || x == '_' || x == '$' => {
                let debut = i;
                while i < n && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') {
                    i += 1;
                }
                let mot: String = c[debut..i].iter().collect();
                regex_ok = MOTS_AVANT_REGEX.contains(&mot.as_str());
            }
            _ => {
                i += 1;
                regex_ok = true;
            }
        }
    }
    if let Some(&(o, p)) = pile.last() {
        return Err(format!("« {} » jamais fermé (ligne {})", nom(o), ligne(p)));
    }
    Ok(())
}

/// \p{Extended_Pictographic} (Unicode, emoji-data.txt)
fn pictographique(x: char) -> bool {
    const R: &[(u32, u32)] = &[
        (0xA9, 0xA9), (0xAE, 0xAE), (0x203C, 0x203C), (0x2049, 0x2049), (0x2122, 0x2122), (0x2139, 0x2139), (0x2194, 0x2199), (0x21A9, 0x21AA),
        (0x231A, 0x231B), (0x2328, 0x2328), (0x2388, 0x2388), (0x23CF, 0x23CF), (0x23E9, 0x23F3), (0x23F8, 0x23FA), (0x24C2, 0x24C2), (0x25AA, 0x25AB),
        (0x25B6, 0x25B6), (0x25C0, 0x25C0), (0x25FB, 0x25FE), (0x2600, 0x2605), (0x2607, 0x2612), (0x2614, 0x2685), (0x2690, 0x2705), (0x2708, 0x2712),
        (0x2714, 0x2714), (0x2716, 0x2716), (0x271D, 0x271D), (0x2721, 0x2721), (0x2728, 0x2728), (0x2733, 0x2734), (0x2744, 0x2744), (0x2747, 0x2747),
        (0x274C, 0x274C), (0x274E, 0x274E), (0x2753, 0x2755), (0x2757, 0x2757), (0x2763, 0x2767), (0x2795, 0x2797), (0x27A1, 0x27A1), (0x27B0, 0x27B0),
        (0x27BF, 0x27BF), (0x2934, 0x2935), (0x2B05, 0x2B07), (0x2B1B, 0x2B1C), (0x2B50, 0x2B50), (0x2B55, 0x2B55), (0x3030, 0x3030), (0x303D, 0x303D),
        (0x3297, 0x3297), (0x3299, 0x3299), (0x1F000, 0x1F0FF), (0x1F10D, 0x1F10F), (0x1F12F, 0x1F12F), (0x1F16C, 0x1F171), (0x1F17E, 0x1F17F),
        (0x1F18E, 0x1F18E), (0x1F191, 0x1F19A), (0x1F1AD, 0x1F1E5), (0x1F201, 0x1F20F), (0x1F21A, 0x1F21A), (0x1F22F, 0x1F22F), (0x1F232, 0x1F23A),
        (0x1F23C, 0x1F23F), (0x1F249, 0x1F3FA), (0x1F400, 0x1F53D), (0x1F546, 0x1F64F), (0x1F680, 0x1F6FF), (0x1F774, 0x1F77F), (0x1F7D5, 0x1F7FF),
        (0x1F80C, 0x1F80F), (0x1F848, 0x1F84F), (0x1F85A, 0x1F85F), (0x1F888, 0x1F88F), (0x1F8AE, 0x1F8FF), (0x1F90C, 0x1F93A), (0x1F93C, 0x1F945),
        (0x1F947, 0x1FAFF), (0x1FC00, 0x1FFFD),
    ];
    let u = x as u32;
    R.iter().any(|&(a, b)| u >= a && u <= b)
}

/// les emoji trouvés (chacun avec son U+FE0F s'il le suit), sans doublon, 6 au plus
fn emojis(src: &str) -> Vec<String> {
    let mut vus: Vec<String> = Vec::new();
    let mut it = src.chars().peekable();
    while let Some(x) = it.next() {
        if pictographique(x) {
            let mut e = x.to_string();
            if it.peek() == Some(&'\u{FE0F}') {
                e.push('\u{FE0F}');
            }
            if !vus.contains(&e) {
                vus.push(e);
            }
        }
    }
    vus.truncate(6);
    vus
}

fn verifier(id: &str, src: &str) -> Vec<Check> {
    let mut out = Vec::new();
    let n = src.encode_utf16().count();
    ck(&mut out, "ko", n <= MAX, format!("taille ≤ 512 Ko ({})", ko(n)), "découpe-le");
    let bas = src.to_ascii_lowercase();
    let (ouvre, ferme) = (compter_script(&bas), bas.matches("</script").count());
    ck(
        &mut out,
        "ko",
        ouvre > 0 && ouvre == ferme,
        "balises <script> appariées",
        if ferme > ouvre { "un </script> en clair dans une string tronque le blade : écris <\\/script>" } else { "il manque un <script> ou sa fermeture" },
    );
    let mut syntaxe = String::new();
    for (k, js) in blocs(src).iter().enumerate() {
        if let Err(e) = equilibre(&neutraliser(js)) {
            syntaxe = format!("{e} (bloc {})", k + 1);
            break;
        }
    }
    ck(&mut out, "ko", syntaxe.is_empty(), "le JS s'équilibre (parenthèses, accolades, chaînes)", syntaxe);
    let enregistre = mot_puis(src, "jOSApps", &['['], false) && (src.contains(format!("'{id}'").as_str()) || src.contains(format!("\"{id}\"").as_str()));
    ck(&mut out, "ko", enregistre, format!("s'enregistre dans window.jOSApps['{id}']"), format!("l'id du fichier et celui de jOSApps doivent être le même : {id}"));
    ck(&mut out, "ko", mot_puis(src, "mount", &[':', '('], true), "a un mount(container, ctx)", "le contrat : mount dessine dans container et rend { unmount }");
    ck(&mut out, "warn", src.contains("unmount"), "rend { unmount }", "unmount nettoie timers et écouteurs globaux");
    ck(&mut out, "warn", src.contains("describe"), "a un describe() (XUI)", "le xer natif et les HUD le lisent");
    let echappe = !src.contains("innerHTML") || mot_puis(src, "esc", &['('], true) || src.contains("jOSb.esc");
    ck(&mut out, "warn", echappe, "échappe le HTML (esc)", "tout ce qui vient de données passe par jOSb.esc");
    let emo = emojis(src);
    let trouve = if emo.is_empty() { String::new() } else { format!("trouvé : {}", emo.join(" ")) };
    ck(&mut out, "warn", emo.is_empty(), "glyphes, jamais d'emoji", trouve);
    let raf = !src.contains("requestAnimationFrame") || src.contains("hidden") || src.contains("visibilit");
    ck(&mut out, "warn", raf, "pas d'animation quand c'est caché", "le xer tourne sur un Pi 4 : rAF seulement si visible");
    out
}

fn afficher(l: &[Check]) -> bool {
    for x in l {
        let g = if x.ok { term::vert("✓") } else if x.niveau == "ko" { term::rouge("✗") } else { term::jaune("△") };
        let aide = if x.aide.is_empty() { String::new() } else { term::pale(&format!(" : {}", x.aide)) };
        println!("  {g} {}{aide}", x.label);
    }
    !l.iter().any(|x| x.niveau == "ko" && !x.ok)
}

fn en_json(l: &[Check]) -> Vec<Value> {
    l.iter().map(|x| json!({ "niveau": x.niveau, "ok": x.ok, "label": x.label, "aide": x.aide })).collect()
}

fn cmd_verifier(args: &[String], json_out: bool) -> i32 {
    let arg = args.first().map(|s| s.as_str()).filter(|s| !s.is_empty());
    let id = id_depuis_arg(arg);
    // (03.11 du xb JS) un fichier hors de l'atelier (le clone du labo : resources/views/ploxions/<id>/app.blade.php) se vérifie tel quel
    let propre = absolu(&fichier_de(&id));
    let hors = arg
        .filter(|a| a.contains('/') || a.contains('\\'))
        .map(|a| {
            let p = absolu(Path::new(a));
            if p.is_dir() { p.join("app.blade.php") } else { p }
        })
        .filter(|p| p.is_file() && *p != propre);
    let (src, fichier) = match hors {
        Some(p) => {
            let s = lire_texte(&p).unwrap_or_else(|| sortie::stop(&format!("{} : illisible", p.display())));
            (s, p)
        }
        None => (lire_source(&id), fichier_de(&id)),
    };
    let l = verifier(&id, &src);
    let ok = !l.iter().any(|x| x.niveau == "ko" && !x.ok);
    if json_out {
        println!("{}", json!({ "ok": ok, "id": id, "fichier": fichier.to_string_lossy(), "checks": en_json(&l) }));
        return if ok { 0 } else { 1 };
    }
    afficher(&l);
    println!("{}", if ok { term::vert("✓ prêt à envoyer") } else { term::rouge("✗ à corriger avant d'envoyer") });
    if ok { 0 } else { 1 }
}

// ---------------------------------------------------------------- envoyer (le brouillon, puis le tsoin dans la file de l'atelier)

/// le compte (url + jeton), comme conf() du xb JS : sinon, dans un terminal, le QR tout de suite
fn compte(json_out: bool) -> Map<String, Value> {
    let k = conf::lire();
    if conf::connecte(&k) {
        return k;
    }
    let qui = conf::nom_bion(&k).map(|n| format!(" (tu es le bion « {n} »)")).unwrap_or_default();
    if json_out || !term::interactif() {
        sortie::stop(&format!("ça demande ton compte{qui} : xb init (un QR à scanner avec ton téléphone)"));
    }
    println!("{} ça demande ton compte{qui} : {}{}", term::jaune("◇"), term::cyan("xb init"), term::pale(" (un QR à scanner avec ton téléphone)"));
    if !connexion::oui_non("  le QR maintenant ?", true) {
        std::process::exit(1);
    }
    if let Err(e) = connexion::init(connexion::Init { url: None, nom: None, jeton: None }) {
        sortie::stop(&e);
    }
    let k2 = conf::lire();
    if !conf::connecte(&k2) {
        sortie::stop("pas connecté");
    }
    k2
}

/// JS : la vérité d'une valeur (r.j.ok)
fn vrai(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|x| x != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn erreur_de(j: &Value, code: u16) -> String {
    for k in ["error", "message"] {
        if let Some(s) = j[k].as_str().filter(|s| !s.is_empty()) {
            return s.to_string();
        }
    }
    format!("http {code}")
}

fn montrer(v: &Value) -> String {
    match v {
        Value::Null => "?".into(),
        Value::String(s) => s.clone(),
        x => x.to_string(),
    }
}

/// un POST au labo avec le jeton (jamais affiché) ; Err : le réseau, dit avec l'adresse
fn poster(k: &Map<String, Value>, chemin: &str, corps: &Value) -> Result<(u16, Value), String> {
    let url = conf::url(k);
    let jeton = conf::chaine(k, "jeton").unwrap_or("");
    let r = connexion::agent_jeton(60).post(&format!("{url}{chemin}")).set("X-Xer-Jeton", jeton);
    connexion::requete(r, Some(corps)).map_err(|e| format!("réseau : {e} ({url})"))
}

/// le brouillon de l'atelier (Err : ce que le labo en dit, ou le réseau)
fn pousser(k: &Map<String, Value>, id: &str, src: &str, note: &str) -> Result<(), String> {
    let (code, j) = poster(k, &format!("/atelier/draft/{id}"), &json!({ "source": src, "note": note }))?;
    if code == 429 {
        return Err("trop vite (limite du serveur) : réessaie dans une minute".into());
    }
    if code != 200 || !vrai(&j["ok"]) {
        return Err(erreur_de(&j, code));
    }
    Ok(())
}

fn cmd_envoyer(args: &[String], json_out: bool) -> i32 {
    let k = compte(json_out);
    let url = conf::url(&k);
    if !conf::url_sure(&url) {
        sortie::stop("l'adresse du labo n'est pas en https : le jeton passerait en clair (xb init --url https://…)");
    }
    // --note texte : main a laissé « texte » parmi les mots ; on le reprend comme note
    let mut mots: Vec<String> = args.to_vec();
    let opt = note_option();
    if let Some(o) = &opt {
        if std::env::args().any(|a| a == "--note") {
            if let Some(i) = mots.iter().position(|m| m == o) {
                mots.remove(i);
            }
        }
    }
    let id = id_depuis_arg(mots.first().map(|s| s.as_str()));
    let dits = mots.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
    let brut = if dits.trim().is_empty() { opt.unwrap_or_default() } else { dits };
    let note = brut.trim().to_string();
    if note.chars().count() < 3 {
        sortie::stop(&format!("dis pourquoi (1 ligne) : xb envoyer {id} \"ajoute le describe()\""));
    }
    let force = drapeau("force");
    let src = lire_source(&id);
    let checks = verifier(&id, &src);
    if json_out {
        if checks.iter().any(|x| x.niveau == "ko" && !x.ok) && !force {
            sortie::stop(&format!("corrige les ✗ (xb verifier {id})"));
        }
    } else {
        println!("{}{id} : les checks :", term::cyan("⧗ "));
        if !afficher(&checks) && !force {
            sortie::stop("corrige les ✗ (ou --force si tu sais pourquoi)");
        }
    }
    let attente = if json_out || !term::interactif() { None } else { Some(term::Attente::new(&format!("{id} : le brouillon part"))) };
    if let Err(e) = pousser(&k, &id, &src, &note) {
        drop(attente);
        sortie::stop(&if e.starts_with("réseau") { e } else { format!("brouillon : {e}") });
    }
    if let Some(a) = &attente {
        a.dire(&format!("{id} : le tsoin part"));
    }
    let rep = poster(&k, &format!("/atelier/tsoin/{id}"), &json!({ "note": note }));
    drop(attente);
    let (code, j) = match rep {
        Ok(x) => x,
        Err(e) => sortie::stop(&e),
    };
    if code != 200 || !vrai(&j["ok"]) {
        sortie::stop(&format!("tsoin : {}", erreur_de(&j, code)));
    }
    let d = &j["diff"];
    if json_out {
        let mut o = Map::new();
        o.insert("ok".into(), json!(true));
        if !j["id"].is_null() {
            o.insert("id".into(), j["id"].clone());
        }
        o.insert("ploxion".into(), json!(id));
        if !d["plus"].is_null() {
            o.insert("plus".into(), d["plus"].clone());
        }
        if !d["minus"].is_null() {
            o.insert("moins".into(), d["minus"].clone());
        }
        println!("{}", Value::Object(o));
        return 0;
    }
    println!("{}{}{}", term::vert("✓ tsoin envoyé "), term::cyan(&montrer(&j["id"])), term::pale(&format!(" (+{} −{})", montrer(&d["plus"]), montrer(&d["minus"]))));
    println!("  il est dans la file de l'atelier ; appliqué, vérifié puis committé dans le repo, il part sur git.j0bot.ch (le nexus).");
    println!("  suivre : {}", term::cyan("xb file"));
    0
}

// ---------------------------------------------------------------- l'entrée

pub fn lancer(commande: &str, args: &[String], json_out: bool) -> i32 {
    match commande {
        "fs" => cmd_fs(args),
        "verifier" | "vérifier" => cmd_verifier(args, json_out),
        "envoyer" => cmd_envoyer(args, json_out),
        x => {
            println!("  {} xb {x} : pas dans ce module (fs, verifier, envoyer)", term::jaune("△"));
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert!(id_valide("mon-ploxion"));
        assert!(id_valide("a1"));
        assert!(!id_valide("a"));
        assert!(!id_valide("-ab"));
        assert!(!id_valide("Ab"));
        assert!(!id_valide(&"a".repeat(41)));
    }

    #[test]
    fn equilibres() {
        assert!(equilibre("var a = (1 + 2) / 3; var r = /[(]/g; var s = 'l\\'heure'; var t = `x ${a + `y ${b}`} z`;").is_ok());
        assert!(equilibre("// l'heure\nvar a = 1; /* l'autre */ return /}/.test(a);").is_ok());
        assert!(equilibre("function f() { return 1;").is_err());
        assert!(equilibre("if (a) { b(]; }").is_err());
        assert!(equilibre("var x = 'abc").is_err());
        assert!(equilibre("var x = `abc ${y`").is_err());
        assert!(equilibre("}").is_err());
    }

    #[test]
    fn blade_neutre() {
        assert_eq!(neutraliser("var a = {{ $x }}; var b = @json($y);\n  @if($z)\nvar c = {!! $w !!};{{-- rien --}}"), "var a = null; var b = null;\n\nvar c = null;");
        assert_eq!(neutraliser("f(@json(g(1)))"), "f(null)");
    }

    #[test]
    fn mots() {
        assert!(mot_puis("x.mount (c)", "mount", &[':', '('], true));
        assert!(!mot_puis("{ unmount: f }", "mount", &[':', '('], true));
        assert!(mot_puis("window.jOSApps [ID]", "jOSApps", &['['], false));
        assert!(mot_puis("jOSb.esc(s)", "esc", &['('], true));
    }

    #[test]
    fn emoji() {
        assert!(emojis("◇ ◈ ◌ △ ✓ ✗ ⧗").is_empty());
        assert_eq!(emojis("a \u{1F600} b \u{2764}\u{FE0F} \u{1F600}"), vec!["\u{1F600}".to_string(), "\u{2764}\u{FE0F}".to_string()]);
    }

    #[test]
    fn un_ploxion_propre() {
        let src = "<script>\n(function () { var ID = 'mon-px'; window.jOSApps = window.jOSApps || {};\n function mount(container, ctx) { container.innerHTML = esc('x'); return { unmount: function () {} }; }\n function describe() { return {}; }\n window.jOSApps[ID] = { manifest: {}, mount: mount, describe: describe }; })();\n</script>\n";
        let l = verifier("mon-px", src);
        for x in &l {
            assert!(x.ok, "{} : {}", x.label, x.aide);
        }
        assert_eq!(blocs(src).len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn prive() {
        assert!(interdit(Path::new("/home/x/.ssh/id_rsa")));
        assert!(interdit(Path::new("/home/x/.ssh")));
        assert!(interdit(Path::new("/home/x/projet/.env.local")));
        assert!(interdit(Path::new("/etc/shadow")));
        assert!(interdit(Path::new("/home/x/cle.pem")));
        assert!(!interdit(Path::new("/home/x/notes.txt")));
        assert!(!interdit(Path::new("/home/x/.envrc")));
        assert_eq!(normaliser(Path::new("/home/x/a/../.ssh/./k")), PathBuf::from("/home/x/.ssh/k"));
    }
}
