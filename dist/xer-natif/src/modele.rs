//! Les TYPES lus depuis le xion — tolérants : un champ absent, nul ou d'un autre type ne fait jamais
//! échouer tout l'instantané (`de_texte` / `de_nombre` acceptent chaîne, nombre, booléen, nul).
//!
//! Instantané XUI (contrat = XerploxionSnapshot d'iOS, ios/Sources/XerploxionShared/XerploxionShared.swift) :
//! `{v:1, quand: ISO, node:{node_id?, xerion?}, hud:{id, nom, elements:[{id, nom, icone}]},
//!   ploxions:[{id, name, icon, items:[{p, kind:'stat'|'gauge'|'action'|'list'|'text', label, value, unit, min,
//!   max, items:[…], act:{port, payload}}]}]}` — publié par le xer web dans `POST /store/xui/snapshot`.
//! La forme iOS (`consoles[].panneaux[]`, `title`, `acts`) est acceptée aussi (aplatie en `ploxions`).
//!
//! Miroirs (`GET /boxions`, plan dossier-xerboxion-v0 §2 : `<home>/boxions/<nom>/` = miroir tiré d'un autre boxion) :
//! `[{nom, url, dernier_import:{quand, fichiers, octets, sautes, erreurs:[…], duree_s}|null, en_cours}]`, et
//! l'événement de progression du bus (topic `boxions.import`) : `{nom, phase:fs|boxion|fini|erreur, fichier, fait,
//! total, octets}` — payload JSON dans `Evenement.payload` (chaîne ou objet, les deux sont acceptés).

use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Un texte depuis n'importe quelle valeur JSON (nul → vide, objet → son label/name/title/value).
pub fn texte(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => (if *b { "oui" } else { "non" }).to_string(),
        Value::Object(o) => o
            .get("label")
            .or_else(|| o.get("name"))
            .or_else(|| o.get("title"))
            .or_else(|| o.get("value"))
            .map(texte)
            .unwrap_or_else(|| v.to_string()),
        Value::Array(a) => a.iter().map(texte).collect::<Vec<_>>().join(", "),
    }
}

fn de_texte<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(texte(&Value::deserialize(d)?))
}

fn nombre(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().replace(',', ".").parse::<f64>().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn de_nombre<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Ok(nombre(&Value::deserialize(d)?))
}

/// `null` (ou absent) → la valeur par défaut, pour les listes et les sous-objets : le bion publie `node: null`
/// quand jOSAppareil manque, et `#[serde(default)]` ne couvre que le champ ABSENT, pas le `null`.
fn de_defaut<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

// ───────────────────────────── /healthz ─────────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Sante {
    #[serde(deserialize_with = "de_texte")]
    pub status: String,
    pub uptime: u64,
    pub ploxions: usize,
    #[serde(deserialize_with = "de_texte")]
    pub commit: String,
    #[serde(deserialize_with = "de_texte")]
    pub node_id: String,
    pub mode: Option<String>,
    #[serde(rename = "type")]
    pub type_: Option<String>,
    pub home: Option<String>,
    pub xerion: Option<String>,
}

// ───────────────────────────── instantané XUI ─────────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Act {
    pub label: Option<String>,
    #[serde(deserialize_with = "de_texte")]
    pub port: String,
    pub payload: Value,
}

