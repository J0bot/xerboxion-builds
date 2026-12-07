//! La notation texte : `parse` (LL(1), une passe) et `write` (sa réciproque : `write(parse(x)) == x` sur les formes canoniques).
//!
//! Un sigil (`k` koin ou kion, `o` wormion, `p` portion, `x` losange, `X` xer), un compte (`k4`, `o3`), des attributs (`:nom`,
//! `@icone`, `~profondeur`), un corps (`[…]`, `(…)`, `{…}`). Exemple : `k3[o2]`, `X[k k k k]`, `p3{k2}`.
//!
//! Comme le codec JavaScript, la lecture se fait en unités UTF-16 : les positions des erreurs (`@i`) et le morceau cité sont les
//! mêmes caractère pour caractère, et les espaces sont ceux de `/\s/` (dont l'espace insécable et U+FEFF, pas U+0085).

use crate::arbre::Glyphe;
use crate::js;

/// Une erreur de lecture, écrite comme le codec : `glyph parse @7: sigil inconnu "q" pres de "q]"`.
#[derive(Clone, Debug, PartialEq)]
pub struct ErreurNotation {
    pub pos: usize,
    pub message: String,
}

impl std::fmt::Display for ErreurNotation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ErreurNotation {}

/// `/\s/` de JavaScript.
fn espace(u: u16) -> bool {
    matches!(u, 0x09..=0x0d | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

fn ctrl(u: u16) -> bool {
    matches!(u, 0x3a | 0x7e | 0x5b | 0x5d | 0x28 | 0x29 | 0x7b | 0x7d | 0x40) // : ~ [ ] ( ) { } @
}

struct Lecteur<'a> {
    s: &'a [u16],
    i: usize,
}

impl Lecteur<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && espace(self.s[self.i]) {
            self.i += 1;
        }
    }
    fn tranche(&self, a: usize, b: usize) -> String {
        let b = b.min(self.s.len());
        let a = a.min(b);
        String::from_utf16_lossy(&self.s[a..b])
    }
    fn fail<T>(&self, m: &str) -> Result<T, ErreurNotation> {
        Err(ErreurNotation { pos: self.i, message: format!("glyph parse @{}: {} pres de \"{}\"", self.i, m, self.tranche(self.i, self.i + 8)) })
    }
    fn read_tok(&mut self) -> Result<String, ErreurNotation> {
        let j = self.i;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if espace(c) || ctrl(c) {
                break;
            }
            self.i += 1;
        }
        if self.i == j {
            return self.fail("valeur d attribut vide");
        }
        Ok(self.tranche(j, self.i))
    }
    fn digits(&mut self) -> Option<f64> {
        let j = self.i;
        while self.i < self.s.len() && (0x30..=0x39).contains(&self.s[self.i]) {
            self.i += 1;
        }
        if self.i > j {
            // parseInt(…, 10) : un entier décimal, arrondi au flottant le plus proche s'il est très long
            self.tranche(j, self.i).parse::<f64>().ok()
        } else {
            None
        }
    }
    fn term(&mut self) -> Result<Glyphe, ErreurNotation> {
        self.ws();
        if self.i >= self.s.len() {
            return self.fail("fin de chaine inattendue");
        }
        let ch = self.s[self.i];
        let mut k = false;
        let mut g = "";
        match ch {
            0x6b => k = true,      // k
            0x6f => g = "wormion", // o
            0x70 => g = "portion", // p
            0x78 => g = "losange", // x
            0x58 => g = "xer",     // X
            _ => {
                let c = self.tranche(self.i, self.i + 1);
                return self.fail(&format!("sigil inconnu \"{c}\""));
            }
        }
        self.i += 1;
        let count = self.digits();
        if k {
            g = if count.is_some() { "kion" } else { "koin" };
        }
        let mut node = Glyphe { g: Some(g.to_string()), ..Default::default() };
        if g == "kion" {
            node.n = Some(count.unwrap_or(4.0));
        }
        if g == "portion" || g == "wormion" {
            node.d = Some(count.unwrap_or(1.0));
        }
        while self.i < self.s.len() {
            match self.s[self.i] {
                0x3a => {
                    self.i += 1;
                    node.l = Some(self.read_tok()?);
                }
                0x40 => {
                    self.i += 1;
                    node.i = Some(self.read_tok()?);
                }
                0x7e => {
                    self.i += 1;
                    match self.digits() {
                        Some(dd) => node.d = Some(dd),
                        None => return self.fail("~ attend un chiffre"),
                    }
                }
                _ => break,
            }
        }
        if self.i < self.s.len() {
            let open = self.s[self.i];
            let close = match open {
                0x5b => Some(0x5d),
                0x28 => Some(0x29),
                0x7b => Some(0x7d),
                _ => None,
            };
            if let Some(close) = close {
                self.i += 1;
                let mut c = Vec::new();
                self.ws();
                while self.i < self.s.len() && self.s[self.i] != close {
                    c.push(self.term()?);
                    self.ws();
                }
                if self.i >= self.s.len() {
                    let o = String::from_utf16_lossy(&[open]);
                    return self.fail(&format!("bracket \"{o}\" non ferme"));
                }
                self.i += 1;
                node.c = Some(c);
            }
        }
        Ok(node)
    }
}

/// `parse(notation)` : l'arbre tel qu'écrit (non normalisé : `normalize` le borne).
pub fn parse(s: &str) -> Result<Glyphe, ErreurNotation> {
    let u: Vec<u16> = s.encode_utf16().collect();
    let mut l = Lecteur { s: &u, i: 0 };
    l.ws();
    let root = l.term()?;
    l.ws();
    if l.i < u.len() {
        return l.fail("tokens en trop");
    }
    Ok(root)
}

/// `write(arbre)` : la notation (la réciproque de `parse`). La profondeur `~` d'un kion n'est pas écrite (la limite du codec).
pub fn write(node: &Glyphe) -> String {
    let g = node.g.as_deref().filter(|s| !s.is_empty()).unwrap_or("koin");
    let sig = match g {
        "koin" | "kion" => "k",
        "wormion" => "o",
        "portion" => "p",
        "xer" => "X",
        _ => "x",
    };
    let mut s = sig.to_string();
    if g == "kion" {
        let n = match (node.n, &node.c) {
            (Some(n), _) => js::nombre(n),
            (None, Some(c)) => c.len().to_string(),
            (None, None) => "4".to_string(),
        };
        s.push_str(&n);
    }
    if g == "portion" || g == "wormion" {
        s.push_str(&js::nombre(node.d.unwrap_or(1.0)));
    }
    if let Some(l) = node.l.as_deref().filter(|l| !l.is_empty()) {
        s.push(':');
        s.push_str(l);
    }
    if let Some(i) = node.i.as_deref().filter(|i| !i.is_empty()) {
        s.push('@');
        s.push_str(i);
    }
    if g == "koin" || g == "losange" {
        if let Some(d) = node.d.filter(|d| *d > 1.0) {
            s.push('~');
            s.push_str(&js::nombre(d));
        }
    }
    if let Some(c) = node.c.as_ref().filter(|c| !c.is_empty()) {
        let (o, f) = match g {
            "wormion" => ('(', ')'),
            "portion" => ('{', '}'),
            _ => ('[', ']'),
        };
        s.push(o);
        s.push_str(&c.iter().map(write).collect::<Vec<_>>().join(" "));
        s.push(f);
    }
    s
}
