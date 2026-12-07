//! xb, en Rust (06.12.2026). Le CLI du xerboxion : ce qui est porté ici tourne ici ; le reste est passé au xb JS (xb.mjs du labo),
//! tel quel, le temps de la transition. Même dossier (~/xerboxion, ou XERBOXION_HOME), même état (etat/xb.json).
//!
//!   xb                      la première fois : le QR (ton compte) ou un nom (le mode bion) ; ensuite le xer terminal (xb JS)
//!   xb init [--url U] [--nom N]     se connecter par le QR (le téléphone déjà connecté au labo valide)
//!   xb mode [bion|xion|xeroction|xerboxion|chill-tekk] [--nom N]   le fil des modes ; les modes d'appareil : xb JS
//!   xb qr <texte> [--ascii]         un QR dans le terminal
//!   xb glyphes [noms] [--petit|--grand] [--ascii] [--chill-tekk]   les glyphes au trait fin
//!   xb dossier                       ton dossier xerboxion : ploxions/, nexus/<labo>/
//!   xb xos [ecrire] [--vers F] [--avec jeu,musique] [--sans-fichiers]   tout le dossier en un xerboxion.xos
//!   xb xos lire|ouvrir [F] [--extraire]   le relire (sans rien changer ; --extraire : les fichiers, sans écraser)
//!   xb xos <F>                       le recréer ici
//!   xb benchmark [--cible U] [--contre U2] [--fois N] [--sans-local] [--json]   la vitesse du labo, du serveur et d'ici, comparée au passage d'avant

mod audit;
mod bench;
mod boxion;
mod cartes;
mod composants;
mod conf;
mod coureur;
mod connexion;
mod dns;
mod dossier;
mod glyphes;
mod gpg;
mod historique;
mod insta;
mod js;
mod liens;
mod pi;
mod presence;
mod maj;
mod modes;
mod qr;
mod redondance;
mod repliquer;
mod sortie;
mod term;
mod tmux;
mod usb;
mod xer;
mod xerbot;
mod xion;
mod xos;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const AVEC_VALEUR: [&str; 28] = ["boucle", "url", "nom", "jeton", "vers", "avec", "max", "max-fichier", "depuis", "cible", "contre", "fois", "machines", "ttl", "classe", "port", "wifi", "mdp", "ssid", "ap-mdp", "carte", "cle", "pour", "duree", "cadre", "taille", "plein", "role"];

#[derive(Default)]
struct Args {
    pos: Vec<String>,
    opts: std::collections::HashMap<String, String>,
}

impl Args {
    fn lire(brut: &[String]) -> Args {
        let mut a = Args::default();
        let mut i = 0;
        while i < brut.len() {
            let s = &brut[i];
            if let Some(o) = s.strip_prefix("--").filter(|o| !o.is_empty()) {
                if let Some((k, v)) = o.split_once('=') {
                    a.opts.insert(k.to_string(), v.to_string());
                } else if AVEC_VALEUR.contains(&o) && i + 1 < brut.len() {
                    a.opts.insert(o.to_string(), brut[i + 1].clone());
                    i += 1;
                } else {
                    a.opts.insert(o.to_string(), String::new());
                }
            } else {
                a.pos.push(s.clone());
            }
            i += 1;
        }
        a
    }
    fn a(&self, k: &str) -> bool {
        self.opts.contains_key(k)
    }
    fn v(&self, k: &str) -> Option<String> {
        self.opts.get(k).filter(|v| !v.is_empty()).cloned()
    }
}

fn passer_ou_dire(brut: &[String]) -> i32 {
    let r = js::passer(brut, true).or_else(|| if js::assurer() { js::passer(brut, true) } else { None });
    match r {
        Some(c) => c,
        None => sortie::stop(&format!(
            "« xb {} » n'est pas encore en Rust, et le xb JS n'est pas installé ici ({}) : curl -fsSL https://labo.j0bot.ch/downloads/xb/installer.sh | sh",
            brut.first().map(|s| s.as_str()).unwrap_or(""),
            conf::home().join("bin").join("xb.mjs").display()
        )),
    }
}

