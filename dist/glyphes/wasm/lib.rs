//! glyphes-wasm : le cadre xer-2 (le crate `glyphes`, son codec porté au bit près) pour le terminal. `xb xer2` (Node pur, sans
//! paquet) charge ce wasm avec `WebAssembly.instantiate` et lit sa mémoire : la même géométrie que la fenêtre native, pas une copie.
//!
//! Sans wasm-bindgen. Le protocole, des fonctions `extern "C"` :
//! - `tampon(n)` : un tampon d'entrée de `n` octets, son adresse (node y écrit de l'UTF-8) ;
//! - `cadre_lire(n)` : le rice (les `n` premiers octets du tampon) ; 1 = lu (il remplace le cadre), 0 = refusé (le cadre d'avant reste) ;
//! - `cadre_defaut()` : xer-2 livré ; `cadre_xer2()` : son texte, dans la sortie ;
//! - `cadre_livre(n)` : un cadre livré par son nom (les `n` premiers octets du tampon : `telephone-1`, `telephone-2`…), comme `cadre_lire` ;
//!   `cadre_texte(n)` : son texte, dans la sortie (0 : inconnu) ;
//! - `disposer(w, h, focus, actif_n, curseur, ouvert, bonus)` : `cadre::disposer` ; `actif` = les `actif_n` premiers octets du tampon
//!   (0 : aucun), `focus` -1 aucun, 0 haut, 1 bas, 2 gauche, 3 droite, 4 centre ; `curseur` NaN : aucun ; `bonus` < 0 : selon la taille ;
//! - `sortie()` et `sortie_len()` : la réponse (du JSON, ou le texte de xer-2).
//!
//! Le plan en JSON compact : `{"bonus":b,"l":[[zone,ferme,eclat‰,x,y,x,y,…],…],"p":[[nom,zone,x0,y0,x1,y1,dx0,dy0,dx1,dy1,forme],…]}`,
//! les zones 0 haut, 1 bas, 2 gauche, 3 droite, 4 centre, 5 à 8 les coins ; les coordonnées au dixième de point.

use std::cell::RefCell;

use glyphes::cadre::{self, Cadre, Etat, Zone, R};

struct Memoire {
    entree: Vec<u8>,
    sortie: Vec<u8>,
    cadre: Option<Cadre>,
}

thread_local! {
    static M: RefCell<Memoire> = const { RefCell::new(Memoire { entree: Vec::new(), sortie: Vec::new(), cadre: None }) };
}

fn zone_code(z: Zone) -> u32 {
    match z {
        Zone::Haut => 0,
        Zone::Bas => 1,
        Zone::Gauche => 2,
        Zone::Droite => 3,
        Zone::Centre => 4,
        Zone::Coin(k) => 5 + k.min(3) as u32,
    }
}

fn zone_de(c: i32) -> Option<Zone> {
    Some(match c {
        0 => Zone::Haut,
        1 => Zone::Bas,
        2 => Zone::Gauche,
        3 => Zone::Droite,
        4 => Zone::Centre,
        _ => return None,
    })
}

