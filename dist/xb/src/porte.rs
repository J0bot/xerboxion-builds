//! ⚿ La porte : la clé USB la tient (12.12.2026). RS-7, en faisant vérifier la sécurité du réseau : « si pas de clé USB, on peut rien
//! faire ». Tout ce qui, depuis le réseau, agit sur cette machine ou sur le monde ne fait rien tant que TA clé USB n'est pas branchée ICI :
//! le bion qui tape au clavier ou bouge la souris (xb bion manette), les roues de Käki (xb rosa conduire), les lumières (xb pilote), le pad
//! du téléphone et /bion (le lien de l'ordion). La clé retirée : tout s'arrête dans la seconde (les touches relâchées, Käki arrêtée).
//!   xb usb appairer [--cle E:]   pose un jeton aléatoire sur la clé (<clé>/xerboxion/porte.id) ; ici, seulement son empreinte
//!                                (etat/porte.json). Plusieurs clés peuvent ouvrir la même machine (appairer chacune)
//!   xb usb porte                 la porte de cette machine : ouverte (la clé est là) ou fermée
//! Pas de clé appairée sur cette machine : la porte reste fermée. Une autre clé xerboxion (sans le jeton, ou avec un autre) n'ouvre rien.
//! Pourquoi une clé et pas le réseau : un paquet peut venir de n'importe où (le Wi-Fi, le VPN, un autre PC qui se fait passer pour le
//! bion) ; une clé branchée, il faut être là.
use crate::{conf, term};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const JETON: &str = "porte.id";

fn fichier() -> PathBuf {
    conf::home().join("etat").join("porte.json")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// les empreintes (SHA-256 du jeton) des clés appairées à cette machine
pub fn empreintes() -> Vec<String> {
    std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["cles"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()))
        .unwrap_or_default()
}

/// la clé (parmi `racines`) dont le jeton a une de ces empreintes
pub fn cle_parmi(racines: &[PathBuf], empreintes: &[String]) -> Option<PathBuf> {
    if empreintes.is_empty() { return None; }
    racines.iter().find(|r| {
        std::fs::read_to_string(r.join("xerboxion").join(JETON)).map(|t| t.trim().len() >= 32 && empreintes.contains(&hex(&Sha256::digest(t.trim().as_bytes())))).unwrap_or(false)
    }).cloned()
}

static VU: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

/// la porte est-elle ouverte (une clé appairée branchée ici) ? Regardé au plus une fois par seconde : les boucles du bion peuvent
/// demander à chaque paquet.
pub fn ouverte() -> bool {
    if let Ok(g) = VU.lock() {
        if let Some((t, o)) = *g { if t.elapsed() < Duration::from_secs(1) { return o; } }
    }
    let o = cle_parmi(&crate::usb::cles(), &empreintes()).is_some();
    if let Ok(mut g) = VU.lock() { *g = Some((Instant::now(), o)); }
    o
}

/// pour dire seulement les changements (la clé arrive, la clé part)
pub struct Suivi(Option<bool>);
impl Suivi {
    pub fn new() -> Self { Suivi(None) }
    /// la porte maintenant, et Some(nouvel état) si elle vient de changer
    pub fn regarder(&mut self) -> (bool, Option<bool>) {
        let o = ouverte();
        let change = (self.0 != Some(o)).then_some(o);
        self.0 = Some(o);
        (o, change)
    }
}

/// la phrase d'un changement, la même partout
pub fn dire(ouverte: bool, quoi: &str) {
    if ouverte {
        println!("\r  {} la clé USB est là : {quoi} agit                                  ", term::vert("⚿"));
    } else if empreintes().is_empty() {
        println!("\r  {} porte fermée : aucune clé USB appairée à cette machine (xb usb appairer, la clé branchée) ; {quoi} ne fait rien", term::rouge("⚿"));
    } else {
        println!("\r  {} porte fermée : ta clé USB n'est pas branchée ici ; {quoi} ne fait rien                ", term::rouge("⚿"));
    }
}

