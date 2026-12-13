//! ◈ xb gardien (12.12.2026). RS-7 : « quand je suis pas connecté à mon partage de connexion, tout tombe ; quand je me reconnecte, rien
//! ne se rallume, je dois tout refaire à la main, ça c'est pas possible » ; « xb réseau : si ça s'éteint et se rallume, il faut que ça
//! remarche tout seul ; tout doit être complètement automatique, c'est le mode chill-tekk ; le mode xerboxion, c'est encore plus
//! qu'automatique : ça cherche à envoyer des tsoins » ; « il faudrait que je voie dans xb labo tous les bails par rapport à ça ».
//! Le plan : docs/RESEAU-QUI-SE-REPARE.md (§1, pas 2 et 3).
//!
//! Un seul gardien par machine (le verrou : UDP 127.0.0.1:8756, qui sert aussi de boîte aux lettres locale : « arreter », « reveil »).
//! Il retient ce que tu as allumé une fois (<xerboxion>/etat/gardien.json, modifiable à la main), le lance, le surveille (try_wait chaque
//! seconde, aucun fil par enfant), relance ce qui meurt après 1 s, 2 s, 4 s… 5 min au plus (1 s de nouveau quand l'enfant avait vécu
//! 10 min), laisse tranquille ce qui est tenu ailleurs (son port pris par un autre : lancé à la main, un ancien .vbs), et voit le retour
//! du réseau sans passer par le DNS (une sonde TCP vers l'adresse du labo gardée en cache). Au retour d'Internet : les morts repartent
//! tout de suite, et la génération de etat/reseau.json monte (le pousseur de tsoins s'y réveille : il envoie dans la seconde).
//!
//! RS-7 : ce code deviendra la base du vrai OS du xerboxion (le gardien = son premier programme). Ici, rien ne dépend du système : la
//! bibliothèque standard seulement. Ce qui touche l'hôte (le démarrage avec la machine, la passerelle, la session graphique, lancer sans
//! fenêtre) vit à part, dans gardien_hote.rs.
//!
//!   xb gardien [--json]                 l'état : ce qui tourne, depuis quand, les relances, le réseau
//!   xb gardien lancer                   le gardien lui-même (ce que le démarrage et xb labo lancent ; un seul par machine)
//!   xb gardien allumer|eteindre <nom>   retenir ou oublier un enfant (pousseur, tsoin-ordion, ordion-lien, mains, reseau)
//!   xb gardien installer · retirer      au démarrage de la machine, sans droits d'administrateur
//!   xb gardien arreter                  arrêter le gardien et ce qu'il tient (le démarrage ou xb labo le relancent)

use crate::gardien_hote as hote;
use crate::{conf, term, VERSION};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Le verrou du gardien (libre le 12.12 : la carte des ports est dans le plan, §0.4).
pub const PORT: u16 = 8756;
const DELAI_MAX: Duration = Duration::from_secs(300);
const VIE_SAINE: Duration = Duration::from_secs(600);
const AILLEURS_REVOIR: Duration = Duration::from_secs(30);
const MAINTIEN_TOUTES: Duration = Duration::from_secs(300);
const JOURNAL_MAX: u64 = 1 << 20;

pub fn ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn dossier() -> PathBuf {
    conf::home().join("etat")
}
pub fn fichier_liste() -> PathBuf {
    dossier().join("gardien.json")
}
pub fn fichier_etat() -> PathBuf {
    dossier().join("gardien-etat.json")
}
pub fn fichier_reseau() -> PathBuf {
    dossier().join("reseau.json")
}
fn fichier_journal() -> PathBuf {
    dossier().join("gardien.log")
}
fn journal_de(nom: &str) -> PathBuf {
    dossier().join("gardien").join(format!("{}.log", nom.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>()))
}

// ─────────────────────────────────────────── le cœur, pur (testé sans rien lancer)

/// Le délai avant de relancer un enfant mort : 1 s la première fois, puis le double du précédent (2, 4, 8… 300 s au plus) ; 1 s de
/// nouveau quand l'enfant avait vécu 10 min (une mort isolée n'est pas une panne qui dure).
pub fn delai_suivant(precedent: Duration, vecu: Duration) -> Duration {
    if precedent.is_zero() || vecu >= VIE_SAINE {
        Duration::from_secs(1)
    } else {
        (precedent * 2).min(DELAI_MAX)
    }
}

/// Ce qu'on fait d'un enfant sorti : son verrou est pris par un autre (lancé à la main, un ancien .vbs, le gardien d'avant) → il est
/// « tenu ailleurs », jamais relancé en boucle (on revérifie dans 30 s) ; sinon il repart après le délai qui grandit.
#[derive(Debug, PartialEq)]
pub enum Suite {
    Ailleurs,
    Relancer(Duration),
}

pub fn apres_sortie(precedent: Duration, vecu: Duration, verrou_pris: bool) -> Suite {
    if verrou_pris {
        Suite::Ailleurs
    } else {
        Suite::Relancer(delai_suivant(precedent, vecu))
    }
}

fn verrou_adresse(v: &str) -> Option<(bool, SocketAddr)> {
    let (p, a) = v.split_once(':')?;
    let a: SocketAddr = a.parse().ok()?;
    match p {
        "udp" => Some((false, a)),
        "tcp" => Some((true, a)),
        _ => None,
    }
}

/// Le verrou d'un enfant (« udp:127.0.0.1:8752 », « tcp:0.0.0.0:8742 ») est-il tenu par quelqu'un ? Seul « adresse déjà prise » compte :
/// un autre refus (un port réservé par Windows) laisse l'enfant essayer et dire lui-même pourquoi. En TCP, un bind sans listen (comme la
/// bibliothèque standard, mais sans écouter : le pare-feu de Windows ne demande rien pour un port qu'on n'ouvre pas).
pub fn tenu_ailleurs(v: &str) -> bool {
    let Some((tcp, a)) = verrou_adresse(v) else { return false };
    let r = if tcp {
        socket2::Socket::new(socket2::Domain::for_address(a), socket2::Type::STREAM, None).and_then(|s| {
            // Unix : SO_REUSEADDR, comme std (une connexion d'avant en TIME_WAIT ne compte pas ; un port qui écoute, si)
            #[cfg(unix)]
            let _ = s.set_reuse_address(true);
            s.bind(&a.into())
        })
    } else {
        UdpSocket::bind(a).map(|_| ())
    };
    matches!(r, Err(e) if e.kind() == std::io::ErrorKind::AddrInUse)
}

/// Une durée lisible : 4 s, 12 min, 2 h 14 min, 3 j.
pub fn duree(ms: u64) -> String {
    let s = ms / 1000;
    if s < 90 {
        format!("{s} s")
    } else if s < 5400 {
        format!("{} min", s / 60)
    } else if s < 172_800 {
        format!("{} h {} min", s / 3600, (s % 3600) / 60)
    } else {
        format!("{} j", s / 86400)
    }
}

fn derniere_ligne(t: &str) -> String {
    t.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).last().unwrap_or("").chars().take(160).collect()
}

// ─────────────────────────────────────────── la liste : ce que RS-7 a allumé une fois

#[derive(Clone, Debug, PartialEq)]
pub enum Sorte {
    /// un programme qui tourne (le pousseur, le lien de l'ordion…) : lancé, surveillé, relancé
    Processus,
    /// quelque chose d'allumé dans le système (le partage de connexion) : vérifié de temps en temps et au retour d'Internet, rallumé
    Maintien,
}

#[derive(Clone, Debug)]
pub struct Def {
    pub nom: String,
    pub titre: String,
    /// un autre programme que xb (un chemin) ; par défaut, xb lui-même
    pub programme: Option<String>,
    pub args: Vec<String>,
    pub verrou: Option<String>,
    pub actif: bool,
    /// vide : partout ; sinon « windows », « linux », « macos »
    pub systemes: Vec<String>,
    /// seulement là où une session graphique est ouverte (un Pi sans écran n'enregistre pas l'ordion)
    pub ecran: bool,
    pub sorte: Sorte,
    /// (maintien) la commande qui dit l'état, et le mot qui dit « allumé » dans sa sortie
    pub etat: Vec<String>,
    pub allume: String,
    /// la commande qui l'arrête vraiment (xb mains arreter : la caméra tenue par xb-mains, sous le xb qu'on tue)
    pub arret: Vec<String>,
    /// (ms) pas de lancement avant : celui que RS-7 vient de lancer à la main a le temps de prendre son verrou (xb mains servir ouvre
    /// ses caméras avant son port : deux à la fois se battraient pour elles)
    pub pas_avant: u64,
}