impl Act {
    /// Le payload tel qu'il part sur le bus : une chaîne telle quelle, un objet sérialisé, nul → vide.
    pub fn payload_texte(&self) -> String {
        match &self.payload {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            autre => autre.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Item {
    #[serde(deserialize_with = "de_nombre")]
    pub p: Option<f64>,
    #[serde(deserialize_with = "de_texte")]
    pub kind: String,
    #[serde(deserialize_with = "de_texte")]
    pub label: String,
    pub value: Value,
    #[serde(deserialize_with = "de_texte")]
    pub unit: String,
    #[serde(deserialize_with = "de_nombre")]
    pub min: Option<f64>,
    #[serde(deserialize_with = "de_nombre")]
    pub max: Option<f64>,
    #[serde(deserialize_with = "de_defaut")]
    pub items: Vec<Value>,
    pub act: Option<Act>,
}

/// Un sous-item de liste tel qu'il s'affiche : `{label, value}` → « label · value », sinon son texte.
pub fn sous_item(v: &Value) -> String {
    if let Value::Object(o) = v {
        let l = o.get("label").map(texte).unwrap_or_default();
        let x = o.get("value").map(texte).unwrap_or_default();
        return match (l.is_empty(), x.is_empty()) {
            (false, false) => format!("{l} · {x}"),
            (false, true) => l,
            (true, false) => x,
            (true, true) => texte(v),
        };
    }
    texte(v)
}

impl Item {
    pub fn priorite(&self) -> u32 {
        self.p.map(|p| p.max(1.0) as u32).unwrap_or(3)
    }
    pub fn valeur(&self) -> String {
        texte(&self.value)
    }
    /// 0…1 pour une jauge (None si la valeur n'est pas un nombre ou si les bornes sont dégénérées).
    pub fn ratio(&self) -> Option<f32> {
        let v = nombre(&self.value)?;
        let lo = self.min.unwrap_or(0.0);
        let hi = self.max.unwrap_or(100.0);
        if hi <= lo {
            return None;
        }
        Some(((v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Describe {
    #[serde(deserialize_with = "de_defaut")]
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Ploxion {
    #[serde(deserialize_with = "de_texte")]
    pub id: String,
    #[serde(alias = "title", deserialize_with = "de_texte")]
    pub name: String,
    #[serde(alias = "icone", deserialize_with = "de_texte")]
    pub icon: String,
    #[serde(deserialize_with = "de_defaut")]
    pub items: Vec<Item>,
    /// Forme `{describe:{items}}` (plan §« d'où viennent les données ») — fusionnée dans `items`.
    pub describe: Option<Describe>,
    /// Forme iOS : les actions à part — transformées en items `action`.
    #[serde(deserialize_with = "de_defaut")]
    pub acts: Vec<Act>,
}

impl Ploxion {
    fn normaliser(&mut self) {
        if self.items.is_empty() {
            if let Some(d) = self.describe.take() {
                self.items = d.items;
            }
        }
        if !self.acts.is_empty() && !self.items.iter().any(|i| i.kind == "action") {
            for a in self.acts.drain(..) {
                self.items.push(Item {
                    p: Some(2.0),
                    kind: "action".into(),
                    label: a.label.clone().unwrap_or_else(|| a.port.clone()),
                    act: Some(a),
                    ..Default::default()
                });
            }
        }
        if self.name.is_empty() {
            self.name = self.id.clone();
        }
        // Coupe du contrat : p ≤ 3, triés par priorité, 8 items max.
        self.items.retain(|i| i.priorite() <= 3);
        self.items.sort_by_key(|i| i.priorite());
        self.items.truncate(8);
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Element {
    #[serde(deserialize_with = "de_texte")]
    pub id: String,
    #[serde(alias = "name", alias = "label", deserialize_with = "de_texte")]
    pub nom: String,
    #[serde(alias = "icon", deserialize_with = "de_texte")]
    pub icone: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Hud {
    #[serde(deserialize_with = "de_texte")]
    pub id: String,
    #[serde(alias = "name", deserialize_with = "de_texte")]
    pub nom: String,
    #[serde(deserialize_with = "de_defaut")]
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Node {
    pub node_id: Option<String>,
    pub xerion: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Console {
    #[serde(deserialize_with = "de_defaut")]
    pub panneaux: Vec<Ploxion>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    #[serde(deserialize_with = "de_nombre")]
    pub v: Option<f64>,
    #[serde(deserialize_with = "de_texte")]
    pub id: String,
    #[serde(deserialize_with = "de_texte")]
    pub quand: String,
    /// Forme iOS (`at` en ms epoch) — gardée pour trier si `quand` manque.
    #[serde(deserialize_with = "de_nombre")]
    pub at: Option<f64>,
    #[serde(deserialize_with = "de_defaut")]
    pub node: Node,
    pub hud: Option<Hud>,
    #[serde(deserialize_with = "de_defaut")]
    pub ploxions: Vec<Ploxion>,
    #[serde(deserialize_with = "de_defaut")]
    pub consoles: Vec<Console>,
    /// Nombre de documents fusionnés (un par fenêtre publieuse) — pas dans le JSON.
    #[serde(skip)]
    pub docs: usize,
}

impl Snapshot {
    /// FUSIONNE les documents de la collection (le bion publie UN doc par fenêtre : `courant`, `courant-ecran2`,
    /// `px-<id>`…) : le plus récent (`quand`) donne l'enveloppe (quand, node, hud), puis les ploxions de tous,
    /// dans l'ordre du plus récent au plus ancien, sans doublon d'id, 80 max. `None` si la liste est vide.
    pub fn fusionner(docs: Vec<Snapshot>) -> Option<Snapshot> {
        let mut docs: Vec<Snapshot> = docs.into_iter().map(Snapshot::normaliser).collect();
        docs.sort_by(|a, b| b.cle_recence().cmp(&a.cle_recence()));
        let mut it = docs.into_iter();
        let mut base = it.next()?;
        base.docs = 1;
        let mut vus: std::collections::HashSet<String> = base.ploxions.iter().map(|p| p.id.clone()).collect();
        for d in it {
            base.docs += 1;
            if base.hud.is_none() {
                base.hud = d.hud;
            }
            if base.node.node_id.is_none() {
                base.node.node_id = d.node.node_id;
            }
            if base.node.xerion.is_none() {
                base.node.xerion = d.node.xerion;
            }
            for p in d.ploxions {
                if vus.insert(p.id.clone()) {
                    base.ploxions.push(p);
                }
            }
        }
        base.ploxions.truncate(80);
        Some(base)
    }

    /// Aplatit la forme iOS, fusionne `describe`, applique la coupe (p ≤ 3, 8 items, 80 ploxions).
    pub fn normaliser(mut self) -> Self {
        if self.ploxions.is_empty() && !self.consoles.is_empty() {
            let mut vus = std::collections::HashSet::new();
            for c in self.consoles.drain(..) {
                for p in c.panneaux {
                    if vus.insert(p.id.clone()) {
                        self.ploxions.push(p);
                    }
                }
            }
        }
        for p in self.ploxions.iter_mut() {
            p.normaliser();
        }
        self.ploxions.truncate(80);
        if self.quand.is_empty() {
            if let Some(ms) = self.at {
                self.quand = format!("epoch {}", (ms / 1000.0) as u64);
            }
        }
        self
    }

    /// Clé de tri « le plus récent gagne » (ISO 8601 se compare en texte ; sinon `at`).
    pub fn cle_recence(&self) -> (String, u64) {
        (self.quand.clone(), self.at.unwrap_or(0.0) as u64)
    }
}

// ───────────────────────────── /fichiers ─────────────────────────────

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Entree {
    #[serde(deserialize_with = "de_texte")]
    pub name: String,
    #[serde(rename = "type", deserialize_with = "de_texte")]
    pub type_: String,
    #[serde(deserialize_with = "de_texte")]
    pub path: String,
    pub size: u64,
    pub mtime: u64,
    #[serde(deserialize_with = "de_texte")]
    pub mime: String,
}

impl Entree {
    pub fn est_dossier(&self) -> bool {
        self.type_ == "dir"
    }
    pub fn taille_lisible(&self) -> String {
        taille_lisible(self.size)
    }
}

/// « 12 o », « 3.4 Kio », « 1.2 Mio », « 2.00 Gio ».
pub fn taille_lisible(octets: u64) -> String {
    let s = octets as f64;
    if s < 1024.0 {
        format!("{octets} o")
    } else if s < 1024.0 * 1024.0 {
        format!("{:.1} Kio", s / 1024.0)
    } else if s < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} Mio", s / 1024.0 / 1024.0)
    } else {
        format!("{:.2} Gio", s / 1024.0 / 1024.0 / 1024.0)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Listing {
    #[serde(deserialize_with = "de_texte")]
    pub racine: String,
    #[serde(deserialize_with = "de_texte")]
    pub dir: String,
    #[serde(deserialize_with = "de_defaut")]
    pub entries: Vec<Entree>,
}

// ───────────────────────────── /boxions (miroirs) ─────────────────────────────

/// Un entier depuis nombre, chaîne ou nul (nul / négatif / non numérique → 0).
fn de_entier<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    Ok(nombre(&Value::deserialize(d)?).map(|n| n.max(0.0) as u64).unwrap_or(0))
}

/// Un booléen depuis booléen, nombre (≠ 0), chaîne (« 1 », « true », « oui ») ou nul (→ faux).
fn de_bool<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Bool(b) => b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "oui" | "vrai"),
        _ => false,
    })
}

/// Le texte d'une erreur d'import : une chaîne telle quelle, un objet `{fichier, erreur}` → « fichier : erreur ».
fn erreur_texte(v: &Value) -> String {
    if let Value::Object(o) = v {
        let f = o.get("fichier").or_else(|| o.get("path")).map(texte).unwrap_or_default();
        let e = o.get("erreur").or_else(|| o.get("error")).or_else(|| o.get("message")).map(texte).unwrap_or_default();
        match (f.is_empty(), e.is_empty()) {
            (false, false) => return format!("{f} : {e}"),
            (false, true) => return f,
            (true, false) => return e,
            (true, true) => {}
        }
    }
    texte(v)
}

/// Une liste de textes (nul → vide, une valeur seule → un élément, objets → `erreur_texte`).
fn de_textes<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Null => Vec::new(),
        Value::Array(a) => a.iter().map(erreur_texte).filter(|s| !s.is_empty()).collect(),
        autre => vec![erreur_texte(&autre)].into_iter().filter(|s| !s.is_empty()).collect(),
    })
}

/// Le bilan du dernier import d'un boxion (`dernier_import` de `GET /boxions`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DernierImport {
    #[serde(deserialize_with = "de_texte")]
    pub quand: String,
    #[serde(deserialize_with = "de_entier")]
    pub fichiers: u64,
    #[serde(deserialize_with = "de_entier")]
    pub octets: u64,
    #[serde(deserialize_with = "de_entier")]
    pub sautes: u64,
    #[serde(deserialize_with = "de_textes")]
    pub erreurs: Vec<String>,
    #[serde(deserialize_with = "de_nombre")]
    pub duree_s: Option<f64>,
}

impl DernierImport {
    /// « 22.09 10:00 » depuis un ISO 8601 (`2026-09-22T10:00:00Z`), sinon le texte tel quel (coupé à 19).
    pub fn quand_lisible(&self) -> String {
        let q = self.quand.trim();
        if q.len() >= 16 && q.as_bytes()[4] == b'-' && q.as_bytes()[7] == b'-' && (q.as_bytes()[10] == b'T' || q.as_bytes()[10] == b' ') {
            return format!("{}.{} {}", &q[8..10], &q[5..7], &q[11..16]);
        }
        q.chars().take(19).collect()
    }
    /// « 42 fichiers · 1.2 Mio · 3 sautés · 1 erreur · 2.5 s ».
    pub fn bilan(&self) -> String {
        let mut parts = vec![format!("{} fichier(s)", self.fichiers), taille_lisible(self.octets)];
        if self.sautes > 0 {
            parts.push(format!("{} sauté(s)", self.sautes));
        }
        if !self.erreurs.is_empty() {
            parts.push(format!("{} erreur(s)", self.erreurs.len()));
        }
        if let Some(d) = self.duree_s {
            parts.push(format!("{d:.1} s"));
        }
        parts.join(" · ")
    }
}

/// Un boxion miroir déclaré au xion (`<home>/boxions/<nom>/`, tiré de `url` avec un jeton d'accès du labo).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Boxion {
    #[serde(deserialize_with = "de_texte")]
    pub nom: String,
    #[serde(deserialize_with = "de_texte")]
    pub url: String,
    pub dernier_import: Option<DernierImport>,
    #[serde(deserialize_with = "de_bool")]
    pub en_cours: bool,
}

/// Un nom de boxion : la MÊME règle que le cœur (`home::nom_boxion_ok`) — `[a-z0-9_-]{1,40}`, minuscules
/// (un nom de dossier identique sur Linux, macOS et Windows). Le cœur répond 400 sinon.
pub fn nom_boxion_ok(nom: &str) -> bool {
    let n = nom.trim();
    !n.is_empty()
        && n.len() <= 40
        && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// La progression d'un import, telle que le xion la publie sur le bus (topic `boxions.import`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ImportProgres {
    #[serde(deserialize_with = "de_texte")]
    pub nom: String,
    /// `fs` (le dossier /fs du labo), `boxion` (le silo /px/boxion/files), `fini`, `erreur`.
    #[serde(deserialize_with = "de_texte")]
    pub phase: String,
    #[serde(deserialize_with = "de_texte")]
    pub fichier: String,
    #[serde(deserialize_with = "de_entier")]
    pub fait: u64,
    #[serde(deserialize_with = "de_entier")]
    pub total: u64,
    #[serde(deserialize_with = "de_entier")]
    pub octets: u64,
    /// Le message quand `phase == erreur` (facultatif).
    #[serde(alias = "message", deserialize_with = "de_texte")]
    pub erreur: String,
}

impl ImportProgres {
    pub const TOPIC: &'static str = "boxions.import";

    /// Depuis un événement du bus : `None` si ce n'est pas un `boxions.import` lisible (topic autre, payload
    /// qui n'est pas du JSON, ou sans `nom`).
    pub fn depuis(ev: &Evenement) -> Option<ImportProgres> {
        if ev.topic != Self::TOPIC {
            return None;
        }
        let p: ImportProgres = serde_json::from_str(ev.payload.trim()).ok()?;
        if p.nom.is_empty() {
            return None;
        }
        Some(p)
    }

    pub fn termine(&self) -> bool {
        matches!(self.phase.as_str(), "fini" | "erreur")
    }

    /// 0…1 (None tant que le total est inconnu).
    pub fn ratio(&self) -> Option<f32> {
        (self.total > 0).then(|| (self.fait as f32 / self.total as f32).clamp(0.0, 1.0))
    }

    /// « labo · fs 3/10 · 2.0 Kio · docs/a.txt » (journal et barre de progression).
    pub fn ligne(&self) -> String {
        let mut s = format!("{} · {}", self.nom, self.phase);
        if self.total > 0 || self.fait > 0 {
            s.push_str(&format!(" {}/{}", self.fait, self.total));
        }
        if self.octets > 0 {
            s.push_str(&format!(" · {}", taille_lisible(self.octets)));
        }
        if !self.fichier.is_empty() {
            s.push_str(&format!(" · {}", self.fichier));
        }
        if !self.erreur.is_empty() {
            s.push_str(&format!(" · {}", self.erreur));
        }
        s
    }
}

// ───────────────────────────── /events ─────────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Evenement {
    pub seq: u64,
    #[serde(deserialize_with = "de_texte")]
    pub kind: String,
    #[serde(deserialize_with = "de_texte")]
    pub from: String,
    #[serde(deserialize_with = "de_texte")]
    pub topic: String,
    #[serde(deserialize_with = "de_texte")]
    pub payload: String,
    #[serde(deserialize_with = "de_texte")]
    pub note: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instantane_contrat_et_forme_ios() {
        let s: Snapshot = serde_json::from_str(r#"{"v":1,"quand":"2026-09-19T20:00:00Z","hud":{"id":"h","nom":"pont","elements":[{"id":"a","nom":"A","icone":"🧭"}]},
            "ploxions":[{"id":"chrono","name":"Chrono","icon":"⏱","items":[
              {"p":1,"kind":"stat","label":"temps","value":12.5,"unit":"s"},
              {"p":4,"kind":"stat","label":"caché","value":"x"},
              {"p":2,"kind":"gauge","label":"niveau","value":"50","min":0,"max":200},
              {"p":2,"kind":"action","label":"go","act":{"port":"ploxion.chrono.cmd","payload":{"cmd":"start"}}}]}]}"#).unwrap();
        let s = s.normaliser();
        assert_eq!(s.ploxions.len(), 1);
        let p = &s.ploxions[0];
        assert_eq!(p.items.len(), 3, "p=4 coupé");
        assert_eq!(p.items[0].valeur(), "12.5");
        assert_eq!(p.items[1].ratio(), Some(0.25));
        assert_eq!(p.items[2].act.as_ref().unwrap().payload_texte(), r#"{"cmd":"start"}"#);
        assert_eq!(s.hud.unwrap().elements[0].nom, "A");

        let ios = serde_json::from_str::<Snapshot>(r#"{"v":1,"at":1758300000000,"consoles":[{"id":"c","title":"C","icon":"","panneaux":[
            {"id":"four","title":"Four","icon":"🔥","items":[{"p":1,"kind":"stat","label":"T","value":"180","unit":"°C"}],"acts":[{"label":"stop","port":"ploxion.four.cmd","payload":"{\"cmd\":\"stop\"}"}]}]}]}"#).unwrap().normaliser();
        assert_eq!(ios.ploxions.len(), 1);
        assert_eq!(ios.ploxions[0].name, "Four");
        assert_eq!(ios.ploxions[0].items.len(), 2);
        assert_eq!(ios.ploxions[0].items[1].kind, "action");
        assert!(ios.quand.starts_with("epoch "));
    }

    #[test]
    fn champs_nuls_tolerés() {
        let s = serde_json::from_str::<Snapshot>(r#"{"ploxions":[{"id":"x","name":null,"icon":null,"items":[{"kind":null,"label":null,"value":null,"unit":null,"min":"a"}]}]}"#).unwrap().normaliser();
        assert_eq!(s.ploxions[0].name, "x");
        assert_eq!(s.ploxions[0].items[0].priorite(), 3);
        let e: Evenement = serde_json::from_str(r#"{"seq":3,"kind":"emit","from":"a","topic":"t","payload":null,"note":""}"#).unwrap();
        assert_eq!(e.seq, 3);
        // le bion publie `node: null` sans jOSAppareil, `hud: null` sans jOSHud ; `items` absent hors des listes
        let s = serde_json::from_str::<Snapshot>(r#"{"v":"1","quand":"2026-09-19T20:00:00Z","node":null,"hud":null,"ploxions":[{"id":"a","name":"A","icon":null,"items":null}],"consoles":null}"#)
            .expect("node/hud/items nuls tolérés")
            .normaliser();
        assert_eq!(s.ploxions.len(), 1);
        assert!(s.node.node_id.is_none() && s.hud.is_none());
        assert_eq!(sous_item(&serde_json::json!({"label":"mar","value":22})), "mar · 22");
        assert_eq!(sous_item(&serde_json::json!("x")), "x");
    }

    #[test]
    fn fusion_des_documents() {
        let a = serde_json::from_str::<Snapshot>(r#"{"v":1,"id":"px-meteo","quand":"2026-09-19T21:00:00Z","node":null,"hud":null,"ploxions":[{"id":"meteo","name":"Météo 2","items":[]}]}"#).unwrap();
        let b = serde_json::from_str::<Snapshot>(r#"{"v":1,"id":"courant","quand":"2026-09-19T20:00:00Z","node":{"xerion":"moi"},"hud":{"id":"h","nom":"H"},"ploxions":[{"id":"chrono","name":"Chrono","items":[]},{"id":"meteo","name":"Météo 1","items":[]}]}"#).unwrap();
        let f = Snapshot::fusionner(vec![b, a]).expect("2 docs");
        assert_eq!(f.docs, 2);
        assert_eq!(f.quand, "2026-09-19T21:00:00Z", "le plus récent donne l'enveloppe");
        assert_eq!(f.ploxions.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["meteo", "chrono"], "récent d'abord, sans doublon");
        assert_eq!(f.ploxions[0].name, "Météo 2");
        assert_eq!(f.hud.as_ref().map(|h| h.id.as_str()), Some("h"), "hud repris du doc qui en a un");
        assert_eq!(f.node.xerion.as_deref(), Some("moi"));
        assert!(Snapshot::fusionner(Vec::new()).is_none());
    }

    #[test]
    fn boxions_contrat() {
        // GET /boxions : le contrat (dernier_import nul ou rempli, erreurs chaînes OU objets, champs tolérants)
        let bs: Vec<Boxion> = serde_json::from_str(r#"[
            {"nom":"labo","url":"https://labo.j0bot.ch","dernier_import":{"quand":"2026-09-22T10:05:30Z","fichiers":42,"octets":1572864,"sautes":3,
             "erreurs":["docs/a.txt : HTTP 404",{"fichier":"b.png","erreur":"délai"}],"duree_s":2.5},"en_cours":false},
            {"nom":"vps2","url":"https://vps2.example","dernier_import":null,"en_cours":"1"},
            {"nom":"","url":"x"}]"#).unwrap();
        assert_eq!(bs.len(), 3);
        let l = &bs[0];
        assert_eq!(l.nom, "labo");
        assert!(!l.en_cours);
        let d = l.dernier_import.as_ref().expect("dernier import");
        assert_eq!((d.fichiers, d.octets, d.sautes), (42, 1572864, 3));
        assert_eq!(d.erreurs, ["docs/a.txt : HTTP 404", "b.png : délai"]);
        assert_eq!(d.quand_lisible(), "22.09 10:05");
        assert_eq!(d.bilan(), "42 fichier(s) · 1.5 Mio · 3 sauté(s) · 2 erreur(s) · 2.5 s");
        assert!(bs[1].dernier_import.is_none() && bs[1].en_cours, "en_cours « 1 » → vrai, dernier_import nul → None");
        assert!(nom_boxion_ok("labo") && nom_boxion_ok("vps-2_b") && !nom_boxion_ok("") && !nom_boxion_ok("a/b") && !nom_boxion_ok(".x") && !nom_boxion_ok("é"));
        // la même règle que le cœur : ni majuscule, ni point (le cœur répondrait 400)
        assert!(!nom_boxion_ok("Labo") && !nom_boxion_ok("vps-2.b") && !nom_boxion_ok(&"x".repeat(41)));
    }

    #[test]
    fn evenement_boxions_import() {
        // payload = chaîne JSON (LiveEvent du cœur : payload String)
        let ev: Evenement = serde_json::from_str(r#"{"seq":9,"kind":"emit","from":"xion","topic":"boxions.import",
            "payload":"{\"nom\":\"labo\",\"phase\":\"fs\",\"fichier\":\"docs/a.txt\",\"fait\":3,\"total\":10,\"octets\":2048}","note":""}"#).unwrap();
        let p = ImportProgres::depuis(&ev).expect("événement boxions.import");
        assert_eq!((p.nom.as_str(), p.phase.as_str(), p.fait, p.total, p.octets), ("labo", "fs", 3, 10, 2048));
        assert_eq!(p.ratio(), Some(0.3));
        assert!(!p.termine());
        assert_eq!(p.ligne(), "labo · fs 3/10 · 2.0 Kio · docs/a.txt");
        // payload = objet (non aplati par l'émetteur) → `de_texte` le sérialise, on le relit
        let ev2: Evenement = serde_json::from_str(r#"{"topic":"boxions.import","payload":{"nom":"labo","phase":"fini","fait":10,"total":10,"octets":4096}}"#).unwrap();
        let p2 = ImportProgres::depuis(&ev2).expect("payload objet");
        assert!(p2.termine() && p2.ratio() == Some(1.0));
        let ev3: Evenement = serde_json::from_str(r#"{"topic":"boxions.import","payload":{"nom":"labo","phase":"erreur","erreur":"HTTP 401 : jeton refusé"}}"#).unwrap();
        assert_eq!(ImportProgres::depuis(&ev3).unwrap().ligne(), "labo · erreur · HTTP 401 : jeton refusé");
        // autre topic, payload illisible, sans nom → None (jamais de panic)
        let autre: Evenement = serde_json::from_str(r#"{"topic":"fichiers.changed","payload":"{\"nom\":\"labo\"}"}"#).unwrap();
        assert!(ImportProgres::depuis(&autre).is_none());
        let cassé: Evenement = serde_json::from_str(r#"{"topic":"boxions.import","payload":"pas du json"}"#).unwrap();
        assert!(ImportProgres::depuis(&cassé).is_none());
        let sans_nom: Evenement = serde_json::from_str(r#"{"topic":"boxions.import","payload":"{\"phase\":\"fs\"}"}"#).unwrap();
        assert!(ImportProgres::depuis(&sans_nom).is_none());
    }
}