pub fn appairer(cle: Option<String>) -> i32 {
    let racines = crate::usb::cles();
    let choisie: Option<PathBuf> = match cle {
        Some(c) => Some(PathBuf::from(if cfg!(windows) && c.len() == 2 && c.ends_with(':') { format!("{c}\\") } else { c })),
        None if racines.len() == 1 => Some(racines[0].clone()),
        None => None,
    };
    let Some(r) = choisie else {
        if racines.is_empty() { println!("  ✗ aucune clé xerboxion branchée (une clé avec un dossier « xerboxion » à sa racine : xb usb installer)"); }
        else { println!("  ✗ {} clés branchées : laquelle ? xb usb appairer --cle <lettre:>", racines.len()); }
        return 1;
    };
    let dossier = r.join("xerboxion");
    if !dossier.is_dir() { println!("  ✗ {} n'a pas de dossier xerboxion (xb usb installer --cle …)", r.display()); return 1; }
    let f = dossier.join(JETON);
    // la clé a déjà un jeton (appairée à une autre machine) : on le garde, la même clé ouvre plusieurs machines
    let jeton = match std::fs::read_to_string(&f).map(|t| t.trim().to_string()) {
        Ok(t) if t.len() >= 32 => t,
        _ => {
            let mut j = [0u8; 32];
            if getrandom::getrandom(&mut j).is_err() { println!("  ✗ pas d'aléa du système"); return 1; }
            let t = hex(&j);
            if std::fs::write(&f, &t).is_err() { println!("  ✗ je n'arrive pas à écrire sur la clé ({})", f.display()); return 1; }
            t
        }
    };
    let e = hex(&Sha256::digest(jeton.as_bytes()));
    let mut l = empreintes();
    if !l.contains(&e) { l.push(e); }
    let _ = std::fs::create_dir_all(conf::home().join("etat"));
    if std::fs::write(fichier(), serde_json::json!({ "cles": l }).to_string()).is_err() { println!("  ✗ je n'arrive pas à écrire {}", fichier().display()); return 1; }
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(fichier(), std::fs::Permissions::from_mode(0o600)); }
    if let Ok(mut g) = VU.lock() { *g = None; }
    println!("  {} la clé {} ouvre maintenant cette machine ({} clé(s) appairée(s)) ; retirée : le bion, Käki et les lumières ne font plus rien", term::vert("⚿"), r.display(), l.len());
    0
}

pub fn etat() -> i32 {
    let l = empreintes();
    let la = cle_parmi(&crate::usb::cles(), &l);
    match (&la, l.is_empty()) {
        (_, true) => println!("  {} porte fermée : aucune clé appairée (xb usb appairer, la clé branchée)", term::rouge("⚿")),
        (Some(r), _) => println!("  {} porte ouverte : la clé {} est là ({} clé(s) appairée(s))", term::vert("⚿"), r.display(), l.len()),
        (None, _) => println!("  {} porte fermée : aucune des {} clé(s) appairée(s) n'est branchée", term::rouge("⚿"), l.len()),
    }
    if la.is_some() { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cle(nom: &str, jeton: Option<&str>) -> PathBuf {
        let r = std::env::temp_dir().join(format!("xb-porte-{}-{nom}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("xerboxion")).unwrap();
        if let Some(j) = jeton { std::fs::write(r.join("xerboxion").join(JETON), j).unwrap(); }
        r
    }

    #[test]
    fn seule_la_cle_appairee_ouvre() {
        let j = "a".repeat(64);
        let e = hex(&Sha256::digest(j.as_bytes()));
        let bonne = cle("bonne", Some(&j));
        let autre = cle("autre", Some(&"b".repeat(64)));
        let vide = cle("vide", None);
        assert_eq!(cle_parmi(&[autre.clone(), vide.clone(), bonne.clone()], &[e.clone()]), Some(bonne.clone()), "la bonne clé, parmi d'autres");
        assert_eq!(cle_parmi(&[autre.clone(), vide.clone()], &[e.clone()]), None, "une autre clé xerboxion n'ouvre rien");
        assert_eq!(cle_parmi(&[bonne.clone()], &[]), None, "rien d'appairé : fermée, même avec une clé");
        assert_eq!(cle_parmi(&[], &[e]), None, "pas de clé : fermée");
        let courte = cle("courte", Some("abc"));
        assert_eq!(cle_parmi(&[courte.clone()], &[hex(&Sha256::digest(b"abc"))]), None, "un jeton trop court ne compte pas");
        for r in [bonne, autre, vide, courte] { let _ = std::fs::remove_dir_all(r); }
    }
}
