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
//!   xb gardien [--json] · lancer · allumer|eteindre <nom> · installer|retirer · arreter   (12.12) ce qui doit tourner, relancé seul

mod alertes;
mod gardien;
mod gardien_hote;
mod tsoin_pousser;
mod tsoin_ordion;
mod videos;
mod vm;
mod porteur;
mod carte_blocs;
mod ordion_lien;
mod fractale_moment;
mod coord;
mod sante;
mod atelier;
mod cle_nexus;
mod partage;
mod fichiers;
mod bion;
mod joindre;
mod camera;
mod jeu;
mod voix;
mod cube;
mod bluetooth;
mod neofetch;
mod mains;
mod obs;
mod tsoin;
mod wifi;
mod supports;
mod affiche;
mod audit;
mod bench;
mod boxion;
mod cartes;
mod pinout;
mod rosa;
mod composants;
mod changelog;
mod claude;
mod souhaits;
mod plugions;
mod build;
mod chaoxion;
mod captures;
mod imprimante;
mod verrou;
mod papier;
mod carte;
mod makelab;
mod vpn;
mod wled;   // (12.12) xb wled : les rubans du réseau local
mod home_assistant;   // (12.12) xb homeassistant (xb ha, xb home assistant)
mod pilote;   // (12.12) xb pilote : le bion et les mains pilotent WLED et Home Assistant
mod wsl;   // (12.12) xb wsl : un WSL à xb seul (Debian nue)
mod multilien;   // (12.12) le premier pilote réseau : tous les liens (câble, Wi-Fi) à la fois
mod conduire;   // (12.12) xb rosa conduire : le clavier conduit Käki
mod manette;   // (12.12) xb bion manette : le bion devient une manette (le tank, la souris)
mod conf;
mod cubion;
mod coureur;
mod connexion;
mod dev;
mod dns;
mod dossier;
mod fab;
mod glyphes;
mod gpg;
mod historique;
mod insta;
mod insta_logo;
mod js;
mod liens;
mod pi;
mod presence;
mod maj;
mod montage;
mod modes;
mod qr;
mod redondance;
mod repliquer;
mod sortie;
mod term;
mod musique;
mod ir;
mod reseau;
mod sdr;
mod tempo;
mod tmux;
mod usb;
mod porte;
mod preuve;
mod pot;
mod xer;
mod xerbot;
mod xion;
mod xos;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const AVEC_VALEUR: [&str; 62] = ["ports", "joueur", "rosa", "code", "compte", "secondes", "jusqu", "periode", "puce", "priorite", "dans", "xion", "serie", "a", "jour", "ouvrir", "taille", "bion", "dessus", "dessous", "avant", "arriere", "gauche", "droite", "cote", "ep", "jours", "ploxion", "tag", "qui", "historique", "sons", "son", "format", "boucle", "url", "nom", "jeton", "vers", "avec", "max", "max-fichier", "depuis", "cible", "contre", "fois", "machines", "ttl", "classe", "port", "wifi", "mdp", "ssid", "ap-mdp", "carte", "cle", "pour", "duree", "cadre", "taille", "plein", "role"];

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

