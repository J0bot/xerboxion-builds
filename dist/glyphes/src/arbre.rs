//! L'arbre d'un glyphe, la source : `{ g, d, n, c, l, i, seed }` (docs/glyphes/README.md, section 5.2).
//!
//! - [`Glyphe`] : l'arbre tel qu'il arrive (la notation lue par `parse`, une spec JSON), chaque champ peut manquer, comme en JavaScript ;
//! - [`Noeud`] : l'arbre normalisé (`normalize` du codec) : la forme validée, `d` et `n` bornés de 1 à 7, les enfants normalisés.

use crate::js;
use crate::json::{self, Json};

/// Les six formes du codec (la forme est la nature).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Forme {
    /// △ un triangle ; `k`
    Koin,
    /// □ ce qui contient des koins ; `kN`
    Kion,
    /// ◎ des cercles emboîtés ; `oN`
    Wormion,
    /// ▣ des carrés emboîtés ; `pN`
    Portion,
    /// ◇ des losanges emboîtés ; `x`
    Losange,
    /// ⊠ le xer, juste un carré ; `X`
    Xer,
}

impl Forme {
    pub fn nom(self) -> &'static str {
        match self {
            Forme::Koin => "koin",
            Forme::Kion => "kion",
            Forme::Wormion => "wormion",
            Forme::Portion => "portion",
            Forme::Losange => "losange",
            Forme::Xer => "xer",
        }
    }
    pub fn depuis_nom(s: &str) -> Option<Forme> {
        Some(match s {
            "koin" => Forme::Koin,
            "kion" => Forme::Kion,
            "wormion" => Forme::Wormion,
            "portion" => Forme::Portion,
            "losange" => Forme::Losange,
            "xer" => Forme::Xer,
            _ => return None,
        })
    }
}

/// Un nœud tel qu'il arrive : la notation lue, ou une spec JSON. Les nombres sont ceux de JavaScript (des `f64`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glyphe {
    /// La forme, en toutes lettres (`"koin"`…) ; absente, c'est un koin ; inconnue, `normalize` refuse.
    pub g: Option<String>,
    pub d: Option<f64>,
    pub n: Option<f64>,
    pub c: Option<Vec<Glyphe>>,
    pub l: Option<String>,
    pub i: Option<String>,
    pub seed: Option<f64>,
}

/// Un nœud normalisé.
#[derive(Clone, Debug, PartialEq)]
pub struct Noeud {
    pub g: Forme,
    /// L'emboîtement, de 1 à 7.
    pub d: i32,
    /// Le nombre de koins d'un kion, de 1 à 7 (le codec borne aussi le `n` des autres formes).
    pub n: i32,
    pub c: Vec<Noeud>,
    pub l: Option<String>,
    pub i: Option<String>,
    pub seed: Option<f64>,
}

impl Noeud {
    /// Un nœud fait à la main (les bornes ne sont pas appliquées : c'est ce que fait le codec pour le kion de plusieurs contenus d'un koin).
    pub fn nu(g: Forme, d: i32, n: i32, c: Vec<Noeud>) -> Noeud {
        Noeud { g, d, n, c, l: None, i: None, seed: None }
    }

    /// La profondeur de l'arbre : 1 pour une feuille, 1 + la plus profonde des branches sinon.
    pub fn profondeur(&self) -> usize {
        1 + self.c.iter().map(|k| k.profondeur()).max().unwrap_or(0)
    }

    /// Le nombre de nœuds.
    pub fn taille(&self) -> usize {
        1 + self.c.iter().map(|k| k.taille()).sum::<usize>()
    }

    /// L'arbre normalisé redevenu un [`Glyphe`] (tous les champs présents), pour `write`.
    pub fn glyphe(&self) -> Glyphe {
        Glyphe {
            g: Some(self.g.nom().to_string()),
            d: Some(self.d as f64),
            n: Some(self.n as f64),
            c: Some(self.c.iter().map(|k| k.glyphe()).collect()),
            l: self.l.clone(),
            i: self.i.clone(),
            seed: self.seed,
        }
    }

    /// Comme `JSON.stringify` du nœud normalisé : `{"g","d","n","c"[,"l"][,"i"][,"seed"]}`, dans cet ordre.
    pub fn json(&self) -> String {
        let mut s = format!("{{\"g\":{},\"d\":{},\"n\":{},\"c\":[", json::chaine(self.g.nom()), self.d, self.n);
        for (k, e) in self.c.iter().enumerate() {
            if k > 0 {
                s.push(',');
            }
            s.push_str(&e.json());
        }
        s.push(']');
        if let Some(l) = &self.l {
            s.push_str(&format!(",\"l\":{}", json::chaine(l)));
        }
        if let Some(i) = &self.i {
            s.push_str(&format!(",\"i\":{}", json::chaine(i)));
        }
        if let Some(x) = self.seed {
            s.push_str(&format!(",\"seed\":{}", json::nombre(x)));
        }
        s.push('}');
        s
    }
}

