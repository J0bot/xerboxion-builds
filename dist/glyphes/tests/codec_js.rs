//! Le codec Rust contre le codec JavaScript du labo, au bit près.
//!
//! Le test lance `node tests/genere.mjs <_glyph_codec.blade.php>` : le `<script>` du bion tourne dans node sur ~1000 specs (chaque
//! primitive de 0 à 8 anneaux, les kions de 0 à 9 koins, des contenus mêlés, les 500 premiers kions de `enumerate()`, 400 arbres au
//! hasard à graine fixe, des cas limites) et ~1000 notations (dont toutes les erreurs de lecture). Pour chaque spec :
//!   - le SVG de `encode` (les coordonnées au centième, comme le labo les écrit) doit être le même au caractère près ;
//!   - le SVG « plein » (le même codec, `fmt(v) = String(v)`) donne chaque coordonnée en entier : chacune doit être identique AU BIT
//!     PRÈS (la demande était 1e-6 ; sin et cos sont ceux de V8, src/fdlibm.rs) ;
//!   - `normalize` et `write` doivent donner le même texte, et les mêmes erreurs.
//! Pour chaque notation : `parse` (l'arbre), `write(parse(x))`, ou le même message d'erreur.
//!
//! Le codec : `$GLYPHES_CODEC_JS`, sinon `~/labo/my_website2/resources/views/partials/_glyph_codec.blade.php`. Sans node ou sans le
//! labo (la CI), le test lit `tests/codec-js.json` (la même série, en empreintes FNV-1a, généré par `genere.mjs --fixture`).

use std::path::PathBuf;
use std::process::Command;

use glyphes::json::{self, Json};
use glyphes::{parse, svg, write, Glyphe, Precision};

fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Les morceaux d'un SVG : le texte entre les nombres, et les nombres.
fn morceaux(s: &str) -> (Vec<String>, Vec<f64>) {
    let b = s.as_bytes();
    let (mut textes, mut nombres) = (vec![String::new()], Vec::new());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let debut_nombre = c.is_ascii_digit() || (c == b'-' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()));
        if debut_nombre {
            let d = i;
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i < b.len() && b[i] == b'.' {
                i += 1;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i + 1 < b.len() && b[i] == b'e' && (b[i + 1] == b'-' || b[i + 1] == b'+' || b[i + 1].is_ascii_digit()) {
                i += 2;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            nombres.push(s[d..i].parse::<f64>().unwrap());
            textes.push(String::new());
        } else {
            let ch = s[i..].chars().next().unwrap();
            textes.last_mut().unwrap().push(ch);
            i += ch.len_utf8();
        }
    }
    (textes, nombres)
}

fn source() -> (Json, &'static str) {
    let ici = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let codec = std::env::var_os("GLYPHES_CODEC_JS").map(PathBuf::from).or_else(|| {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("labo/my_website2/resources/views/partials/_glyph_codec.blade.php"))
    });
    if let Some(c) = codec.filter(|c| c.is_file()) {
        let sortie = Command::new("node").arg(ici.join("tests/genere.mjs")).arg(&c).output();
        if let Ok(o) = sortie {
            if o.status.success() {
                let t = String::from_utf8(o.stdout).expect("utf8");
                return (json::lire(&t).expect("le JSON de genere.mjs"), "node, en direct depuis le bion");
            }
            eprintln!("genere.mjs a échoué : {}", String::from_utf8_lossy(&o.stderr));
        }
    }
    let t = std::fs::read_to_string(ici.join("tests/codec-js.json")).expect("tests/codec-js.json");
    (json::lire(&t).expect("tests/codec-js.json"), "tests/codec-js.json (empreintes)")
}

