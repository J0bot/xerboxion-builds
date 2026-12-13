//! ◬ Un seul fil de modes (RS-7 05.12 : « xb mode xerboxion, xb mode chill-tekk, xb mode xeroction, xb mode xion, xb mode bion ; au
//! début, c'est xb mode bion »). Un seul état : le champ « niveau » de etat/xb.json, le même que xb.mjs 1.75+ (à côté de « mode »,
//! qui reste le mode d'APPAREIL : capteur, xer, kiosque, ledion… ; ceux-là sont passés au xb JS, qui les installe).
//! Sans niveau noté : bion sans compte, xeroction avec un compte (les appareils déjà reliés, comme avant).
//! Les alias : chill, chilltekk, chill-tech → chill-tekk ; xer-boxion → xerboxion ; les accents ignorés.

use crate::{conf, connexion, glyphes, sortie, term, VERSION};
use serde_json::{json, Map, Value};

pub struct Niveau {
    pub nom: &'static str,
    pub glyphe: &'static str,
    pub ouvre: &'static str,
    pub compte: bool,
}

pub const NIVEAUX: [Niveau; 6] = [
    Niveau { nom: "bion", glyphe: "trion", ouvre: "l'atelier et ses ploxions", compte: false },
    Niveau { nom: "xion", glyphe: "wormion", ouvre: "tes appareils et ton réseau : l'ordion, le maillage", compte: false },
    Niveau { nom: "xeroction", glyphe: "ion", ouvre: "le compte et le nexus", compte: true },
    Niveau { nom: "xerboxion", glyphe: "tsoin", ouvre: "tout", compte: true },
    Niveau { nom: "chill-tekk", glyphe: "portion", ouvre: "tout, habillé chill-tekk ; les tsoins partent quand tu le décides", compte: true },
    // (11.12, RS-7 « rien qui tourne, pas de tsoins et rien, c'est le mode chill ») : ≠ chill-tekk (les tsoins à la main)
    Niveau { nom: "chill", glyphe: "koin", ouvre: "rien ne tourne : aucun tsoin, rien en fond", compte: false },
];

pub fn niveau(nom: &str) -> Option<&'static Niveau> {
    NIVEAUX.iter().find(|n| n.nom == nom)
}

fn sans_accents(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' | 'É' => 'e',
            'à' | 'â' => 'a',
            'î' | 'ï' => 'i',
            'ô' => 'o',
            'ù' | 'û' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect::<String>()
        .to_lowercase()
}

/// Le nom d'un niveau d'après ce qui est tapé (les alias), ou None (un mode d'appareil, ou inconnu).
pub fn normaliser(s: &str) -> Option<&'static str> {
    let s = sans_accents(s.trim());
    let s = match s.as_str() {
        "chilltekk" | "chill-tech" | "chilltech" | "chill_tekk" => "chill-tekk",
        "xer-boxion" => "xerboxion",
        x => x,
    };
    niveau(s).map(|n| n.nom)
}

pub fn niveau_de(k: &Map<String, Value>) -> &'static str {
    conf::chaine(k, "niveau").and_then(|n| niveau(n)).map(|n| n.nom).unwrap_or(if conf::connecte(k) { "xeroction" } else { "bion" })
}

pub fn chill(k: &Map<String, Value>) -> bool {
    niveau_de(k) == "chill-tekk"
}

/// une ligne : le mode, ce qu'il ouvre, connecté ou pas
pub fn ligne_niveau(k: &Map<String, Value>) -> String {
    let n = niveau(niveau_de(k)).unwrap();
    let qui = if conf::connecte(k) {
        format!("{}{}", term::vert("connecté"), term::pale(&format!(" ({})", conf::url(k).trim_start_matches("https://").trim_start_matches("http://"))))
    } else if let Some(b) = conf::nom_bion(k) {
        term::jaune(&format!("bion « {b} », hors ligne"))
    } else {
        term::jaune("pas connecté")
    };
    format!("mode {}{}{}{}", term::cyan(n.nom), term::pale(&format!(" : {}", n.ouvre)), term::pale(" · "), qui)
}