pub(crate) fn passer_ou_dire(brut: &[String]) -> i32 {
    // un plugion branché sur ce mot (07.12, le standard des plugions)
    if let Some(c) = plugions::essayer(brut) {
        return c;
    }
    // une commande que le xb JS ne connaît pas non plus : un souhait (07.12), pas une erreur
    if let Some(m) = brut.first() {
        let js = souhaits::commandes_js();
        if !js.is_empty() && !m.starts_with('-') && !js.iter().any(|c| c == m) {
            let rust: Vec<&str> = AIDE_RUST.iter().filter_map(|(c, _)| c.strip_prefix("xb ").and_then(|x| x.split_whitespace().next())).collect();
            return souhaits::noter(brut, &rust);
        }
    }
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

/// (07.12, RS-7 : « il faut le xb aide pour tout et n'importe quoi, pas juste les commandes de base ; les commandes de l'ancien truc aussi,
/// c'est un problème de merge ») : toutes les commandes Rust, puis celles du xb JS (pas encore portées) ; xb aide <mot> cherche dans les deux.
const AIDE_RUST: &[(&str, &str)] = &[
    ("xb login [temp]", "te connecter (le QR) ; temp : 12 h au plus"), ("xb deco · xb logout", "tous les jetons quittent cette machine"),
    ("xb xeroction temporaire", "ta clé USB : xeroction le temps qu'elle est branchée"), ("xb usb xeroction poser", "poser ton mode xeroction sur la clé (ton ordi)"),
    ("xb maj", "tout mettre à jour"), ("xb bluetooth partout --devices \"Realtek,JBL\"", "le son de l'ordi sur toutes les enceintes, les annonces sur une"), ("xb cube piloter --code 123456", "le gyroscope du cube pilote la base roulante de Rosa"), ("xb voix [--executer] [--modele small]", "la parole devient des commandes (Whisper en Rust) ; affichée dans xb labo"), ("xb xbxr [--mains] [--fenetre]", "le jeu (Bevy) ; --mains : modéliser avec les mains (pincer pose, pouce exporte pour SolidCraft)"), ("xb neofetch", "ta machine, avec ton glyphe (un xeroction : le logo X violet)"), ("xb mains [--code 123456]", "piloter Rosa avec les mains : les caméras, les gestes (la carte graphique)"), ("xb camera [liste|servir]", "une caméra servie sur le réseau (MJPEG), annoncée au xion"), ("xb obs [cameras|scene|live|ajouter|mdp]", "OBS : toutes les caméras du xion en grille, les scènes, le live"), ("xb xion joindre · xb xion cle-wifi", "rejoindre un xion : un Wi-Fi connu, sinon un xion-* avec la clé du xion, sinon son propre point d'accès (la veille le fait seule)"), ("xb wifi [add <ssid> [mdp]|rm|partager <ssid>]", "un Wi-Fi gardé (le partage du téléphone) ; partager : à tous tes appareils"), ("xb rosa", "Rosa, le xion 3.0 : toutes ses commandes (l'écran, les capteurs, le bras, la base, la voix)"), ("xb tsoin record [nom] · stop · liste", "le tsoin des capteurs du xerbot (rosa), 4 lignes/s"), ("xb --version", "les versions"), ("xb changelog [--jours 7] [--tag fix]", "les tsoins du jour"), ("xb xion vpn [--tout] · etat · stop · iphone · hub", "le xion dans un tunnel WireGuard, le hub sur le boxion ; xb ordion"), ("xb makelab [reseau|file|veille]", "le xion-makelab : son Wi-Fi, la file d'impression, les clés USB qui connectent les imprimantes"), ("xb pi carte D: · xb pi sauver D:", "la carte SD : vérifier quel disque c'est, puis la sauvegarder (fichiers + image entière)"), ("xb rag index · xb rag cherche \"<question>\"", "chercher dans tout le xerboxion (docs, braindumps, papiers, tsoins) sans tout relire"), ("xb xion alertes [--une-fois]", "sur le boxion : un appareil qui se tait (la batterie), revient, change de réseau, manque de courant, ou un nouveau : dans coord"), ("xb papier [lire n|ouvrir]", "le papier Xerboxion, sur chaque machine"), ("xb lock [usb] [--duree 2h] · xb unlock [usb]", "verrouiller xb avec un mot de passe temporaire (5 erreurs : xb deco)"), ("xb imprimante [add|hello|envoyer|son|voir|journal]", "le makelab : piloter les Prusa et les Bambu Lab, la pièce recalculée du G-code"), ("xb captures [desktop|phone|tout] [--jour d] [--ouvrir n]", "toutes les captures (ici, le chaoxion, les boxions), jour par jour"), ("xb build [xb|labo|xer|xerboxion|tout]", "tout construire ici : le source, Rust, les dépendances, les binaires dans <xerboxion>/bin"), ("xb claude [maj|loop|mode chill|xeroction|xerboxion|veille|sessions]", "Claude Code dans tmux : à gauche, coord à droite"),
    ("xb gardien [--json] · allumer|eteindre <nom> · installer|retirer", "ce que tu as allumé reste allumé : relancé s'il meurt, réveillé quand le réseau revient (un seul par machine, au démarrage sans administrateur)"),
    ("xb tmux", "toutes tes consoles"), ("xb tmux xion", "le shell : @n° texte, @tout texte"), ("xb tmux new|add|rm <nom>", "créer, partager, retirer"),
    ("xb tmux send <console> \"texte\"", "écrire à une console"), ("xb xion liens", "tes appareils et leurs chemins"), ("xb xion veille [--service]", "cette machine dans ton xion"),
    ("xb xion tor · xb xion socks", "le chemin Tor"), ("xb xion <appareil> share <compte>", "partager un appareil"), ("xb xion cle <publique.asc>", "la clé GPG de l'historique"),
    ("xb xion historique [lire|copier]", "l'historique chiffré du xion"), ("xb xion pi", "π de cette machine"), ("xb xion ir [lire|apprendre <nom>|<nom>|envoyer NEC 0x04 0x08]", "l'infrarouge (le cœur de Mysonied) : la télé"), ("xb xion confiance nexus|proche", "une machine partagée n'entre pas dans tes consoles"), ("xb gpg", "gpg, installé s'il manque"),
    ("xb usb [maj|repliquer|planifier]", "ta clé USB"), ("xb xerbot", "les cartes branchées et les xions du réseau"), ("xb pinout [carte|gpio17]", "le brochage de chaque carte (aussi : xb gpio, raspi, ardu, esp)"), ("xb xerbot flasher [tout]", "flasher une carte, ou toutes en même temps"),
    ("xb xerbot nommer <port> <nom>", "nommer une carte (son étiquette)"), ("xb xerbot wifi --port COM15", "donner le Wi-Fi à un xion"),
    ("xb musique tout", "tous tes sons, les playlists, les tags"), ("xb musique xerkion --vers F:\\", "tout sur le xerkion son"),
    ("xb telecharger <playlist> · xb dl", "télécharger une playlist"), ("xb montage [liste|faire|tout|amarrer]", "tes tsoins en vidéo"),
    ("xb fab laser <stl|dossier> [--logo] [--planche]", "la découpeuse : rouge couper, bleu graver"), ("xb fab boite [--cote 128] [--ep 3]", "une boîte à entures (le xerkion son)"),
    ("xb fab cubion-xion <dossier>", "les 6 faces du cubion xion, glyphes et emplacements"), ("xb fab cartes [--url]", "les cartes de visite"), ("xb cubion faces", "les pièces, les éléments, les tailles"), ("xb cubion piece <pièce> --taille N [--vis] [--bion L,l,h]", "une pièce à imprimer (OpenSCAD, ici)"), ("xb cubion laser --taille N --dessus … --dessous … [--logo]", "les six faces en bois, ce qu'on pose sur chacune"),
    ("xb affiche quetes [--format a0|a1]", "l'affiche des missions"), ("xb new ploxion|bion|cubion|plugion|xerbot <nom>", "créer"),
    ("xb forge envoyer \"<commit>\"", "le tsoin à la forge"), ("xb vscode", "l'extension VS Code"), ("xb cmd", "tes commandes réutilisables"),
    ("xb bions trouver · xb bions xos <nom>", "les bions, en .xos"), ("xb xos ouvrir <f.xos>", "ouvrir un .xos"), ("xb xer · xb labo", "xb labo, le xer natif"),
    ("xb bench · xb audit", "mesurer"), ("xb dns", "ta zone DNS"), ("xb repliquer", "ton compte ici, en entier"), ("xb qr <texte>", "un QR au terminal"), ("xb reseau dns heig|<ip>|auto", "le DNS de la connexion active (HEIG : 10.193.64.16)"), ("xb reseau mdp", "le nom, le mot de passe et le QR du partage de connexion"), ("xb usb installer", "xb depuis la clé, sans Internet (sinon : sh <clé>/xerboxion/installer.sh)"), ("xb sdr spectre [fm|88:108] [--une-fois]", "le spectre de la clé RTL-SDR (en Rust) : le ploxion ⌁ le SDR, le tsoin sdr"), ("xb sdr pilote [--retirer]", "Windows : WinUSB sur la clé, un clic UAC (sans Zadig) ; Linux : le module TNT, les droits"), ("xb sdr diagnostic", "la clé RTL-SDR : tuner, pilote, un essai de réception"), ("xb blocs", "la carte de tous les blocs : les crates, les commandes, les ports (qui parle à qui), les ploxions du labo triés"), ("xb rosa preparer · xb rosa porter · xb rosa bilan", "Rosa porte les ploxions du labo en Rust avec Qwen, hors ligne"), ("xb vm [image] · xb vm installer", "l'OS du xerboxion dans QEMU, live, ton dossier xerboxion en lecture seule"), ("xb sdr ecouter 98.2", "écouter une fréquence (JS : rtl_fm)"),
];

fn aide_tout(filtre: Option<String>) -> i32 {
    let f = filtre.as_deref().map(|x| x.to_lowercase());
    let garde = |c: &str, d: &str| f.as_ref().map(|q| c.to_lowercase().contains(q.as_str()) || d.to_lowercase().contains(q.as_str())).unwrap_or(true);
    println!();
    println!("  {}  xb {VERSION}   {}", term::cyan("◈"), term::pale(&match &f { Some(q) => format!("l'aide pour « {q} »"), None => "toute l'aide".to_string() }));
    println!("  {}", term::cyan("en Rust"));
    let mut n = 0;
    for (c, d) in AIDE_RUST {
        if garde(c, d) {
            println!("    {:<44} {}", term::cyan(c), d);
            n += 1;
        }
    }
    // le xb JS : son aide, filtrée de la même façon
    if let Some((_, sortie)) = js::passer_capture(&["aide".to_string()]) {
        let lignes: Vec<&str> = sortie.lines().filter(|l| l.contains("xb ") && f.as_ref().map(|q| l.to_lowercase().contains(q.as_str())).unwrap_or(true)).collect();
        if !lignes.is_empty() {
            println!("  {}", term::cyan("l'ancien xb (JS), pas encore porté"));
            for l in lignes {
                println!("    {}", l.trim());
                n += 1;
            }
        }
    }
    if n == 0 {
        println!("    ◌ rien pour « {} » (xb aide tout : tout)", filtre.unwrap_or_default());
    }
    println!();
    0
}

fn aide() {
    // (07.12, RS-7 : « l'aide, quel bourbier ») : l'essentiel, rangé ; « xb aide tout » pour tout (le xb JS compris)
    let t = |s: &str| term::cyan(s);
    println!();
    println!("  {}  xb {VERSION}   {}", term::cyan("◈"), term::pale("l'outil du xerboxion"));
    for (titre, lignes) in [
        ("toi", vec![("xb login", "te connecter (un QR) ; xb login temp : pour un moment, xb deco"), ("xb maj", "tout mettre à jour"), ("xb --version", "les versions")]),
        ("le xion", vec![("xb xion liens", "tes appareils, et par où les joindre"), ("xb xion veille --service", "cette machine dans ton xion"), ("xb xion adresse <nom>", "son nom public (un serveur)"), ("xb xion pi", "π de cette machine")]),
        ("les consoles", vec![("xb tmux", "toutes tes consoles (ici et tes machines)"), ("xb tmux xion", "le shell du xion : toutes les consoles, une ou toutes"), ("xb tmux new <nom>", "une nouvelle console"), ("xb tmux add <nom>", "la partager avec ton xion"), ("xb tmux <console> <texte>", "lui écrire")]),
        ("ta machine", vec![("xb xer", "xb labo, le xer"), ("xb usb", "ta clé USB (santé, réplication)"), ("xb xerbot", "les cartes et les xerbots ; flasher tout : xb xerbot flasher tout"), ("xb bench · xb audit", "mesurer")]),
        ("créer", vec![("xb new ploxion|bion <nom>", "un ploxion natif, un bion"), ("xb new cubion|plugion|xerbot <nom>", "un objet (le xerbot : sa plateforme)"), ("xb cmd", "tes commandes réutilisables"), ("xb montage", "tes tsoins en vidéo (YouTube, Shorts)"), ("xb fab laser <face.kicad_pcb>", "la découpeuse : rouge couper, bleu graver"), ("xb new tester", "les tests"), ("xb forge envoyer \"<commit>\"", "le tsoin à la forge"), ("xb vscode", "l'extension VS Code")]),
        ("xeroction", vec![("xb dns", "ta zone DNS"), ("xb gpg · xb xion cle", "ta clé"), ("xb repliquer", "ton compte ici, en entier"), ("xb xeroction temporaire", "par ta clé USB, ailleurs (xb usb xeroction poser d'abord)"), ("xb changelog", "les tsoins du jour (--jours 7, --tag fix)")]),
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
    let mut a = Args::lire(&brut);
    // (10.12, coord #5027, #4945 : « xb xion flasher ») : flasher un objet du xion = le même chemin que xb xerbot flasher (la MKR, les ESP)
    if a.pos.first().map(|s| s == "xion").unwrap_or(false) && a.pos.get(1).map(|s| s == "flasher").unwrap_or(false) { a.pos[0] = "xerbot".into(); }
    // --puce esp32 : passée au flasher (aussi pour flasher tout) par l'environnement
    if let Some(p) = a.v("puce") { std::env::set_var("XB_PUCE", p); }
    term::forcer_ascii(a.a("ascii"));
    let json_out = a.a("json");
    sortie::JSON.store(json_out, std::sync::atomic::Ordering::Relaxed);
    let cmd = a.pos.first().map(|s| s.as_str()).unwrap_or("");
    // (07.12) le mode xeroction temporaire : la clé USB retirée (ou 12 h passées), déconnecté avant toute commande
    tempo::verifier();
    // (07.12) xb lock : verrouillé, rien ne passe sauf xb unlock
    if let Some(c) = verrou::garde(cmd) {
        std::process::exit(c);
    }
    let code = match cmd {
        "makelab" => match a.pos.get(1).map(|s| s.as_str()) {
            Some("reseau" | "wifi") => makelab::reseau(a.v("ssid").as_deref()),
            Some("file") => makelab::file(&a.pos[2..]),
            Some("veille") => makelab::veille(a.a("installer")),
            Some("gadget") => makelab::gadget(),
            Some("serie" | "série") => makelab::serie(a.a("installer")),
            Some("envoyer") => makelab::envoyer(a.v("port").as_deref(), &a.pos[2..]),
            _ => {
                println!("  ◈ xb makelab : reseau (le Wi-Fi du Pi) · file (la file d'impression, choisir pour la clé) · veille [--installer] (les clés USB des imprimantes) · gadget, serie [--installer] (sur le Pi : le port série USB-C) · envoyer --port COM5 <commande> (depuis le PC)");
                0
            }
        },
        "pi" if a.pos.get(1).map(|x| x == "carte").unwrap_or(false) => carte::carte(a.pos.get(2).map(|s| s.as_str())),
        "pi" if a.pos.get(1).map(|x| x == "sauver" || x == "backup").unwrap_or(false) => carte::sauver_vers(a.pos.get(2).map(|s| s.as_str()), a.v("vers").as_deref(), a.v("xion").as_deref()),
        "papier" | "paper" => papier::lancer(&a.pos[1..]),
        "lock" | "verrouiller" if a.pos.get(1).map(|x| x == "usb").unwrap_or(false) => verrou::verrouiller_usb(a.v("duree").as_deref()),
        "lock" | "verrouiller" => verrou::verrouiller(a.v("duree").as_deref()),
        "unlock" | "deverrouiller" | "déverrouiller" => verrou::deverrouiller(a.pos.get(1).map(|x| x == "usb").unwrap_or(false)),
        "usb" if a.pos.get(1).map(|s| s == "xeroction").unwrap_or(false) && a.pos.get(2).map(|s| s == "poser").unwrap_or(false) => tempo::poser(a.v("cle").as_deref()),
        "xeroction" if a.pos.get(1).map(|s| s == "temporaire" || s == "entrer").unwrap_or(false) => tempo::entrer(a.v("cle").as_deref()),
        "xeroction" if a.pos.get(1).map(|s| s == "sortir").unwrap_or(false) => tempo::sortir("à ta demande"),
        "xeroction" if a.pos.get(1).map(|s| s == "deco").unwrap_or(false) => tempo::deco(),
        "deco" | "logout" | "deconnexion" | "déconnexion" => tempo::deco(),
        // (07.12, RS-7 : « xb telecharger zone 1 ») : télécharger une playlist, c'est xb musique telecharger
        // (11.12, RS-7 « des playlists où il manque des sons ; changer le lien du son ») : xb musique manque · xb musique lien <id> <lien>
        "musique" | "music" if a.pos.get(1).map(|s| s == "manque" || s == "manquants").unwrap_or(false) => musique::manque(json_out),
        "musique" | "music" if a.pos.get(1).map(|s| s == "lien").unwrap_or(false) => musique::lien(a.pos.get(2).map(|s| s.as_str()), a.pos.get(3).map(|s| s.as_str())),
        "musique" | "music" if a.pos.get(1).map(|s| s == "tout").unwrap_or(false) => musique::tout(),
        // (07.12, RS-7 : « xb musique dl, c'est censé tout télécharger en entier ») : dl sans nom = tout
        "musique" | "music" if a.pos.len() == 2 && matches!(a.pos[1].as_str(), "dl" | "telecharger" | "télécharger" | "download") => musique::tout(),
        "musique" | "music" if a.pos.len() == 1 || a.pos.get(1).map(|s| s == "aide").unwrap_or(false) => {
            let c = passer_ou_dire(&["musique".to_string()]);
            println!("  {}", term::pale("en plus : xb musique tout (tous tes sons, les playlists, les tags) · xb musique dl <playlist> · xb musique xerkion --vers F:\\ (tout sur le xerkion son)"));
            c
        }
        "musique" | "music" if a.pos.get(1).map(|s| s == "xerkion").unwrap_or(false) => musique::xerkion(a.v("vers").as_deref()),
        "cubion" if a.pos.get(1).map(|s| s == "faces" || s == "face" || s == "elements").unwrap_or(false) => cubion::faces(),
        "cubion" if a.pos.get(1).map(|s| s == "verifier" || s == "vérifier" || s == "check").unwrap_or(false) => { let r = cubion::verifier(a.v("cote").as_deref()); println!(); r.max(cubion::assemblage(a.v("cote").as_deref())) }
        "cubion" if a.pos.get(1).map(|s| s == "piece" || s == "pièce").unwrap_or(false) => cubion::piece(a.pos.get(2).map(|s| s.as_str()), a.v("taille").as_deref(), a.a("vis"), a.v("bion").as_deref(), a.v("vers").as_deref()),
        "cubion" if a.pos.get(1).map(|s| s == "laser" || s == "taille").unwrap_or(false) => {
            // xb cubion taille 128 : la taille en position ; sans aucune face choisie, celles du cubion xion
            let taille = a.v("taille").or_else(|| if a.pos[1] == "taille" { a.pos.get(2).cloned() } else { None });
            let faces = ["dessus", "dessous", "avant", "arriere", "gauche", "droite"];
            let aucune = faces.iter().all(|f| a.v(f).is_none());
            let defaut = |f: &str| match f { "dessus" => "xerkion", "dessous" => "pi-zero", "avant" => "esp8266", "arriere" => "connecteurs", "gauche" => "18650", _ => "grille" };
            let choix: Vec<(String, String)> = faces.iter().map(|f| (f.to_string(), a.v(f).unwrap_or_else(|| if aucune { defaut(f).to_string() } else { "vide".to_string() }))).collect();
            cubion::laser(taille.as_deref(), choix, a.a("logo"), a.v("vers").as_deref())
        }
        "xion" if a.pos.get(1).map(|s| s == "ir").unwrap_or(false) => ir::lancer(&a.pos[2..]),
        "xion" | "ordion" if a.pos.get(1).map(|s| s == "vpn").unwrap_or(false) || (a.pos[0] == "ordion" && !matches!(a.pos.get(1).map(|s| s.as_str()), Some("lien" | "reseau" | "réseau" | "tsoin" | "iphone"))) => {
            let r = if a.pos[0] == "ordion" { &a.pos[1..] } else { &a.pos[2..] };
            match r.first().map(|s| s.as_str()) {
                Some("hub") => vpn::hub_lancer(a.a("installer")),
                Some("stop" | "couper") => vpn::stop(),
                Some("etat") => vpn::etat(),
                Some("trafic") => vpn::trafic(),
                Some("iphone" | "inviter") => vpn::invite(r.get(1).map(|s| s.as_str()).unwrap_or("iphone"), a.a("tout")),
                // (12.12) le VPN si possible, et toujours l'ordion local (le pare-feu, xb ordion lien)
                _ => { let r = vpn::entrer(a.a("tout")); let l = vpn::ordion_local(); if l == 0 { 0 } else { r } }
            }
        }
        "xion" if a.pos.get(1).map(|s| s == "noms" || s == "hosts").unwrap_or(false) => presence::noms(a.a("ecrire")),
        "xion" if a.pos.get(1).map(|s| s == "confiance").unwrap_or(false) => presence::poser_confiance(a.pos.get(2).map(|s| s.as_str())),
        "xion" if a.pos.get(1).map(|s| s == "refuser").unwrap_or(false) => presence::refuser(a.pos.get(2).map(|s| s.as_str()), true),
        "xion" if a.pos.get(1).map(|s| s == "accepter").unwrap_or(false) => presence::refuser(a.pos.get(2).map(|s| s.as_str()), false),
        "xion" if a.pos.get(1).map(|s| s == "refuses").unwrap_or(false) => presence::refuser(None, true),
        // (12.12, RS-7 « ça capte rien ; on doit avoir les tsoins sdr ») : xb sdr en Rust (la clé par rs-rtl : ni rtl_power, ni Zadig, ni Node) ;
        // écouter et GNU Radio restent au xb JS
        "sdr" if !matches!(a.pos.get(1).map(|s| s.as_str()), Some("ecouter" | "écouter" | "gnuradio")) => sdr::lancer(&std::env::args().skip_while(|x| x != "sdr").skip(1).collect::<Vec<_>>(), json_out),
        "reseau" | "réseau" | "hotspot" if a.pos.get(1).map(|s| s == "dns").unwrap_or(false) => reseau::dns(a.pos.get(2).map(|s| s.as_str())),
        "reseau" | "réseau" | "hotspot" if a.pos.get(1).map(|s| s == "mdp" || s == "infos" || s == "qr").unwrap_or(false) => reseau::mdp(),
        "telecharger" | "télécharger" | "dl" if a.pos.len() == 1 => musique::tout(),
        "telecharger" | "télécharger" | "dl" => {
            let mut v: Vec<String> = vec!["musique".into(), "telecharger".into()];
            v.extend(a.pos[1..].iter().cloned());
            passer_ou_dire(&v)
        }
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
        "-h" | "aide" | "help" if a.pos.len() > 1 => aide_tout(if a.pos[1] == "tout" { None } else { Some(a.pos[1..].join(" ")) }),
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
            // (07.12) xb login temp : le QR xeroction, une session qui se ferme (12 h, xb deco)
            let temp = a.a("temp") || a.pos.get(1).map(|s| s == "temp" || s == "temporaire").unwrap_or(false);
            // (12.12) xb login --tout : une approbation, tous les droits, même sur une machine pas encore xeroction (un compte admin l'approuve)
            if a.a("tout") { std::env::set_var("XB_TOUT", "1"); }
            if temp {
                tempo::login_temp_avant();
            }
            let r = connexion::init(connexion::Init { url: a.v("url"), nom: a.v("nom"), jeton: a.v("jeton") });
            if temp {
                tempo::login_temp_apres(r.is_ok());
            }
            match r {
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
        // (11.12) le compte à rebours du logo : une image par jour, le cube dans les bras le 01.01.2027
        "insta" if a.pos.get(1).map(|s| s == "logo").unwrap_or(false) => insta_logo::lancer(a.v("depuis").as_deref(), a.v("jusqu").as_deref(), a.v("periode").and_then(|p| p.parse().ok()).unwrap_or(6.0), a.v("dans").as_deref()),
        "insta" if a.pos.get(1).map(|s| s == "sons").unwrap_or(false) => insta::lancer(a.pos.get(2).map(|s| s.as_str()), a.v("duree").and_then(|d| d.parse().ok()).unwrap_or(90), a.v("depuis").and_then(|d| d.parse().ok()).unwrap_or(1)),
        "xion" if a.pos.get(1).map(|s| s == "ssh-tmux").unwrap_or(false) => presence::ssh_tmux(),
        // (07.12) xb xion share <compte> (cet appareil) · xb xion <appareil> share <compte> · unshare pour retirer
        "xion" if a.pos.get(1).map(|s| matches!(s.as_str(), "share" | "partager" | "unshare")).unwrap_or(false) => presence::partager(None, a.pos.get(2).map(|s| s.as_str()), a.pos[1] == "unshare" || a.a("retirer")),
        "xion" if a.pos.len() >= 3 && matches!(a.pos[2].as_str(), "share" | "partager" | "unshare") => presence::partager(Some(&a.pos[1]), a.pos.get(3).map(|s| s.as_str()), a.pos[2] == "unshare" || a.a("retirer")),
        "xion" if a.pos.get(1).map(|s| s == "tor").unwrap_or(false) => presence::tor(),
        "xion" if a.pos.get(1).map(|s| s == "socks").unwrap_or(false) && a.pos.len() >= 4 => presence::socks(&a.pos[2], a.pos[3].parse().unwrap_or(22)),
        "xion" if a.pos.get(1).map(|s| s == "adresse" || s == "addresse" || s == "address").unwrap_or(false) && a.pos.len() >= 3 => {
            // (07.12) l'adresse doit mener à CETTE machine : n1.j0bot.ch menait au labo, et tes appareils joignaient deux fois la même
            let nom = a.pos[2].rsplit('@').next().unwrap_or(&a.pos[2]).to_string();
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
        // (10.12) les caméras du xion et OBS (coord #5176, #5178)
        "camera" | "caméra" | "cameras" => camera::lancer(&a.pos[1..], a.v("port").and_then(|p| p.parse().ok()), a.v("video"), a.a("service")),
        "neofetch" | "fetch" => neofetch::lancer(),
        // (10.12) le jeu, en Rust de bout en bout (sous Windows) ; --mains : la main devient une manette
        // (11.12) Ultimate Bluetooth : le son de l'ordi sur toutes les enceintes, les annonces sur une seule
        "bluetooth" | "bt" | "basses" => bluetooth::lancer(&std::env::args().skip_while(|x| x != "bluetooth" && x != "bt" && x != "basses").skip(1).collect::<Vec<_>>()),
        // (11.12) le cube-runes : son gyroscope pilote la base roulante de Rosa
        "cube" if a.pos.len() == 1 || matches!(a.pos.get(1).map(|s| s.as_str()), Some("piloter" | "conduire" | "ecouter")) => cube::lancer(&std::env::args().skip_while(|x| x != "cube").skip(1).collect::<Vec<_>>()),
        // (11.12) la parole : le micro, Whisper en Rust ; ce qu'il entend → les commandes, xb labo (le ploxion voix, les sous-titres), le tsoin
        "voix" | "ecoute" | "écoute" => voix::lancer(&std::env::args().skip_while(|x| x != "voix" && x != "ecoute" && x != "écoute").skip(1).collect::<Vec<_>>()),
        "xbxr" | "jeu" => jeu::lancer(&std::env::args().skip_while(|x| x != "xbxr" && x != "jeu").skip(1).collect::<Vec<_>>()),
        "obs" => obs::lancer(&a.pos[1..], a.v("hote")),
        // (10.12) rejoindre le xion : la clé du xion, et une tentative (la veille le fait seule)
        "xion" if a.pos.get(1).map(|s| s == "cle-wifi").unwrap_or(false) => joindre::cle_wifi(a.a("montrer")),
        "xion" if a.pos.get(1).map(|s| s == "joindre" || s == "rejoindre").unwrap_or(false) => joindre::joindre(),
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
        // (12.12, RS-7 « il faut avoir des honeypot pour gérer du zbeul ») : le pot de miel
        "pot" if a.pos.get(1).map(|s| s == "journal").unwrap_or(false) => pot::journal(),
        "pot" => pot::lancer(a.v("ports")),
        "usb" if a.pos.len() == 1 => usb::lister(a.v("cle")),
        // (12.12, RS-7 « si pas de clé USB, on peut rien faire ») : la porte de cette machine
        "usb" if a.pos.get(1).map(|s| s == "appairer" || s == "appaire").unwrap_or(false) => porte::appairer(a.v("cle")),
        "usb" if a.pos.get(1).map(|s| s == "porte").unwrap_or(false) => porte::etat(),
        "usb" if a.pos.get(1).map(|s| s == "planifier").unwrap_or(false) => usb::planifier(&a.pos[2..].join(" "), a.v("cle"), a.v("pour")),
        "usb" if a.pos.get(1).map(|s| s == "maj").unwrap_or(false) => usb::maj(a.v("cle")),
        "usb" if a.pos.get(1).map(|s| s == "installer" || s == "installe").unwrap_or(false) => usb::installer(a.v("cle")),
        "usb" if a.pos.get(1).map(|s| s == "repliquer" || s == "sync").unwrap_or(false) => usb::repliquer(a.v("cle")),
        "usb" if a.pos.get(1).map(|s| s == "veille").unwrap_or(false) => usb::veille(a.a("installer")),
        "usb" if a.pos.get(1).map(|s| s == "lancer").unwrap_or(false) => {
            for c in a.v("cle").map(|c| vec![std::path::PathBuf::from(c)]).unwrap_or_else(usb::cles) {
                println!("  {} : {} script(s)", c.display(), usb::lancer_scripts(&c));
            }
            0
        }
        // (08.12, RS-7 : « xb rag avec tantivy, en Rust ») : le binaire xbrag (dist/xbrag), à côté de xb ; tantivy reste hors de xb
        "rag" => {
            let moi = std::env::current_exe().ok();
            let pres = moi.as_ref().and_then(|m| m.parent()).map(|d| d.join(format!("xbrag{}", std::env::consts::EXE_SUFFIX)));
            // (12.12) xbrag absent : téléchargé du labo (les coureurs le construisent), comme xb-mains
            let bin = pres.filter(|p| p.exists()).or_else(|| Some(conf::home().join("bin").join(format!("xbrag{}", std::env::consts::EXE_SUFFIX)))).filter(|p| p.exists())
                .or_else(porteur::xbrag_telecharger);
            match bin {
                Some(b) => std::process::Command::new(b).args(&brut[1..]).status().map(|s| s.code().unwrap_or(1)).unwrap_or(1),
                None => { println!("  ✗ xbrag absent : cargo build --release dans xerboxion-rt/dist/xbrag, puis le binaire à côté de xb"); 1 }
            }
        }
        "xion" if a.pos.get(1).map(|s| s == "alertes").unwrap_or(false) => alertes::lancer(a.a("une-fois")),
        "xion" | "pi" | "π" if a.pos.iter().any(|s| s == "check") && (a.pos[0] != "xion" || a.pos.get(1).map(|s| s == "pi" || s == "π").unwrap_or(false)) => pi::check(a.a("coord")),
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
            let mots = ["pi", "tmux", "liens", "send", "share", "veille", "adresse", "tor", "cle", "historique", "etat", "arreter"];
            let proche = mots.iter().find(|m| { let (x, y) = (m.as_bytes(), mot.as_bytes()); x.len().abs_diff(y.len()) <= 1 && x.iter().zip(y).filter(|(p, q)| p != q).count() <= 1 || mot.starts_with(*m) || m.starts_with(&mot) });
            // (08.12, RS-7 : « que les agents essaient des commandes qui n'existent pas : ça l'ajoute, au cas où ») : sans mot proche, un
            // souhait, comme au premier niveau
            if let Some(p) = proche {
                println!("  ✗ xb xion {mot} : je ne connais pas ce mot ; tu voulais « xb xion {p} » ?");
                println!("    {}", term::pale("xb xion --help"));
                1
            } else {
                souhaits::noter(&brut, &[])
            }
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
        // (08.12, RS-7 : « mets l'installation de wireguard-tools dans xb devenir xion : ultra important, pour les cubions, les xerbots et
        // mon xion ») : le xb JS fait le reste, puis la machine entre dans le VPN du xion (wireguard-tools posé au passage)
        "devenir" if matches!(a.pos.get(1).map(|s| s.as_str()), Some("xion") | Some("xerbot")) && !a.a("sans-vpn") => {
            let c = passer_ou_dire(&brut);
            println!();
            println!("  ▶ le VPN du xion (WireGuard) …");
            let v = vpn::entrer(false);
            if c != 0 { c } else { v }
        }
        "devenir" if a.pos.get(1).map(|s| s.as_str()) == Some("makelab") || (a.pos.get(1).map(|s| s.as_str()) == Some("xeroction") && a.pos.get(2).map(|s| s.as_str()) == Some("makelab")) => makelab::devenir(),
        // (12.12, RS-7 sur un PC neuf : « j'ai fait xb login, coord ça marche pas ; le git non plus, rien ne marche ») : le premier login
        // d'une machine neuve n'avait que les droits de base (pas encore connectée, donc pas encore xeroction), et le xb JS clonait avant que
        // la clé soit sur la forge (refusé : la forge coupait alors tout le monde quelques minutes). Maintenant, dans cet ordre : la machine
        // est notée xeroction, UNE approbation avec tous les droits si coord manque, la clé sur la forge, puis les étapes du xb JS.
        "devenir" if a.pos.get(1).map(|s| s.as_str()) == Some("xeroction") && a.pos.get(2).is_none() && !a.a("js") => {
            let mut k = conf::lire();
            if conf::chaine(&k, "niveau").is_none() {
                k.insert("niveau".into(), serde_json::json!("xeroction"));
                let _ = conf::ecrire(&k);
            }
            let a_coord = k.get("coord").and_then(|c| c["droits"].as_array()).map(|d| d.iter().any(|x| x == "coord.moteur")).unwrap_or(false);
            if !a_coord {
                if let Err(e) = connexion::init(connexion::Init { url: a.v("url"), nom: a.v("nom"), jeton: None }) { return sortie::stop(&e); }
            }
            // la clé de la forge AVANT tout clone (au rang xerboxion, le labo l'ajoute tout seul)
            let _ = cle_nexus::lancer("cle", &[], false);
            passer_ou_dire(&brut)
        }
        "devenir" if a.pos.get(1).map(|s| s.as_str()) == Some("boxion") && !a.a("js") => boxion::devenir(a.a("coureur")),
        "devenir" if a.pos.get(1).map(|s| s.as_str()) == Some("coureur") => {
            coureur::devenir(coureur::Opts { jeton: a.v("jeton"), compte: a.v("compte"), nom: a.v("nom"), sans_service: a.a("sans-service") })
        }
        "coureur" => coureur::etat(json_out),
        // (12.12, RS-7 « une map de tous les blocs qui existent, de tout ce qui communique entre eux ») : la carte des blocs
        "blocs" => carte_blocs::lancer(&std::env::args().skip_while(|x| x != "blocs").skip(1).collect::<Vec<_>>(), json_out),
        "cartes" | "carte" if a.pos.get(1).map(|s| s == "blocs").unwrap_or(false) => carte_blocs::lancer(&std::env::args().skip_while(|x| x != "blocs").skip(1).collect::<Vec<_>>(), json_out),
        "cartes" | "carte" => cartes::lancer(json_out),
        // (11.12, RS-7 « ça envoie le tsoin directement au boxion toutes les 30 secondes ») : xb tsoin pousser
        // (11.12, RS-7 « un portail dans ma chambre dans le passé, grâce à toutes les vidéos ») : xb videos indexer <dossier>…
        "videos" | "vidéos" | "video" | "vidéo" if a.pos.get(1).map(|s| s == "indexer" || s == "index").unwrap_or(false) => videos::lancer(&a.pos[2..], json_out),
        // (11.12, RS-7 « faut pouvoir faire des tsoins d'ordion ») : xb tsoin ordion (aussi xb ordion tsoin)
        "tsoin" | "tsoins" if a.pos.get(1).map(|s| s == "ordion" || s == "ordi").unwrap_or(false) => tsoin_ordion::lancer(&std::env::args().skip_while(|x| x != "ordion" && x != "ordi").skip(1).collect::<Vec<_>>()),
        // (12.12, RS-7 « l'installation éclair ») : le bilan de la machine, en Rust
        "sante" | "santé" | "doctor" => sante::lancer(json_out),
        // (12.12, RS-7 « en finir avec tout le mjs ») : xb coord en Rust (jeton, lire, dire) ; le direct interactif reste au xb JS pour l'instant
        "coord" if matches!(a.pos.get(1).map(|s| s.as_str()), None | Some("jeton" | "token" | "lire" | "tail" | "dire" | "say" | "ecrire" | "écrire")) && !a.a("direct") => coord::lancer(&std::env::args().skip_while(|x| x != "coord").skip(1).collect::<Vec<_>>(), json_out),
        // (12.12, RS-7 « trouver la fractale d'un moment ») : xb fractale <traces.jsonl>
        // (12.12, RS-7 « xb vm, ça nous l'ouvre sur QEMU ») : l'OS du xerboxion, live, avec ton dossier xerboxion en lecture seule
        "vm" => vm::lancer(&std::env::args().skip_while(|x| x != "vm").skip(1).collect::<Vec<_>>(), json_out),
        "fractale" if a.pos.len() > 1 => fractale_moment::lancer(&std::env::args().skip_while(|x| x != "fractale").skip(1).collect::<Vec<_>>(), json_out),
        // (12.12, RS-7 « sans internet, les trois ordis font leur propre réseau et se passent les tsoins ») : xb ordion lien
        "ordion" if a.pos.get(1).map(|s| s == "lien" || s == "reseau" || s == "réseau").unwrap_or(false) => ordion_lien::lancer(),
        "ordion" if a.pos.get(1).map(|s| s == "iphone").unwrap_or(false) => ordion_lien::iphone(),
        "ordion" if a.pos.get(1).map(|s| s == "tsoin").unwrap_or(false) => tsoin_ordion::lancer(&std::env::args().skip_while(|x| x != "tsoin").skip(1).collect::<Vec<_>>()),
        "tsoin" | "tsoins" if a.pos.get(1).map(|s| s == "pousser" || s == "envoyer").unwrap_or(false) => tsoin_pousser::lancer(&std::env::args().skip_while(|x| x != "pousser" && x != "envoyer").skip(1).collect::<Vec<_>>()),
        "tsoin" | "tsoins" if a.pos.get(1).map(|s| ["record", "rec", "enregistrer", "stop", "arreter", "liste", "etat"].contains(&s.as_str())).unwrap_or(false) => tsoin::lancer(&a.pos[1..]),   // xb tsoin seul : celui du JS (le terminal enregistré pour coord)
        "wifi" => wifi::lancer(&a.pos[1..], a.v("priorite").and_then(|x| x.parse().ok())),
        // (12.12, RS-7 « quand je me reconnecte, rien ne se rallume, je dois tout refaire à la main ») : xb gardien, un seul par machine,
        // tient ce que tu as allumé une fois et le relance (docs/RESEAU-QUI-SE-REPARE.md, pas 2 et 3)
        "gardien" => gardien::commande(&a.pos[1..], json_out),
        // (12.12) xb reseau (le partage de connexion, xb JS) : allumé ou arrêté, le gardien le retient ; il le rallume quand il retombe
        "reseau" | "réseau" if matches!(a.pos.get(1).map(|s| s.as_str()), None | Some("demarrer" | "démarrer" | "arreter" | "arrêter")) => {
            let arreter = matches!(a.pos.get(1).map(|s| s.as_str()), Some("arreter" | "arrêter"));
            if arreter {
                gardien::retenir("reseau", false, None, false);
            }
            let c = passer_ou_dire(&brut);
            if !arreter && c == 0 {
                gardien::retenir("reseau", true, None, false);
            }
            c
        }
        // (10.12) piloter Rosa avec les mains (xb-mains : les caméras, les gestes) ; les options passent telles quelles
        // (12.12) xb mains servir : le gardien le retient (et le relance) ; xb mains arreter : il l'oublie d'abord (sinon il le relancerait)
        "mains" => {
            let brut: Vec<String> = std::env::args().skip_while(|x| x != "mains").skip(1).collect();
            match brut.first().map(|s| s.as_str()) {
                Some("servir" | "serve") => { gardien::retenir("mains", true, Some(std::iter::once("mains".to_string()).chain(brut.iter().cloned()).collect()), true); }
                Some("arreter" | "arrêter" | "stop" | "quitter") => { gardien::retenir("mains", false, None, false); }
                _ => {}
            }
            let sans = brut.iter().any(|x| x == "--sans-reseau");
            mains::lancer(&brut.into_iter().filter(|x| x != "--sans-reseau").collect::<Vec<_>>(), sans)
        }
        // (11.12, RS-7 « xb rosa flasher : tout lui donner pour qu'il devienne un élément en plus de Rosa ») : flasher, puis inscrire chez Rosa
        // (11.12, RS-7 « c'est pas pour le xion, c'est pour le premier bion de xerboxion ») ; xb ou : le Find My des appareils
        "bion" if a.pos.get(1).map(|s| s == "flasher").unwrap_or(false) => bion::flasher(a.v("port"), a.v("nom"), a.v("wifi"), a.v("mdp")),
        // (12.12, RS-7 « le Wi-Fi xion doit être envoyé au bion-1 ») : xb bion wifi [bion-1] [--ssid S --mdp M] [--port P]
        // (12.12, RS-7 devant Tank Trouble « contrôler le tank avec le bion ; contrôler l'écran avec le bion ») : xb bion manette
        "bion" | "cube" if a.pos.get(1).map(|s| s == "manette" || s == "souris" || s == "tank").unwrap_or(false) => manette::lancer(a.v("joueur").and_then(|j| j.parse().ok()).unwrap_or(1), a.v("nom"), a.a("souris") || a.pos.get(1).map(|s| s == "souris").unwrap_or(false)),
        "bion" if a.pos.get(1).map(|s| s == "wifi").unwrap_or(false) => bion::wifi(a.pos.get(2).map(|s| s.as_str()), a.v("ssid"), a.v("mdp"), a.v("port")),
        "ou" | "où" => bion::ou(a.pos.get(1).map(|s| s.as_str()), json_out),
        // (12.12) la première mission de Rosa : porter les ploxions du labo en Rust, avec Qwen, hors ligne
        "rosa" if a.pos.get(1).map(|s| s == "preparer" || s == "préparer").unwrap_or(false) => porteur::preparer(std::env::args().skip_while(|x| x != "--depuis").nth(1)),
        "rosa" if a.pos.get(1).map(|s| s == "porter").unwrap_or(false) => porteur::porter(&std::env::args().skip_while(|x| x != "porter").skip(1).collect::<Vec<_>>()),
        "rosa" if a.pos.get(1).map(|s| s == "bilan").unwrap_or(false) => porteur::bilan(),
        // (12.12, RS-7 « je veux pouvoir utiliser le xerbot ») : le clavier conduit la base de Rosa (Käki)
        "rosa" | "xerbot" | "kaki" | "käki" if a.pos.get(1).map(|s| s == "conduire" || s == "piloter" || s == "drive").unwrap_or(false) => {
            // « bion » est une option à valeur ailleurs dans xb : ici on lit les mots tels quels (--bion, --souris, bion, souris, dans l'ordre qu'on veut)
            let mots: Vec<String> = std::env::args().collect();
            let a_mot = |m: &str| mots.iter().any(|x| x == m || x.trim_start_matches("--") == m);
            conduire::lancer(a.v("rosa"), a.v("code").filter(|c| !c.starts_with("--")), a_mot("bion"), a_mot("souris"))
        }
        "rosa" if a.pos.get(1).map(|s| s == "flasher").unwrap_or(false) => xerbot::flasher_rosa(a.v("port"), a.v("nom"), a.v("wifi"), a.v("mdp")),
        "rosa" => rosa::lancer(&std::env::args().skip_while(|x| x != "rosa").skip(1).collect::<Vec<_>>()),
        "pinout" | "gpio" | "brochage" => pinout::lancer(a.pos.get(1).map(|s| s.as_str()), None, json_out),
        "raspi" | "ardu" | "esp" => {
            let f = match a.pos[0].as_str() { "raspi" => "raspi", "ardu" => "ardu", _ => "esp" };
            pinout::lancer(a.pos.get(1).map(|s| s.as_str()), Some(f), json_out)
        }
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
        "xer" | "labo" | "gui" if a.pos.len() == 1 || a.pos.get(1).map(|s| s == "ouvrir").unwrap_or(false) => xer::lancer(a.a("classique"), a.v("cadre"), a.v("taille"), a.v("plein").or_else(|| a.a("tous").then(|| "tous".to_string()))),
        // (12.12, RS-7 « xb wled, xb home assistant, voir les xerbots de l'ordion ») : les rubans WLED du réseau local
        // (12.12, RS-7 « contrôler WLED avec les mains, et avec le bion : chaque position du bion, une position différente ») : xb pilote
        "pilote" => pilote::lancer(&a.pos[1..], a.v("nom"), a.a("continu")),
        // (12.12, RS-7 « une instance Debian 13 ou plus barebones : un nouveau WSL, mais un WSL xb ») : xb wsl [creer|ouvrir|supprimer]
        "wsl" => wsl::lancer(&a.pos[1..], a.v("nom"), a.a("oui")),
        // (12.12, RS-7 « le Wi-Fi xion, c'est la fibre : de vrais benchmarks ; tous les ports internet en même temps ») : xb reseau banc
        "reseau" | "réseau" | "banc" if a.pos.get(1).map(|s| s == "banc" || s == "reseau" || s == "réseau").unwrap_or(false) => multilien::banc(a.v("secondes").and_then(|s| s.parse().ok()).unwrap_or(8), json_out),
        "wled" | "ha" | "homeassistant" if matches!(a.pos.get(1).map(|s| s.as_str()), Some("bion" | "cube" | "mains" | "main")) => pilote::lancer(&a.pos[1..], a.v("nom"), a.a("continu")),
        "wled" => wled::lancer(&a.pos[1..], json_out),
        // (12.12, RS-7 « on va prendre contrôle de notre home assistant, et avoir xb homeassistant ») : http://homeassistant.local:8123
        "homeassistant" | "ha" => home_assistant::lancer(&a.pos[1..], a.v("jeton"), json_out),
        "home" if a.pos.get(1).map(|s| s == "assistant").unwrap_or(false) => home_assistant::lancer(&a.pos[2..], a.v("jeton"), json_out),
        "xerbot" if a.pos.get(1).map(|s| s == "nommer" || s == "nom" || s == "label").unwrap_or(false) => xerbot::nommer(a.pos.get(2).map(|s| s.as_str()), a.pos.get(3).map(|s| s.as_str())),
        "xerbot" if a.pos.get(1).map(|s| s == "flasher").unwrap_or(false) && a.pos.get(2).map(|s| s == "tout" || s == "tous").unwrap_or(false) => xerbot::flasher_tout(),
        "xerbot" if a.pos.get(1).map(|s| s == "wifi").unwrap_or(false) => xerbot::wifi(a.v("port"), a.v("ssid"), a.v("mdp")),
        "xerbot" if a.pos.len() == 1 || a.pos.get(1).map(|s| s == "liste" || s == "chercher").unwrap_or(false) => xerbot::lister(),
        // (07.12) une ESP branchée (et pas de MKR) : le xion de l'ESP8266
        "xerbot" if a.pos.get(1).map(|s| s == "flasher").unwrap_or(false)
            && (a.v("puce").is_some() || a.v("carte").map(|c| c.contains("esp")).unwrap_or(false)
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
        // (07.12) créer des bions et des ploxions natifs, les tester, les voir, les envoyer à la forge ; l'extension VS Code
        "new" | "nouveau" => match a.pos.get(1).map(|s| s.as_str()) {
            Some("bion") | Some("ploxion") => dev::nouveau(&a.pos[1], &a.pos[2..], a.v("depuis").as_deref()),
            Some("cubion") | Some("plugion") | Some("xerbot") => dev::nouveau_objet(&a.pos[1], &a.pos[2..], a.v("carte").as_deref()),
            Some("tester") | Some("voir") => match dev::depot() {
                Some(d) => {
                    let (m, run) = if a.pos[1] == "tester" { (d.join("dist").join("ploxions-natifs").join("Cargo.toml"), "test") } else { (d.join("dist").join("xer-natif").join("Cargo.toml"), "run") };
                    let mut c = std::process::Command::new("cargo");
                    c.arg(run);
                    if run == "run" { c.arg("--release"); }
                    c.arg("--manifest-path").arg(m).status().map(|s| s.code().unwrap_or(1)).unwrap_or(1)
                }
                None => { println!("  ✗ je ne trouve pas le dépôt xerboxion-rt"); 1 }
            },
            _ => {
                println!("  xb new ploxion <nom>   un ploxion natif (son interface en egui, dans la face « ✎ ploxions » de xb labo)");
                println!("  xb new bion <nom>      un bion (une fonction pure, testée)");
                println!("  xb new tester          les tests de tous ; xb new voir : xb labo, pour les voir");
                println!("  xb forge envoyer \"<commit>\"   le tsoin à la forge");
                0
            }
        },
        "forge" if a.pos.get(1).map(|s| s == "envoyer").unwrap_or(false) => dev::envoyer(a.pos.get(2).map(|s| s.as_str())),
        "vscode" => dev::vscode(),
        "cmd" => dev::cmd(&a.pos[1..]),
        "fab" if a.pos.get(1).map(|s| s == "cubion-xion").unwrap_or(false) => fab::cubion_xion(a.pos.get(2).map(|s| s.as_str()), a.v("vers").as_deref()),
        "fab" if a.pos.get(1).map(|s| s == "boite" || s == "boîte").unwrap_or(false) => fab::boite(a.v("cote").as_deref(), a.v("ep").as_deref(), a.v("vers").as_deref()),
        "fab" if a.pos.get(1).map(|s| s == "cartes").unwrap_or(false) => fab::cartes(a.v("url").as_deref(), a.v("vers").as_deref()),
        "fab" if a.pos.get(1).map(|s| s == "laser").unwrap_or(false) => fab::laser_avec(a.pos.get(2).map(|s| s.as_str()), a.v("vers").as_deref(), a.a("logo"), a.a("planche")),
        "claude" => claude::lancer(&a.pos[1..]),
        "chaoxion" if a.pos.get(1).map(|s| s == "jeton" || s == "token").unwrap_or(false) => chaoxion::jeton_approuver(),
        "chaoxion" if a.pos.get(1).map(|s| s == "deposer" || s == "déposer" || s == "envoyer").unwrap_or(false) => chaoxion::deposer(&a.pos[2..], a.v("dans").as_deref()),
        "chaoxion" if a.pos.get(1).map(|s| s == "repliquer" || s == "miroir").unwrap_or(false) => chaoxion::repliquer(a.pos.get(2).map(|s| s.as_str()), a.v("vers").as_deref()),
        "imprimante" | "imprimantes" | "printer" if a.pos.get(1).map(|s| s == "supports").unwrap_or(false) => supports::lancer(&a.pos[2..], a.v("angle").and_then(|x| x.parse().ok())),
        "imprimante" | "imprimantes" | "printer" => imprimante::lancer(&a.pos[1..], a.v("cle").as_deref(), a.v("serie").or_else(|| a.v("ssid")).as_deref(), a.a("lancer"), a.v("a").and_then(|x| x.parse().ok()), a.v("nom").as_deref()),
        "captures" | "capture-list" => captures::lancer(a.pos.get(1).map(|s| s.as_str()).unwrap_or("desktop"), a.v("jour").as_deref(), a.v("ouvrir").and_then(|x| x.parse().ok())),
        "build" | "construire-tout" => build::lancer(&a.pos[1..], a.a("sans-installer")),
        "plugion" | "plugions" => plugions::lancer(&a.pos[1..]),
        "souhaits" | "souhait" => souhaits::lancer(&a.pos[1..]),
        "changelog" => changelog::lancer(a.v("jours"), a.v("ploxion"), a.v("tag"), a.v("qui"), a.v("max")),
        "montage" => match a.pos.get(1).map(|s| s.as_str()) {
            Some("faire") => montage::faire(&a.pos[2..], a.v("son").as_deref(), a.v("format").as_deref(), a.v("vers").as_deref()),
            Some("amarrer") | Some("docking") => montage::amarrer(a.v("historique").as_deref(), a.v("sons").as_deref(), a.v("format").as_deref(), a.v("vers").as_deref(), a.v("depuis").and_then(|d| d.parse().ok())),
            Some("tout") | Some("ultra") => montage::tout(a.v("son").as_deref(), a.v("format").as_deref(), a.v("vers").as_deref(), a.v("depuis").and_then(|d| d.parse().ok())),
            _ => montage::liste(),
        },
        "affiche" if a.pos.get(1).map(|s| s == "quetes" || s == "quêtes" || s == "missions").unwrap_or(false) => affiche::quetes(a.v("format").as_deref().unwrap_or("a0"), a.v("vers").as_deref(), !a.a("sans-achats")),
        "bions" if a.pos.get(1).map(|s| s == "trouver").unwrap_or(false) => dev::bions_trouver(a.pos.get(2).map(|s| s.as_str())),
        "bions" | "bion" if a.pos.get(1).map(|s| s == "xos").unwrap_or(false) => dev::bions_xos(a.pos.get(2).map(|s| s.as_str())),
        // une commande à toi (xb cmd add) avant le xb JS
        // (12.12, RS-7 « en finir avec tout le mjs ») : quatre groupes de commandes portés du xb JS (l'ultracode, 4 agents)
        "statut" | "status" => atelier::lancer("statut", &a.pos[1..], json_out),
        "liste" | "list" => atelier::lancer("liste", &a.pos[1..], json_out),
        "infos" => atelier::lancer("infos", &a.pos[1..], json_out),
        "file" | "queue" => atelier::lancer("file", &a.pos[1..], json_out),
        "prendre" => atelier::lancer("prendre", &a.pos[1..], json_out),
        "cle" | "clé" => cle_nexus::lancer("cle", &a.pos[1..], json_out),
        "nexus" => cle_nexus::lancer("nexus", &a.pos[1..], json_out),
        "outils" => cle_nexus::lancer("outils", &a.pos[1..], json_out),
        "sync" => partage::lancer("sync", &a.pos[1..], json_out),
        "publier" => partage::lancer("publier", &a.pos[1..], json_out),
        "partager" | "share" => partage::lancer("partager", &a.pos[1..], json_out),
        "fs" => fichiers::lancer("fs", &a.pos[1..], json_out),
        "verifier" | "vérifier" => fichiers::lancer("verifier", &a.pos[1..], json_out),
        "envoyer" => fichiers::lancer("envoyer", &a.pos[1..], json_out),
        c if dev::lancer_cmd(c, &brut[1..]).map(|r| { std::process::exit(r) }).is_some() => 0,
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
