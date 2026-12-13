//! ✚ xb sante (12.12.2026), en Rust. RS-7 (#5331) : « faire en sorte que xb s'installe le plus rapidement possible, toute l'onboarding
//! experience ; que toutes les commandes marchent direct sans devoir tout installer dans tous les sens ». Le bilan d'une machine en une
//! commande, groupe par groupe ; ce qui manque a sa commande à droite. (Le xb JS vérifiait Node, Docker, VS Code, le labo local : le
//! monde d'avant ; ici, celui de xb en Rust.)
//!   xb sante [--json]   (aussi : xb santé, xb doctor)
use crate::{conf, term};
use serde_json::json;
use std::path::PathBuf;

fn sortie(prog: &str, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new(prog).args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").trim().to_string())
}

/// la place libre sur le disque du dossier xerboxion (Go)
fn place_libre(p: &std::path::Path) -> Option<f64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let w: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut libre = 0u64;
        let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut libre, std::ptr::null_mut(), std::ptr::null_mut()) };
        return (ok != 0).then(|| libre as f64 / 1e9);
    }
    #[cfg(not(windows))]
    {
        let o = std::process::Command::new("df").args(["-Pk"]).arg(p).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        let kb: f64 = t.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
        Some(kb * 1024.0 / 1e9)
    }
}

pub fn lancer(json_out: bool) -> i32 {
    let k = conf::lire();
    let h = conf::home();
    let mut l: Vec<(&str, bool, String, &str)> = vec![];   // (groupe, ok, ce qu'on voit, la commande pour régler)
    let ex = std::env::consts::EXE_SUFFIX;
    // la base
    l.push(("base", true, format!("xb {} · {}", env!("CARGO_PKG_VERSION"), h.display()), ""));
    let libre = place_libre(&h);
    l.push(("base", libre.map(|g| g > 10.0).unwrap_or(true), libre.map(|g| format!("{g:.0} Go libres sur le disque du dossier xerboxion")).unwrap_or("la place libre : inconnue".into()), "fais de la place (les vidéos : le stockage d'une autre machine de l'ordion)"));
    l.push(("base", true, format!("mode {}", crate::modes::niveau_de(&k)), ""));
    // le compte
    let connecte = conf::chaine(&k, "jeton").is_some();
    l.push(("compte", connecte, if connecte { format!("connecté à {}", conf::url(&k)) } else { "pas connecté".into() }, "xb login"));
    let coord = k.get("coord").map(|c| c["jeton"].is_string() || c["envoi"].is_string()).unwrap_or(false);
    l.push(("compte", coord, if coord { "coord : lire et écrire d'ici".into() } else { "coord : pas de jeton".into() }, "xb coord jeton"));
    let chx = k.get("chaoxion").map(|c| c["jeton"].is_string()).unwrap_or(false);
    l.push(("compte", chx, if chx { "le chaoxion : jeton".into() } else { "le chaoxion : pas de jeton".into() }, "xb chaoxion jeton"));
    let cle = crate::joindre::cle().is_some();
    l.push(("compte", cle, if cle { "la clé du xion (l'ordion, les caméras, les bions)".into() } else { "pas de clé du xion".into() }, "xb xion cle-wifi"));
    // les composants
    let labo = h.join("natif").join("bin").join(format!("xer-natif{ex}")).is_file();
    l.push(("composants", labo, if labo { "xb labo".into() } else { "xb labo pas encore là".into() }, "xb labo"));
    let mains = h.join("bin").join("mains").join(format!("xb-mains{ex}")).is_file();
    l.push(("composants", mains, if mains { "xb mains".into() } else { "xb mains pas encore là".into() }, "xb mains"));
    // les outils
    let git = sortie("git", &["--version"]);
    l.push(("outils", git.is_some(), git.unwrap_or("git".into()), if cfg!(windows) { "winget install -e --id Git.Git --source winget" } else { "sudo apt install git" }));
    let ff_local = h.join("opt").join("ffmpeg").join("bin").join(format!("ffmpeg{ex}"));
    let ff = if ff_local.is_file() { Some("ffmpeg (dans xerboxion/opt)".to_string()) } else { sortie("ffmpeg", &["-version"]).map(|v| v.chars().take(40).collect()) };
    l.push(("outils", ff.is_some(), ff.unwrap_or("ffmpeg : les vidéos, la GoPro".into()), if cfg!(windows) { "winget install --id Gyan.FFmpeg -e --source winget" } else { "sudo apt install ffmpeg" }));
    let gpu = sortie("nvidia-smi", &["--query-gpu=name,memory.total", "--format=csv,noheader"]);
    l.push(("outils", true, gpu.map(|g| format!("carte graphique : {g}")).unwrap_or("pas de carte NVIDIA vue (les modèles tournent sur le processeur, ou DirectML)".into()), ""));
    let wg: Option<PathBuf> = if cfg!(windows) { Some(PathBuf::from("C:\\Program Files\\WireGuard\\wg.exe")).filter(|p| p.is_file()) } else { sortie("wg", &["--version"]).map(|_| PathBuf::from("wg")) };
    l.push(("outils", wg.is_some(), if wg.is_some() { "WireGuard (le VPN du xion)".into() } else { "pas de WireGuard (le VPN du xion)".into() }, if cfg!(windows) { "winget install --id WireGuard.WireGuard --source winget" } else { "sudo apt install wireguard-tools" }));
    // l'ordion
    let voisines: Vec<String> = std::fs::read_to_string(h.join("etat").join("horloge-ordion.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.as_object().map(|m| m.iter().map(|(n, x)| format!("{n} ({} ms)", x["ecart_ms"])).collect())).unwrap_or_default();
    l.push(("ordion", !voisines.is_empty(), if voisines.is_empty() { "aucune voisine vue (xb labo lance le lien ; le pare-feu : autoriser xb sur les réseaux privés)".into() } else { format!("voisines : {}", voisines.join(", ")) }, "xb ordion lien"));
    if json_out {
        println!("{}", json!({ "ok": true, "checks": l.iter().map(|(g, ok, t, f)| json!({ "groupe": g, "ok": ok, "label": t, "fix": if *ok { "" } else { f } })).collect::<Vec<_>>() }));
        return 0;
    }
    let mut g0 = "";
    for (g, ok, t, f) in &l {
        if *g != g0 { g0 = g; println!("{}", term::cyan(&format!("◇ {g}"))); }
        if *ok { println!("  {} {t}", term::vert("✓")); } else { println!("  {} {t}   {}", term::jaune("△"), term::pale(f)); }
    }
    let n = l.iter().filter(|x| !x.1).count();
    println!("{}", if n == 0 { term::vert("✓ tout est prêt") } else { term::jaune(&format!("△ {n} chose(s) à régler (la commande est à droite)")) });
    0
}
