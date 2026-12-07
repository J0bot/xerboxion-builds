//! S'arrêter en disant pourquoi (en JSON avec --json : une ligne { ok: false, erreur }).

use crate::term;
use std::sync::atomic::{AtomicBool, Ordering};

pub static JSON: AtomicBool = AtomicBool::new(false);

pub fn stop(msg: &str) -> ! {
    if JSON.load(Ordering::Relaxed) {
        println!("{}", serde_json::json!({ "ok": false, "erreur": msg }));
    } else {
        eprintln!("{} {msg}", term::rouge(term::sym("✗", "x")));
    }
    std::process::exit(1)
}
