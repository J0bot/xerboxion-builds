//! ◈ xb neofetch (10.12.2026, coord #4826). RS-7 : « dans le neofetch, ça donne le glyphe de la personne qui l'utilise, et moi c'est le logo
//! xeroction violet ; c'est le logo à mettre partout ». À gauche : le glyphe du niveau du compte (un xeroction : le logo X, en violet, le même
//! bitmap que l'écran de Rosa) ; à droite : la machine, le système, xb, depuis quand elle tourne, la mémoire, l'adresse, le xion.
use crate::{conf, modes, term};

static LOGO: &[u8] = include_bytes!("logo-xeroction.pbm");

fn violet(s: &str) -> String { if std::env::var_os("NO_COLOR").is_some() { s.to_string() } else { format!("\x1b[38;5;135m{s}\x1b[0m") } }

/// le logo en demi-blocs : 2 pixels par caractère en largeur, 2 en hauteur (▀ ▄ █), recadré sur ce qui est dessiné
fn logo() -> Vec<String> {
    let d = &LOGO[LOGO.len() - 1024..];   // P4 128 × 64 : 1 = noir
    let px = |x: usize, y: usize| d[y * 16 + x / 8] & (0x80 >> (x % 8)) == 0;
    let (mut x0, mut x1, mut y0, mut y1) = (128, 0, 64, 0);
    for y in 0..64 { for x in 0..128 { if px(x, y) { x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y); } } }
    if x1 < x0 { return vec![]; }
    let mut l = vec![];
    let mut y = y0 & !3;
    while y <= y1 {
        let mut s = String::new();
        let mut x = x0 & !1;
        while x <= x1 {
            let haut = px(x, y) || px(x + 1, y) || px(x, y + 1) || px(x + 1, y + 1);
            let bas = px(x, y + 2) || px(x + 1, y + 2) || px(x, y + 3) || px(x + 1, y + 3);
            s.push(match (haut, bas) { (true, true) => '█', (true, false) => '▀', (false, true) => '▄', _ => ' ' });
            x += 2;
        }
        l.push(s);
        y += 4;
    }
    l
}

fn lire(f: &str) -> String { std::fs::read_to_string(f).unwrap_or_default() }

pub fn lancer() -> i32 {
    let k = conf::lire();
    let n = modes::niveau(modes::niveau_de(&k));
    let nom_niveau = n.map(|n| n.nom).unwrap_or("bion");
    let gauche: Vec<String> = if nom_niveau == "xeroction" { logo().into_iter().map(|l| violet(&l)).collect() }
        else { n.map(|n| crate::glyphes::lignes(n.glyphe, 8)).unwrap_or_default().into_iter().map(|l| term::cyan(&l)).collect() };
    // à droite
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "moi".into());
    let machine = crate::presence::nom_machine();
    let os = if cfg!(target_os = "linux") { lire("/etc/os-release").lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|s| s.trim_matches('"').to_string())).unwrap_or_else(|| "Linux".into()) } else { std::env::consts::OS.to_string() };
    let modele = lire("/proc/device-tree/model").trim_end_matches('\0').to_string();
    let allume = lire("/proc/uptime").split_whitespace().next().and_then(|s| s.parse::<f64>().ok()).map(|s| { let s = s as u64; format!("{} j {} h {} min", s / 86400, s % 86400 / 3600, s % 3600 / 60) }).unwrap_or_default();
    let mem = { let m = lire("/proc/meminfo"); let v = |c: &str| m.lines().find_map(|l| l.strip_prefix(c).and_then(|r| r.split_whitespace().next()).and_then(|x| x.parse::<u64>().ok())).unwrap_or(0);
        let (t, d) = (v("MemTotal:"), v("MemAvailable:")); if t > 0 { format!("{} / {} Mo", (t - d) / 1024, t / 1024) } else { String::new() } };
    let ip = crate::presence::ip_locale().unwrap_or_default();
    let vpn = if cfg!(target_os = "linux") { std::process::Command::new("ip").args(["-4", "-o", "addr", "show"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().find(|w| w.starts_with("10.77.")).map(|w| w.split('/').next().unwrap_or("").to_string()).unwrap_or_default()).unwrap_or_default() } else { String::new() };
    let titre = format!("{user}@{machine}");
    let mut droite = vec![if nom_niveau == "xeroction" { violet(&titre) } else { term::cyan(&titre) }, term::pale(&"─".repeat(titre.chars().count()))];
    let mut ligne = |c: &str, v: String| if !v.is_empty() { droite.push(format!("{} {v}", if nom_niveau == "xeroction" { violet(&format!("{c:<9}")) } else { term::cyan(&format!("{c:<9}")) })); };
    ligne("niveau", nom_niveau.to_string());
    ligne("système", os);
    ligne("machine", modele);
    ligne("xb", crate::VERSION.to_string());
    ligne("allumé", allume);
    ligne("mémoire", mem);
    ligne("adresse", ip);
    ligne("xion", if vpn.is_empty() { String::new() } else { format!("{vpn} (le VPN)") });
    ligne("compte", if conf::connecte(&k) { conf::url(&k).trim_start_matches("https://").to_string() } else { "pas connecté".into() });
    // côte à côte
    let larg = |s: &str| -> usize { let mut n = 0usize; let mut esc = false; for c in s.chars() { if c == '\x1b' { esc = true } else if esc { if c == 'm' { esc = false } } else { n += 1 } } n };
    let lg = gauche.iter().map(|l| larg(l)).max().unwrap_or(0);
    println!();
    for i in 0..gauche.len().max(droite.len()) {
        let g = gauche.get(i).cloned().unwrap_or_default();
        let pad = " ".repeat(lg.saturating_sub(larg(&g)));
        println!("  {g}{pad}   {}", droite.get(i).cloned().unwrap_or_default());
    }
    println!();
    0
}
