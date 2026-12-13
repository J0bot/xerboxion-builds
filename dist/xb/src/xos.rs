//! ⬢ LE XERBOXION.XOS (RS-7 05.12 : « dans chaque .xos, il y a le xerboxion ; toujours user/xerboxion ; toutes les choses du
//! xerboxion vont là »). xb xos écrit TON dossier xerboxion en un fichier, ~/xerboxion/xerboxion.xos : le manifeste (les dossiers,
//! le mode, les labos du nexus, le kit natif) ET ce qui doit voyager (tes ploxions, ton atelier, tes labos du nexus), jamais un secret.
//!
//! Le format (texte, une ligne par chose, les mots séparés par des espaces ; le même genre « dossier » que xb.mjs 1.75, qui le relit) :
//!   xos.new XERBOXION
//!   xos.meta genre dossier            ce .xos décrit un dossier xerboxion (les autres genres : tsoin, natif, l'installation)
//!   xos.meta format 2                 2 = avec des fichiers dedans (1 = le manifeste seul, xb.mjs 1.75)
//!   xos.meta <clé> <valeur…>          mode, bion, nexus, xb, date, systeme, note
//!   xos.dossier <nom> <octets> <fichiers> <taille>     un dossier du xerboxion (un + à la fin : compté en partie)
//!   xos.labo <nom> <adresse>          un labo du nexus où l'appareil est relié (jamais son jeton)
//!   xos.natif <système> <sha256> <programmes,…>         le kit natif installé (réinstallé, pas copié)
//!   xos.fichier <chemin> <octets> <sha256> <base64>     un fichier qui voyage (chemin relatif au dossier, %-encodé)
//!   xos.saute <chemin> <raison>       un fichier laissé là (trop-gros, secret, lien, quota)
//!   xos.fin <fichiers>                la fin : le nombre de xos.fichier (un .xos coupé se voit)
//! Un lecteur ignore les lignes qu'il ne connaît pas : un xb d'avant (1.75 à 1.85) lit le manifeste et ignore les fichiers.
//!
//! Ce qui voyage par défaut : atelier/, ploxions/, nexus/ (--avec jeu,musique pour en ajouter ; --sans-fichiers : le manifeste seul).
//! Jamais : etat/ (les jetons), bin/, opt/, natif/ (réinstallé), cache/, journal/, boxions/ (les données des autres), un lien
//! symbolique, un .git/, un fichier au nom de secret (.env, *.jeton, *.key, *.pem, id_rsa…, coffre…, xb.json), un fichier qui contient
//! une valeur secrète de etat/*.json ou un jeton xj_… ; 4 Mo par fichier et 32 Mo en tout au plus (--max-fichier, --max).
//! Relire : xb xos lire|ouvrir [fichier] (rien n'est changé ; chaque empreinte vérifiée) ; xb xos ouvrir <fichier> --extraire, ou
//! xb xos <fichier> : le recréer ici, sans jamais écraser (un fichier différent arrive à côté : <nom>.du-xos).

use crate::{conf, dossier, js, modes, sortie, term, VERSION};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const INTERDITS: [&str; 7] = ["etat", "bin", "opt", "natif", "cache", "journal", "boxions"];
pub const PAR_DEFAUT: [&str; 3] = ["atelier", "ploxions", "nexus"];
const DOSSIERS: [&str; 7] = ["ploxions", "nexus", "natif", "jeu", "musique", "atelier", "etat"];

// ------------------------------------------------------------------ sha256 et base64, sans dépendance

