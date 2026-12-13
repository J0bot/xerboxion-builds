//! (dev) un .sc d'essai : xbxr::solidcraft, sans Bevy. cargo run --no-default-features --bin sc_essai -- sortie.sc
fn main() {
    let f = std::env::args().nth(1).unwrap_or_else(|| "essai.sc".into());
    let c = [xbxr::solidcraft::Cube { centre: [0.0, 0.0, 8.0], cote: 16.0 }, xbxr::solidcraft::Cube { centre: [32.0, 0.0, 24.0], cote: 48.0 }, xbxr::solidcraft::Cube { centre: [0.0, 40.0, 8.0], cote: 16.0 }];
    std::fs::write(&f, xbxr::solidcraft::fichier_sc("essai-mains", &c)).unwrap();
    println!("{f}");
}
