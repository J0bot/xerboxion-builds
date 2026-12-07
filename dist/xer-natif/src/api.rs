//! Le CLIENT du xion — HTTP loopback (ureq, bloquant : appelé UNIQUEMENT depuis les threads de fond,
//! jamais depuis le thread de l'UI). Toute erreur devient une `String` lisible (bandeau rouge), jamais un panic.
//!
//! Routes (crates/xerboxion-host/src/serve.rs) :
//!   GET  /healthz                                   → Sante
//!   GET  /store/xui/snapshot                        → [Snapshot…] (le plus récent gagne)
//!   GET  /fichiers/list?dir=&racine=                → {racine, dir, entries:[{name,type,path,size,mtime,mime}]}
//!   GET  /fichiers/read?path=&racine=               → le contenu (flux)
//!   POST /fichiers/write?racine=  multipart path+file (path = dossier existant → path/<nom du fichier>)
//!   POST /fichiers/mkdir|delete {path} · /fichiers/move {from,to}   (JSON, + racine)
//!   POST /emit {topic, payload}                     → 202
//!   GET  /events (SSE : `event: <kind>` / `data: <LiveEvent JSON>`)
//! Miroirs des autres boxions (`<home>/boxions/<nom>/`, plan dossier-xerboxion-v0 §2) :
//!   GET  /boxions                                   → [{nom, url, dernier_import|null, en_cours}]
//!   POST /boxions {nom, url, jeton}                 · DELETE /boxions/<nom>
//!   POST /boxions/<nom>/importer {fs, boxion}       → 202 ; progression = événements `boxions.import` sur /events
//!   GET  /fichiers/list?racine=boxions              (lecture seule : un dossier par boxion, dedans fs/ et boxion/<catégorie>/)
//! Jeton `X-Xer-Token` seulement s'il est posé (XER_STORE_TOKEN / --jeton) : en loopback mode xerboxion,
//! le lanceur ne le pose pas et l'écriture est ouverte.

use std::io::{BufRead, BufReader, Cursor, Read};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::modele::{Boxion, Entree, Evenement, Listing, Sante, Snapshot};

pub struct Client {
    base: String,
    jeton: Option<String>,
    agent: ureq::Agent,
    /// Agent SANS délai de lecture court : pour le flux SSE (keep-alive toutes les 15 s côté xion).
    agent_flux: ureq::Agent,
}

fn erreur(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, resp) => {
            let corps = resp.into_string().unwrap_or_default();
            let msg = serde_json::from_str::<Value>(&corps)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
                .unwrap_or(corps);
            let msg: String = msg.trim().chars().take(240).collect();
            if msg.is_empty() { format!("HTTP {code}") } else { format!("HTTP {code} : {msg}") }
        }
        ureq::Error::Transport(t) => format!("xion injoignable : {t}"),
    }
}

