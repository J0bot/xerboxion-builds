//! ⧗ xb tsoin ordion (11.12.2026). RS-7 : « faut pouvoir faire des tsoins d'ordion ». Le tsoin de l'ordinateur lui-même (l'ordion) : une
//! ligne par seconde dans <xerboxion>/tsoins/ordion-<machine>-<AAAAMMJJ-HHMMSS>.jsonl, que le pousseur de tsoins envoie au boxion selon le
//! mode (xerboxion : toutes les 30 s ; xeroction : en direct ; chill-tekk : quand tu le décides). En mode chill, rien ne s'enregistre.
//!   {"t": ms depuis 1970, "machine", "appli", "fenetre", "souris": [x, y], "inactif_ms", "cpu": %, "ram": [Mo utilisés, Mo en tout]}
//! Jamais les touches tapées (ni un mot de passe) : seulement depuis combien de temps rien n'a été touché. La fenêtre et l'appli : sous
//! Windows (Win32) ; ailleurs, le processeur et la mémoire seulement, pour l'instant.
//!   xb tsoin ordion [--toutes 1] [--une-fois]   enregistre (un seul par machine : le verrou UDP 127.0.0.1:8753)
use crate::{conf, term};
use std::io::Write;

fn machine() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into())
}

fn ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }

/// (12.12) depuis combien de temps personne n'a touché le clavier ni la souris (Windows ; ailleurs : inconnu)
pub fn inactif_ms() -> Option<u64> { sys::inactif_ms() }

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, POINT};
    use windows_sys::Win32::System::SystemInformation::{GetTickCount, GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::{GetSystemTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};

    /// (l'appli, le titre de la fenêtre) au premier plan
    pub fn premier_plan() -> (String, String) {
        unsafe {
            let h = GetForegroundWindow();
            if h.is_null() { return (String::new(), String::new()); }
            let mut b = [0u16; 512];
            let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32).max(0) as usize;
            let titre = String::from_utf16_lossy(&b[..n]);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            let mut appli = String::new();
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !p.is_null() {
                let mut c = [0u16; 1024];
                let mut l = c.len() as u32;
                if QueryFullProcessImageNameW(p, 0, c.as_mut_ptr(), &mut l) != 0 {
                    let chemin = String::from_utf16_lossy(&c[..l as usize]);
                    appli = chemin.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                }
                CloseHandle(p);
            }
            (appli, titre)
        }
    }
    pub fn souris() -> Option<[i32; 2]> { unsafe { let mut p = POINT { x: 0, y: 0 }; (GetCursorPos(&mut p) != 0).then_some([p.x, p.y]) } }
    pub fn inactif_ms() -> Option<u64> {
        unsafe {
            let mut l = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            (GetLastInputInfo(&mut l) != 0).then(|| GetTickCount().wrapping_sub(l.dwTime) as u64)
        }
    }
    fn ft(f: &FILETIME) -> u64 { ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64 }
    /// (occupé, total) en centaines de ns depuis le démarrage
    pub fn temps_cpu() -> Option<(u64, u64)> {
        unsafe {
            let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
            let (mut i, mut k, mut u) = (z, z, z);
            if GetSystemTimes(&mut i, &mut k, &mut u) == 0 { return None; }
            let total = ft(&k) + ft(&u);
            Some((total - ft(&i), total))
        }
    }
    pub fn ram_mo() -> Option<[u64; 2]> {
        unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            (GlobalMemoryStatusEx(&mut m) != 0).then(|| [(m.ullTotalPhys - m.ullAvailPhys) / 1_048_576, m.ullTotalPhys / 1_048_576])
        }
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn premier_plan() -> (String, String) { (String::new(), String::new()) }
    pub fn souris() -> Option<[i32; 2]> { None }
    pub fn inactif_ms() -> Option<u64> { None }
    pub fn temps_cpu() -> Option<(u64, u64)> {
        let t = std::fs::read_to_string("/proc/stat").ok()?;
        let v: Vec<u64> = t.lines().next()?.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
        let total: u64 = v.iter().sum();
        let repos = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
        Some((total - repos, total))
    }
    pub fn ram_mo() -> Option<[u64; 2]> {
        let t = std::fs::read_to_string("/proc/meminfo").ok()?;
        let val = |k: &str| t.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|x| x.parse::<u64>().ok());
        let (tot, dispo) = (val("MemTotal:")?, val("MemAvailable:")?);
        Some([(tot - dispo) / 1024, tot / 1024])
    }
}

pub fn lancer(args: &[String]) -> i32 {
    let toutes = args.iter().position(|a| a == "--toutes").and_then(|i| args.get(i + 1)).and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.05, 3600.0);
    let une_fois = args.iter().any(|a| a == "--une-fois");
    let Ok(_verrou) = std::net::UdpSocket::bind("127.0.0.1:8753") else { println!("  ◇ un tsoin d'ordion s'enregistre déjà sur cette machine"); return 0; };
    let dossier = conf::home().join("tsoins");
    let _ = std::fs::create_dir_all(&dossier);
    let m = machine();
    let t0 = conf::maintenant().replace([':', '-'], "").replace('T', "-");
    let f = dossier.join(format!("ordion-{}-{}.jsonl", m.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>(), t0.chars().take(15).collect::<String>()));
    let Ok(mut sortie) = std::fs::OpenOptions::new().create(true).append(true).open(&f) else { println!("  ✗ {}", f.display()); return 1; };
    if !une_fois { println!("  {} le tsoin de l'ordion « {m} » : {} (toutes les {toutes} s ; Ctrl+C pour arrêter)", term::vert("⧗"), f.display()); }
    let mut avant = sys::temps_cpu();
    let mut lignes = 0u64;
    loop {
        std::thread::sleep(std::time::Duration::from_secs_f32(if une_fois { 0.25 } else { toutes }));
        // en mode chill, rien ne tourne (le mode est relu à chaque tour)
        if !une_fois && crate::modes::niveau_de(&conf::lire()) == "chill" { continue; }
        let (appli, fenetre) = sys::premier_plan();
        let maintenant = sys::temps_cpu();
        let cpu = match (avant, maintenant) { (Some((o0, t0)), Some((o1, t1))) if t1 > t0 => Some(((o1 - o0) as f64 * 100.0 / (t1 - t0) as f64 * 10.0).round() / 10.0), _ => None };
        avant = maintenant;
        let l = serde_json::json!({ "t": ms(), "machine": m, "appli": appli, "fenetre": fenetre, "souris": sys::souris(), "inactif_ms": sys::inactif_ms(), "cpu": cpu, "ram": sys::ram_mo() });
        if writeln!(sortie, "{l}").is_err() { return 1; }
        lignes += 1;
        if une_fois { println!("{l}"); return 0; }
        if lignes % 600 == 0 { let _ = sortie.flush(); }
    }
}