fn aide() {
    // (07.12, RS-7 : « l'aide, quel bourbier ») : l'essentiel, rangé ; « xb aide tout » pour tout (le xb JS compris)
    let t = |s: &str| term::cyan(s);
    println!();
    println!("  {}  xb {VERSION}   {}", term::cyan("◈"), term::pale("l'outil du xerboxion"));
    for (titre, lignes) in [
        ("toi", vec![("xb login", "te connecter (un QR)"), ("xb maj", "tout mettre à jour"), ("xb --version", "les versions")]),
        ("le xion", vec![("xb xion liens", "tes appareils, et par où les joindre"), ("xb xion veille --service", "cette machine dans ton xion"), ("xb xion adresse <nom>", "son nom public (un serveur)"), ("xb xion pi", "π de cette machine")]),
        ("les consoles", vec![("xb tmux", "toutes tes consoles (ici et tes machines)"), ("xb tmux new <nom>", "une nouvelle console"), ("xb tmux add <nom>", "la partager avec ton xion"), ("xb tmux <console> <texte>", "lui écrire")]),
        ("ta machine", vec![("xb xer", "xb labo, le xer"), ("xb usb", "ta clé USB (santé, réplication)"), ("xb xerbot", "les cartes et les xerbots"), ("xb bench · xb audit", "mesurer")]),
        ("xeroction", vec![("xb dns", "ta zone DNS"), ("xb gpg · xb xion cle", "ta clé"), ("xb repliquer", "ton compte ici, en entier")]),
    ] {
        println!("\n  {}", term::pale(titre));
        for (c, d) in lignes {
            println!("    {:<30} {}", t(c), d);
        }
    }
    println!("\n  {}\n", term::pale("tout le reste : xb aide tout · le xer terminal d'avant : xb terminal"));
}