impl Client {
    pub fn new(base: &str, jeton: Option<String>) -> Client {
        let base = base.trim().trim_end_matches('/').to_string();
        Client {
            base,
            jeton: jeton.filter(|j| !j.trim().is_empty()),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(3))
                .timeout_read(Duration::from_secs(20))
                .timeout_write(Duration::from_secs(120))
                .build(),
            agent_flux: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(3))
                .timeout_read(Duration::from_secs(60))
                .build(),
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, chemin: &str) -> String {
        format!("{}{}", self.base, chemin)
    }

    fn jeton(&self, r: ureq::Request) -> ureq::Request {
        match &self.jeton {
            Some(j) => r.set("X-Xer-Token", j),
            None => r,
        }
    }

    fn get_json<T: serde::de::DeserializeOwned>(&self, chemin: &str, query: &[(&str, &str)]) -> Result<T, String> {
        let mut r = self.jeton(self.agent.get(&self.url(chemin)));
        for (k, v) in query {
            r = r.query(k, v);
        }
        let corps = r.call().map_err(erreur)?.into_string().map_err(|e| format!("lecture : {e}"))?;
        serde_json::from_str::<T>(&corps).map_err(|e| format!("JSON inattendu sur {chemin} : {e}"))
    }

    fn post_json(&self, chemin: &str, query: &[(&str, &str)], corps: &Value) -> Result<Value, String> {
        let mut r = self
            .jeton(self.agent.post(&self.url(chemin)))
            .set("Content-Type", "application/json");
        for (k, v) in query {
            r = r.query(k, v);
        }
        let texte = r
            .send_string(&corps.to_string())
            .map_err(erreur)?
            .into_string()
            .map_err(|e| format!("lecture : {e}"))?;
        Ok(serde_json::from_str::<Value>(&texte).unwrap_or(Value::String(texte)))
    }

    // ───── état ─────

    pub fn sante(&self) -> Result<Sante, String> {
        self.get_json("/healthz", &[])
    }

    /// L'instantané XUI de la collection `xui/snapshot` : le bion web publie UN document par fenêtre
    /// (`courant`, `courant-ecran2`, `px-<id>`…) → on les FUSIONNE (`Snapshot::fusionner` : le plus récent
    /// donne l'enveloppe, les ploxions de tous sans doublon). None : la collection est vide.
    pub fn snapshot(&self) -> Result<Option<Snapshot>, String> {
        let v: Value = self.get_json("/store/xui/snapshot", &[])?;
        let docs: Vec<Value> = match v {
            Value::Array(a) => a,
            Value::Object(_) => vec![v],
            _ => Vec::new(),
        };
        let lus: Vec<Snapshot> = docs
            .into_iter()
            .filter_map(|d| match serde_json::from_value::<Snapshot>(d) {
                Ok(s) => Some(s),
                Err(e) => {
                    eprintln!("[xer-natif] document xui/snapshot ignoré : {e}");
                    None
                }
            })
            .collect();
        Ok(Snapshot::fusionner(lus))
    }

    // ───── fichiers ─────

    pub fn lister(&self, racine: &str, dir: &str) -> Result<Listing, String> {
        self.get_json("/fichiers/list", &[("dir", dir), ("racine", racine)]).map_err(|e| {
            if e.starts_with("HTTP 404") {
                format!("{e} — le xion ne sert pas /fichiers : aucun dossier xerboxion ouvert (`xion init`, `serve --home`)")
            } else if e.starts_with("HTTP 400") && racine == "boxions" {
                format!("{e} — ce xion ne connaît pas la racine `boxions` (cœur trop ancien)")
            } else {
                e
            }
        })
    }

    // ───── boxions (miroirs) ─────

    /// Les boxions déclarés au xion et le bilan de leur dernier import. Un tableau, ou `{boxions:[…]}` (toléré).
    pub fn boxions(&self) -> Result<Vec<Boxion>, String> {
        let v: Value = self.get_json("/boxions", &[]).map_err(|e| {
            if e.starts_with("HTTP 404") {
                format!("{e} — ce xion ne sert pas /boxions (cœur trop ancien : mets le xerboxion à jour)")
            } else {
                e
            }
        })?;
        let liste: Vec<Value> = match v {
            Value::Array(a) => a,
            Value::Object(mut o) => o.remove("boxions").and_then(|x| x.as_array().cloned()).unwrap_or_default(),
            _ => Vec::new(),
        };
        Ok(liste
            .into_iter()
            .filter_map(|b| match serde_json::from_value::<Boxion>(b) {
                Ok(b) => Some(b),
                Err(e) => {
                    eprintln!("[xer-natif] entrée /boxions ignorée : {e}");
                    None
                }
            })
            .filter(|b| !b.nom.is_empty())
            .collect())
    }

    /// Déclare un boxion : `nom` (= le dossier `<home>/boxions/<nom>/`), `url` (le labo, `https://labo.j0bot.ch`),
    /// `jeton` (le jeton d'accès par appareil émis par le labo ; le cœur l'enverra en `X-Xer-Jeton`).
    pub fn boxion_ajouter(&self, nom: &str, url: &str, jeton: &str) -> Result<(), String> {
        self.post_json("/boxions", &[], &serde_json::json!({ "nom": nom, "url": url, "jeton": jeton }))
            .map(|_| ())
    }

    pub fn boxion_retirer(&self, nom: &str) -> Result<(), String> {
        self.jeton(self.agent.delete(&self.url(&format!("/boxions/{}", encoder(nom)))))
            .call()
            .map_err(erreur)
            .map(|_| ())
    }

    /// Lance un import (202 : le cœur travaille en fond, la progression arrive par `boxions.import` sur /events).
    pub fn boxion_importer(&self, nom: &str, fs: bool, boxion: bool) -> Result<(), String> {
        self.post_json(
            &format!("/boxions/{}/importer", encoder(nom)),
            &[],
            &serde_json::json!({ "fs": fs, "boxion": boxion }),
        )
        .map(|_| ())
    }

    pub fn mkdir(&self, racine: &str, path: &str) -> Result<(), String> {
        self.post_json("/fichiers/mkdir", &[("racine", racine)], &serde_json::json!({ "path": path }))
            .map(|_| ())
    }

    pub fn supprimer(&self, racine: &str, path: &str) -> Result<(), String> {
        self.post_json("/fichiers/delete", &[("racine", racine)], &serde_json::json!({ "path": path }))
            .map(|_| ())
    }

    pub fn deplacer(&self, racine: &str, from: &str, to: &str) -> Result<(), String> {
        self.post_json("/fichiers/move", &[("racine", racine)], &serde_json::json!({ "from": from, "to": to }))
            .map(|_| ())
    }

    /// Dépose un fichier du disque local dans `dir` (multipart `path` + `file`, flux : jamais tout en RAM).
    pub fn deposer(&self, racine: &str, dir: &str, fichier: &Path) -> Result<Entree, String> {
        let meta = std::fs::metadata(fichier).map_err(|e| format!("{} : {e}", fichier.display()))?;
        if meta.is_dir() {
            return Err(format!("{} est un dossier : dépose des fichiers (v0)", fichier.display()));
        }
        let nom = fichier
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "fichier".to_string())
            .replace(['"', '\r', '\n'], "_");
        let f = std::fs::File::open(fichier).map_err(|e| format!("{} : {e}", fichier.display()))?;
        let (tete, queue, limite) = multipart(dir, &nom);
        let longueur = tete.len() as u64 + meta.len() + queue.len() as u64;
        let corps = Cursor::new(tete).chain(f).chain(Cursor::new(queue));
        let r = self
            .jeton(self.agent.post(&self.url("/fichiers/write")))
            .query("racine", racine)
            .set("Content-Type", &format!("multipart/form-data; boundary={limite}"))
            .set("Content-Length", &longueur.to_string());
        let texte = r.send(corps).map_err(erreur)?.into_string().map_err(|e| format!("lecture : {e}"))?;
        let v: Value = serde_json::from_str(&texte).map_err(|e| format!("réponse write : {e}"))?;
        serde_json::from_value::<Entree>(v.get("entry").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("réponse write : {e}"))
    }

    /// Télécharge `path` dans `vers` (flux → fichier local).
    pub fn telecharger(&self, racine: &str, path: &str, vers: &Path) -> Result<u64, String> {
        let resp = self
            .jeton(self.agent.get(&self.url("/fichiers/read")))
            .query("path", path)
            .query("racine", racine)
            .call()
            .map_err(erreur)?;
        if let Some(parent) = vers.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{} : {e}", parent.display()))?;
        }
        let mut sortie = std::fs::File::create(vers).map_err(|e| format!("{} : {e}", vers.display()))?;
        let mut lecteur = resp.into_reader();
        std::io::copy(&mut lecteur, &mut sortie).map_err(|e| format!("téléchargement : {e}"))
    }

    /// L'URL directe d'un fichier (pour « ouvrir dans le navigateur »).
    pub fn url_lecture(&self, racine: &str, path: &str) -> String {
        format!(
            "{}/fichiers/read?racine={}&path={}",
            self.base,
            encoder(racine),
            encoder(path)
        )
    }

    // ───── bus ─────

    pub fn emettre(&self, topic: &str, payload: &str) -> Result<(), String> {
        let corps = serde_json::json!({ "topic": topic, "payload": payload }).to_string();
        let mut r = self.jeton(self.agent.post(&self.url("/emit"))).set("Content-Type", "application/json");
        // Plan de contrôle du bus (`require_bus_token` de serve.rs) : `Authorization: Bearer <XION_BUS_TOKEN>`
        // seulement si ce jeton-là est posé dans l'environnement (jamais par le lanceur en mode xerboxion).
        if let Some(b) = std::env::var("XION_BUS_TOKEN").ok().filter(|s| !s.trim().is_empty()) {
            r = r.set("Authorization", &format!("Bearer {}", b.trim()));
        }
        r.send_string(&corps).map_err(erreur).map(|_| ())
    }

    /// Lit `/events` (SSE) : `connecte` une fois le flux ouvert, puis `f` pour chaque événement. Bloque tant
    /// que le flux vit ; rend `Err` quand il tombe (le thread appelant se reconnecte).
    pub fn evenements(&self, connecte: impl FnOnce(), mut f: impl FnMut(Evenement)) -> Result<(), String> {
        let resp = self
            .jeton(self.agent_flux.get(&self.url("/events")))
            .set("Accept", "text/event-stream")
            .call()
            .map_err(erreur)?;
        connecte();
        let lecteur = BufReader::new(resp.into_reader());
        let mut data = String::new();
        for ligne in lecteur.lines() {
            let ligne = ligne.map_err(|e| format!("flux /events : {e}"))?;
            if ligne.is_empty() {
                if !data.is_empty() {
                    if let Ok(ev) = serde_json::from_str::<Evenement>(&data) {
                        f(ev);
                    }
                    data.clear();
                }
            } else if let Some(v) = ligne.strip_prefix("data:") {
                data.push_str(v.trim_start());
            }
            // `event:`, `id:`, `: keep-alive` — ignorés (le JSON porte déjà kind + seq).
        }
        Err("flux /events terminé".to_string())
    }
}