/// Un entier, sans `core::fmt` (le wasm reste petit).
fn entier(s: &mut Vec<u8>, v: i64) {
    if v < 0 {
        s.push(b'-');
    }
    let mut n = v.unsigned_abs();
    let mut t = [0u8; 20];
    let mut i = t.len();
    loop {
        i -= 1;
        t[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    s.extend_from_slice(&t[i..]);
}

/// Un nombre au dixième près (« 12.5 », « 12 », « -0.3 »).
fn nombre(s: &mut Vec<u8>, v: f64) {
    let d = if v.is_finite() { (v * 10.0).round() as i64 } else { 0 };
    if d < 0 {
        s.push(b'-');
    }
    let a = d.unsigned_abs();
    entier(s, (a / 10) as i64);
    if a % 10 != 0 {
        s.push(b'.');
        s.push(b'0' + (a % 10) as u8);
    }
}

fn chaine(s: &mut Vec<u8>, t: &str) {
    s.push(b'"');
    for ch in t.chars() {
        match ch {
            '"' => s.extend_from_slice(b"\\\""),
            '\\' => s.extend_from_slice(b"\\\\"),
            '\n' => s.extend_from_slice(b"\\n"),
            '\t' => s.extend_from_slice(b"\\t"),
            c if (c as u32) < 0x20 => {
                s.extend_from_slice(b"\\u00");
                let h = b"0123456789abcdef";
                s.push(h[(c as usize >> 4) & 15]);
                s.push(h[c as usize & 15]);
            }
            c => {
                let mut b = [0u8; 4];
                s.extend_from_slice(c.encode_utf8(&mut b).as_bytes());
            }
        }
    }
    s.push(b'"');
}

fn rect(s: &mut Vec<u8>, r: &R) {
    for (i, v) in [r.x0, r.y0, r.x1, r.y1].into_iter().enumerate() {
        if i > 0 {
            s.push(b',');
        }
        nombre(s, v);
    }
}

fn liste(s: &mut Vec<u8>, l: &[String]) {
    s.push(b'[');
    for (i, n) in l.iter().enumerate() {
        if i > 0 {
            s.push(b',');
        }
        chaine(s, n);
    }
    s.push(b']');
}

/// Ce que node sait d'un cadre lu : ses notes, les panneaux de ses colonnes, les touches de ses rangées (le lecteur), sa notation.
fn decrire(s: &mut Vec<u8>, c: &Cadre) {
    s.extend_from_slice(b"{\"ok\":true,\"notes\":");
    liste(s, &c.notes);
    s.extend_from_slice(b",\"gauche\":");
    liste(s, &c.panneaux_de(Zone::Gauche));
    s.extend_from_slice(b",\"droite\":");
    liste(s, &c.panneaux_de(Zone::Droite));
    s.extend_from_slice(b",\"touches\":{\"haut\":");
    liste(s, &c.touches(Zone::Haut));
    s.extend_from_slice(b",\"bas\":");
    liste(s, &c.touches(Zone::Bas));
    s.extend_from_slice(b"},\"notation\":");
    chaine(s, &c.notation);
    s.push(b'}');
}

#[no_mangle]
pub extern "C" fn tampon(n: u32) -> *mut u8 {
    M.with(|m| {
        let mut m = m.borrow_mut();
        m.entree.clear();
        m.entree.resize(n as usize, 0);
        m.entree.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn sortie() -> *const u8 {
    M.with(|m| m.borrow().sortie.as_ptr())
}

#[no_mangle]
pub extern "C" fn sortie_len() -> u32 {
    M.with(|m| m.borrow().sortie.len() as u32)
}

#[no_mangle]
pub extern "C" fn cadre_lire(n: u32) -> u32 {
    M.with(|m| {
        let mut m = m.borrow_mut();
        let n = (n as usize).min(m.entree.len());
        let texte = String::from_utf8_lossy(&m.entree[..n]).into_owned();
        let mut s = Vec::new();
        let ok = match Cadre::lire(&texte) {
            Ok(c) => {
                decrire(&mut s, &c);
                m.cadre = Some(c);
                1
            }
            Err(e) => {
                s.extend_from_slice(b"{\"ok\":false,\"erreur\":");
                chaine(&mut s, &e);
                s.push(b'}');
                0
            }
        };
        m.sortie = s;
        ok
    })
}

/// Le nom écrit dans le tampon (les `n` premiers octets).
fn nom_du_tampon(m: &Memoire, n: u32) -> String {
    let n = (n as usize).min(m.entree.len());
    String::from_utf8_lossy(&m.entree[..n]).into_owned()
}

#[no_mangle]
pub extern "C" fn cadre_livre(n: u32) -> u32 {
    let texte = M.with(|m| cadre::livre(&nom_du_tampon(&m.borrow(), n)));
    match texte {
        Some(t) => {
            let b = t.as_bytes();
            let p = tampon(b.len() as u32);
            // SAFETY : `tampon` vient de donner `b.len()` octets à cette adresse
            unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len()) };
            cadre_lire(b.len() as u32)
        }
        None => M.with(|m| {
            let mut m = m.borrow_mut();
            m.sortie = b"{\"ok\":false,\"erreur\":\"pas de cadre livr\xc3\xa9 de ce nom\"}".to_vec();
            0
        }),
    }
}

#[no_mangle]
pub extern "C" fn cadre_texte(n: u32) -> u32 {
    M.with(|m| {
        let mut m = m.borrow_mut();
        let nom = nom_du_tampon(&m, n);
        m.sortie = cadre::livre(&nom).map(|t| t.as_bytes().to_vec()).unwrap_or_default();
        m.sortie.len() as u32
    })
}

#[no_mangle]
pub extern "C" fn cadre_defaut() -> u32 {
    M.with(|m| {
        let mut m = m.borrow_mut();
        let c = Cadre::defaut();
        let mut s = Vec::new();
        decrire(&mut s, &c);
        m.cadre = Some(c);
        m.sortie = s;
        1
    })
}

#[no_mangle]
pub extern "C" fn cadre_xer2() -> u32 {
    M.with(|m| {
        let mut m = m.borrow_mut();
        m.sortie = cadre::XER2.as_bytes().to_vec();
        m.sortie.len() as u32
    })
}

#[no_mangle]
pub extern "C" fn disposer(w: f64, h: f64, focus: i32, actif_n: u32, curseur: f64, ouvert: u32, bonus: i32) -> u32 {
    M.with(|m| {
        let mut m = m.borrow_mut();
        if m.cadre.is_none() {
            m.cadre = Some(Cadre::defaut());
        }
        let n = (actif_n as usize).min(m.entree.len());
        let actif = if n > 0 { Some(String::from_utf8_lossy(&m.entree[..n]).into_owned()) } else { None };
        let etat = Etat {
            focus: zone_de(focus),
            actif,
            curseur: if curseur.is_nan() { None } else { Some(curseur) },
            centre_ouvert: ouvert != 0,
            bonus: if bonus < 0 { None } else { Some(bonus as u32) },
        };
        let plan = cadre::disposer(m.cadre.as_ref().unwrap(), w, h, &etat);
        let mut s = Vec::with_capacity(plan.lignes.len() * 64 + 4096);
        s.extend_from_slice(b"{\"bonus\":");
        entier(&mut s, plan.bonus as i64);
        s.extend_from_slice(b",\"l\":[");
        for (i, l) in plan.lignes.iter().enumerate() {
            if i > 0 {
                s.push(b',');
            }
            s.push(b'[');
            entier(&mut s, zone_code(l.zone) as i64);
            s.push(b',');
            s.push(if l.ferme { b'1' } else { b'0' });
            s.push(b',');
            entier(&mut s, (l.eclat.clamp(0.0, 1.0) * 1000.0).round() as i64);
            for p in &l.pts {
                s.push(b',');
                nombre(&mut s, p[0]);
                s.push(b',');
                nombre(&mut s, p[1]);
            }
            s.push(b']');
        }
        s.extend_from_slice(b"],\"p\":[");
        for (i, p) in plan.panneaux.iter().enumerate() {
            if i > 0 {
                s.push(b',');
            }
            s.push(b'[');
            chaine(&mut s, &p.nom);
            s.push(b',');
            entier(&mut s, zone_code(p.zone) as i64);
            s.push(b',');
            rect(&mut s, &p.rect);
            s.push(b',');
            rect(&mut s, &p.dedans);
            s.push(b',');
            chaine(&mut s, p.forme.map(|f| f.nom()).unwrap_or(""));
            s.push(b']');
        }
        s.extend_from_slice(b"]}");
        let len = s.len() as u32;
        m.sortie = s;
        len
    })
}