/// Le `String(x)` de JavaScript pour une valeur JSON qui tient lieu d'étiquette.
fn texte_js(v: &Json) -> Option<String> {
    match v {
        Json::Null => None,
        Json::Bool(b) => Some(b.to_string()),
        Json::Num(x) => Some(js::nombre(*x)),
        Json::Str(s) => Some(s.clone()),
        Json::Arr(_) => Some(String::new()),
        Json::Obj(_) => Some("[object Object]".to_string()),
    }
}

/// `ToNumber` pour `d`, `n`, `seed`.
fn nombre_js(v: &Json) -> Option<f64> {
    match v {
        Json::Null => None,
        Json::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Json::Num(x) => Some(*x),
        Json::Str(s) => {
            let t = s.trim();
            Some(if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) })
        }
        _ => Some(f64::NAN),
    }
}

impl Glyphe {
    /// Une spec JSON (un objet ; `null` est un koin, comme `node || {}`).
    pub fn depuis_json(v: &Json) -> Result<Glyphe, String> {
        match v {
            Json::Null => return Ok(Glyphe::default()),
            Json::Obj(_) => {}
            _ => return Err("glyph : un nœud est un objet { g, d, n, c, l, i }".to_string()),
        }
        let g = match v.get("g") {
            None | Some(Json::Null) => None,
            // `node.g || 'koin'` : une valeur fausse (false, 0, "") est un koin
            Some(Json::Bool(false)) => None,
            Some(Json::Num(x)) if *x == 0.0 || x.is_nan() => None,
            Some(Json::Str(s)) if s.is_empty() => None,
            Some(x) => texte_js(x),
        };
        let c = match v.get("c") {
            None | Some(Json::Null) => None,
            Some(Json::Arr(a)) => Some(a.iter().map(Glyphe::depuis_json).collect::<Result<Vec<_>, _>>()?),
            Some(_) => return Err("glyph : c est une liste de nœuds".to_string()),
        };
        Ok(Glyphe {
            g,
            d: v.get("d").and_then(nombre_js),
            n: v.get("n").and_then(nombre_js),
            c,
            l: v.get("l").and_then(texte_js),
            i: v.get("i").and_then(texte_js),
            seed: v.get("seed").and_then(nombre_js),
        })
    }

    pub fn depuis_texte_json(s: &str) -> Result<Glyphe, String> {
        Glyphe::depuis_json(&json::lire(s)?)
    }

    /// `normalize(spec)` : les défauts, les bornes 1..7, la forme validée, récursivement.
    pub fn normalize(&self) -> Result<Noeud, String> {
        let nom = self.g.as_deref().filter(|s| !s.is_empty()).unwrap_or("koin");
        let g = Forme::depuis_nom(nom).ok_or_else(|| format!("glyph: g invalide \"{nom}\""))?;
        let c = match &self.c {
            Some(v) => v.iter().map(|k| k.normalize()).collect::<Result<Vec<_>, _>>()?,
            None => Vec::new(),
        };
        let d = js::to_int32(self.d.unwrap_or(1.0)).clamp(1, 7);
        let n0 = match self.n {
            Some(x) => x,
            None if !c.is_empty() => c.len() as f64,
            None => 4.0,
        };
        let n = js::to_int32(n0).clamp(1, 7);
        Ok(Noeud { g, d, n, c, l: self.l.clone(), i: self.i.clone(), seed: self.seed })
    }

    /// Comme `JSON.stringify` de l'arbre lu, avec seulement les champs présents, dans l'ordre g, d, n, c, l, i, seed.
    pub fn json(&self) -> String {
        let mut p: Vec<String> = Vec::new();
        if let Some(g) = &self.g {
            p.push(format!("\"g\":{}", json::chaine(g)));
        }
        if let Some(d) = self.d {
            p.push(format!("\"d\":{}", json::nombre(d)));
        }
        if let Some(n) = self.n {
            p.push(format!("\"n\":{}", json::nombre(n)));
        }
        if let Some(c) = &self.c {
            p.push(format!("\"c\":[{}]", c.iter().map(|k| k.json()).collect::<Vec<_>>().join(",")));
        }
        if let Some(l) = &self.l {
            p.push(format!("\"l\":{}", json::chaine(l)));
        }
        if let Some(i) = &self.i {
            p.push(format!("\"i\":{}", json::chaine(i)));
        }
        if let Some(x) = self.seed {
            p.push(format!("\"seed\":{}", json::nombre(x)));
        }
        format!("{{{}}}", p.join(","))
    }

    /// Les enfants (vide s'il n'y en a pas).
    pub fn enfants(&self) -> &[Glyphe] {
        self.c.as_deref().unwrap_or(&[])
    }

    /// La forme lue (un koin si elle manque).
    pub fn forme(&self) -> Option<Forme> {
        Forme::depuis_nom(self.g.as_deref().filter(|s| !s.is_empty()).unwrap_or("koin"))
    }
}