pub fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&bits.to_be_bytes());
    for bloc in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([bloc[4 * i], bloc[4 * i + 1], bloc[4 * i + 2], bloc[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

pub fn de_b64(s: &str) -> Option<Vec<u8>> {
    let mut v = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut n) = (0u32, 0);
    for &c in s.as_bytes() {
        let x = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        } as u32;
        acc = acc << 6 | x;
        n += 6;
        if n >= 8 {
            n -= 8;
            v.push((acc >> n) as u8);
            acc &= (1 << n) - 1;
        }
    }
    Some(v)
}

/// %-encodage d'un chemin (les espaces et le reste) ; les / restent.
pub fn coder(p: &str) -> String {
    p.bytes().map(|b| if b.is_ascii_alphanumeric() || b"._~/-".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn decoder(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut v = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            v.push(u8::from_str_radix(std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?, 16).ok()?);
            i += 3;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(v).ok()
}

pub fn taille(o: u64) -> String {
    let f = o as f64;
    if o < 1024 {
        format!("{o} o")
    } else if f < 1048576.0 {
        format!("{:.1} Ko", f / 1024.0)
    } else if f < 1073741824.0 {
        format!("{:.1} Mo", f / 1048576.0)
    } else {
        format!("{:.1} Go", f / 1073741824.0)
    }
}

/// 500K, 4M, 1.5G, ou un nombre d'octets
pub fn octets(s: &str) -> Option<u64> {
    let s = s.trim().to_uppercase();
    let (n, m) = match s.chars().last()? {
        'K' => (&s[..s.len() - 1], 1024.0),
        'M' => (&s[..s.len() - 1], 1048576.0),
        'G' => (&s[..s.len() - 1], 1073741824.0),
        _ => (&s[..], 1.0),
    };
    n.parse::<f64>().ok().filter(|x| *x >= 0.0).map(|x| (x * m) as u64)
}

// ------------------------------------------------------------------ les secrets

/// Les valeurs secrètes connues (etat/*.json : jeton, token, secret, mdp, clé…) : aucune ne doit finir dans un .xos (comme xb.mjs).
pub fn secrets() -> Vec<String> {
    fn voir(v: &Value, cle: &str, s: &mut Vec<String>) {
        match v {
            Value::Array(a) => a.iter().for_each(|w| voir(w, cle, s)),
            Value::Object(o) => o.iter().for_each(|(k, w)| voir(w, k, s)),
            Value::String(t) => {
                let c = cle.to_lowercase();
                if t.len() >= 8 && ["jeton", "token", "secret", "mdp", "pass", "cle", "key", "cred"].iter().any(|m| c.contains(m)) && !s.contains(t) {
                    s.push(t.clone());
                }
            }
            _ => {}
        }
    }
    let mut s = vec![];
    if let Ok(rd) = std::fs::read_dir(conf::home().join("etat")) {
        for e in rd.flatten() {
            if e.path().extension().map(|x| x == "json").unwrap_or(false) {
                if let Some(v) = std::fs::read_to_string(e.path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                    voir(&v, "", &mut s);
                }
            }
        }
    }
    s
}

/// Un nom de fichier de secret : jamais dans un .xos, jamais restauré.
pub fn nom_secret(nom: &str) -> bool {
    let n = nom.to_lowercase();
    n == "xb.json"
        || n.starts_with(".env")
        || n.starts_with("id_rsa")
        || n.starts_with("id_ed25519")
        || n.starts_with("id_ecdsa")
        || n.contains("secret")
        || n.contains("credential")
        || n.contains("coffre")
        || [".jeton", ".key", ".pem", ".p12", ".pfx", ".kdbx", ".gpg", ".asc"].iter().any(|x| n.ends_with(x))
}

/// Un jeton xj_ suivi d'au moins 20 caractères hexa.
pub fn a_un_jeton(b: &[u8]) -> bool {
    b.windows(3).enumerate().any(|(i, w)| w == b"xj_" && b.len() >= i + 23 && b[i + 3..i + 23].iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c)))
}

fn contient(b: &[u8], s: &str) -> bool {
    let s = s.as_bytes();
    !s.is_empty() && b.windows(s.len()).any(|w| w == s)
}

// ------------------------------------------------------------------ écrire

pub struct Ecrire {
    pub vers: Option<PathBuf>,
    pub sans_fichiers: bool,
    pub avec: Vec<String>,
    pub max: u64,
    pub max_fichier: u64,
    pub json: bool,
}

struct Paquet {
    lignes: Vec<String>,
    total: u64,
    n: usize,
    sautes: Vec<(String, String)>,
}

fn emballer(h: &Path, rel: &str, p: &mut Paquet, o: &Ecrire, sec: &[String]) {
    let d = h.join(rel);
    let Ok(rd) = std::fs::read_dir(&d) else { return };
    let mut l: Vec<_> = rd.flatten().collect();
    l.sort_by_key(|e| e.file_name());
    for e in l {
        let nom = e.file_name().to_string_lossy().to_string();
        let r = format!("{rel}/{nom}");
        let Ok(t) = std::fs::symlink_metadata(e.path()) else { continue };
        if t.file_type().is_symlink() {
            p.sautes.push((r, "lien".into()));
        } else if t.is_dir() {
            if nom == ".git" || nom == "node_modules" || nom == "target" {
                p.sautes.push((r + "/", "depot".into()));
            } else {
                emballer(h, &r, p, o, sec);
            }
        } else if t.is_file() {
            if nom_secret(&nom) {
                p.sautes.push((r, "secret".into()));
            } else if nom.ends_with(".part") || nom.ends_with(".neuf") {
                continue;
            } else if t.len() > o.max_fichier {
                p.sautes.push((r, "trop-gros".into()));
            } else if p.total + t.len() > o.max {
                p.sautes.push((r, "quota".into()));
            } else if let Ok(b) = std::fs::read(e.path()) {
                if a_un_jeton(&b) || sec.iter().any(|s| contient(&b, s)) {
                    p.sautes.push((r, "secret".into()));
                    continue;
                }
                p.total += b.len() as u64;
                p.n += 1;
                p.lignes.push(format!("xos.fichier {} {} {} {}", coder(&r), b.len(), sha256(&b), b64(&b)));
            }
        }
    }
}

fn taille_dossier(d: &Path) -> (u64, u64, bool) {
    let (mut o, mut n) = (0, 0);
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(4);
    let mut pile = vec![d.to_path_buf()];
    while let Some(x) = pile.pop() {
        if std::time::Instant::now() > fin {
            return (o, n, true);
        }
        let Ok(rd) = std::fs::read_dir(&x) else { continue };
        for e in rd.flatten() {
            let Ok(t) = std::fs::symlink_metadata(e.path()) else { continue };
            if t.is_dir() {
                pile.push(e.path());
            } else if t.is_file() {
                n += 1;
                o += t.len();
            }
        }
    }
    (o, n, false)
}

pub fn plat_ici() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos-aarch64"),
        ("macos", _) => Some("macos-x86_64"),
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("windows", "x86_64") => Some("windows-x86_64"),
        _ => None,
    }
}