fn chaines(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

impl Def {
    pub fn depuis(v: &Value) -> Option<Def> {
        let nom = v["nom"].as_str().filter(|s| !s.is_empty())?.to_string();
        let args = chaines(&v["args"]);
        Some(Def {
            titre: v["titre"].as_str().unwrap_or(&nom).to_string(),
            nom,
            programme: v["programme"].as_str().filter(|s| !s.is_empty()).map(String::from),
            args,
            verrou: v["verrou"].as_str().filter(|s| !s.is_empty()).map(String::from),
            actif: v["actif"].as_bool().unwrap_or(false),
            systemes: chaines(&v["systemes"]),
            ecran: v["ecran"].as_bool().unwrap_or(false),
            sorte: if v["sorte"].as_str() == Some("maintien") { Sorte::Maintien } else { Sorte::Processus },
            etat: chaines(&v["etat"]),
            allume: v["allume"].as_str().unwrap_or("allumé").to_string(),
            arret: chaines(&v["arret"]),
            pas_avant: v["pas_avant"].as_u64().unwrap_or(0),
        })
    }
    pub fn commande(&self) -> String {
        let p = self.programme.as_deref().map(|p| Path::new(p).file_name().and_then(|n| n.to_str()).unwrap_or(p).to_string()).unwrap_or_else(|| "xb".into());
        format!("{p} {}", self.args.join(" ")).trim().to_string()
    }
    pub fn ici(&self) -> bool {
        self.systemes.is_empty() || self.systemes.iter().any(|s| s == std::env::consts::OS)
    }
}

/// La liste par défaut (posée une fois, au premier lancement) : ce que xb labo lançait lui-même jusqu'au 12.12 (le pousseur de tsoins,
/// le tsoin de l'ordion, le lien de l'ordion), plus xb mains servir et le partage de connexion de xb reseau, éteints tant que RS-7 ne
/// les a pas allumés (xb mains servir, xb reseau les notent ici ; le partage déjà créé une fois par xb reseau compte comme allumé).
pub fn liste_par_defaut(k: &serde_json::Map<String, Value>) -> Vec<Value> {
    let partage = k.get("reseau").and_then(|r| r.get("ssid")).and_then(|s| s.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
    vec![
        json!({ "nom": "pousseur", "titre": "le pousseur de tsoins", "args": ["tsoin", "pousser"], "verrou": "udp:127.0.0.1:8752", "actif": true }),
        json!({ "nom": "tsoin-ordion", "titre": "le tsoin de l'ordion", "args": ["tsoin", "ordion"], "verrou": "udp:127.0.0.1:8753", "actif": true, "ecran": true }),
        json!({ "nom": "ordion-lien", "titre": "le lien de l'ordion", "args": ["ordion", "lien"], "verrou": "udp:0.0.0.0:8754", "actif": true }),
        json!({ "nom": "mains", "titre": "les caméras (xb mains servir)", "args": ["mains", "servir"], "verrou": "tcp:0.0.0.0:8742", "actif": false, "arret": ["mains", "arreter"] }),
        json!({ "nom": "reseau", "titre": "le partage de connexion", "sorte": "maintien", "args": ["reseau", "demarrer"], "etat": ["reseau", "etat"], "allume": "allumé", "systemes": ["windows"], "actif": partage }),
    ]
}

/// La liste lue (les enfants par défaut qui manquent y sont ajoutés, éteints ou non selon la liste par défaut) ; et si le fichier existait.
pub fn liste_lue() -> (Vec<Value>, bool) {
    let lu: Option<Value> = std::fs::read_to_string(fichier_liste()).ok().and_then(|t| serde_json::from_str(&t).ok());
    let existait = lu.is_some();
    let mut l: Vec<Value> = lu.as_ref().and_then(|v| v["enfants"].as_array().cloned()).unwrap_or_default();
    for d in liste_par_defaut(&conf::lire()) {
        if !l.iter().any(|e| e["nom"] == d["nom"]) {
            l.push(d);
        }
    }
    (l, existait)
}

fn ecrire_atomique(f: &Path, texte: &str) -> std::io::Result<()> {
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    let neuf = f.with_extension("neuf");
    std::fs::write(&neuf, texte)?;
    if std::fs::rename(&neuf, f).is_err() {
        let _ = std::fs::remove_file(f);
        std::fs::rename(&neuf, f)?;
    }
    Ok(())
}

pub fn ecrire_liste(l: &[Value]) -> std::io::Result<()> {
    let v = json!({
        "v": 1,
        "note": "(12.12) la liste du gardien : ce que tu as allumé une fois. Modifiable à la main ; « actif »: false pour qu'il ne tourne plus ; xb gardien allumer|eteindre <nom>.",
        "enfants": l,
    });
    ecrire_atomique(&fichier_liste(), &(serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"))
}

/// (12.12, RS-7 : « il retient ce que j'ai allumé une fois ») : xb reseau, xb mains servir, xb gardien allumer… le notent ici ; le
/// gardien relit la liste quand elle change. Rien n'est noté quand c'est le gardien lui-même qui lance la commande (XB_GARDIEN).
/// `a_la_main` : la commande tourne déjà au premier plan (xb mains servir) ; le gardien lui laisse 3 min pour prendre son verrou.
/// Rend vrai si quelque chose a changé.
pub fn retenir(nom: &str, actif: bool, args: Option<Vec<String>>, a_la_main: bool) -> bool {
    if std::env::var_os("XB_GARDIEN").is_some() {
        return false;
    }
    let (mut l, _) = liste_lue();
    let ici = l.iter().find(|e| e["nom"] == nom).and_then(Def::depuis).map(|d| d.ici()).unwrap_or(false);
    let mut change = false;
    let mut allume_neuf = false;
    for e in l.iter_mut().filter(|e| e["nom"] == nom) {
        if e["actif"].as_bool() != Some(actif) {
            e["actif"] = json!(actif);
            change = true;
            allume_neuf = actif;
        }
        if a_la_main {
            e["pas_avant"] = json!(ms() + 180_000);
            change = true;
        }
        if let Some(a) = &args {
            if chaines(&e["args"]) != *a {
                // xb mains servir --port N : le verrou suit le port
                if nom == "mains" {
                    let port = a.iter().position(|x| x == "--port").and_then(|i| a.get(i + 1)).and_then(|p| p.parse::<u16>().ok()).unwrap_or(8742);
                    e["verrou"] = json!(format!("tcp:0.0.0.0:{port}"));
                }
                e["args"] = json!(a);
                change = true;
            }
        }
    }
    if change && ecrire_liste(&l).is_err() {
        return false;
    }
    // (sur un système où il ne tourne pas, le partage de connexion sous Linux que NetworkManager tient seul : noté, rien de lancé)
    if allume_neuf && ici {
        println!("  {} le gardien le retient : il le relancera s'il s'arrête (xb gardien eteindre {nom})", term::cyan("◈"));
    }
    if change && actif && ici {
        assurer();
    }
    change
}

// ─────────────────────────────────────────── le réseau, vu sans le DNS (plan §1.5)

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EtatReseau {
    HorsLigne,
    Local,
    Internet,
}

impl EtatReseau {
    pub fn cle(self) -> &'static str {
        match self {
            EtatReseau::HorsLigne => "hors-ligne",
            EtatReseau::Local => "local",
            EtatReseau::Internet => "internet",
        }
    }
    pub fn mot(self) -> &'static str {
        match self {
            EtatReseau::HorsLigne => "hors ligne",
            EtatReseau::Local => "local seul",
            EtatReseau::Internet => "Internet",
        }
    }
}

#[derive(Clone, Debug)]
struct Reseau {
    etat: EtatReseau,
    ip_locale: Option<IpAddr>,
    passerelle: Option<IpAddr>,
    ip_labo: Option<IpAddr>,
    ip_labo_vue: u64,
}

/// L'adresse d'ici qui sortirait vers `ip` : un « connect » UDP n'envoie rien, il demande seulement la route au système (pas de route
/// par défaut : hors ligne). Aucun appel propre à un système.
fn route_vers(ip: IpAddr) -> Option<IpAddr> {
    let s = UdpSocket::bind(if ip.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).ok()?;
    s.connect((ip, 9)).ok()?;
    let l = s.local_addr().ok()?.ip();
    (!l.is_unspecified() && !l.is_loopback()).then_some(l)
}

/// Internet est-il là ? Une sonde TCP de 3 s vers l'adresse du labo gardée en cache, puis 1.1.1.1:443 (le labo peut être tombé seul).
/// Jamais de DNS ici : un DNS mort bloque sans délai.
fn internet_ok(ip_labo: Option<IpAddr>, port: u16) -> bool {
    let mut cibles = vec![];
    if let Some(ip) = ip_labo {
        cibles.push(SocketAddr::new(ip, port));
    }
    cibles.push(SocketAddr::from(([1, 1, 1, 1], 443)));
    cibles.iter().any(|a| TcpStream::connect_timeout(a, Duration::from_secs(3)).is_ok())
}

fn hote_port(url: &str) -> (String, u16) {
    let https = !url.starts_with("http://");
    let reste = url.split("://").nth(1).unwrap_or(url);
    let h = reste.split(['/', '?', '#']).next().unwrap_or("");
    let h = h.rsplit('@').next().unwrap_or(h);
    match h.rsplit_once(':').and_then(|(a, p)| p.parse::<u16>().ok().map(|p| (a.to_string(), p))) {
        Some(x) if !h.starts_with('[') => x,
        _ => (h.to_string(), if https { 443 } else { 80 }),
    }
}

/// Le fil de la sonde (un seul, toutes les 5 s) : la route, la passerelle, et la sonde TCP (toutes les 30 s quand tout va bien, toutes
/// les 5 s sinon). Le DNS du labo, lui, se fait dans un fil à part, un seul à la fois, dont personne n'attend la fin.
fn sonder_en_fond(hote_labo: String, port: u16, depart: Reseau) -> Arc<Mutex<Reseau>> {
    let partage = Arc::new(Mutex::new(depart));
    let r = partage.clone();
    let _ = std::thread::Builder::new().name("gardien-reseau".into()).spawn(move || {
        let resolution = Arc::new(AtomicBool::new(false));
        let mut dernier_dns: Option<Instant> = None;
        let mut tcp_ok: Option<Instant> = None;
        let mut locale_avant: Option<IpAddr> = None;
        let mut passerelle: Option<IpAddr> = None;
        let mut passerelle_vue = Instant::now() - Duration::from_secs(3600);
        let mut etat_avant = EtatReseau::HorsLigne;
        loop {
            let (ip_labo, vue) = r.lock().map(|x| (x.ip_labo, x.ip_labo_vue)).unwrap_or((None, 0));
            let locale = route_vers(ip_labo.unwrap_or(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))));
            if locale != locale_avant || passerelle_vue.elapsed() > Duration::from_secs(60) {
                passerelle = hote::passerelle(locale);
                passerelle_vue = Instant::now();
            }
            let etat = match locale {
                None => EtatReseau::HorsLigne,
                Some(_) => {
                    let frais = etat_avant == EtatReseau::Internet && locale == locale_avant && tcp_ok.map(|t| t.elapsed() < Duration::from_secs(30)).unwrap_or(false);
                    if frais {
                        EtatReseau::Internet
                    } else if internet_ok(ip_labo, port) {
                        tcp_ok = Some(Instant::now());
                        EtatReseau::Internet
                    } else {
                        tcp_ok = None;
                        EtatReseau::Local
                    }
                }
            };
            // l'adresse du labo : quand une route existe, s'il n'y en a pas encore ou qu'elle a 6 h ; une tentative par minute au plus
            let vieille = ip_labo.is_none() || ms().saturating_sub(vue) > 6 * 3600 * 1000;
            if locale.is_some() && vieille && !resolution.load(Ordering::Relaxed) && dernier_dns.map(|t| t.elapsed() > Duration::from_secs(60)).unwrap_or(true) && !hote_labo.is_empty() {
                dernier_dns = Some(Instant::now());
                resolution.store(true, Ordering::Relaxed);
                let (h, r2, drapeau) = (hote_labo.clone(), r.clone(), resolution.clone());
                std::thread::spawn(move || {
                    if let Ok(mut it) = (h.as_str(), port).to_socket_addrs() {
                        if let Some(a) = it.find(|a| a.is_ipv4()) {
                            if let Ok(mut x) = r2.lock() {
                                x.ip_labo = Some(a.ip());
                                x.ip_labo_vue = ms();
                            }
                        }
                    }
                    drapeau.store(false, Ordering::Relaxed);
                });
            }
            if let Ok(mut x) = r.lock() {
                x.etat = etat;
                x.ip_locale = locale;
                x.passerelle = passerelle;
            }
            locale_avant = locale;
            etat_avant = etat;
            std::thread::sleep(Duration::from_secs(5));
        }
    });
    partage
}

