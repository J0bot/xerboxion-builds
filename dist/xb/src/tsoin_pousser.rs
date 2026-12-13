//! ⇡ xb tsoin pousser (11.12.2026). RS-7 : « à partir de maintenant, ça envoie le tsoin directement au boxion toutes les 30 secondes : le
//! dossier tsoins du xion ; le but, c'est que tous les objets du xion envoient leurs tsoins là-bas ; chez moi, ils iront sur SILENTBEAST
//! (la 3080, 64 Go) pour entraîner tout ça sur moi, et mon avatar 3D ». Toutes les 30 s, chaque tsoin neuf ou qui a grandi (xb mains, xb voix,
//! xb tsoin, le xer) part au chaoxion du boxion, dans xion/tsoins/<cette machine>/ (le même nom : la version d'avant est remplacée).
//!   xb tsoin pousser [--toutes 30] [--une-fois]
//! (11.12, RS-7) selon le mode, relu à chaque tour : chill, rien ; chill-tekk, seulement quand tu le décides (--une-fois, ✉ coord) ;
//! xerboxion, toutes les 30 s ; xeroction, le live (toutes les 2 s : le boxion a les données presque en direct) ; bion et xion : à la main.
//! (12.12) Sauf le SDR (sdr-<machine>-<AAAAMMJJ>-<HH>.jsonl, ~4 Mo par heure) : son fichier part quand il ne bouge plus depuis 2 min.
use std::collections::HashMap;
use std::time::Duration;

fn machine() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into()).to_lowercase()
}

pub fn lancer(args: &[String]) -> i32 {
    let toutes: u64 = args.iter().position(|a| a == "--toutes").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(30).max(5);
    let une_fois = args.iter().any(|a| a == "--une-fois");
    // un seul pousseur par machine (xb labo en lance un à chaque ouverture)
    let Ok(_verrou) = std::net::UdpSocket::bind("127.0.0.1:8752") else { println!("  ◇ un pousseur de tsoins tourne déjà sur cette machine"); return 0; };
    let h = crate::conf::home();
    let dans: &'static str = Box::leak(format!("xion/tsoins/{}", machine()).into_boxed_str());
    let mut vus: HashMap<std::path::PathBuf, u64> = HashMap::new();
    println!("  ⇡ le pousseur de tsoins de {} (chaoxion {dans}) ; Ctrl+C pour arrêter", machine());
    let mut dit = String::new();
    loop {
        // le mode, relu à chaque tour : changer de mode change le rythme tout de suite
        let mode = crate::modes::niveau_de(&crate::conf::lire());
        let rythme: Option<u64> = if une_fois { Some(0) } else { match mode { "xerboxion" => Some(toutes), "xeroction" => Some(2), _ => None } };
        if dit != mode { dit = mode.to_string(); println!("  ◬ mode {mode} : {}", match rythme { Some(0) => "un envoi".to_string(), Some(s) => format!("les tsoins partent toutes les {s} s"), None => "les tsoins restent ici (xb tsoin pousser --une-fois, ou ✉ coord dans xb labo)".to_string() }); }
        let Some(rythme) = rythme else { std::thread::sleep(Duration::from_secs(5)); continue };
        let mut neufs = vec![];
        for d in [h.join("chaoxion").join("tsoins"), h.join("tsoins")] {
            let Ok(l) = std::fs::read_dir(&d) else { continue };
            for e in l.flatten() {
                let p = e.path();
                if p.extension().map(|x| x != "jsonl").unwrap_or(true) { continue; }
                // (11.12) les tsoins de xb labo (*.tsoin.jsonl) contiennent tout ce qui est tapé (des mots de passe peut-être) : ils restent sur
                // cette machine, comme leur en-tête le promet ; jamais envoyés (« les tsoins vus par l'agent, sauf les mots de passe »)
                if p.file_name().and_then(|n| n.to_str()).map(|n| n.ends_with(".tsoin.jsonl")).unwrap_or(false) { continue; }
                // le fichier lui-même, pas l'entrée du dossier : sous Windows (NTFS), celle d'un fichier encore ouvert en écriture
                // (le SDR, l'ordion) peut garder une taille et une date en retard
                let meta = std::fs::metadata(&p).ok();
                // (12.12) le SDR (xb sdr spectre) écrit ~1 Ko par seconde, et un envoi renvoie le fichier entier : son fichier de l'heure
                // part une fois fini (rien d'écrit depuis 2 min), pas toutes les 2 s ; --une-fois l'envoie tel quel
                if !une_fois && p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("sdr-")).unwrap_or(false)
                    && meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).map(|d| d < Duration::from_secs(120)).unwrap_or(true) { continue; }
                let n = meta.map(|m| m.len()).unwrap_or(0);
                if n > 0 && vus.get(&p) != Some(&n) { vus.insert(p.clone(), n); neufs.push(p.to_string_lossy().to_string()); }
            }
        }
        if !neufs.is_empty() {
            let code = crate::chaoxion::deposer(&neufs, Some(dans));
            if code != 0 { for f in &neufs { vus.remove(std::path::Path::new(f)); } }   // réessayé au prochain tour
        }
        if une_fois { return 0; }
        // (12.12, RS-7 « le mode xerboxion, c'est encore plus qu'automatique : ça cherche à envoyer des tsoins ») : le réseau revient (le
        // gardien fait monter la génération de etat/reseau.json) → le tour suivant part tout de suite, ce qui n'était pas parti avec
        crate::gardien::dormir(Duration::from_secs(rythme.max(1)));
    }
}