fn plat() -> String {
    plat_ici().map(|s| s.to_string()).unwrap_or_else(|| format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH))
}

pub fn ecrire(o: Ecrire) -> i32 {
    let k = conf::lire();
    dossier::preparer(&k, false);
    let h = conf::home();
    let f = o.vers.clone().unwrap_or_else(|| h.join("xerboxion.xos"));
    for a in &o.avec {
        if INTERDITS.contains(&a.as_str()) || !dossier::nom_ok(a) {
            sortie::stop(&format!("--avec {a} : {a}/ ne voyage jamais dans un .xos ({})", INTERDITS.join(", ")));
        }
    }
    let mut noms: Vec<String> = DOSSIERS.iter().map(|s| s.to_string()).collect();
    if let Ok(rd) = std::fs::read_dir(&h) {
        let mut l: Vec<String> = rd.flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| dossier::nom_ok(n) && !noms.contains(n)).collect();
        l.sort();
        noms.extend(l);
    }
    let mut lignes = vec!["xos.new XERBOXION".to_string(), "xos.meta genre dossier".into(), format!("xos.meta format {}", if o.sans_fichiers { 1 } else { 2 }), format!("xos.meta mode {}", modes::niveau_de(&k))];
    if let Some(b) = conf::nom_bion(&k) {
        lignes.push(format!("xos.meta bion {}", conf::propre_nom(&b)));
    }
    if let Some(u) = conf::chaine(&k, "url").filter(|u| (u.starts_with("https://") || u.starts_with("http://")) && !u.contains(char::is_whitespace)) {
        lignes.push(format!("xos.meta nexus {u}"));
    }
    lignes.push(format!("xos.meta xb {VERSION}"));
    lignes.push(format!("xos.meta date {}", conf::maintenant()));
    lignes.push(format!("xos.meta systeme {}", plat()));
    lignes.push("xos.meta note le dossier xerboxion de cette machine (xb xos). xb xos <ce fichier> le recrée ailleurs : les dossiers, le mode, les fichiers qui voyagent, le kit natif. Jamais un jeton.".into());
    let mut lus = vec![];
    for n in &noms {
        let d = h.join(n);
        if !d.exists() {
            lignes.push(format!("xos.dossier {n} 0 0"));
            lus.push((n.clone(), None));
            continue;
        }
        let (oo, nn, coupe) = taille_dossier(&d);
        let p = if coupe { "+" } else { "" };
        lignes.push(format!("xos.dossier {n} {oo}{p} {nn}{p} {}{p}", taille(oo).replace(' ', "")));
        lus.push((n.clone(), Some((oo, nn, coupe))));
    }
    for (n, u) in dossier::labos(&k) {
        lignes.push(format!("xos.labo {n} {u}"));
    }
    let marque = h.join("natif").join("kit.sha256");
    if let Ok(t) = std::fs::read_to_string(&marque) {
        let hh = t.split_whitespace().next().unwrap_or("");
        if hh.len() == 64 && hh.chars().all(|c| c.is_ascii_hexdigit()) {
            let mut prog: Vec<String> = std::fs::read_dir(h.join("natif").join("bin")).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|x| dossier::nom_ok(x)).collect()).unwrap_or_default();
            prog.sort();
            lignes.push(format!("xos.natif {} {hh}{}", plat(), if prog.is_empty() { String::new() } else { format!(" {}", prog.join(",")) }));
        }
    }
    let sec = secrets();
    let mut p = Paquet { lignes: vec![], total: 0, n: 0, sautes: vec![] };
    let mut voyagent: Vec<String> = vec![];
    if !o.sans_fichiers {
        for d in PAR_DEFAUT.iter().map(|s| s.to_string()).chain(o.avec.iter().cloned()) {
            if !voyagent.contains(&d) {
                emballer(&h, &d, &mut p, &o, &sec);
                voyagent.push(d);
            }
        }
    }
    let manifeste = lignes.join("\n");
    // la vérification d'avant d'écrire, sur tout le texte (les fichiers ont été vérifiés avant leur encodage)
    if sec.iter().any(|s| manifeste.contains(s.as_str())) || a_un_jeton(manifeste.as_bytes()) {
        sortie::stop("une valeur secrète de etat/ se retrouverait dans le .xos : je n'écris rien");
    }
    lignes.extend(p.lignes);
    for (r, why) in &p.sautes {
        lignes.push(format!("xos.saute {} {why}", coder(r)));
    }
    lignes.push(format!("xos.fin {}", p.n));
    let texte = lignes.join("\n") + "\n";
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let neuf = f.with_extension("xos.neuf");
    if let Err(e) = std::fs::write(&neuf, &texte).and_then(|_| {
        if cfg!(windows) {
            let _ = std::fs::remove_file(&f);
        }
        std::fs::rename(&neuf, &f)
    }) {
        sortie::stop(&format!("écrire {} : {e}", f.display()));
    }
    if o.json {
        println!("{}", json!({ "ok": true, "fichier": f.display().to_string(), "octets": texte.len(), "fichiers": p.n, "sautes": p.sautes.len(), "voyagent": voyagent }));
        return 0;
    }
    println!("{} {}{}", term::cyan(term::sym("⬢", "#")), f.display(), term::pale(&format!("  ({}, mode {})", taille(texte.len() as u64), modes::niveau_de(&k))));
    for (n, t) in &lus {
        let v = voyagent.contains(n);
        match t {
            Some((oo, nn, coupe)) => println!(
                "  {} {:<12}{}",
                term::vert(term::sym("▣", "#")),
                n,
                term::pale(&format!("{}{} · {nn} fichier(s){}", taille(*oo), if *coupe { " et plus" } else { "" }, if v { " · voyage" } else { "" }))
            ),
            None => println!("  {} {:<12}{}", term::pale(term::sym("◌", "o")), n, term::pale("vide (recréé là-bas)")),
        }
    }
    if !o.sans_fichiers {
        println!("  {} {} fichier(s) dedans, {}{}", term::cyan(term::sym("◇", "<>")), p.n, taille(p.total), term::pale(&format!(" ({})", voyagent.join(", "))));
        let mut par: Map<String, Value> = Map::new();
        for (_, why) in &p.sautes {
            let e = par.entry(why.clone()).or_insert(json!(0));
            *e = json!(e.as_u64().unwrap_or(0) + 1);
        }
        if !par.is_empty() {
            println!("  {} laissés là : {}", term::jaune(term::sym("△", "!")), par.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(", "));
        }
    }
    println!("{}", term::pale(&format!("  jamais un jeton ; sur une autre machine : xb xos {} (xb xos lire : le relire sans rien changer)", f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default())));
    0
}