fn lire_json(f: &Path) -> Value {
    std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

/// La génération du réseau (etat/reseau.json) : elle monte à chaque retour d'Internet.
pub fn generation() -> u64 {
    lire_json(&fichier_reseau())["generation"].as_u64().unwrap_or(0)
}

/// (12.12, RS-7 « le mode xerboxion : ça cherche à envoyer des tsoins ») : dormir `d` par tranches d'une seconde, et repartir tout de
/// suite quand le réseau revient (la génération de etat/reseau.json change). Sans gardien : un sommeil ordinaire.
pub fn dormir(d: Duration) {
    let g0 = generation();
    let fin = Instant::now() + d;
    loop {
        let reste = fin.saturating_duration_since(Instant::now());
        if reste.is_zero() {
            return;
        }
        std::thread::sleep(reste.min(Duration::from_secs(1)));
        if generation() != g0 {
            return;
        }
    }
}

// ─────────────────────────────────────────── les enfants

struct Enfant {
    def: Def,
    proc: Option<Child>,
    /// quand le processus vivant est parti (l'horloge monotone, et l'heure pour l'état)
    lance: Option<(Instant, u64)>,
    relances: u32,
    /// le dernier délai appliqué (zéro : aucun)
    attente: Duration,
    prochain: Instant,
    prochain_ms: u64,
    code: Option<i32>,
    ailleurs: bool,
    /// le prochain départ est une relance (il est mort)
    mort: bool,
    note: String,
    /// en attente de quelque chose (une session graphique, Internet, ce système) : pourquoi
    attendu: Option<String>,
    /// (maintien) la vérification en cours : le processus, « démarrer » ou « état », depuis quand
    verif: Option<(Child, bool, Instant)>,
    allume: Option<bool>,
    allume_vu: u64,
}

impl Enfant {
    fn new(def: Def) -> Enfant {
        Enfant {
            def,
            proc: None,
            lance: None,
            relances: 0,
            attente: Duration::ZERO,
            prochain: Instant::now(),
            prochain_ms: 0,
            code: None,
            ailleurs: false,
            mort: false,
            note: String::new(),
            attendu: None,
            verif: None,
            allume: None,
            allume_vu: 0,
        }
    }

    fn plus_tard(&mut self, d: Duration) {
        self.prochain = Instant::now() + d;
        self.prochain_ms = ms() + d.as_millis() as u64;
    }

    fn arreter(&mut self, xb: &Path) {
        let avait = self.proc.is_some();
        if let Some(mut p) = self.proc.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
        if let Some((mut p, _, _)) = self.verif.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
        if avait && !self.def.arret.is_empty() {
            let mut c = Command::new(xb);
            c.args(&self.def.arret).env("XB_GARDIEN", "1").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            hote::sans_fenetre(&mut c);
            let _ = c.status();
        }
        self.lance = None;
    }

    fn json(&self) -> Value {
        let etat = match self.def.sorte {
            _ if !self.def.actif => "eteint",
            _ if self.attendu.is_some() => "attente",
            Sorte::Processus if self.proc.is_some() => "vivant",
            Sorte::Processus if self.ailleurs => "ailleurs",
            Sorte::Processus if self.mort => "mort",
            Sorte::Maintien if self.allume == Some(true) => "vivant",
            Sorte::Maintien if self.allume == Some(false) => "mort",
            _ => "attente",
        };
        json!({
            "nom": self.def.nom,
            "titre": self.def.titre,
            "commande": self.def.commande(),
            "sorte": if self.def.sorte == Sorte::Maintien { "maintien" } else { "processus" },
            "actif": self.def.actif,
            "etat": etat,
            "pid": self.proc.as_ref().map(|p| p.id()),
            "depuis": self.lance.map(|l| l.1),
            "relances": self.relances,
            "code": self.code,
            "prochain": if etat == "mort" || etat == "ailleurs" { Some(self.prochain_ms) } else { None },
            "verrou": self.def.verrou,
            "note": self.attendu.clone().unwrap_or_else(|| self.note.clone()),
            "allume_vu": if self.allume_vu > 0 { Some(self.allume_vu) } else { None },
        })
    }
}

fn journal(m: &str) {
    let f = fichier_journal();
    if std::fs::metadata(&f).map(|x| x.len() > JOURNAL_MAX).unwrap_or(false) {
        let _ = std::fs::rename(&f, f.with_extension("log.1"));
    }
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
        let _ = writeln!(o, "{} {m}", conf::maintenant());
    }
    println!("  {m}");
}

