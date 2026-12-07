//! LES PLANCHES DU TRIKION : ce que le codec ne sait pas dessiner (le lecteur, le nœud papillon courbé, les spirales carrées, les
//! bandeaux en trapèzes…), pris tel quel dans son fichier Figma « trikion » : ses vecteurs, exportés en SVG, mis en polylignes et
//! normalisés dans 0 0 100 100 (`trikion/planches.txt`, généré par `trikion/outils/planches.py` ; le catalogue : `docs/glyphes/trikion`
//! du labo).
//!
//! Le codec ne les voit jamais : c'est le cadre (le rice) qui les pose, par leur nom (`@lecteur`, `@papillon`, `@spirale-carree`…).
//! Chaque planche a son ratio (largeur / hauteur) ; ses traits vont de 0 à 100 sur chaque axe. Une touche (`T`) est une case qui répond
//! au clavier (les cinq touches du lecteur).
//!
//! La lecture du texte ne passe par aucun flottant écrit en décimal : chaque nombre est un entier de dixièmes (dix-millièmes pour le
//! ratio), divisé ensuite ; le natif et le wasm lisent donc les mêmes bits.

use std::sync::OnceLock;

/// Le texte des planches, embarqué (le natif et le wasm du terminal).
pub const TEXTE: &str = include_str!("../trikion/planches.txt");

/// D'autres noms pour une même planche.
pub const ALIAS: [(&str, &str); 3] = [("spirale-carree", "zinzin-1"), ("tsoin-de-zinzin", "zinzin-1"), ("trikion", "xer-1")];

#[derive(Clone, Debug, PartialEq)]
pub struct TraitPlanche {
    pub pts: Vec<[f64; 2]>,
    pub ferme: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Planche {
    pub nom: String,
    /// Largeur / hauteur, dans le Figma.
    pub ratio: f64,
    pub traits: Vec<TraitPlanche>,
    /// Les touches : (nom, [x0, y0, x1, y1]) dans 0..100.
    pub touches: Vec<(String, [f64; 4])>,
}

/// Un nombre décimal court (« 12.5 », « -3 », « 1.1064 ») : un entier, puis divisé par 10^k.
fn nombre(s: &str) -> Option<f64> {
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let (e, f) = s.split_once('.').unwrap_or((s, ""));
    if e.is_empty() && f.is_empty() {
        return None;
    }
    let mut v: i64 = 0;
    for c in e.bytes().chain(f.bytes()) {
        if !c.is_ascii_digit() {
            return None;
        }
        v = v.checked_mul(10)?.checked_add((c - b'0') as i64)?;
    }
    let mut d = 1.0;
    for _ in 0..f.len() {
        d *= 10.0;
    }
    let x = v as f64 / d;
    Some(if neg { -x } else { x })
}

fn point(s: &str) -> Option<[f64; 2]> {
    let (a, b) = s.split_once(',')?;
    Some([nombre(a)?, nombre(b)?])
}

/// Lit le texte des planches (une erreur : la ligne fautive est sautée, jamais de panique).
pub fn lire(texte: &str) -> Vec<Planche> {
    let mut v: Vec<Planche> = Vec::new();
    for l in texte.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(r) = l.strip_prefix('@') {
            let mut m = r.split_whitespace();
            let (Some(nom), Some(ratio)) = (m.next(), m.next().and_then(nombre)) else { continue };
            v.push(Planche { nom: nom.to_string(), ratio: if ratio > 0.0 { ratio } else { 1.0 }, traits: Vec::new(), touches: Vec::new() });
            continue;
        }
        let Some(p) = v.last_mut() else { continue };
        let (tete, reste) = l.split_at(1);
        match tete {
            "F" | "L" => {
                let pts: Option<Vec<[f64; 2]>> = reste.split_whitespace().map(point).collect();
                if let Some(pts) = pts.filter(|p| p.len() >= 2) {
                    p.traits.push(TraitPlanche { pts, ferme: tete == "F" });
                }
            }
            "T" => {
                let mut m = reste.split_whitespace();
                if let (Some(nom), Some(r)) = (m.next(), m.next()) {
                    let n: Option<Vec<f64>> = r.split(',').map(nombre).collect();
                    if let Some(n) = n.filter(|n| n.len() == 4) {
                        p.touches.push((nom.to_string(), [n[0], n[1], n[2], n[3]]));
                    }
                }
            }
            _ => {}
        }
    }
    v
}

/// Toutes les planches livrées, lues une fois.
pub fn toutes() -> &'static [Planche] {
    static P: OnceLock<Vec<Planche>> = OnceLock::new();
    P.get_or_init(|| lire(TEXTE))
}

/// Une planche par son nom (ou un alias).
pub fn planche(nom: &str) -> Option<&'static Planche> {
    let nom = ALIAS.iter().find(|(a, _)| *a == nom).map(|(_, n)| *n).unwrap_or(nom);
    toutes().iter().find(|p| p.nom == nom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_planches_se_lisent() {
        let t = toutes();
        assert!(t.len() >= 65, "{} planches", t.len());
        for p in t {
            assert!(!p.traits.is_empty(), "{} n'a pas de trait", p.nom);
            assert!(p.ratio > 0.1 && p.ratio < 20.0, "{} : ratio {}", p.nom, p.ratio);
            for tr in &p.traits {
                for q in &tr.pts {
                    assert!((-0.01..=100.01).contains(&q[0]) && (-0.01..=100.01).contains(&q[1]), "{} : {q:?}", p.nom);
                }
            }
        }
        let l = planche("lecteur").unwrap();
        let noms: Vec<&str> = l.touches.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(noms, ["precedent", "recule", "pause", "avance", "suivant"]);
        assert!(planche("spirale-carree").is_some() && planche("papillon").is_some() && planche("rien").is_none());
        assert_eq!(nombre("12.5"), Some(12.5));
        assert_eq!(nombre("-0.3"), Some(-0.3));
        assert_eq!(nombre("1.1064"), Some(1.1064));
        assert_eq!(nombre("x"), None);
    }
}
