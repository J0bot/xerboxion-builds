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