/// Un enfant, lancé sans fenêtre, sa sortie dans etat/gardien/<nom>.log (vidé à chaque départ, borné à 1 Mo).
fn lancer_enfant(xb: &Path, def: &Def) -> Result<Child, String> {
    let prog = def.programme.as_ref().map(PathBuf::from).unwrap_or_else(|| xb.to_path_buf());
    let f = journal_de(&def.nom);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let sortie = std::fs::OpenOptions::new().create(true).append(true).open(&f).map_err(|e| format!("{} : {e}", f.display()))?;
    let _ = sortie.set_len(0);
    let erreurs = sortie.try_clone().map_err(|e| e.to_string())?;
    let mut c = Command::new(&prog);
    c.args(&def.args)
        .stdin(Stdio::null())
        .stdout(sortie)
        .stderr(erreurs)
        .current_dir(conf::home())
        .env("XB_GARDIEN", "1")
        .env("NO_COLOR", "1")
        .env("XB_SILENCE", "1")
        .env_remove("XB_GARDIEN_HOTE");
    hote::sans_fenetre(&mut c);
    c.spawn().map_err(|e| format!("{} : {e}", prog.display()))
}

/// Une commande dont on lit la sortie (l'état du partage), sans fenêtre.
fn lancer_capture(xb: &Path, args: &[String]) -> Result<Child, String> {
    let mut c = Command::new(xb);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).current_dir(conf::home()).env("XB_GARDIEN", "1").env("NO_COLOR", "1").env("XB_SILENCE", "1").env_remove("XB_GARDIEN_HOTE");
    hote::sans_fenetre(&mut c);
    c.spawn().map_err(|e| e.to_string())
}

fn queue_du_journal(nom: &str) -> String {
    let Ok(mut f) = std::fs::File::open(journal_de(nom)) else { return String::new() };
    let n = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut b = vec![];
    use std::io::Seek;
    let _ = f.seek(std::io::SeekFrom::Start(n.saturating_sub(4096)));
    let _ = f.read_to_end(&mut b);
    derniere_ligne(&String::from_utf8_lossy(&b))
}

struct Ctx<'a> {
    xb: &'a Path,
    internet: bool,
    ecran: bool,
}

/// Un tour d'un enfant qui est un programme : est-il vivant ? mort ? tenu ailleurs ? à lancer ?
fn tour_processus(e: &mut Enfant, c: &Ctx) {
    let attendu = if !e.def.actif {
        Some("éteint (xb gardien allumer ".to_string() + &e.def.nom + ")")
    } else if !e.def.ici() {
        Some("pas sur ce système".to_string())
    } else if e.def.ecran && !c.ecran {
        Some("en attente d'une session graphique".to_string())
    } else {
        None
    };
    if let Some(a) = attendu {
        if e.proc.is_some() {
            journal(&format!("◼ {} : arrêté ({a})", e.def.titre));
            e.arreter(c.xb);
        }
        e.attendu = Some(a);
        e.ailleurs = false;
        return;
    }
    e.attendu = None;
    if let Some(p) = e.proc.as_mut() {
        match p.try_wait() {
            Ok(None) => return,
            Ok(Some(s)) => e.code = s.code(),
            Err(_) => e.code = None,
        }
        let vecu = e.lance.map(|l| l.0.elapsed()).unwrap_or_default();
        e.proc = None;
        e.lance = None;
        let pris = e.def.verrou.as_deref().map(tenu_ailleurs).unwrap_or(false);
        match apres_sortie(e.attente, vecu, pris) {
            Suite::Ailleurs => {
                e.ailleurs = true;
                e.note = format!("tenu ailleurs ({})", e.def.verrou.clone().unwrap_or_default());
                e.plus_tard(AILLEURS_REVOIR);
                journal(&format!("● {} : tenu ailleurs (son verrou est pris), je ne le relance pas", e.def.titre));
            }
            Suite::Relancer(d) => {
                e.attente = d;
                e.mort = true;
                e.note = queue_du_journal(&e.def.nom);
                e.plus_tard(d);
                journal(&format!("✗ {} est sorti ({}, a vécu {}) : relancé dans {}", e.def.titre, e.code.map(|c| format!("code {c}")).unwrap_or_else(|| "tué".into()), duree(vecu.as_millis() as u64), duree(d.as_millis() as u64)));
            }
        }
        return;
    }
    if Instant::now() < e.prochain {
        return;
    }
    if ms() < e.def.pas_avant && e.def.verrou.as_deref().map(|v| !tenu_ailleurs(v)).unwrap_or(true) {
        e.note = "laissé à celui que tu viens de lancer à la main (3 min pour prendre son port)".into();
        e.plus_tard(Duration::from_secs(5));
        return;
    }
    if let Some(v) = e.def.verrou.clone() {
        if tenu_ailleurs(&v) {
            if !e.ailleurs {
                journal(&format!("● {} : tenu ailleurs ({v})", e.def.titre));
            }
            e.ailleurs = true;
            e.note = format!("tenu ailleurs ({v})");
            e.plus_tard(AILLEURS_REVOIR);
            return;
        }
    }
    e.ailleurs = false;
    match lancer_enfant(c.xb, &e.def) {
        Ok(p) => {
            if e.mort {
                e.relances += 1;
            }
            journal(&format!("▸ {} : {} (pid {}, {})", e.def.titre, if e.mort { "relancé" } else { "lancé" }, p.id(), e.def.commande()));
            e.mort = false;
            e.note.clear();
            e.lance = Some((Instant::now(), ms()));
            e.proc = Some(p);
        }
        Err(err) => {
            e.attente = delai_suivant(e.attente, Duration::ZERO);
            e.mort = true;
            e.note = err.clone();
            let d = e.attente;
            e.plus_tard(d);
            journal(&format!("✗ {} ne se lance pas : {err} (dans {})", e.def.titre, duree(d.as_millis() as u64)));
        }
    }
}

