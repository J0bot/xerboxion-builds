//! ᛒ xb bluetooth (11.12.2026). RS-7 : « j'ai 2 basses Bluetooth ; il faut mélanger ça avec Ultimate Bluetooth ; le son de mon ordinateur et
//! de mes 2 basses en même temps, le son partout, en 3D ; et quand je fais des commandes, ça me répond sur une des basses : la musique
//! partout, mais une des basses baisse de son et m'annonce le truc ». Le moteur : Ultimate Bluetooth (le dépôt ultimate-bluetooth, en Rust :
//! la capture du son de Windows par WASAPI loopback, le même son vers plusieurs enceintes, un retard et un volume par enceinte, la
//! calibration au micro), son programme ub-audio tenu à jour par xb.
//!   xb bluetooth                                 les sorties (les enceintes appairées dans Windows y apparaissent)
//!   xb bluetooth partout --devices "Realtek,JBL,Sony" [--delays "Realtek=200"] [--annonces Sony]
//!                                                le son de Windows sur toutes ; les annonces sur une seule (la musique y baisse)
//!   xb bluetooth calibrer --devices "…" [--mic …]  le retard de chaque enceinte, mesuré au micro
//!   xb bluetooth dire "j'ouvre mappion" [--sur Sony]
//!   xb bluetooth <commande de ub-audio> …         (devices, play, multi, calibrate, autocalibrate, mics, loopback)
pub fn lancer(args: &[String]) -> i32 {
    let exe = if cfg!(windows) { "ub-audio.exe" } else { "ub-audio" };
    let Some(prog) = crate::voix::outil("bluetooth", exe) else { return 1 };
    let mut a: Vec<String> = args.to_vec();
    match a.first().map(String::as_str) {
        None | Some("liste") | Some("sorties") => a = vec!["devices".into()],
        Some("partout") | Some("surround") => a[0] = "loopback".into(),
        Some("calibrer") => a[0] = "autocalibrate".into(),
        _ => {}
    }
    match std::process::Command::new(prog).args(&a).status() { Ok(s) => s.code().unwrap_or(0), Err(e) => { println!("  ✗ {e}"); 1 } }
}