#[test]
fn le_codec_rust_est_le_codec_javascript_au_bit_pres() {
    let (j, d_ou) = source();
    let s = |e: &Json, k: &str| e.get(k).and_then(|v| v.as_str()).map(|v| v.to_string());
    let mut fautes: Vec<String> = Vec::new();
    let (mut n_specs, mut n_svg, mut n_coord, mut n_bit, mut ecart_max, mut n_plein) = (0, 0, 0usize, 0usize, 0.0f64, 0);
    for e in j.get("specs").and_then(|v| v.as_arr()).expect("specs") {
        n_specs += 1;
        let texte = s(e, "spec").unwrap();
        let g = Glyphe::depuis_texte_json(&texte).unwrap_or_else(|x| panic!("{texte} : {x}"));
        if let Some(w) = s(e, "write") {
            if write(&g) != w {
                fautes.push(format!("write {texte} : rust {:?} js {w:?}", write(&g)));
            }
        }
        let r = match (g.normalize(), s(e, "err")) {
            (Err(x), Some(y)) => {
                if x != y {
                    fautes.push(format!("erreur {texte} : rust {x:?} js {y:?}"));
                }
                continue;
            }
            (Ok(r), None) => r,
            (a, b) => {
                fautes.push(format!("{texte} : rust {:?} js {b:?}", a.err()));
                continue;
            }
        };
        let norm = r.json();
        match (s(e, "norm"), s(e, "norm_fnv")) {
            (Some(n), _) if n != norm => fautes.push(format!("normalize {texte} :\n rust {norm}\n js   {n}")),
            (None, Some(h)) if h != fnv(&norm) => fautes.push(format!("normalize {texte} : empreinte différente ({norm})")),
            _ => {}
        }
        let a = svg(&r, 100.0, Precision::Arrondi);
        match (s(e, "svg"), s(e, "svg_fnv")) {
            (Some(x), _) if x != a => fautes.push(format!("svg {texte} :\n rust {a}\n js   {x}")),
            (None, Some(h)) if h != fnv(&a) => fautes.push(format!("svg {texte} : empreinte différente")),
            _ => n_svg += 1,
        }
        let p = svg(&r, 100.0, Precision::Plein);
        if let Some(h) = s(e, "plein_fnv") {
            if h != fnv(&p) {
                fautes.push(format!("svg plein {texte} : empreinte différente (une coordonnée n'est pas au bit près)"));
            }
        }
        if let Some(x) = s(e, "plein") {
            n_plein += 1;
            let (ta, na) = morceaux(&p);
            let (tb, nb) = morceaux(&x);
            if ta != tb || na.len() != nb.len() {
                fautes.push(format!("svg plein {texte} : pas la même structure\n rust {p}\n js   {x}"));
                continue;
            }
            for (u, v) in na.iter().zip(&nb) {
                n_coord += 1;
                let dx = (u - v).abs();
                ecart_max = ecart_max.max(dx);
                if u.to_bits() == v.to_bits() {
                    n_bit += 1;
                }
                // la demande : à 1e-6 près ; le portage tient mieux : chaque coordonnée au bit près (fdlibm compris)
                if u.to_bits() != v.to_bits() {
                    fautes.push(format!("coordonnée {texte} : rust {u:e} js {v:e} (écart {dx:e})"));
                }
            }
        }
    }
    let mut n_not = 0;
    for e in j.get("notations").and_then(|v| v.as_arr()).expect("notations") {
        n_not += 1;
        let n = s(e, "n").unwrap();
        match (parse(&n), s(e, "err")) {
            (Err(x), Some(y)) => {
                if x.message != y {
                    fautes.push(format!("parse {n:?} : rust {:?} js {y:?}", x.message));
                }
            }
            (Ok(t), None) => {
                let c = t.json();
                match (s(e, "parse"), s(e, "parse_fnv")) {
                    (Some(p), _) if p != c => fautes.push(format!("parse {n:?} :\n rust {c}\n js   {p}")),
                    (None, Some(h)) if h != fnv(&c) => fautes.push(format!("parse {n:?} : empreinte différente ({c})")),
                    _ => {}
                }
                if s(e, "write").as_deref() != Some(write(&t).as_str()) {
                    fautes.push(format!("write(parse({n:?})) : rust {:?} js {:?}", write(&t), s(e, "write")));
                }
            }
            (a, b) => fautes.push(format!("parse {n:?} : rust {:?} js {b:?}", a.err())),
        }
    }
    eprintln!(
        "codec JS ({d_ou}) : {n_specs} specs, {n_svg} SVG identiques au caractère près ; {n_plein} SVG pleins : {n_coord} coordonnées, \
         {n_bit} identiques au bit près, écart max {ecart_max:e} ; {n_not} notations"
    );
    if !fautes.is_empty() {
        let n = fautes.len();
        fautes.truncate(25);
        panic!("{n} différences avec le codec JavaScript :\n{}", fautes.join("\n"));
    }
    assert!(n_specs > 900 && n_not > 900, "la série est trop courte");
}

/// fdlibm (src/fdlibm.rs) contre `Math.sin` / `Math.cos` de node, bit à bit, sur 300 000 arguments (graine fixe) de 1e-9 à 2¹⁹·π/2,
/// et les angles exacts du codec. Sans node : rien à comparer, le test le dit et passe.
#[test]
fn sin_cos_de_v8_au_bit_pres() {
    let script = r#"
      let a = 20261205 | 0; const r = () => { a = a + 0x6D2B79F5 | 0; let t = Math.imul(a ^ a >>> 15, 1 | a); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
      const xs = [];
      for (let n = 3; n <= 40; n++) for (let i = 0; i < n; i++) xs.push((-90 + 180 / n + i * 360 / n) * Math.PI / 180);
      for (let a2 = 0; a2 < 3; a2++) xs.push((-90 + a2 * 120) * Math.PI / 180);
      for (let k = 0; k < 300000; k++) { const e = -9 + r() * 15.2; xs.push((r() < 0.5 ? -1 : 1) * Math.pow(10, e)); }
      for (let k = 1; k < 64; k++) { xs.push(k * Math.PI / 4); xs.push(-k * Math.PI / 2); }
      const b = new Float64Array(3), u = new BigUint64Array(b.buffer); const out = [];
      for (const x of xs) { b[0] = x; b[1] = Math.sin(x); b[2] = Math.cos(x); out.push(u[0].toString(16) + ' ' + u[1].toString(16) + ' ' + u[2].toString(16)); }
      process.stdout.write(out.join('\n'));
    "#;
    let Ok(o) = Command::new("node").arg("-e").arg(script).output() else {
        eprintln!("pas de node : sin/cos non comparés à V8");
        return;
    };
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let t = String::from_utf8(o.stdout).unwrap();
    let (mut n, mut fautes) = (0, Vec::new());
    for l in t.lines() {
        let v: Vec<u64> = l.split(' ').map(|h| u64::from_str_radix(h, 16).unwrap()).collect();
        let x = f64::from_bits(v[0]);
        n += 1;
        let (s, c) = (glyphes::fdlibm::sin(x), glyphes::fdlibm::cos(x));
        if s.to_bits() != v[1] || c.to_bits() != v[2] {
            fautes.push(format!("x = {x:e} : sin rust {s:e} v8 {:e} ; cos rust {c:e} v8 {:e}", f64::from_bits(v[1]), f64::from_bits(v[2])));
        }
    }
    eprintln!("sin/cos : {n} arguments, {} différents de V8", fautes.len());
    fautes.truncate(10);
    assert!(fautes.is_empty(), "{}", fautes.join("\n"));
}