/// Un tour d'un enfant qui est un état du système (le partage de connexion) : on regarde de temps en temps et au retour d'Internet ;
/// éteint alors qu'il y a une connexion à partager → on le rallume par la commande qui existe (xb reseau demarrer).
fn tour_maintien(e: &mut Enfant, c: &Ctx) {
    let attendu = if !e.def.actif {
        Some("éteint (xb gardien allumer ".to_string() + &e.def.nom + ")")
    } else if !e.def.ici() {
        Some("pas sur ce système".to_string())
    } else if e.def.etat.is_empty() {
        Some("pas de commande d'état dans gardien.json".to_string())
    } else {
        None
    };
    if let Some(a) = attendu {
        if let Some((mut p, _, _)) = e.verif.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
        e.attendu = Some(a);
        return;
    }
    if let Some((p, _, debut)) = e.verif.as_mut() {
        let fini = match p.try_wait() {
            Ok(None) if debut.elapsed() > Duration::from_secs(120) => {
                let _ = p.kill();
                let _ = p.wait();
                Some(false)
            }
            Ok(None) => return,
            Ok(Some(s)) => Some(s.success()),
            Err(_) => Some(false),
        };
        let (mut p, demarrer, debut) = e.verif.take().expect("verif");
        let ok = fini.unwrap_or(false);
        let mut sortie = String::new();
        if let Some(mut o) = p.stdout.take() {
            let _ = o.read_to_string(&mut sortie);
        }
        if debut.elapsed() > Duration::from_secs(120) {
            e.note = "trop long (2 min) : je réessaie plus tard".into();
            e.plus_tard(MAINTIEN_TOUTES);
            return;
        }
        if !demarrer {
            if sortie.contains(&e.def.allume) {
                if e.allume != Some(true) {
                    journal(&format!("● {} : allumé", e.def.titre));
                }
                e.allume = Some(true);
                e.allume_vu = ms();
                e.attente = Duration::ZERO;
                e.note = derniere_ligne(&sortie);
                e.plus_tard(MAINTIEN_TOUTES);
            } else if c.internet {
                e.allume = Some(false);
                match lancer_capture(c.xb, &e.def.args) {
                    Ok(p) => {
                        journal(&format!("◌ {} : éteint, je le rallume ({})", e.def.titre, e.def.commande()));
                        e.verif = Some((p, true, Instant::now()));
                    }
                    Err(err) => {
                        e.note = err;
                        e.plus_tard(MAINTIEN_TOUTES);
                    }
                }
            } else {
                e.allume = Some(false);
                e.note = "éteint ; il revient avec Internet".into();
                e.plus_tard(MAINTIEN_TOUTES);
            }
        } else if ok {
            e.relances += 1;
            e.attente = Duration::ZERO;
            e.note = "rallumé".into();
            journal(&format!("● {} : rallumé", e.def.titre));
            // revérifié bientôt : Windows met quelques secondes à l'annoncer
            e.plus_tard(Duration::from_secs(20));
        } else {
            e.attente = delai_suivant(e.attente, Duration::ZERO).max(Duration::from_secs(30));
            e.note = format!("refusé : {}", derniere_ligne(&sortie));
            let d = e.attente;
            e.plus_tard(d);
            journal(&format!("✗ {} : {} (je réessaie dans {})", e.def.titre, e.note, duree(d.as_millis() as u64)));
        }
        return;
    }
    if !c.internet {
        // un partage de connexion a besoin d'une connexion à partager : sans elle, on ne touche à rien (et jamais à la carte Wi-Fi)
        e.attendu = Some("en attente d'Internet (un partage a besoin d'une connexion à partager)".into());
        return;
    }
    e.attendu = None;
    if Instant::now() >= e.prochain {
        match lancer_capture(c.xb, &e.def.etat) {
            Ok(p) => e.verif = Some((p, false, Instant::now())),
            Err(err) => {
                e.note = err;
                e.plus_tard(MAINTIEN_TOUTES);
            }
        }
    }
}

struct Gardien {
    xb: PathBuf,
    enfants: Vec<Enfant>,
}

impl Gardien {
    fn relire(&mut self, l: &[Value]) {
        let defs: Vec<Def> = l.iter().filter_map(Def::depuis).collect();
        // ceux qui ont quitté la liste : arrêtés
        let xb = self.xb.clone();
        for e in self.enfants.iter_mut().filter(|e| !defs.iter().any(|d| d.nom == e.def.nom)) {
            e.arreter(&xb);
        }
        self.enfants.retain(|e| defs.iter().any(|d| d.nom == e.def.nom));
        for d in defs {
            match self.enfants.iter_mut().find(|e| e.def.nom == d.nom) {
                Some(e) => {
                    // une autre commande : il repart avec la nouvelle (ce n'est pas une relance)
                    if (e.def.args != d.args || e.def.programme != d.programme) && e.proc.is_some() {
                        journal(&format!("↻ {} : la commande a changé ({})", d.titre, d.commande()));
                        e.arreter(&xb);
                        e.prochain = Instant::now();
                    }
                    e.def = d;
                }
                None => self.enfants.push(Enfant::new(d)),
            }
        }
    }

    /// Le réseau est revenu : les délais repartent de 1 s et les morts repartent tout de suite ; le partage est revu dans 10 s.
    fn reveiller(&mut self) -> usize {
        let mut n = 0;
        for e in self.enfants.iter_mut().filter(|e| e.def.actif) {
            match e.def.sorte {
                Sorte::Processus if e.proc.is_none() => {
                    e.attente = Duration::ZERO;
                    e.plus_tard(Duration::ZERO);
                    n += 1;
                }
                Sorte::Maintien if e.verif.is_none() => {
                    e.plus_tard(Duration::from_secs(10));
                    n += 1;
                }
                _ => {}
            }
        }
        n
    }

    fn tour(&mut self, c: &Ctx) {
        for e in self.enfants.iter_mut() {
            match e.def.sorte {
                Sorte::Processus => tour_processus(e, c),
                Sorte::Maintien => tour_maintien(e, c),
            }
        }
    }

    fn tout_arreter(&mut self) {
        let xb = self.xb.clone();
        for e in self.enfants.iter_mut() {
            e.arreter(&xb);
        }
    }
}

fn empreinte_de(f: &Path) -> Option<(u64, SystemTime)> {
    let m = std::fs::metadata(f).ok()?;
    Some((m.len(), m.modified().ok()?))
}

fn date_de(f: &Path) -> Option<SystemTime> {
    std::fs::metadata(f).ok().and_then(|m| m.modified().ok())
}

fn ecrire_reseau(r: &Reseau, generation: u64, depuis: u64, retours: u64) {
    let v = json!({
        "etat": r.etat.cle(),
        "mot": r.etat.mot(),
        "depuis": depuis,
        "generation": generation,
        "retours": retours,
        "ip_locale": r.ip_locale.map(|i| i.to_string()),
        "passerelle": r.passerelle.map(|i| i.to_string()),
        "ip_labo": r.ip_labo.map(|i| i.to_string()),
        "ip_labo_vue": r.ip_labo_vue,
        "vu": ms(),
    });
    let _ = ecrire_atomique(&fichier_reseau(), &(v.to_string() + "\n"));
}

