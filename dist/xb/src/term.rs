//! Ce que le terminal sait faire : l'UTF-8, le braille (les traits fins des glyphes), les couleurs.
//! Sans dépendance : les variables d'environnement, `IsTerminal` de std.
//!   XB_ASCII=1 (ou --ascii)  tout en ASCII (le QR en ##, les glyphes en traits ASCII)
//!   NO_COLOR                 sans couleurs
//!   TERM=linux               la console texte de Linux : les demi-blocs oui, le braille non

use std::io::IsTerminal;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Term {
    pub utf8: bool,
    pub braille: bool,
    pub couleur: bool,
    pub vraies_couleurs: bool,
}

static TERM: OnceLock<Term> = OnceLock::new();
static ASCII_FORCE: OnceLock<bool> = OnceLock::new();

/// À appeler une fois, avant tout affichage, si `--ascii` est passé.
pub fn forcer_ascii(oui: bool) {
    let _ = ASCII_FORCE.set(oui);
}

fn locale_utf8() -> Option<bool> {
    for v in ["LC_ALL", "LC_CTYPE", "LANG"] {
        if let Ok(s) = std::env::var(v) {
            if !s.is_empty() {
                let s = s.to_lowercase();
                return Some(s.contains("utf-8") || s.contains("utf8"));
            }
        }
    }
    None
}

pub fn detecter() -> Term {
    let force = *ASCII_FORCE.get().unwrap_or(&false) || std::env::var("XB_ASCII").map(|v| !v.is_empty() && v != "0").unwrap_or(false);
    let term = std::env::var("TERM").unwrap_or_default();
    // Windows : la console reçoit de l'UTF-16 (WriteConsoleW) ; ailleurs, la locale dit, et sans locale on suppose l'UTF-8 (macOS, a-Shell)
    let utf8 = !force && (cfg!(windows) || locale_utf8().unwrap_or(true)) && term != "dumb";
    let braille = utf8 && term != "linux";
    let couleur = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() && term != "dumb";
    let ct = std::env::var("COLORTERM").unwrap_or_default().to_lowercase();
    let vraies_couleurs = couleur && (cfg!(windows) || ct.contains("truecolor") || ct.contains("24bit"));
    Term { utf8, braille, couleur, vraies_couleurs }
}

pub fn t() -> Term {
    *TERM.get_or_init(detecter)
}

pub fn interactif() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// Un écran pour ouvrir le navigateur (pas en ssh sans affichage).
pub fn ecran() -> bool {
    cfg!(windows) || cfg!(target_os = "macos") || std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() || wsl()
}

pub fn wsl() -> bool {
    cfg!(target_os = "linux") && std::fs::read_to_string("/proc/version").map(|s| s.to_lowercase().contains("microsoft")).unwrap_or(false)
}

pub fn colonnes() -> usize {
    std::env::var("COLUMNS").ok().and_then(|s| s.parse().ok()).filter(|&n: &usize| n >= 20).unwrap_or(80)
}

fn teinte(code: &str, s: &str) -> String {
    if t().couleur { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() }
}
pub fn vert(s: &str) -> String { teinte("32", s) }
pub fn rouge(s: &str) -> String { teinte("31", s) }
pub fn gras(s: &str) -> String { teinte("1", s) }
pub fn jaune(s: &str) -> String { teinte("33", s) }
pub fn cyan(s: &str) -> String { teinte("36", s) }
pub fn pale(s: &str) -> String { teinte("2", s) }

/// Un caractère du projet, ou son repli ASCII.
pub fn sym(unicode: &'static str, ascii: &'static str) -> &'static str {
    if t().utf8 { unicode } else { ascii }
}

/// Une couleur RGB (24 bits) ou sa plus proche des 256 ; sans couleur : le texte tel quel.
pub fn rgb(r: u8, g: u8, b: u8, s: &str) -> String {
    let tt = t();
    if !tt.couleur || s.trim().is_empty() {
        return s.to_string();
    }
    if tt.vraies_couleurs {
        format!("\x1b[38;2;{r};{g};{b}m{s}\x1b[0m")
    } else {
        let q = |x: u8| ((x as f64) / 51.0).round() as u32;
        format!("\x1b[38;5;{}m{s}\x1b[0m", 16 + 36 * q(r) + 6 * q(g) + q(b))
    }
}

/// (07.12, RS-7 : « c'est trop statique : une barre de chargement, ou une petite animation de ce qui se passe ») : une attente animée
/// sur stderr (◐◓◑◒ + le message, mis à jour) ; elle s'efface quand on la lâche.
pub struct Attente {
    msg: std::sync::Arc<std::sync::Mutex<String>>,
    fin: std::sync::Arc<std::sync::atomic::AtomicBool>,
    fil: Option<std::thread::JoinHandle<()>>,
}

impl Attente {
    pub fn new(m: &str) -> Attente {
        use std::io::Write;
        let msg = std::sync::Arc::new(std::sync::Mutex::new(m.to_string()));
        let fin = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (m2, f2) = (msg.clone(), fin.clone());
        let fil = std::thread::spawn(move || {
            let tours = ["◐", "◓", "◑", "◒"];
            let mut i = 0;
            // (07.12, RS-7) : l'animation n'apparaît que si ça dure plus d'1 seconde
            for _ in 0..10 {
                if f2.load(std::sync::atomic::Ordering::Relaxed) { return; }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            while !f2.load(std::sync::atomic::Ordering::Relaxed) {
                let t = m2.lock().map(|s| s.clone()).unwrap_or_default();
                let mut e = std::io::stderr();
                let _ = write!(e, "\r  {} {}\x1b[K", cyan(tours[i % 4]), pale(&t));
                let _ = e.flush();
                i += 1;
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            let mut e = std::io::stderr();
            let _ = write!(e, "\r\x1b[K");
            let _ = e.flush();
        });
        Attente { msg, fin, fil: Some(fil) }
    }

    pub fn dire(&self, m: &str) {
        if let Ok(mut s) = self.msg.lock() {
            *s = m.to_string();
        }
    }
}

impl Drop for Attente {
    fn drop(&mut self) {
        self.fin.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}

/// Une question au terminal, avec sa réponse par défaut (hors terminal : la réponse par défaut, sans attendre).
pub fn demander(question: &str, defaut: &str) -> String {
    use std::io::Write;
    if !interactif() {
        return defaut.to_string();
    }
    print!("  {} {} {} ", cyan("?"), question, pale(&format!("[{defaut}]")));
    let _ = std::io::stdout().flush();
    let mut l = String::new();
    if std::io::stdin().read_line(&mut l).is_err() {
        return defaut.to_string();
    }
    let l = l.trim();
    if l.is_empty() { defaut.to_string() } else { l.to_string() }
}
