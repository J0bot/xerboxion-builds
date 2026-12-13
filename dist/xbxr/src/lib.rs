//! xbxr, la partie sans Bevy : le monde procédural selon le boson de Higgs (`univers`) et ses morceaux de 32 × 32 × 32 blocs (`morceau`).
//! Testable seule : `cargo test --lib --no-default-features`.
pub mod morceau;
pub mod univers;
pub mod solidcraft;   // (10.12) l'export SolidCraft (.sc) de ce qu'on modélise avec les mains