fn main() {
    // « xb … | head » : la sortie fermée n'est pas une erreur de xb
    let defaut = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        let m = i.payload().downcast_ref::<String>().map(|s| s.as_str()).unwrap_or("");
        if m.contains("Broken pipe") || m.contains("os error 32") {
            std::process::exit(0);
        }
        defaut(i)
    }));
    maj::nettoyer();
    let brut: Vec<String> = std::env::args().skip(1).collect();
    let a = Args::lire(&brut);
    term::forcer_ascii(a.a("ascii"));
    let json_out = a.a("json");
    sortie::JSON.store(json_out, std::sync::atomic::Ordering::Relaxed);
    let cmd = a.pos.first().map(|s| s.as_str()).unwrap_or("");
    let code = match cmd {
        "" if a.a("version") => {
            // (07.12) « 1.86.0 » seul prêtait à confusion avec le xb JS (1.86.1) : on dit les deux
            println!();
            println!("  {}  xb {}   {}", term::cyan("◈"), term::gras(VERSION), term::pale("Rust · un seul binaire"));
            if let Some(v) = js::version() {
                println!("  {}  xb {}  {}", term::pale("◇"), v, term::pale("JS · les commandes pas encore portées en Rust"));
            }
            println!();
            0
        }
        "" if a.a("help") => {
            aide();
            0
        }
        "-v" => {
            println!("{VERSION}");
            0
        }
        "-h" | "aide" | "help" if a.pos.get(1).map(|s| s == "tout").unwrap_or(false) => {
            let _ = js::passer(&["aide".to_string()], false);
            0
        }
        "-h" | "aide" | "help" => {
            aide();
            0
        }
        "terminal" | "tui" => js::passer(&[], false).unwrap_or(1),
        "" => {
            if term::interactif() && std::env::var_os("XB_TEXTE").is_none() {
                if connexion::accueil() {
                    // (07.12, RS-7 : « quand je fais juste xb, je veux juste avoir xb ») : l'essentiel, pas le xer terminal du JS
                    // (lui : xb terminal)
                    let k = conf::lire();
                    for l in modes::entete(&k) {
                        println!("{l}");
                    }
                    aide();
                    0
                } else {
                    1
                }
            } else {
                js::passer(&[], false).unwrap_or_else(|| {
                    aide();
                    0
                })
            }
        }
        "init" | "connexion" | "login" if !a.a("coller") => {
            match connexion::init(connexion::Init { url: a.v("url"), nom: a.v("nom"), jeton: a.v("jeton") }) {
                Ok(()) => 0,
                Err(e) => sortie::stop(&e),
            }
        }
        "init" | "connexion" | "login" => {
            let mut b = brut.clone();
            b[0] = "init".into();
            passer_ou_dire(&b)
        }
        "qr" => {
            // tel quel : les mots après « qr », sans les options de xb
            let t = a.pos[1..].join(" ");
            if t.trim().is_empty() {
                sortie::stop("xb qr <texte ou adresse>");
            }
            let q = qr::faire(&t).unwrap_or_else(|| sortie::stop("trop long pour un QR (2953 octets au plus)"));
            for l in qr::lignes(&q) {
                println!("{l}");
            }
            println!("{}", term::pale(&format!("  {} version {} · correction {} · {} × {} modules", term::sym("▦", "#"), q.version, q.ecc, q.n, q.n)));
            0
        }
        "glyphes" | "glyphe" => {
            let k = conf::lire();
            let ch = modes::chill(&k) || a.a("chill-tekk");
            let s = if a.a("petit") { 8 } else if a.a("grand") { 32 } else { 20 };
            let noms: Vec<String> = if a.pos.len() > 1 { a.pos[1..].iter().map(|x| x.to_lowercase()).collect() } else { glyphes::NOMS.iter().map(|s| s.to_string()).collect() };
            for n in &noms {
                if !glyphes::NOMS.contains(&n.as_str()) {
                    sortie::stop(&format!("glyphe inconnu : {n} ({})", glyphes::NOMS.join(", ")));
                }
            }
            let par = ((term::colonnes() - 2) / (glyphes::largeur(s) + 2)).clamp(1, 7);
            let refs: Vec<&str> = noms.iter().map(|s| s.as_str()).collect();
            for bout in refs.chunks(par) {
                for l in glyphes::rangee(bout, s, ch, true) {
                    println!("  {l}");
                }
                println!();
            }
            if !term::t().braille {
                println!("{}", term::pale("  (sans le braille ici : le repli en traits ASCII ; un terminal UTF-8 les dessine au trait fin)"));
            }
            0
        }
        "mode" => match a.pos.get(1) {
            None => {
                modes::lister(json_out);
                0
            }
            Some(n) => match modes::normaliser(n) {
                Some(nom) => modes::choisir(modes::Choix { nom, nom_bion: a.v("nom"), json: json_out }),
                // les modes d'appareil (kiosque, ledion, capteur, relancer…) : le xb JS les installe
                None => passer_ou_dire(&brut),
            },
        },
        "dossier" => {
            dossier::montrer(json_out);
            0
        }
        "xos" => {
            let s = a.pos.get(1).map(|s| s.as_str()).unwrap_or("");
            let max = a.v("max").map(|m| xos::octets(&m).unwrap_or_else(|| sortie::stop("--max : 32M, 1G…"))).unwrap_or(32 * 1048576);
            let max_fichier = a.v("max-fichier").map(|m| xos::octets(&m).unwrap_or_else(|| sortie::stop("--max-fichier : 4M, 500K…"))).unwrap_or(4 * 1048576);
            match s {
                "" | "ecrire" | "écrire" | "emballer" => xos::ecrire(xos::Ecrire {
                    vers: a.v("vers").map(std::path::PathBuf::from),
                    sans_fichiers: a.a("sans-fichiers"),
                    avec: a.v("avec").map(|v| v.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default(),
                    max,
                    max_fichier,
                    json: json_out,
                }),
                "lire" | "ouvrir" => {
                    let f = a.pos.get(2).map(std::path::PathBuf::from).unwrap_or_else(|| conf::home().join("xerboxion.xos"));
                    if f.to_string_lossy().starts_with("http://") || f.to_string_lossy().starts_with("https://") {
                        passer_ou_dire(&brut)
                    } else {
                        xos::lire(&f, a.a("extraire"), json_out)
                    }
                }
                u if u.starts_with("http://") || u.starts_with("https://") => passer_ou_dire(&brut),
                f => {
                    let p = std::path::PathBuf::from(f);
                    if !p.is_file() {
                        sortie::stop(&format!("{f} : introuvable (xb xos : écrire le tien ; xb xos lire <fichier> : en relire un)"));
                    }
                    if a.a("essai") {
                        xos::lire(&p, false, json_out)
                    } else {
                        xos::recreer(&p, &brut, a.a("sans-natif"))
                    }
                }
            }
        }
        "audit" => audit::lancer(a.v("vers"), json_out),
        "insta" if a.pos.get(1).map(|s| s == "sons").unwrap_or(false) => insta::lancer(a.pos.get(2).map(|s| s.as_str()), a.v("duree").and_then(|d| d.parse().ok()).unwrap_or(90), a.v("depuis").and_then(|d| d.parse().ok()).unwrap_or(1)),
        "xion" if a.pos.get(1).map(|s| s == "ssh-tmux").unwrap_or(false) => presence::ssh_tmux(),
        "xion" if a.pos.get(1).map(|s| s == "tor").unwrap_or(false) => presence::tor(),
        "xion" if a.pos.get(1).map(|s| s == "socks").unwrap_or(false) && a.pos.len() >= 4 => presence::socks(&a.pos[2], a.pos[3].parse().unwrap_or(22)),
        "xion" if a.pos.get(1).map(|s| s == "adresse" || s == "addresse" || s == "address").unwrap_or(false) && a.pos.len() >= 3 => {
            // (07.12) l'adresse doit mener à CETTE machine : n1.j0bot.ch menait au labo, et tes appareils joignaient deux fois la même
            let nom = a.pos[2].clone();
            let ips_cible: Vec<String> = std::net::ToSocketAddrs::to_socket_addrs(&(nom.as_str(), 22)).map(|v| v.map(|x| x.ip().to_string()).collect()).unwrap_or_default();
            let moi = presence::ips_publiques();
            if !ips_cible.is_empty() && !moi.is_empty() && !ips_cible.iter().any(|i| moi.contains(i)) && !a.a("force") {
                println!("  ✗ {nom} mène à {} : ce n'est pas cette machine ({}). Rien n'est changé (--force si tu es sûr)", ips_cible.join(", "), moi.join(", "));
                1
            } else {
                let mut k = conf::lire();
                k.insert("adresse".into(), serde_json::Value::String(nom));
                let _ = conf::ecrire(&k);
                println!("  ✓ cette machine se joint par {}", presence::adresse_ssh());
                0
            }
        }
        // xb xion veille [--service] [--role boxion|xerboxion|cubion|xerbot|…] : chaque objet du xion s'y annonce avec son rôle
        "xion" if a.pos.get(1).map(|s| s == "veille").unwrap_or(false) => {
            if let Some(r) = a.v("role") {
                let mut k = conf::lire();
                k.insert("role".into(), serde_json::Value::String(r));
                let _ = conf::ecrire(&k);
            }
            presence::veille(a.a("installer") || a.a("service"))
        }
        "xion" if a.pos.get(1).map(|s| s == "liens").unwrap_or(false) => liens::liens(a.pos.get(2).map(|s| s.as_str())),
        // xb tmux add <nom> <user@hôte> : une machine distante ; xb tmux add <session> : une console d'ici, pour la joindre d'ailleurs
        // (« xb tmux xion add … » pareil)
        // (07.12) une option (--help, --quoi que ce soit) n'envoie JAMAIS rien : le parseur la retire des positions, il ne resterait que le texte
        // (07.12, RS-7 : « xb xion tmux et xb tmux xion font des trucs différents ; le texte devrait partir comme un commit, entre guillemets »)
        // une seule grammaire : xb tmux … = xb xion tmux … ; seul « send » envoie
        "tmux" => tmux::commande(&a.pos[1..], !a.opts.is_empty()),
        "xion" if a.pos.get(1).map(|s| s == "tmux").unwrap_or(false) => tmux::commande(&a.pos[2..], !a.opts.is_empty()),
        "xion" if a.pos.get(1).map(|s| matches!(s.as_str(), "send" | "envoyer" | "dire")).unwrap_or(false) => tmux::send(&a.pos[2..]),
        "gpg" => gpg::lancer(),
        "dns" => dns::lancer(&a.pos[1..], a.v("ttl").and_then(|t| t.parse().ok()).unwrap_or(300)),
        "usb" if a.pos.len() == 1 => usb::lister(a.v("cle")),
        "usb" if a.pos.get(1).map(|s| s == "planifier").unwrap_or(false) => usb::planifier(&a.pos[2..].join(" "), a.v("cle"), a.v("pour")),
        "usb" if a.pos.get(1).map(|s| s == "maj").unwrap_or(false) => usb::maj(a.v("cle")),
        "usb" if a.pos.get(1).map(|s| s == "repliquer" || s == "sync").unwrap_or(false) => usb::repliquer(a.v("cle")),
        "usb" if a.pos.get(1).map(|s| s == "veille").unwrap_or(false) => usb::veille(a.a("installer")),
        "usb" if a.pos.get(1).map(|s| s == "lancer").unwrap_or(false) => {
            for c in a.v("cle").map(|c| vec![std::path::PathBuf::from(c)]).unwrap_or_else(usb::cles) {
                println!("  {} : {} script(s)", c.display(), usb::lancer_scripts(&c));
            }
            0
        }
        "xion" if a.pos.get(1).map(|s| s == "pi" || s == "π").unwrap_or(false) => pi::lancer(),
        "xion" if a.pos.get(1).map(|s| s == "historique").unwrap_or(false) => historique::lancer(&a.pos[2..]),
        "xion" if a.pos.get(1).map(|s| s == "cle" || s == "clé").unwrap_or(false) => historique::cle(a.pos.get(2).map(|s| s.as_str())),
        "xion" if a.a("help") || a.a("aide") || a.pos.get(1).map(|s| s == "aide").unwrap_or(false) => {
            println!("  xb xion            le core local (sans Internet) · etat · arreter");
            println!("  xb xion pi         les chiffres de π de cette machine");
            println!("  xb xion tmux …     les consoles (xb tmux --help)");
            println!("  xb xion liens [x]  les chemins vers les xions, mesurés · xb xion dire <x> <texte>");
            println!("  xb xion cle <publique.asc> · xb xion historique [lire | copier <dossier>]");
            0
        }
        // le core : seulement pour ses mots à lui ; un autre mot (une faute) montre l'aide au lieu de lancer le core
        "xion" if a.pos.len() == 1 || a.pos.get(1).map(|s| matches!(s.as_str(), "demarrer" | "démarrer" | "etat" | "état" | "arreter" | "arrêter" | "stop")).unwrap_or(false) => xion::lancer(a.pos.get(1).map(|s| s.as_str()).unwrap_or("demarrer")),
        "xion" => {
            let mot = a.pos.get(1).cloned().unwrap_or_default();
            let mots = ["pi", "tmux", "liens", "send", "veille", "adresse", "tor", "cle", "historique", "etat", "arreter"];
            let proche = mots.iter().find(|m| { let (x, y) = (m.as_bytes(), mot.as_bytes()); x.len().abs_diff(y.len()) <= 1 && x.iter().zip(y).filter(|(p, q)| p != q).count() <= 1 || mot.starts_with(*m) || m.starts_with(&mot) });
            println!("  ✗ xb xion {mot} : je ne connais pas ce mot{}", proche.map(|p| format!(" ; tu voulais « xb xion {p} » ?")).unwrap_or_default());
            println!("    {}", term::pale("xb xion --help"));
            1
        }
        "repliquer" | "replication" | "réplication" => repliquer::lancer(repliquer::Opts {
            boucle: a.v("boucle").and_then(|n| n.parse().ok()),
            classe: a.v("classe"),
            max: a.v("max").and_then(|m| xos::octets(&m)),
            json: json_out,
        }),
        "maj" | "update" => maj::lancer(&brut),
        "installer" => match a.pos.get(1).map(|s| s.as_str()) {
            None => maj::installer(),
            Some("liste") | Some("list") => composants::liste(),
            Some(q) => composants::installer(q),
        },
        "devenir" if a.pos.get(1).map(|s| s.as_str()) == Some("boxion") && !a.a("js") => boxion::devenir(a.a("coureur")),
        "devenir" if a.pos.get(1).map(|s| s.as_str()) == Some("coureur") => {
            coureur::devenir(coureur::Opts { jeton: a.v("jeton"), nom: a.v("nom"), sans_service: a.a("sans-service") })
        }
        "coureur" => coureur::etat(json_out),
        "cartes" | "carte" => cartes::lancer(json_out),
        "redondance" => {
            // xb redondance [nom] [--machines labo=83.228.206.118,n1=179.237.85.58] [--appliquer] [--ttl 300]
            let nom = a.pos.get(1).cloned().unwrap_or_else(|| "secours.j0bot.ch".into());
            let machines: Vec<(String, String)> = a
                .v("machines")
                .unwrap_or_else(|| "labo=83.228.206.118,n1=179.237.85.58".into())
                .split(',')
                .filter_map(|p| p.split_once('=').map(|(n, ip)| (n.trim().to_string(), ip.trim().to_string())))
                .collect();
            redondance::lancer(redondance::Opts { nom, machines, appliquer: a.a("appliquer"), ttl: a.v("ttl").and_then(|t| t.parse().ok()).unwrap_or(300), json: json_out })
        }
        // (07.12, RS-7 : « xb c'est encore nul pour reconnaître les cartes ») : avant de flasher le croquis du xerbot (fait pour la MKR WiFi
        // 1010), on regarde ce qui est vraiment branché ; une autre carte (une ESP derrière un FTDI…) = on s'arrête et on le dit
        "xer" | "labo" if a.pos.len() == 1 || a.pos.get(1).map(|s| s == "ouvrir").unwrap_or(false) => xer::lancer(a.a("classique"), a.v("cadre"), a.v("taille"), a.v("plein").or_else(|| a.a("tous").then(|| "tous".to_string()))),
        "xerbot" if a.pos.get(1).map(|s| s == "wifi").unwrap_or(false) => xerbot::wifi(a.v("port"), a.v("ssid"), a.v("mdp")),
        "xerbot" if a.pos.len() == 1 || a.pos.get(1).map(|s| s == "liste" || s == "chercher").unwrap_or(false) => xerbot::lister(),
        // (07.12) une ESP branchée (et pas de MKR) : le xion de l'ESP8266
        "xerbot" if a.pos.get(1).map(|s| s == "flasher").unwrap_or(false)
            && (a.v("carte").map(|c| c.contains("esp")).unwrap_or(false)
                || (a.v("carte").is_none() && !cartes::lister()["ports"].as_array().map(|v| v.iter().any(|p| p["carte"].as_str().unwrap_or("").contains("MKR"))).unwrap_or(false)
                    && cartes::lister()["ports"].as_array().map(|v| v.iter().any(|p| matches!(p["famille"].as_str().unwrap_or(""), "CH340" | "CH9102" | "CP210x" | "FTDI" | "Espressif"))).unwrap_or(false))) =>
        {
            xerbot::flasher(a.v("port"), a.v("nom"), a.v("wifi"), a.v("mdp"), a.v("ap-mdp"))
        }
        "xerbot" | "flasher" if (cmd == "xerbot" && a.pos.get(1).map(|s| s.as_str()) == Some("flasher")) || (cmd == "flasher" && a.pos.get(1).map(|s| s.as_str()) == Some("arduino") && a.pos.get(2).map(|s| s.as_str()).unwrap_or("").starts_with("xer")) => {
            let l = cartes::lister();
            let ports = l["ports"].as_array().cloned().unwrap_or_default();
            let mkr = ports.iter().any(|p| p["carte"].as_str().unwrap_or("").contains("MKR") || p["carte"].as_str().unwrap_or("").contains("Nano 33"));
            if a.v("carte").is_some() || a.v("port").is_some() || mkr {
                passer_ou_dire(&brut)
            } else {
                println!("  ✗ le croquis du xerbot est fait pour une MKR WiFi 1010, et je n'en vois aucune branchée.");
                if ports.is_empty() {
                    println!("    aucune carte en USB (xb cartes pour les pistes : câble, pilote, double-clic sur RESET)");
                }
                for p in &ports {
                    println!("    {}  {}  →  {}", p["port"].as_str().unwrap_or(""), p["carte"].as_str().unwrap_or(""), p["outil"].as_str().unwrap_or(""));
                }
                println!("    branche la MKR (seule), ou force : --carte arduino:samd:mkrwifi1010 --port …");
                1
            }
        }
        "benchmark" | "bench" => bench::lancer(bench::Opts {
            cible: a.v("cible").or_else(|| a.pos.get(1).filter(|p| p.starts_with("http")).cloned()),
            contre: a.v("contre"),
            fois: a.v("fois").and_then(|n| n.parse().ok()).unwrap_or(5),
            sans_local: a.a("sans-local"),
            json: json_out,
        }),
        _ => passer_ou_dire(&brut),
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments() {
        let a = Args::lire(&["xos".into(), "--vers".into(), "/tmp/x.xos".into(), "--sans-fichiers".into(), "--avec=jeu,musique".into()]);
        assert_eq!(a.pos, vec!["xos"]);
        assert_eq!(a.v("vers").as_deref(), Some("/tmp/x.xos"));
        assert!(a.a("sans-fichiers"));
        assert_eq!(a.v("avec").as_deref(), Some("jeu,musique"));
    }
}