/// Le gardien lui-même (xb gardien lancer).
pub fn lancer() -> i32 {
    let verrou = match UdpSocket::bind(("127.0.0.1", PORT)) {
        Ok(s) => s,
        // lancé par un superviseur (systemd --user, launchd) qui relancerait un gardien sorti : il attend son tour, sans bruit
        Err(_) if hote::supervise() => loop {
            std::thread::sleep(Duration::from_secs(5));
            if let Ok(s) = UdpSocket::bind(("127.0.0.1", PORT)) {
                break s;
            }
        },
        Err(_) => {
            println!("  ◇ un gardien tourne déjà sur cette machine (xb gardien : son état)");
            return 0;
        }
    };
    let _ = verrou.set_nonblocking(true);
    let _ = std::fs::create_dir_all(dossier().join("gardien"));
    // le chemin de xb, pris maintenant : sous Linux, une fois xb remplacé par une mise à jour, current_exe() dit « (deleted) »
    let xb = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("xb"));
    let empreinte = empreinte_de(&xb);
    let (l, existait) = liste_lue();
    if !existait {
        let _ = ecrire_liste(&l);
    }
    let mut g = Gardien { xb: xb.clone(), enfants: vec![] };
    g.relire(&l);
    let mut liste_date = date_de(&fichier_liste());

    // le réseau : l'adresse du labo et la génération d'avant (elle ne redescend jamais)
    let avant = lire_json(&fichier_reseau());
    let mut generation = avant["generation"].as_u64().unwrap_or(0);
    let mut retours = avant["retours"].as_u64().unwrap_or(0);
    let depart = Reseau {
        etat: EtatReseau::HorsLigne,
        ip_locale: None,
        passerelle: None,
        ip_labo: avant["ip_labo"].as_str().and_then(|s| s.parse().ok()),
        ip_labo_vue: avant["ip_labo_vue"].as_u64().unwrap_or(0),
    };
    let (hote_labo, port) = hote_port(&conf::url(&conf::lire()));
    let net = sonder_en_fond(hote_labo, port, depart);
    let depuis = ms();
    let machine = crate::presence::nom_machine();
    journal(&format!("◈ le gardien de {machine} part (xb {VERSION}, pid {})", std::process::id()));

    let mut etat_avant: Option<EtatReseau> = None;
    let mut etat_depuis = ms();
    let mut labo_avant: Option<IpAddr> = None;
    let mut ecran = hote::session_graphique();
    let mut ecran_vu = Instant::now();
    let mut minute = Instant::now();
    let mut hote_vu = Instant::now() - Duration::from_secs(3600);
    let mut demarrage = (false, String::new());
    let mut ailleurs: Vec<(String, String)> = vec![];
    let mut ecrit = String::new();
    let mut ecrit_a = Instant::now() - Duration::from_secs(3600);
    // le mode (etat/xb.json), relu toutes les 5 s pour l'état (sobre : pas à chaque seconde)
    let mut mode = crate::modes::niveau_de(&conf::lire());
    let mut mode_vu = Instant::now();
    loop {
        // les messages (le verrou est aussi une boîte aux lettres, sur cette machine seulement)
        let mut b = [0u8; 64];
        while let Ok((n, _)) = verrou.recv_from(&mut b) {
            match &b[..n] {
                b"arreter" => {
                    journal("◼ le gardien s'arrête, et ce qu'il tient avec lui (xb gardien arreter)");
                    g.tout_arreter();
                    let mut e = lire_json(&fichier_etat());
                    if let Some(o) = e.as_object_mut() {
                        o.insert("arrete".into(), json!(ms()));
                        let _ = ecrire_atomique(&fichier_etat(), &(Value::Object(o.clone()).to_string() + "\n"));
                    }
                    return 0;
                }
                b"reveil" => {
                    g.reveiller();
                }
                _ => {}
            }
        }
        // la liste, relue quand le fichier change (xb reseau, xb mains servir, xb gardien allumer, ou à la main)
        let d = date_de(&fichier_liste());
        if d != liste_date {
            liste_date = d;
            journal("↻ la liste a changé : relue");
            g.relire(&liste_lue().0);
        }
        // le réseau
        let r = net.lock().map(|x| x.clone()).unwrap_or(Reseau { etat: EtatReseau::HorsLigne, ip_locale: None, passerelle: None, ip_labo: None, ip_labo_vue: 0 });
        if Some(r.etat) != etat_avant {
            if r.etat == EtatReseau::Internet && etat_avant.is_some() {
                generation += 1;
                retours += 1;
                let n = g.reveiller();
                journal(&format!("⬡ {} → Internet : {n} enfants réveillés", etat_avant.map(|e| e.mot()).unwrap_or("")));
            } else {
                journal(&format!("⬡ réseau : {}{}", r.etat.mot(), r.ip_locale.map(|i| format!(" ({i})")).unwrap_or_default()));
            }
            etat_avant = Some(r.etat);
            etat_depuis = ms();
            labo_avant = r.ip_labo;
            ecrire_reseau(&r, generation, etat_depuis, retours);
        } else if r.ip_labo != labo_avant {
            labo_avant = r.ip_labo;
            ecrire_reseau(&r, generation, etat_depuis, retours);
        }
        // la session graphique (Linux, pour le tsoin de l'ordion), revue chaque minute
        if ecran_vu.elapsed() > Duration::from_secs(60) {
            ecran = hote::session_graphique();
            ecran_vu = Instant::now();
        }
        g.tour(&Ctx { xb: &xb, internet: r.etat == EtatReseau::Internet, ecran });
        // chaque minute : les journaux des enfants bornés (1 Mo), et xb a-t-il changé (une mise à jour) ?
        if minute.elapsed() > Duration::from_secs(60) {
            minute = Instant::now();
            for e in g.enfants.iter().filter(|e| e.proc.is_some()) {
                let f = journal_de(&e.def.nom);
                if std::fs::metadata(&f).map(|m| m.len() > JOURNAL_MAX).unwrap_or(false) {
                    if let Ok(o) = std::fs::OpenOptions::new().write(true).open(&f) {
                        let _ = o.set_len(0);
                    }
                }
            }
            let maintenant = empreinte_de(&xb);
            if maintenant.is_some() && maintenant != empreinte && maintenant.map(|m| m.0 > 0).unwrap_or(false) {
                // les enfants continuent (le gardien suivant les voit « tenus ailleurs » et les reprend à leur mort) ; sous systemd,
                // c'est lui qui relance le gardien
                journal("◈ xb a changé (une mise à jour) : le gardien se relance avec le nouveau");
                drop(verrou);
                if !hote::supervise() {
                    let mut c = Command::new(&xb);
                    c.args(["gardien", "lancer"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                    hote::detacher(&mut c);
                    let _ = c.spawn();
                }
                return 0;
            }
        }
        // l'hôte : le démarrage installé ? ce qui démarre par ailleurs (les anciens .vbs, les unités xb-*) ; toutes les 5 min
        if hote_vu.elapsed() > Duration::from_secs(300) {
            hote_vu = Instant::now();
            demarrage = hote::demarrage_vite();
            ailleurs = hote::ailleurs();
        }
        // l'état : écrit quand il change, et au moins toutes les 30 s (le « vu » dit que le gardien vit)
        if mode_vu.elapsed() > Duration::from_secs(5) {
            mode = crate::modes::niveau_de(&conf::lire());
            mode_vu = Instant::now();
        }
        let e = json!({
            "v": 1,
            "pid": std::process::id(),
            "machine": machine,
            "xb": VERSION,
            "chemin": xb.display().to_string(),
            "depuis": depuis,
            "mode": mode,
            "reseau": {
                "etat": r.etat.cle(),
                "mot": r.etat.mot(),
                "depuis": etat_depuis,
                "generation": generation,
                "retours": retours,
                "ip_locale": r.ip_locale.map(|i| i.to_string()),
                "passerelle": r.passerelle.map(|i| i.to_string()),
            },
            "enfants": g.enfants.iter().map(|e| e.json()).collect::<Vec<_>>(),
            "demarrage": { "installe": demarrage.0, "comment": demarrage.1 },
            "ailleurs": ailleurs.iter().map(|(n, e)| json!({ "nom": n, "etat": e })).collect::<Vec<_>>(),
        });
        let t = e.to_string();
        if t != ecrit || ecrit_a.elapsed() > Duration::from_secs(30) {
            let mut avec_vu = e.clone();
            avec_vu["vu"] = json!(ms());
            if ecrire_atomique(&fichier_etat(), &(avec_vu.to_string() + "\n")).is_ok() {
                ecrit = t;
                ecrit_a = Instant::now();
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

// ─────────────────────────────────────────── les commandes

/// Un gardien tourne-t-il sur cette machine (son verrou est pris) ?
pub fn tourne() -> bool {
    UdpSocket::bind(("127.0.0.1", PORT)).is_err()
}

/// (12.12) xb labo ne lance plus rien lui-même : il s'assure que le gardien tourne (par l'hôte s'il y est installé, sinon détaché, sans
/// fenêtre). Rend vrai s'il tourne déjà ou s'il vient d'être lancé.
pub fn assurer() -> bool {
    if tourne() {
        return true;
    }
    if hote::demarrer_par_l_hote() {
        return true;
    }
    let Ok(xb) = std::env::current_exe() else { return false };
    let mut c = Command::new(xb);
    c.args(["gardien", "lancer"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).env_remove("XB_GARDIEN_HOTE");
    hote::detacher(&mut c);
    c.spawn().is_ok()
}

fn envoyer(m: &[u8]) -> bool {
    UdpSocket::bind("127.0.0.1:0").and_then(|s| s.send_to(m, ("127.0.0.1", PORT))).is_ok()
}

pub fn arreter(dire: bool) -> i32 {
    let par_l_hote = hote::arreter_par_l_hote();
    if tourne() {
        envoyer(b"arreter");
    }
    let fin = Instant::now() + Duration::from_secs(5);
    while tourne() && Instant::now() < fin {
        std::thread::sleep(Duration::from_millis(200));
    }
    if dire {
        if tourne() {
            println!("  {} le gardien ne s'est pas arrêté (5 s) : xb gardien, puis son pid", term::jaune("◇"));
            return 1;
        }
        println!("  {} le gardien est arrêté{}", term::vert("◼"), if par_l_hote { " (et son service)" } else { "" });
        println!("    {}", term::pale("le démarrage le relance (Windows : dans 5 min au plus), xb labo aussi quand il s'ouvre ; xb gardien retirer pour de bon"));
    }
    0
}

fn allumer(nom: Option<&str>, actif: bool) -> i32 {
    let (l, _) = liste_lue();
    let noms: Vec<String> = l.iter().filter_map(|e| e["nom"].as_str().map(String::from)).collect();
    let Some(nom) = nom.filter(|n| noms.iter().any(|x| x == n)) else {
        println!("  xb gardien {} <nom>   ({})", if actif { "allumer" } else { "eteindre" }, noms.join(", "));
        return 1;
    };
    let titre = l.iter().find(|e| e["nom"] == nom).and_then(|e| e["titre"].as_str().map(String::from)).unwrap_or_else(|| nom.to_string());
    let change = retenir(nom, actif, None, false);
    if !change {
        println!("  {} {titre} : déjà {}", term::pale("◇"), if actif { "allumé" } else { "éteint" });
    } else if !actif {
        println!("  {} {titre} : éteint ; le gardien l'arrête dans la seconde", term::vert("◼"));
    }
    if actif {
        assurer();
    }
    0
}

fn aide() -> i32 {
    println!("  {} xb gardien : ce que tu as allumé une fois reste allumé, et revient seul avec le réseau", term::cyan("◈"));
    for (c, d) in [
        ("xb gardien [--json]", "l'état : ce qui tourne, depuis quand, les relances, le réseau"),
        ("xb gardien lancer", "le gardien lui-même (un seul par machine ; le démarrage et xb labo le lancent)"),
        ("xb gardien allumer|eteindre <nom>", "retenir ou oublier un enfant (pousseur, tsoin-ordion, ordion-lien, mains, reseau)"),
        ("xb gardien installer", "au démarrage de la machine, sans droits d'administrateur"),
        ("xb gardien retirer", "plus au démarrage (xb labo le relance encore quand il s'ouvre)"),
        ("xb gardien arreter", "arrêter le gardien et ce qu'il tient"),
    ] {
        println!("    {:<40} {}", term::cyan(c), d);
    }
    println!("    {}", term::pale("la liste : <xerboxion>/etat/gardien.json · le journal : etat/gardien.log · le réseau : etat/reseau.json"));
    0
}

pub fn commande(args: &[String], json_out: bool) -> i32 {
    match args.first().map(|s| s.as_str()) {
        None | Some("etat" | "état" | "status") => etat(json_out),
        Some("lancer" | "demarrer" | "démarrer" | "tourner") => lancer(),
        Some("installer" | "install") => {
            let Ok(xb) = std::env::current_exe() else { return 1 };
            match hote::installer(&xb) {
                Ok(l) => {
                    for x in l {
                        println!("{x}");
                    }
                    assurer();
                    0
                }
                Err(e) => {
                    println!("  {} {e}", term::rouge("✗"));
                    1
                }
            }
        }
        Some("retirer" | "desinstaller" | "désinstaller" | "uninstall") => {
            for x in hote::retirer() {
                println!("{x}");
            }
            arreter(false);
            println!("  {} le gardien ne démarre plus avec la machine ; xb labo le relance quand il s'ouvre (xb gardien installer pour revenir)", term::vert("◼"));
            0
        }
        Some("arreter" | "arrêter" | "stop") => arreter(true),
        Some("allumer" | "on") => allumer(args.get(1).map(|s| s.as_str()), true),
        Some("eteindre" | "éteindre" | "off") => allumer(args.get(1).map(|s| s.as_str()), false),
        Some("reveil" | "réveil") => {
            envoyer(b"reveil");
            0
        }
        Some("aide" | "help") => aide(),
        Some(_) => {
            aide();
            1
        }
    }
}

fn glyphe(etat: &str) -> String {
    match etat {
        "vivant" => term::vert("●"),
        "ailleurs" => term::cyan("●"),
        "mort" => term::jaune("✗"),
        "eteint" => term::pale("◌"),
        _ => term::jaune("◌"),
    }
}

/// Une ligne d'un enfant, la même au terminal et (en texte) dans xb labo.
fn ligne_enfant(e: &Value, maintenant: u64) -> String {
    let etat = e["etat"].as_str().unwrap_or("");
    let depuis = e["depuis"].as_u64().map(|d| duree(maintenant.saturating_sub(d)));
    let relances = e["relances"].as_u64().unwrap_or(0);
    let note = e["note"].as_str().unwrap_or("");
    let quoi = match etat {
        "vivant" if e["sorte"] == "maintien" => format!("allumé{}", e["allume_vu"].as_u64().map(|v| format!(" (vu il y a {})", duree(maintenant.saturating_sub(v)))).unwrap_or_default()),
        "vivant" => format!("vivant{}", depuis.map(|d| format!(" depuis {d}")).unwrap_or_default()),
        "ailleurs" => "tenu ailleurs".to_string(),
        "mort" if e["sorte"] == "maintien" => format!("éteint{}", if note.is_empty() { String::new() } else { format!(" : {note}") }),
        "mort" => format!("mort, relancé {}", e["prochain"].as_u64().map(|p| if p > maintenant { format!("dans {}", duree(p - maintenant)) } else { "maintenant".into() }).unwrap_or_default()),
        "eteint" => "éteint".to_string(),
        _ => if note.is_empty() { "en attente".to_string() } else { note.to_string() },
    };
    let mut l = format!("{:<30} {:<22} {quoi}", e["titre"].as_str().unwrap_or(""), e["commande"].as_str().unwrap_or(""));
    if relances > 0 || etat == "vivant" {
        l.push_str(&format!(" · {relances} relance{}", if relances > 1 { "s" } else { "" }));
    }
    if let Some(c) = e["code"].as_i64().filter(|_| etat == "mort") {
        l.push_str(&format!(" (code {c})"));
    }
    if etat == "mort" && e["sorte"] != "maintien" && !note.is_empty() {
        l.push_str(&format!(" · « {note} »"));
    }
    l
}

fn etat(json_out: bool) -> i32 {
    let marche = tourne();
    let e = lire_json(&fichier_etat());
    let (liste, _) = liste_lue();
    let (installe, comment) = hote::demarrage();
    if json_out {
        println!("{}", json!({ "tourne": marche, "etat": e, "liste": liste, "demarrage": { "installe": installe, "comment": comment }, "reseau": lire_json(&fichier_reseau()) }));
        return 0;
    }
    let maintenant = ms();
    let frais = e.is_object() && e["arrete"].is_null();
    println!();
    if marche && frais {
        println!(
            "  {} le gardien de {} : tourne depuis {}  {}",
            term::vert("◈"),
            e["machine"].as_str().unwrap_or(""),
            duree(maintenant.saturating_sub(e["depuis"].as_u64().unwrap_or(maintenant))),
            term::pale(&format!("(pid {}, xb {}, mode {})", e["pid"], e["xb"].as_str().unwrap_or("?"), e["mode"].as_str().unwrap_or("?")))
        );
    } else if marche {
        println!("  {} un gardien tourne ici (il n'a pas encore écrit son état)", term::vert("◈"));
    } else {
        let vu = e["vu"].as_u64().map(|v| format!(" (dernier signe il y a {})", duree(maintenant.saturating_sub(v)))).unwrap_or_default();
        println!("  {} le gardien ne tourne pas{vu} : xb gardien lancer (xb labo le lance aussi)", term::jaune("◌"));
    }
    // le réseau
    let r = if marche && frais { e["reseau"].clone() } else { lire_json(&fichier_reseau()) };
    if r.is_object() {
        let etat = r["etat"].as_str().unwrap_or("");
        let g = match etat {
            "internet" => term::vert("●"),
            "local" => term::jaune("◐"),
            _ => term::rouge("◌"),
        };
        let adr = match (r["ip_locale"].as_str(), r["passerelle"].as_str()) {
            (Some(i), Some(p)) => format!(" · {i} → passerelle {p}"),
            (Some(i), None) => format!(" · {i}"),
            _ => String::new(),
        };
        let retours = r["retours"].as_u64().unwrap_or(0);
        println!(
            "    réseau : {g} {} depuis {}{adr}{}",
            r["mot"].as_str().unwrap_or(etat),
            duree(maintenant.saturating_sub(r["depuis"].as_u64().unwrap_or(maintenant))),
            if retours > 0 { format!(" · {retours} retour{}", if retours > 1 { "s" } else { "" }) } else { String::new() }
        );
    }
    // les enfants
    println!();
    if marche && frais {
        for x in e["enfants"].as_array().cloned().unwrap_or_default() {
            println!("    {} {}", glyphe(x["etat"].as_str().unwrap_or("")), ligne_enfant(&x, maintenant));
        }
    } else {
        for x in &liste {
            if let Some(d) = Def::depuis(x) {
                println!("    {} {:<30} {:<22} {}", term::pale("◌"), d.titre, d.commande(), if d.actif { "retenu (le gardien le lancera)" } else { "éteint" });
            }
        }
    }
    // ce qui démarre par ailleurs (montré, pas tenu)
    let ailleurs: Vec<String> = if marche && frais {
        e["ailleurs"].as_array().cloned().unwrap_or_default().iter().map(|a| format!("{} ({})", a["nom"].as_str().unwrap_or(""), a["etat"].as_str().unwrap_or(""))).collect()
    } else {
        hote::ailleurs().into_iter().map(|(n, e)| format!("{n} ({e})")).collect()
    };
    println!();
    if !ailleurs.is_empty() {
        println!("    {} {}", term::pale("démarre aussi par ailleurs :"), ailleurs.join(" · "));
    }
    if installe {
        println!("    {} au démarrage : {comment}", term::vert("✓"));
    } else {
        println!("    {} pas encore au démarrage de la machine : xb gardien installer {}", term::jaune("◌"), term::pale(&format!("({comment})")));
    }
    println!("    {}", term::pale("xb gardien allumer|eteindre <nom> · le journal : etat/gardien.log"));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gardien_la_table_des_delais() {
        let s = Duration::from_secs;
        let mut d = Duration::ZERO;
        let mut vus = vec![];
        for _ in 0..11 {
            d = delai_suivant(d, s(2));
            vus.push(d.as_secs());
        }
        assert_eq!(vus, vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);
        // un enfant qui avait vécu 10 min : on repart de 1 s
        assert_eq!(delai_suivant(s(300), s(600)), s(1));
        assert_eq!(delai_suivant(s(300), s(599)), s(300));
    }

    #[test]
    fn gardien_un_enfant_tenu_ailleurs_n_est_pas_relance() {
        assert_eq!(apres_sortie(Duration::from_secs(8), Duration::from_millis(30), true), Suite::Ailleurs);
        assert_eq!(apres_sortie(Duration::from_secs(8), Duration::from_millis(30), false), Suite::Relancer(Duration::from_secs(16)));
        // un vrai port pris : le verrou le voit
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        let v = format!("udp:{}", s.local_addr().unwrap());
        assert!(tenu_ailleurs(&v));
        drop(s);
        assert!(!tenu_ailleurs(&v));
        let t = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(tenu_ailleurs(&format!("tcp:{}", t.local_addr().unwrap())));
        assert!(!tenu_ailleurs("n'importe quoi"));
    }

    #[test]
    fn gardien_la_liste_par_defaut_se_lit() {
        let mut k = serde_json::Map::new();
        let l = liste_par_defaut(&k);
        let defs: Vec<Def> = l.iter().filter_map(Def::depuis).collect();
        assert_eq!(defs.len(), 5);
        assert!(defs.iter().any(|d| d.nom == "pousseur" && d.actif && d.verrou.as_deref() == Some("udp:127.0.0.1:8752")));
        let reseau = defs.iter().find(|d| d.nom == "reseau").unwrap();
        assert_eq!(reseau.sorte, Sorte::Maintien);
        assert!(!reseau.actif);
        k.insert("reseau".into(), json!({ "ssid": "xerboxion-essai" }));
        let l = liste_par_defaut(&k);
        assert!(Def::depuis(l.iter().find(|e| e["nom"] == "reseau").unwrap()).unwrap().actif);
        assert_eq!(defs.iter().find(|d| d.nom == "mains").unwrap().commande(), "xb mains servir");
    }

    #[test]
    fn gardien_hote_et_port_du_labo() {
        assert_eq!(hote_port("https://labo.j0bot.ch"), ("labo.j0bot.ch".to_string(), 443));
        assert_eq!(hote_port("http://127.0.0.1:8000/x"), ("127.0.0.1".to_string(), 8000));
        assert_eq!(hote_port("https://a.b:8443"), ("a.b".to_string(), 8443));
    }

    #[test]
    fn gardien_durees() {
        assert_eq!(duree(4_000), "4 s");
        assert_eq!(duree(12 * 60_000), "12 min");
        assert_eq!(duree((2 * 3600 + 14 * 60) * 1000), "2 h 14 min");
    }

    /// (à la main : cargo test gardien_sonde -- --ignored --nocapture) la sonde sur cette machine : la route sans rien envoyer, la
    /// passerelle, Internet par TCP sans DNS
    #[test]
    #[ignore]
    fn gardien_sonde_ici() {
        let locale = route_vers(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)));
        let passerelle = hote::passerelle(locale);
        let internet = internet_ok(None, 443);
        println!("route : {locale:?} · passerelle : {passerelle:?} · Internet : {internet}");
        assert!(locale.is_some());
    }

    /// (à la main : cargo test gardien -- --ignored) un enfant factice, tué, revient en moins de 2 s
    #[cfg(unix)]
    #[test]
    #[ignore]
    fn gardien_un_enfant_tue_revient() {
        let d = std::env::temp_dir().join(format!("xb-gardien-{}", std::process::id()));
        std::env::set_var("XERBOXION_HOME", &d);
        let _ = std::fs::create_dir_all(d.join("etat"));
        let def = Def::depuis(&json!({ "nom": "factice", "programme": "sleep", "args": ["30"], "actif": true })).unwrap();
        let mut g = Gardien { xb: PathBuf::from("xb"), enfants: vec![Enfant::new(def)] };
        let c = Ctx { xb: Path::new("xb"), internet: true, ecran: true };
        g.tour(&c);
        let pid = g.enfants[0].proc.as_ref().map(|p| p.id()).expect("lancé");
        let _ = Command::new("kill").arg(pid.to_string()).status();
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(2) {
            g.tour(&c);
            if g.enfants[0].relances == 1 && g.enfants[0].proc.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(g.enfants[0].relances, 1, "{:?}", g.enfants[0].note);
        assert!(g.enfants[0].proc.as_ref().map(|p| p.id()) != Some(pid));
        g.tout_arreter();
        let _ = std::fs::remove_dir_all(&d);
    }
}
