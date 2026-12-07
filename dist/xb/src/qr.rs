//! ▦ Le QR dans le terminal. L'encodeur : qrcodegen (Nayuki, licence MIT), le même que xb.mjs (porté là-bas en JS) et dist/xer-natif.
//! Deux modules par caractère en hauteur (les demi-blocs ▀ ▄ █), 4 modules de zone calme ; les modules clairs en blanc sur fond
//! noir (comme xb.mjs : un terminal sombre se scanne). Repli ASCII (XB_ASCII, --ascii, une locale sans UTF-8) : un module = « ## »
//! ou deux espaces, une ligne par module.

use qrcodegen::{QrCode, QrCodeEcc};

pub struct Qr {
    pub n: usize,
    pub version: u8,
    pub ecc: char,
    noir: Vec<bool>,
}

impl Qr {
    pub fn noir(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.n && (y as usize) < self.n && self.noir[y as usize * self.n + x as usize]
    }
}

pub fn faire(texte: &str) -> Option<Qr> {
    /* le mode octets toujours (comme xb.mjs), la correction montée tant que la version ne change pas */
    let q = QrCode::encode_binary(texte.as_bytes(), QrCodeEcc::Low).ok()?;
    let n = q.size() as usize;
    let mut noir = vec![false; n * n];
    for y in 0..n {
        for x in 0..n {
            noir[y * n + x] = q.get_module(x as i32, y as i32);
        }
    }
    let ecc = match q.error_correction_level() {
        QrCodeEcc::Low => 'L',
        QrCodeEcc::Medium => 'M',
        QrCodeEcc::Quartile => 'Q',
        QrCodeEcc::High => 'H',
    };
    Some(Qr { n, version: q.version().value(), ecc, noir })
}

/// En demi-blocs (sans couleur : le texte nu, les clairs en █).
pub fn lignes_blocs(q: &Qr, marge: i32) -> Vec<String> {
    let n = q.n as i32;
    let clair = |x: i32, y: i32| !q.noir(x, y);
    let mut l = vec![];
    let mut y = -marge;
    while y < n + marge {
        let mut s = String::new();
        for x in -marge..n + marge {
            let a = clair(x, y);
            let b = if y + 1 < n + marge { clair(x, y + 1) } else { true };
            s.push(match (a, b) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                _ => ' ',
            });
        }
        l.push(s);
        y += 2;
    }
    l
}

pub fn lignes_ascii(q: &Qr, marge: i32) -> Vec<String> {
    let n = q.n as i32;
    (-marge..n + marge)
        .map(|y| (-marge..n + marge).map(|x| if q.noir(x, y) { "  " } else { "##" }).collect())
        .collect()
}

/// Les lignes à afficher, selon le terminal.
pub fn lignes(q: &Qr) -> Vec<String> {
    let t = crate::term::t();
    if !t.utf8 {
        return lignes_ascii(q, 4);
    }
    let l = lignes_blocs(q, 4);
    if t.couleur { l.into_iter().map(|s| format!("\x1b[97;40m{s}\x1b[0m")).collect() } else { l }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_lien_du_qr_tient_en_petite_version() {
        let q = faire("https://labo.j0bot.ch/px/miroir/ok?code=ABCD-EFGH").unwrap();
        assert!(q.version <= 4, "version {}", q.version);
        assert_eq!(q.n, 17 + 4 * q.version as usize);
        // les trois repères : leurs coins sont noirs, le quatrième coin non
        assert!(q.noir(0, 0) && q.noir(q.n as i32 - 1, 0) && q.noir(0, q.n as i32 - 1));
        assert!(!q.noir(q.n as i32 - 8, q.n as i32 - 8) || q.version > 1);
    }

    #[test]
    fn blocs_et_ascii_ont_la_bonne_taille() {
        let q = faire("xerboxion").unwrap();
        let w = q.n + 8;
        let b = lignes_blocs(&q, 4);
        assert_eq!(b.len(), w.div_ceil(2));
        assert!(b.iter().all(|l| l.chars().count() == w));
        let a = lignes_ascii(&q, 4);
        assert_eq!(a.len(), w);
        assert!(a.iter().all(|l| l.is_ascii() && l.len() == 2 * w));
    }

    #[test]
    fn la_meme_version_que_xb_js() {
        // tests/donnees/qr-js.txt : « xb qr <texte> » de xb.mjs 1.85.0 (NO_COLOR), les lignes du QR seules. Le masque choisi peut
        // différer (les deux se décodent : vérifié avec zxing-cpp le 06.12) ; la version, la taille et la zone calme sont les mêmes.
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/qr-js.txt");
        let t = std::fs::read_to_string(d).unwrap();
        let mut it = t.lines();
        let texte = it.next().unwrap();
        let attendu: Vec<String> = it.map(|l| l.to_string()).collect();
        let r = lignes_blocs(&faire(texte).unwrap(), 4);
        assert_eq!(r.len(), attendu.len());
        assert_eq!(r[0].chars().count(), attendu[0].chars().count());
        assert_eq!(r[0], attendu[0]);
        assert_eq!(r[r.len() - 1], attendu[attendu.len() - 1]);
    }
}