/// En-tête + pied d'un corps multipart `path` (dossier cible, AVANT `file`) + `file`.
fn multipart(dir: &str, nom: &str) -> (Vec<u8>, Vec<u8>, String) {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let limite = format!("----xernatif{n:x}");
    let tete = format!(
        "--{limite}\r\nContent-Disposition: form-data; name=\"path\"\r\n\r\n{dir}\r\n--{limite}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{nom}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    let queue = format!("\r\n--{limite}--\r\n");
    (tete.into_bytes(), queue.into_bytes(), limite)
}

/// Encodage URL minimal (query) : tout sauf les non-réservés.
pub fn encoder(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for o in s.bytes() {
        match o {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(o as char),
            _ => out.push_str(&format!("%{o:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_forme() {
        let (t, q, l) = multipart("/docs", "a b.txt");
        let t = String::from_utf8(t).unwrap();
        assert!(t.starts_with(&format!("--{l}\r\nContent-Disposition: form-data; name=\"path\"\r\n\r\n/docs\r\n--{l}\r\n")));
        assert!(t.contains("filename=\"a b.txt\""));
        assert!(t.ends_with("\r\n\r\n"));
        assert_eq!(String::from_utf8(q).unwrap(), format!("\r\n--{l}--\r\n"));
    }

    #[test]
    fn encodage() {
        assert_eq!(encoder("/a b/é.txt"), "/a%20b/%C3%A9.txt");
    }
}