// ------------------------------------------------------------------ lire

pub struct Lu {
    pub meta: Map<String, Value>,
    pub dossiers: Vec<(String, u64, u64, bool)>,
    pub labos: Vec<(String, String)>,
    pub natif: Option<Vec<String>>,
    pub fichiers: Vec<(String, u64, String, String)>,
    pub sautes: Vec<(String, String)>,
    pub fin: Option<usize>,
}

pub fn lire_texte(t: &str) -> Lu {
    let mut lu = Lu { meta: Map::new(), dossiers: vec![], labos: vec![], natif: None, fichiers: vec![], sautes: vec![], fin: None };
    for l in t.lines() {
        let m: Vec<&str> = l.split_whitespace().collect();
        match m.as_slice() {
            ["xos.meta", k, rest @ ..] => {
                lu.meta.insert(k.to_string(), json!(rest.join(" ")));
            }
            ["xos.dossier", n, o, f, ..] if dossier::nom_ok(n) => {
                lu.dossiers.push((n.to_string(), o.trim_end_matches('+').parse().unwrap_or(0), f.trim_end_matches('+').parse().unwrap_or(0), o.ends_with('+')))
            }
            ["xos.dossier", n] | ["xos.dossier", n, _] if dossier::nom_ok(n) => lu.dossiers.push((n.to_string(), 0, 0, false)),
            ["xos.labo", n, u] if dossier::nom_ok(n) => lu.labos.push((n.to_string(), u.to_string())),
            ["xos.natif", rest @ ..] => lu.natif = Some(rest.iter().map(|s| s.to_string()).collect()),
            ["xos.fichier", c, o, h, d] => {
                if let Some(r) = decoder(c) {
                    lu.fichiers.push((r, o.parse().unwrap_or(0), h.to_string(), d.to_string()));
                }
            }
            ["xos.fichier", c, o, h] if *o == "0" => {
                if let Some(r) = decoder(c) {
                    lu.fichiers.push((r, 0, h.to_string(), String::new()));
                }
            }
            ["xos.saute", c, why, ..] => lu.sautes.push((decoder(c).unwrap_or_else(|| c.to_string()), why.to_string())),
            ["xos.fin", n] => lu.fin = n.parse().ok(),
            _ => {}
        }
    }
    lu
}

