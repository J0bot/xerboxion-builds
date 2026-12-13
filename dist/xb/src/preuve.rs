//! ⚿ La preuve de la clé du xion, sans la donner (12.12.2026, la sécurité du réseau). Avant : un PC envoyait la clé du xion en clair
//! (X-Xion-Cle) à toute machine qui avait dit bonjour sur l'UDP 8754 ; une machine du réseau n'avait qu'à dire bonjour pour la recevoir.
//! Maintenant : le serveur donne un défi (GET /defi : 16 octets au hasard, valable 60 s, une seule fois) ; le client répond
//! X-Xion-Preuve: <défi>.<HMAC-SHA256(clé, « défi MÉTHODE chemin »)>. Une fausse machine reçoit une preuve pour SON défi : elle ne sert
//! nulle part ailleurs, et la clé ne voyage plus. X-Xion-Cle reste accepté par les serveurs (le téléphone : sa page n'a pas de WebCrypto en
//! HTTP), mais xb ne l'envoie plus jamais à une machine trouvée sur le réseau.
use sha2::{Digest, Sha256};
use std::sync::Mutex;
use std::time::{Duration, Instant};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn hmac(cle: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if cle.len() > 64 { k[..32].copy_from_slice(&Sha256::digest(cle)); } else { k[..cle.len()].copy_from_slice(cle); }
    let (mut ipad, mut opad) = ([0x36u8; 64], [0x5cu8; 64]);
    for i in 0..64 { ipad[i] ^= k[i]; opad[i] ^= k[i]; }
    let interne = Sha256::new().chain_update(ipad).chain_update(msg).finalize();
    Sha256::new().chain_update(opad).chain_update(interne).finalize().into()
}

/// égalité en temps constant (la comparaison ne dit pas où ça diffère)
pub fn egal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// la preuve d'une requête, pour l'en-tête X-Xion-Preuve
pub fn preuve(cle: &str, defi: &str, methode: &str, chemin: &str) -> String {
    format!("{defi}.{}", hex(&hmac(cle.as_bytes(), format!("{defi} {methode} {chemin}").as_bytes())))
}

static DEFIS: Mutex<Vec<(String, Instant)>> = Mutex::new(vec![]);

/// un défi neuf (servi par GET /defi) : gardé 60 s, au plus 256 en même temps
pub fn nouveau_defi() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::getrandom(&mut b);
    let d = hex(&b);
    if let Ok(mut g) = DEFIS.lock() {
        g.retain(|x| x.1.elapsed() < Duration::from_secs(60));
        if g.len() >= 256 { g.remove(0); }
        g.push((d.clone(), Instant::now()));
    }
    d
}

/// la requête prouve-t-elle la clé ? Le défi sert une seule fois.
pub fn verifier(cle: &str, entete: &str, methode: &str, chemin: &str) -> bool {
    if cle.is_empty() { return false; }
    let Some((defi, _)) = entete.trim().split_once('.') else { return false };
    let connu = DEFIS.lock().map(|mut g| {
        let i = g.iter().position(|x| x.0 == defi && x.1.elapsed() < Duration::from_secs(60));
        i.map(|i| g.remove(i)).is_some()
    }).unwrap_or(false);
    connu && egal(preuve(cle, defi, methode, chemin).as_bytes(), entete.trim().as_bytes())
}

/// l'accès : la preuve (les machines), ou la clé elle-même (le téléphone, les anciens xb), comparée en temps constant
pub fn acces(cle: &str, cle_vue: &str, preuve_vue: &str, methode: &str, chemin: &str) -> bool {
    !cle.is_empty() && ((!cle_vue.is_empty() && egal(cle.as_bytes(), cle_vue.as_bytes())) || (!preuve_vue.is_empty() && verifier(cle, preuve_vue, methode, chemin)))
}

/// côté client : demander un défi à `adr`, puis l'en-tête de la requête
pub fn entete_pour(adr: std::net::SocketAddr, cle: &str, methode: &str, chemin: &str) -> Option<String> {
    use std::io::{Read, Write};
    let mut t = std::net::TcpStream::connect_timeout(&adr, Duration::from_secs(3)).ok()?;
    let _ = t.set_read_timeout(Some(Duration::from_secs(5)));
    write!(t, "GET /defi HTTP/1.0\r\nConnection: close\r\n\r\n").ok()?;
    let mut r = vec![];
    let _ = t.take(4096).read_to_end(&mut r);
    let i = r.windows(4).position(|w| w == b"\r\n\r\n")?;
    if !r.starts_with(b"HTTP/1.0 200") && !r.starts_with(b"HTTP/1.1 200") { return None; }
    let defi = String::from_utf8_lossy(&r[i + 4..]).trim().to_string();
    (defi.len() == 32 && defi.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("X-Xion-Preuve: {}", preuve(cle, &defi, methode, chemin)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_rfc4231() {
        // RFC 4231, cas 2
        assert_eq!(hex(&hmac(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn la_preuve_sert_une_fois_et_pour_un_chemin() {
        let d = nouveau_defi();
        let p = preuve("la-cle-du-xion", &d, "GET", "/tsoins");
        assert!(!verifier("la-cle-du-xion", &p, "GET", "/tsoins?tout=1"), "un autre chemin : refusé");
        let d = nouveau_defi();
        let p = preuve("la-cle-du-xion", &d, "GET", "/tsoins");
        assert!(!verifier("une-autre-cle", &p, "GET", "/tsoins"), "une autre clé : refusé");
        let d = nouveau_defi();
        let p = preuve("la-cle-du-xion", &d, "GET", "/tsoins");
        assert!(verifier("la-cle-du-xion", &p, "GET", "/tsoins"), "la bonne preuve");
        assert!(!verifier("la-cle-du-xion", &p, "GET", "/tsoins"), "rejouée : refusée");
        assert!(!verifier("la-cle-du-xion", &preuve("la-cle-du-xion", "0123456789abcdef0123456789abcdef", "GET", "/tsoins"), "GET", "/tsoins"), "un défi jamais donné : refusé");
        assert!(acces("k1234567", "k1234567", "", "GET", "/"), "la clé elle-même (le téléphone)");
        assert!(!acces("k1234567", "k1234568", "", "GET", "/"));
        assert!(!acces("", "", "", "GET", "/"), "pas de clé ici : personne");
    }
}