/// l'en-tête de xb : les six glyphes, puis la version et le mode
pub fn entete(k: &Map<String, Value>) -> Vec<String> {
    let mut l: Vec<String> = glyphes::rangee(&glyphes::ENTETE, 20, chill(k), true).into_iter().map(|x| format!("  {x}")).collect();
    l.push(String::new());
    l.push(format!("  {}{}{}", term::cyan(&format!("xb {VERSION}")), term::pale(" · "), ligne_niveau(k)));
    l
}

fn ligne_mode(n: &Niveau, actuel: bool, k: &Map<String, Value>) -> [String; 2] {
    let g = glyphes::lignes(n.glyphe, 8);
    let ch = chill(k);
    let dispo = if !n.compte {
        term::pale("sans compte")
    } else if conf::connecte(k) {
        term::pale("ton compte")
    } else {
        term::jaune("demande ton compte (xb init, le QR)")
    };
    let marque = if actuel { term::vert(term::sym("● ", "* ")) } else { "  ".into() };
    let nom = if actuel { term::cyan(&format!("{:<11}", n.nom)) } else { format!("{:<11}", n.nom) };
    let blanc = " ".repeat(glyphes::largeur(8));
    let l2 = g.get(1).cloned().unwrap_or(blanc.clone());
    // en ASCII le glyphe a 4 lignes : les deux premières suffisent à côté du nom
    [format!("  {}  {marque}{nom} {}", glyphes::colorer(n.glyphe, &g[0], ch), n.ouvre), format!("  {}    {}{dispo}", glyphes::colorer(n.glyphe, &l2, ch), " ".repeat(12))]
}

pub fn lister(json_out: bool) {
    let k = conf::lire();
    let n0 = niveau_de(&k);
    if json_out {
        let l: Vec<Value> = NIVEAUX.iter().map(|n| json!({ "nom": n.nom, "glyphe": n.glyphe, "ouvre": n.ouvre, "compte": n.compte, "actuel": n.nom == n0 })).collect();
        println!("{}", json!({ "ok": true, "niveau": n0, "connecte": conf::connecte(&k), "bion": conf::nom_bion(&k), "niveaux": l }));
        return;
    }
    println!("{}{}", term::cyan(&format!("{} ton mode", term::sym("◬", "/.\\"))), term::pale("  (xb mode <nom>)"));
    for n in NIVEAUX.iter() {
        for l in ligne_mode(n, n.nom == n0, &k) {
            println!("{l}");
        }
    }
    println!();
    modes_appareil(&k);
}

/// les modes de cet appareil (ce qu'il fait), servis par le labo : /downloads/xb/modes.json ; les installer reste au xb JS
fn modes_appareil(k: &Map<String, Value>) {
    let base = conf::url(k);
    let m = connexion::requete(connexion::agent(8).get(&format!("{base}/downloads/xb/modes.json")), None).ok().filter(|(c, _)| *c == 200).map(|(_, j)| j);
    let Some(m) = m.as_ref().and_then(|j| j["modes"].as_object()) else {
        println!("{}", term::pale(&format!("{} les modes de cet appareil : le labo ne répond pas (réseau ?), plus tard", term::sym("▣", "#"))));
        return;
    };
    let en_cours = conf::chaine(k, "mode").unwrap_or("capteur");
    println!("{}{}", term::cyan(&format!("{} les modes de cet appareil", term::sym("▣", "#"))), term::pale(&format!("  (ce qu'il fait ; en cours : {en_cours})")));
    for (n, v) in m {
        let g = v["glyphe"].as_str().filter(|_| term::t().utf8).unwrap_or("-");
        println!("  {g} {n:<10} {}", v["quoi"].as_str().unwrap_or("").replace(" — ", " : "));
    }
}

pub struct Choix {
    pub nom: &'static str,
    pub nom_bion: Option<String>,
    pub json: bool,
}