/// Un chemin relatif sûr pour la restauration : pas de .., pas d'absolu, pas de \ ni de :, pas un dossier interdit, pas un nom de secret.
pub fn chemin_sur(r: &str) -> bool {
    let parts: Vec<&str> = r.split('/').collect();
    parts.len() >= 2
        && parts.iter().all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.contains(['\\', ':', '\0']))
        && dossier::nom_ok(parts[0])
        && !INTERDITS.contains(&parts[0])
        && !nom_secret(parts[parts.len() - 1])
}

fn statut_fichier(d: &str, h: &str) -> Option<Vec<u8>> {
    let b = de_b64(d)?;
    (sha256(&b) == h).then_some(b)
}

pub fn lire(f: &Path, extraire: bool, json_out: bool) -> i32 {
    let t = match std::fs::read_to_string(f) {
        Ok(t) => t,
        Err(e) => sortie::stop(&format!("{} : {e}", f.display())),
    };
    let lu = lire_texte(&t);
    let genre = lu.meta.get("genre").and_then(|v| v.as_str()).unwrap_or("");
    if genre == "bion" {
        // (07.12) un bion en .xos : son fichier Rust ; --extraire le pose dans dist/ploxions-natifs/src/bions du dépôt, sans jamais écraser
        let id = lu.meta.get("bion").and_then(|v| v.as_str()).unwrap_or("?").to_string();
        println!("{} {}", term::cyan(&format!("{} le bion « {id} »", term::sym("◇", "<>"))), term::pale(lu.meta.get("role").and_then(|v| v.as_str()).unwrap_or("")));
        for (r, o, h, d) in &lu.fichiers {
            let ok = statut_fichier(d, h);
            println!("  {} {r} {}", if ok.is_some() { term::vert("✓") } else { term::rouge("✗") }, term::pale(&taille(*o)));
            if let (true, Some(b), true) = (extraire, ok, chemin_sur(r)) {
                let Some(dep) = crate::dev::depot() else { sortie::stop("je ne trouve pas le dépôt xerboxion-rt pour y poser le bion") };
                let mut dest = dep.join("dist").join("ploxions-natifs").join("src").join("bions").join(r);
                if dest.exists() && std::fs::read(&dest).ok().as_deref() != Some(b.as_slice()) {
                    dest = dest.with_extension("rs.du-xos");
                }
                if std::fs::write(&dest, &b).is_ok() {
                    println!("  {} posé : {}", term::vert("✓"), dest.display());
                }
            }
        }
        if !extraire {
            println!("{}", term::pale("  (rien n'est changé : xb xos ouvrir <ce fichier> --extraire le pose dans tes bions)"));
        }
        return 0;
    }
    if genre != "dossier" {
        // un .xos d'un autre genre (tsoin, natif, l'installation) : le xb JS le lit
        let mut a = vec!["xos".to_string(), "lire".into(), f.display().to_string()];
        if json_out {
            a.push("--json".into());
        }
        return js::passer(&a, true).unwrap_or_else(|| sortie::stop(&format!("ce .xos est de genre « {genre} » : le xb JS le lit (pas installé ici)")));
    }
    let ok_fichiers: Vec<bool> = lu.fichiers.iter().map(|(_, _, h, d)| statut_fichier(d, h).is_some()).collect();
    let coupe = lu.fin.map(|n| n != lu.fichiers.len()).unwrap_or(lu.meta.get("format").and_then(|v| v.as_str()) == Some("2"));
    if json_out && !extraire {
        let fs: Vec<Value> = lu.fichiers.iter().zip(&ok_fichiers).map(|((r, o, _, _), ok)| json!({ "chemin": r, "octets": o, "ok": ok })).collect();
        println!("{}", json!({ "ok": !coupe && ok_fichiers.iter().all(|x| *x), "meta": lu.meta, "dossiers": lu.dossiers.iter().map(|d| d.0.clone()).collect::<Vec<_>>(), "labos": lu.labos.iter().map(|l| json!({"nom": l.0, "url": l.1})).collect::<Vec<_>>(), "fichiers": fs, "coupe": coupe }));
        return 0;
    }
    let m = |k: &str| lu.meta.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let date = m("date");
    let entete = [
        (!date.is_empty()).then(|| format!("écrit le {}", date.get(..16).unwrap_or(&date).replace('T', " "))),
        (!m("systeme").is_empty()).then(|| format!("sur {}", m("systeme"))),
        (!m("xb").is_empty()).then(|| format!("xb {}", m("xb"))),
    ];
    println!("{}{}", term::cyan(&format!("{} le xerboxion.xos", term::sym("⬢", "#"))), term::pale(&format!("  {}", entete.into_iter().flatten().collect::<Vec<_>>().join(" · "))));
    if let Some(n) = modes::niveau(&m("mode")) {
        println!("  {}{}{}", term::pale("mode "), term::cyan(n.nom), term::pale(&format!(" : {}{}", n.ouvre, if m("bion").is_empty() { String::new() } else { format!(" · bion « {} »", conf::propre_nom(&m("bion"))) })));
    }
    let h = conf::home();
    for (n, o, nn, plus) in &lu.dossiers {
        let la = h.join(n).exists();
        let quoi = if la { "déjà là" } else if extraire { "créé" } else { "à créer" };
        if !la && extraire {
            let _ = std::fs::create_dir_all(h.join(n));
        }
        println!("  {} {:<12}{}", if la { term::pale(term::sym("◌", "o")) } else if extraire { term::vert(term::sym("✓", "+")) } else { term::cyan(term::sym("◇", "<>")) }, n, term::pale(&format!("{quoi}{}", if *o > 0 { format!(" · là-bas {}{}, {nn} fichier(s)", taille(*o), if *plus { " et plus" } else { "" }) } else { String::new() })));
    }
    for (n, u) in &lu.labos {
        println!("  {} {}{}", term::cyan(term::sym("◇", "<>")), n, term::pale(&format!("  un labo du nexus : {u}")));
    }
    if let Some(nat) = &lu.natif {
        println!("  {} le kit natif{}", term::cyan(term::sym("⬢", "#")), term::pale(&format!(" (là-bas {}{})", nat.first().map(|s| s.as_str()).unwrap_or(""), nat.get(2).map(|p| format!(" : {}", p.replace(',', ", "))).unwrap_or_default())));
    }
    let total: u64 = lu.fichiers.iter().map(|x| x.1).sum();
    let mauvais = ok_fichiers.iter().filter(|x| !**x).count();
    if !lu.fichiers.is_empty() {
        println!("  {} {} fichier(s) dedans, {}{}", term::cyan(term::sym("◇", "<>")), lu.fichiers.len(), taille(total), if mauvais > 0 { term::rouge(&format!(" · {mauvais} abîmé(s)")) } else { term::pale(" · empreintes ✓") });
    }
    if !lu.sautes.is_empty() {
        println!("  {} {} laissé(s) là-bas{}", term::jaune(term::sym("△", "!")), lu.sautes.len(), term::pale(&format!(" ({})", lu.sautes.iter().take(4).map(|s| format!("{} : {}", s.0, s.1)).collect::<Vec<_>>().join(", "))));
    }
    if coupe {
        println!("  {} ce .xos est coupé (xos.fin manque ou ne compte pas pareil) : ce qui est lisible est gardé", term::jaune(term::sym("△", "!")));
    }
    if !extraire {
        println!("{}", term::pale("  (rien n'est changé : xb xos <ce fichier> pour le recréer ici ; xb xos ouvrir <ce fichier> --extraire : les fichiers seuls)"));
        return 0;
    }
    let (mut ecrits, mut la, mut cote, mut refuses) = (0, 0, 0, 0);
    for ((r, _, hh, d), ok) in lu.fichiers.iter().zip(&ok_fichiers) {
        if !ok || !chemin_sur(r) {
            refuses += 1;
            continue;
        }
        let dest = h.join(r);
        // jamais à travers un lien symbolique (un dossier du xerboxion qui pointerait ailleurs)
        let mut lien = false;
        let mut a = h.clone();
        for p in r.split('/') {
            a = a.join(p);
            if std::fs::symlink_metadata(&a).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
                lien = true;
            }
        }
        if lien {
            refuses += 1;
            continue;
        }
        let b = statut_fichier(d, hh).unwrap();
        if dest.exists() {
            if std::fs::read(&dest).map(|x| sha256(&x) == *hh).unwrap_or(false) {
                la += 1;
                continue;
            }
            let mut c = PathBuf::from(format!("{}.du-xos", dest.display()));
            let mut i = 2;
            while c.exists() && !std::fs::read(&c).map(|x| sha256(&x) == *hh).unwrap_or(false) {
                c = PathBuf::from(format!("{}.du-xos-{i}", dest.display()));
                i += 1;
            }
            if !c.exists() && std::fs::write(&c, &b).is_ok() {
                cote += 1;
            }
            continue;
        }
        if dest.parent().map(|p| std::fs::create_dir_all(p).is_ok()).unwrap_or(false) && std::fs::write(&dest, &b).is_ok() {
            ecrits += 1;
        } else {
            refuses += 1;
        }
    }
    if !lu.fichiers.is_empty() {
        println!("  {} fichiers : {ecrits} écrit(s), {la} déjà là{}{}", term::vert(term::sym("✓", "+")), if cote > 0 { format!(", {cote} différent(s) posé(s) à côté (.du-xos)") } else { String::new() }, if refuses > 0 { term::jaune(&format!(", {refuses} refusé(s)")) } else { String::new() });
    }
    0
}

