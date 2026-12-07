//! # glyphes : le codec des glyphes de RS-7, en Rust
//!
//! Le portage, au bit près, du codec JavaScript du labo (`window.jOSGlyphCodec`, `resources/views/partials/_glyph_codec.blade.php`) :
//! un arbre `{ g, d, n, c, l, i }` est la source ; la notation texte (`k3[o2]`) et les contours (le SVG du viewBox `0 0 100 100`)
//! en sont deux vues. Sans dépendance, sans aléatoire (le codec n'en a pas : `seed` est gardé, jamais lu).
//!
//! - [`parse`] / [`write`] : la notation ⟷ l'arbre ([`Glyphe`], tel qu'écrit) ;
//! - [`Glyphe::normalize`] : l'arbre borné ([`Noeud`]) ;
//! - [`contours`] : les traits (polygones, carrés, cercles, étiquettes) avec leur anneau et leur profondeur ; [`svg`] les écrit comme
//!   `encode` ;
//! - [`cadre`] : le cadre xer-2 (le xer du labo) lu dans une notation de glyphes, mis à la taille d'une fenêtre (le rice) ;
//! - [`planches`] : ce que le codec ne dessine pas, pris tel quel dans son Figma (le trikion), que le cadre pose par `@nom`.
//!
//! La preuve : `tests/codec_js.rs` fait tourner le codec JavaScript (node, extrait du bion) sur des centaines de specs et compare
//! chaque SVG au caractère près et chaque coordonnée au bit près.
//!
//! Pas porté (pas demandé par le xer) : `collapse`, `shapesFrom`, `enumerate`, et `wHub` (jamais appelé par le codec).

pub mod arbre;
pub mod cadre;
pub mod fdlibm;
pub mod js;
pub mod json;
pub mod notation;
pub mod planches;
pub mod trace;

pub use arbre::{Forme, Glyphe, Noeud};
pub use notation::{parse, write, ErreurNotation};
pub use trace::{contours, svg, Dessin, Precision, Trait};

/// `encode(spec)` depuis la notation : lire, normaliser, écrire le SVG comme le codec.
pub fn encode_notation(n: &str, taille: f64) -> Result<String, String> {
    let g = parse(n).map_err(|e| e.message)?;
    let r = g.normalize()?;
    Ok(svg(&r, taille, Precision::Arrondi))
}