pub fn choisir(c: Choix) -> i32 {
    let n = niveau(c.nom).unwrap();
    let tty = term::interactif() && !c.json;
    if c.nom == "xeroction" && !c.json {
        println!("{}", term::pale("  une machine prêtée : xb xeroction qr (coord le temps d'un usage, rien n'est gardé ici)"));
    }
    if n.compte && !conf::connecte(&conf::lire()) {
        if c.json {
            println!("{}", json!({ "ok": false, "erreur": format!("le mode {} demande ton compte : xb init", c.nom) }));
            return 1;
        }
        println!("{} le mode {} demande ton compte : {}{}", term::jaune(term::sym("◇", "<>")), c.nom, term::cyan("xb init"), term::pale(" (un QR à scanner avec ton téléphone)"));
        if !tty || !connexion::oui_non("  le QR maintenant ?", true) {
            return 1;
        }
        if let Err(e) = connexion::init(connexion::Init { url: None, nom: None, jeton: None }) {
            sortie::stop(&e);
        }
        if !conf::connecte(&conf::lire()) {
            return 1;
        }
    }
    let mut k = conf::lire();
    if c.nom == "bion" && !conf::connecte(&k) && conf::nom_bion(&k).is_none() {
        let mut nb = conf::propre_nom(c.nom_bion.as_deref().unwrap_or(""));
        if nb.is_empty() && tty {
            nb = conf::propre_nom(&connexion::question(&format!("{} ton nom de bion : ", term::cyan(term::sym("◇", "<>")))));
        }
        if nb.is_empty() {
            nb = conf::propre_nom(&std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default());
        }
        if nb.is_empty() {
            nb = "bion".into();
        }
        k.insert("bion".into(), json!({ "nom": nb, "depuis": conf::maintenant() }));
    }
    k.insert("niveau".into(), json!(c.nom));
    if let Err(e) = conf::ecrire(&k) {
        sortie::stop(&format!("écrire {} : {e}", conf::fichier().display()));
    }
    crate::dossier::preparer(&k, false);
    if c.json {
        println!("{}", json!({ "ok": true, "niveau": c.nom, "ouvre": n.ouvre }));
        return 0;
    }
    let g = glyphes::lignes(n.glyphe, 8);
    let ch = c.nom == "chill-tekk";
    println!("  {}  {} mode {} : {}", glyphes::colorer(n.glyphe, &g[0], ch), term::vert("✓"), term::cyan(c.nom), n.ouvre);
    let suite = if c.nom == "bion" && !conf::connecte(&k) {
        format!("bion « {} » ; le compte quand tu veux : xb init (le QR)", conf::nom_bion(&k).unwrap_or_default())
    } else {
        "xb : le xer terminal".to_string()
    };
    println!("  {}    {}", glyphes::colorer(n.glyphe, g.get(1).map(|s| s.as_str()).unwrap_or(""), ch), term::pale(&suite));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_des_modes() {
        assert_eq!(normaliser("chill"), Some("chill"));   // (11.12) chill ≠ chill-tekk
        assert_eq!(normaliser("chilltekk"), Some("chill-tekk"));
        assert_eq!(normaliser("Chill-Tech"), Some("chill-tekk"));
        assert_eq!(normaliser("XERBOXION"), Some("xerboxion"));
        assert_eq!(normaliser("xéroction"), Some("xeroction"));
        assert_eq!(normaliser("kiosque"), None);
        assert_eq!(normaliser("relancer"), None);
    }

    #[test]
    fn niveau_par_defaut_comme_le_js() {
        let mut k = Map::new();
        assert_eq!(niveau_de(&k), "bion");
        k.insert("url".into(), json!("https://labo.j0bot.ch"));
        k.insert("jeton".into(), json!("xj_x"));
        assert_eq!(niveau_de(&k), "xeroction");
        k.insert("niveau".into(), json!("chill-tekk"));
        assert_eq!(niveau_de(&k), "chill-tekk");
        k.insert("niveau".into(), json!("inconnu"));
        assert_eq!(niveau_de(&k), "xeroction");
    }
}