/// xb xos <fichier> : recréer le dossier ici (les dossiers, le mode, les fichiers ; le kit natif par le xb JS)
pub fn recreer(f: &Path, args_js: &[String], sans_natif: bool) -> i32 {
    let t = std::fs::read_to_string(f).unwrap_or_else(|e| sortie::stop(&format!("{} : {e}", f.display())));
    let lu = lire_texte(&t);
    if lu.meta.get("genre").and_then(|v| v.as_str()) != Some("dossier") {
        return js::passer(args_js, true).unwrap_or_else(|| sortie::stop("ce .xos n'est pas un dossier xerboxion : le xb JS le lit (pas installé ici)"));
    }
    let r = lire(f, true, false);
    // le mode, le nom de bion, le nexus : repris seulement là où cette machine n'a encore rien choisi ; jamais un jeton (il n'y en a pas)
    let mut k = conf::lire();
    let avant = k.clone();
    let m = |c: &str| lu.meta.get(c).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let nx = m("nexus");
    // Sécu (n1, 07.12) : un .xos reçu ne choisit JAMAIS le nexus (sinon xb maj / xb init partiraient
    // chez celui qui l'a fabriqué). On le montre ; c'est toi qui le poses avec xb init --url.
    if conf::chaine(&k, "url").is_none() && conf::url_sure(&nx) {
        println!("  ◇ ce .xos vient du nexus {} : pour t'y connecter, xb init --url {}", nx.trim_end_matches('/'), nx.trim_end_matches('/'));
    }
    let b = conf::propre_nom(&m("bion"));
    if conf::nom_bion(&k).is_none() && !b.is_empty() {
        k.insert("bion".into(), json!({ "nom": b, "depuis": conf::maintenant() }));
    }
    if let Some(n) = modes::niveau(&m("mode")) {
        if k.get("niveau").is_none() {
            if n.compte && !conf::connecte(&k) {
                println!("{} là-bas le mode était {} : il demande ton compte, {}{}{}", term::jaune(term::sym("◇", "<>")), n.nom, term::cyan("xb init"), term::pale(" (le QR) puis "), term::cyan(&format!("xb mode {}", n.nom)));
            } else {
                k.insert("niveau".into(), json!(n.nom));
            }
        }
    }
    if k != avant {
        if let Err(e) = conf::ecrire(&k) {
            sortie::stop(&format!("écrire {} : {e}", conf::fichier().display()));
        }
        println!("{} {}", term::vert(term::sym("✓", "+")), modes::ligne_niveau(&k));
    }
    if lu.natif.is_some() && !sans_natif {
        // le kit natif de CE système : le xb JS sait l'installer (kitNatif) ; il relit le même .xos (les dossiers et le mode sont déjà là)
        if js::passer(args_js, true).is_none() {
            println!("{} le kit natif : le xb JS l'installe (xb maj, puis xb xos {})", term::jaune(term::sym("△", "!")), f.display());
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_connu() {
        assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256(&[b'a'; 1000]), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }

    #[test]
    fn base64_aller_retour() {
        for n in 0..70u8 {
            let v: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37)).collect();
            assert_eq!(de_b64(&b64(&v)).unwrap(), v);
        }
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert!(de_b64("Zm9v!").is_none());
    }

    #[test]
    fn chemins() {
        assert_eq!(decoder(&coder("atelier/mon ploxion/app.blade.php")).unwrap(), "atelier/mon ploxion/app.blade.php");
        assert!(!coder("a b").contains(' '));
        assert!(chemin_sur("atelier/x/app.blade.php"));
        assert!(!chemin_sur("../x"));
        assert!(!chemin_sur("atelier/../../x"));
        assert!(!chemin_sur("/etc/passwd"));
        assert!(!chemin_sur("etat/xb.json"));
        assert!(!chemin_sur("boxions/labo/a"));
        assert!(!chemin_sur("atelier/.env"));
        assert!(!chemin_sur("atelier/C:x"));
        assert!(!chemin_sur("atelier"));
    }

    #[test]
    fn secrets_reperes() {
        assert!(a_un_jeton(format!("x = 'xj_{}'", "0a".repeat(24)).as_bytes()));
        assert!(!a_un_jeton(b"xj_court"));
        assert!(nom_secret("id_ed25519.pub"));
        assert!(nom_secret("coffre.json"));
        assert!(!nom_secret("app.blade.php"));
    }

    #[test]
    fn octets_et_tailles() {
        assert_eq!(octets("4M"), Some(4 * 1048576));
        assert_eq!(octets("500k"), Some(512000));
        assert_eq!(octets("12"), Some(12));
        assert_eq!(octets("x"), None);
        assert_eq!(taille(1536), "1.5 Ko");
    }
}
