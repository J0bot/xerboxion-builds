//! Un lecteur et un écrivain JSON minimes (le crate n'a aucune dépendance) : de quoi lire une spec `{ g, d, n, c, l, i }` et écrire
//! un arbre comme `JSON.stringify` (les chaînes, les nombres de JavaScript).

use crate::js;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    /// Les clés dans l'ordre du texte.
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(v) => v.iter().rev().find(|(c, _)| c == k).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Json::Str(s) = self {
            Some(s)
        } else {
            None
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        if let Json::Num(n) = self {
            Some(*n)
        } else {
            None
        }
    }
    pub fn as_arr(&self) -> Option<&[Json]> {
        if let Json::Arr(a) = self {
            Some(a)
        } else {
            None
        }
    }
}

pub fn lire(s: &str) -> Result<Json, String> {
    let mut l = Lecteur { b: s.as_bytes(), i: 0 };
    l.ws();
    let v = l.valeur(0)?;
    l.ws();
    if l.i < l.b.len() {
        return Err(format!("json : texte en trop à l'octet {}", l.i));
    }
    Ok(v)
}

struct Lecteur<'a> {
    b: &'a [u8],
    i: usize,
}

impl Lecteur<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn err<T>(&self, m: &str) -> Result<T, String> {
        Err(format!("json : {m} à l'octet {}", self.i))
    }
    fn mot(&mut self, m: &str, v: Json) -> Result<Json, String> {
        if self.b[self.i..].starts_with(m.as_bytes()) {
            self.i += m.len();
            Ok(v)
        } else {
            self.err("valeur inconnue")
        }
    }
    fn valeur(&mut self, prof: usize) -> Result<Json, String> {
        if prof > 512 {
            return self.err("trop profond");
        }
        let Some(&c) = self.b.get(self.i) else { return self.err("fin inattendue") };
        match c {
            b'n' => self.mot("null", Json::Null),
            b't' => self.mot("true", Json::Bool(true)),
            b'f' => self.mot("false", Json::Bool(false)),
            b'"' => self.chaine().map(Json::Str),
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Json::Arr(v));
                }
                loop {
                    self.ws();
                    v.push(self.valeur(prof + 1)?);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Json::Arr(v));
                        }
                        _ => return self.err("',' ou ']' attendu"),
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut v = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Json::Obj(v));
                }
                loop {
                    self.ws();
                    if self.b.get(self.i) != Some(&b'"') {
                        return self.err("clé attendue");
                    }
                    let k = self.chaine()?;
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return self.err("':' attendu");
                    }
                    self.i += 1;
                    self.ws();
                    let x = self.valeur(prof + 1)?;
                    v.push((k, x));
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Json::Obj(v));
                        }
                        _ => return self.err("',' ou '}' attendu"),
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                let d = self.i;
                while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.b[d..self.i]).unwrap_or("");
                t.parse::<f64>().map(Json::Num).or_else(|_| self.err("nombre illisible"))
            }
            _ => self.err("valeur attendue"),
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        let Some(h) = self.b.get(self.i..self.i + 4) else { return self.err("\\u incomplet") };
        let t = std::str::from_utf8(h).map_err(|_| "json : \\u illisible".to_string())?;
        let v = u32::from_str_radix(t, 16).map_err(|_| "json : \\u illisible".to_string())?;
        self.i += 4;
        Ok(v)
    }
    fn chaine(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut u: Vec<u16> = Vec::new();
        loop {
            let Some(&c) = self.b.get(self.i) else { return self.err("chaîne non fermée") };
            match c {
                b'"' => {
                    self.i += 1;
                    return Ok(String::from_utf16_lossy(&u));
                }
                b'\\' => {
                    self.i += 1;
                    let Some(&e) = self.b.get(self.i) else { return self.err("échappement incomplet") };
                    self.i += 1;
                    match e {
                        b'"' => u.push(0x22),
                        b'\\' => u.push(0x5c),
                        b'/' => u.push(0x2f),
                        b'b' => u.push(0x08),
                        b'f' => u.push(0x0c),
                        b'n' => u.push(0x0a),
                        b'r' => u.push(0x0d),
                        b't' => u.push(0x09),
                        b'u' => {
                            let v = self.hex4()?;
                            u.push(v as u16);
                        }
                        _ => return self.err("échappement inconnu"),
                    }
                }
                _ => {
                    // un caractère UTF-8 entier (sa longueur se lit sur le premier octet), recopié en UTF-16
                    let l = match c {
                        0x00..=0x7f => 1,
                        0xc0..=0xdf => 2,
                        0xe0..=0xef => 3,
                        _ => 4,
                    };
                    let fin = (self.i + l).min(self.b.len());
                    match std::str::from_utf8(&self.b[self.i..fin]).ok().and_then(|t| t.chars().next()) {
                        Some(ch) => {
                            let mut buf = [0u16; 2];
                            u.extend_from_slice(ch.encode_utf16(&mut buf));
                            self.i += ch.len_utf8();
                        }
                        None => {
                            u.push(0xfffd);
                            self.i += 1;
                        }
                    }
                }
            }
        }
    }
}

/// Une chaîne comme `JSON.stringify` l'écrit (les guillemets, `\\`, les contrôles ; le reste tel quel).
pub fn chaine(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\u{08}' => o.push_str("\\b"),
            '\u{0c}' => o.push_str("\\f"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Un nombre comme `JSON.stringify` l'écrit (NaN et ±∞ deviennent `null`).
pub fn nombre(x: f64) -> String {
    if x.is_finite() {
        js::nombre(x)
    } else {
        "null".to_string()
    }
}
