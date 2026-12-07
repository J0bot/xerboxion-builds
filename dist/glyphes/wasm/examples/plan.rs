//! Le même protocole que le wasm, en natif : une ligne par cas sur l'entrée (`w h focus curseur ouvert bonus [actif]`, curseur `-` = aucun),
//! le plan JSON en sortie. `verifier.mjs` compare chaque plan avec celui du wasm : une seule géométrie.
use std::io::{BufRead, Write};

fn main() {
    let rice = std::env::args().nth(1).map(|f| std::fs::read_to_string(f).expect("le rice"));
    let ecrire = |t: &[u8]| {
        let p = glyphes_wasm::tampon(t.len() as u32);
        unsafe { std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len()) };
    };
    match &rice {
        Some(t) => {
            ecrire(t.as_bytes());
            glyphes_wasm::cadre_lire(t.len() as u32);
        }
        None => {
            glyphes_wasm::cadre_defaut();
        }
    }
    let out = std::io::stdout();
    let mut out = out.lock();
    for l in std::io::stdin().lock().lines() {
        let l = l.unwrap();
        let m: Vec<&str> = l.split_whitespace().collect();
        if m.len() < 6 {
            continue;
        }
        let actif = m.get(6).copied().unwrap_or("");
        ecrire(actif.as_bytes());
        let curseur = if m[3] == "-" { f64::NAN } else { m[3].parse().unwrap() };
        let n = glyphes_wasm::disposer(m[0].parse().unwrap(), m[1].parse().unwrap(), m[2].parse().unwrap(), actif.len() as u32, curseur, m[4].parse().unwrap(), m[5].parse().unwrap());
        let s = unsafe { std::slice::from_raw_parts(glyphes_wasm::sortie(), n as usize) };
        out.write_all(s).unwrap();
        out.write_all(b"\n").unwrap();
    }
}
