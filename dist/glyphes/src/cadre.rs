//! LE CADRE (xer-2, le dessin de RS-7 du 05.12, `docs/glyphes/xer-terminal/` du labo) lu dans une notation de glyphes : le xer du
//! labo est un glyphe, et ce texte est le rice. `disposer` le met à la taille d'une fenêtre : des lignes (le trait, jamais rempli) et
//! des panneaux (des rectangles où le xer pose son contenu). Pur : sans egui ; le terminal le rendra en braille avec la même géométrie.
//!
//! La lecture (les étiquettes `:nom` disent le rôle, la forme dit le dessin) :
//!
//! ```text
//! X:xer[                                       la racine : un xer
//!   k8:haut~3                                  le bandeau du haut : un kion de 8 koins (l'octogone), 3 anneaux
//!   k~4 k~4 k~4 k~4                            sans étiquette (ou :coin) : les quatre coins (haut gauche, haut droite, bas gauche, bas droite)
//!   p1:gauche[p1:koins o3:wormion p1:journal]  la colonne de gauche : ses enfants s'empilent
//!   X:centre[k~3 k~3 k~3 k~3]                  le centre : le X quand rien n'est ouvert, un koin dans chaque coin
//!   p1:droite[p1:ploxions k2:sablier[o2] p1:curseur{o1} x~4:ploxion p1:fiche]
//!   k8:bas~5                                   le bandeau du bas : il pend de son bord du haut, comme dans xer-2
//! ]
//! ```
//!
//! Les formes, dans un rectangle :
//! - `pN` des rectangles emboîtés (un panneau ; dans une colonne, il prend la place qui reste) ;
//! - `kN`, N ≥ 5 : l'octogone (les coins coupés à 45° ; dans un bandeau, seulement ceux du bord de la fenêtre, où se posent les
//!   coins) ; `k3` : des trapèzes ; `k4` : un carré et ses diagonales ; `k2` : deux koins pointe contre pointe (le sablier), son
//!   enfant au milieu (l'œil) ; `k` : un koin, un triangle rectangle posé dans un coin ;
//! - `oN` des cercles, `x~N` des losanges : les contours du codec ([`crate::contours`]) mis dans un carré ;
//! - `X` : le X du xer (deux arcs `)(` qui se touchent au centre).
//!
//! Le nombre d'anneaux : `d` (`~3`, `o3`, `p2`), plus un ou plusieurs quand la fenêtre grandit (`bonus`), plus un pour le panneau qui
//! a le focus (et son trait plus clair). Un panneau `curseur` est une bande étroite à droite des glyphes qui l'entourent (son enfant `o`
//! est le bouton qui glisse).
//!
//! LES PLANCHES (05.12, RS-7 : « check le trikion.figcraft, y a tout dedans ») : ce que le codec ne dessine pas (le lecteur, le nœud
//! papillon courbé, les spirales carrées, les bandeaux en trapèzes…) se pose par son nom, pris tel quel dans son Figma
//! ([`crate::planches`]). C'est une écriture du cadre, pas du codec : avant la lecture, chaque mot `@nom` devient une portion que le
//! cadre reconnaît (`p1:role@§nom`) ; le codec ne lit jamais `@lecteur`.
//!
//! ```text
//! @lecteur                  la planche « lecteur » (son rôle, son nom de panneau : lecteur)
//! @deux-koins/h             en miroir gauche-droite (/v : haut-bas, /hv : les deux)
//! @lecteur:musique          avec un autre rôle (le panneau s'appelle musique, ses touches musique.pause…)
//! ```
//!
//! LES RANGÉES (ses deux téléphones du trikion) : un bandeau (`haut` ou `bas`) dont les enfants sont des `rangee` est une pile de
//! rangées, comme le bas de ses téléphones. Chaque rangée met ses glyphes côte à côte à la même hauteur, chacun à sa largeur (le ratio
//! de sa planche ; 1 pour un glyphe du codec, dessiné par le codec lui-même) ; les rangées remplissent la largeur de la fenêtre et
//! s'empilent contre le bord, plus petites si la fenêtre manque de hauteur. Un `p1:pile[…]` dans une rangée empile ses glyphes.
//!
//! ```text
//! p1:bas[
//!   p1:rangee[@deux-koins o4 @sablier p7 @deux-koins/h]
//!   p1:rangee[@lecteur]
//! ]
//! ```
//!
//! Une planche qui a des touches (le lecteur : precedent, recule, pause, avance, suivant) les donne en panneaux (`lecteur.pause`) ;
//! la touche nommée par `Etat::actif` a deux anneaux de plus. Un centre en portion (`p1:centre`) est un écran vide.

use crate::arbre::{Forme, Glyphe, Noeud};
use crate::notation;
use crate::planches::{self, Planche};
use crate::trace::{self, Dessin};

/// Le cadre xer-2 livré par défaut (le rice de départ).
pub const XER2: &str = include_str!("../cadres/xer-2.glyphes");

/// Les cadres livrés, par leur nom (`xb xer2 telephone-1`, `xb labo --glyphes --cadre telephone-1`).
pub const LIVRES: [(&str, &str); 4] = [
    ("xer-2", XER2),
    ("telephone-1", include_str!("../cadres/telephone-1.glyphes")),
    ("telephone-2", include_str!("../cadres/telephone-2.glyphes")),
    ("exemple-trapezes", include_str!("../cadres/exemple-trapezes.glyphes")),
];

/// Le texte d'un cadre livré.
pub fn livre(nom: &str) -> Option<&'static str> {
    LIVRES.iter().find(|(n, _)| *n == nom).map(|(_, t)| *t)
}

/// Une planche posée : son nom et ses miroirs.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub nom: String,
    pub miroir_h: bool,
    pub miroir_v: bool,
}

/// La planche que porte un glyphe (la portion que le cadre a mise à la place de `@nom`).
pub fn pose_de(g: &Glyphe) -> Option<Pose> {
    let i = g.i.as_deref()?.strip_prefix('§')?;
    let (nom, d) = i.split_once('/').unwrap_or((i, ""));
    Some(Pose { nom: nom.to_string(), miroir_h: d.contains('h'), miroir_v: d.contains('v') })
}

/// Chaque `@nom` au début d'un mot devient `p1:role@§nom` (avec `/h`, `/v`) : la notation du codec, que le cadre relit en planche.
fn planches_en_codec(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    let mut o = String::with_capacity(t.len() + 32);
    let mut i = 0;
    while i < c.len() {
        let debut = i == 0 || c[i - 1].is_whitespace() || matches!(c[i - 1], '[' | '(' | '{');
        if c[i] == '@' && debut {
            let mut j = i + 1;
            let mut nom = String::new();
            while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '-' || c[j] == '_') {
                nom.push(c[j]);
                j += 1;
            }
            let mut drap = String::new();
            if j < c.len() && c[j] == '/' {
                j += 1;
                while j < c.len() && matches!(c[j], 'h' | 'v') {
                    drap.push(c[j]);
                    j += 1;
                }
            }
            let mut role = String::new();
            if j < c.len() && c[j] == ':' {
                j += 1;
                while j < c.len() && !c[j].is_whitespace() && !matches!(c[j], '[' | ']' | '(' | ')' | '{' | '}' | '@' | '~' | ':') {
                    role.push(c[j]);
                    j += 1;
                }
            }
            if !nom.is_empty() {
                o.push_str("p1:");
                o.push_str(if role.is_empty() { &nom } else { &role });
                o.push_str("@§");
                o.push_str(&nom);
                if !drap.is_empty() {
                    o.push('/');
                    o.push_str(&drap);
                }
                i = j;
                continue;
            }
        }
        o.push(c[i]);
        i += 1;
    }
    o
}

/// Les planches inconnues d'un arbre (pour le dire, sans refuser le cadre).
fn planches_inconnues(g: &Glyphe, notes: &mut Vec<String>) {
    if let Some(p) = pose_de(g) {
        if planches::planche(&p.nom).is_none() {
            notes.push(format!("planche inconnue : @{}", p.nom));
        }
    }
    for e in g.enfants() {
        planches_inconnues(e, notes);
    }
}

/// Un bandeau fait de rangées (ses téléphones) : au moins un enfant `rangee`.
fn est_pile(g: &Glyphe) -> bool {
    g.enfants().iter().any(|e| etiquette(e) == "rangee")
}

/// La largeur d'un glyphe d'une rangée pour une hauteur de 1 : le ratio de sa planche, 1 pour un glyphe du codec, une pile en hauteur.
fn ratio_de(g: &Glyphe) -> f64 {
    if let Some(p) = pose_de(g) {
        return planches::planche(&p.nom).map(|q| q.ratio).unwrap_or(1.0);
    }
    if etiquette(g) == "pile" && !g.enfants().is_empty() {
        let s: f64 = g.enfants().iter().map(|e| 1.0 / ratio_de(e)).sum();
        return if s > 0.0 { 1.0 / s } else { 1.0 };
    }
    1.0
}

/// Les noms des touches d'un glyphe (`lecteur.pause`…), de gauche à droite.
fn touches_de(g: &Glyphe, v: &mut Vec<String>) {
    if let Some(p) = pose_de(g) {
        if let Some(q) = planches::planche(&p.nom) {
            let mut t: Vec<&(String, [f64; 4])> = q.touches.iter().collect();
            if p.miroir_h {
                t.reverse();
            }
            for (n, _) in t {
                v.push(format!("{}.{}", etiquette(g), n));
            }
        }
    }
    if etiquette(g) == "pile" {
        for e in g.enfants() {
            touches_de(e, v);
        }
    }
}

pub type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl R {
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> R {
        R { x0, y0, x1, y1 }
    }
    pub fn w(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f64 {
        self.y1 - self.y0
    }
    pub fn cx(&self) -> f64 {
        (self.x0 + self.x1) / 2.0
    }
    pub fn cy(&self) -> f64 {
        (self.y0 + self.y1) / 2.0
    }
    pub fn retrait(&self, d: f64) -> R {
        let dx = d.min(self.w() / 2.0 - 1.0).max(0.0);
        let dy = d.min(self.h() / 2.0 - 1.0).max(0.0);
        R::new(self.x0 + dx, self.y0 + dy, self.x1 - dx, self.y1 - dy)
    }
    fn lerp(&self, b: &R, t: f64) -> R {
        let l = |a: f64, b: f64| a + (b - a) * t;
        R::new(l(self.x0, b.x0), l(self.y0, b.y0), l(self.x1, b.x1), l(self.y1, b.y1))
    }
    fn carre_centre(&self) -> R {
        let s = self.w().min(self.h());
        R::new(self.cx() - s / 2.0, self.cy() - s / 2.0, self.cx() + s / 2.0, self.cy() + s / 2.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    Haut,
    Bas,
    Gauche,
    Droite,
    Centre,
    /// Les coins de la fenêtre : 0 haut gauche, 1 haut droite, 2 bas gauche, 3 bas droite.
    Coin(u8),
}

/// Une ligne du trait : fermée (un contour) ou ouverte ; `eclat` de 0 à 1 (l'opacité du trait pâle).
#[derive(Clone, Debug, PartialEq)]
pub struct Ligne {
    pub pts: Vec<P>,
    pub ferme: bool,
    pub eclat: f64,
    pub zone: Zone,
}

/// Un panneau : là où le xer pose un contenu. `nom` = l'étiquette du glyphe (`haut`, `koins`, `wormion`, `centre`…).
#[derive(Clone, Debug, PartialEq)]
pub struct Panneau {
    pub nom: String,
    pub zone: Zone,
    /// Le glyphe entier.
    pub rect: R,
    /// L'intérieur, pour le contenu (dans l'anneau le plus profond).
    pub dedans: R,
    pub forme: Option<Forme>,
}

/// Le cadre lu : la notation et ce que chaque glyphe y fait.
#[derive(Clone, Debug, PartialEq)]
pub struct Cadre {
    /// La notation, sans les notes `#`.
    pub notation: String,
    pub haut: Option<Glyphe>,
    pub bas: Option<Glyphe>,
    pub coins: Vec<Glyphe>,
    pub gauche: Option<Glyphe>,
    pub droite: Option<Glyphe>,
    pub centre: Option<Glyphe>,
    /// Ce qui a été lu sans servir (une étiquette inconnue…), pour le dire sans refuser le cadre.
    pub notes: Vec<String>,
}

/// L'état qui change le dessin : le focus, le panneau actif, le curseur, le centre ouvert.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Etat {
    pub focus: Option<Zone>,
    /// Le panneau où l'on est entré (Entrée) : un anneau de plus encore.
    pub actif: Option<String>,
    /// La position du curseur, de 0 (en haut) à 1 ; `None` : rien ne défile.
    pub curseur: Option<f64>,
    pub centre_ouvert: bool,
    /// Les anneaux en plus ; `None` : selon la taille de la fenêtre.
    pub bonus: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub lignes: Vec<Ligne>,
    pub panneaux: Vec<Panneau>,
    pub bonus: u32,
}

impl Plan {
    pub fn panneau(&self, nom: &str) -> Option<&Panneau> {
        self.panneaux.iter().find(|p| p.nom == nom)
    }
}

fn etiquette(g: &Glyphe) -> &str {
    g.l.as_deref().unwrap_or("")
}

impl Cadre {
    /// Lit un cadre : les lignes qui commencent par `#` sont des notes, le reste est UNE notation dont la racine est un xer (`X[…]`).
    pub fn lire(texte: &str) -> Result<Cadre, String> {
        let notation: String = texte
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string();
        let racine = notation::parse(&planches_en_codec(&notation)).map_err(|e| e.message)?;
        if racine.forme() != Some(Forme::Xer) {
            return Err("le cadre est un xer : X[…] (ses enfants : haut, bas, gauche, droite, centre, et les koins des coins)".into());
        }
        let mut c = Cadre { notation, haut: None, bas: None, coins: Vec::new(), gauche: None, droite: None, centre: None, notes: Vec::new() };
        for e in racine.enfants() {
            let f = e.forme();
            if f.is_none() {
                c.notes.push(format!("forme inconnue : {}", e.g.clone().unwrap_or_default()));
                continue;
            }
            let place = match etiquette(e) {
                "haut" => &mut c.haut,
                "bas" => &mut c.bas,
                "gauche" => &mut c.gauche,
                "droite" => &mut c.droite,
                "centre" => &mut c.centre,
                "" | "coin" => {
                    if c.coins.len() < 4 {
                        c.coins.push(e.clone());
                    } else {
                        c.notes.push("plus de quatre coins : les suivants sont ignorés".into());
                    }
                    continue;
                }
                autre => {
                    c.notes.push(format!("« {autre} » : ni haut, bas, gauche, droite, centre, ni coin"));
                    continue;
                }
            };
            if place.is_some() {
                c.notes.push(format!("« {} » deux fois : le premier compte", etiquette(e)));
            } else {
                *place = Some(e.clone());
            }
        }
        planches_inconnues(&racine, &mut c.notes);
        Ok(c)
    }

    /// Les touches d'un bandeau en rangées (`lecteur.precedent`…), de gauche à droite et de haut en bas : ce que A et D parcourent.
    pub fn touches(&self, z: Zone) -> Vec<String> {
        let g = match z {
            Zone::Haut => &self.haut,
            Zone::Bas => &self.bas,
            _ => return Vec::new(),
        };
        let mut v = Vec::new();
        if let Some(g) = g.as_ref().filter(|g| est_pile(g)) {
            for r in g.enfants().iter().filter(|r| etiquette(r) == "rangee") {
                for c in r.enfants() {
                    touches_de(c, &mut v);
                }
            }
        }
        v
    }

    pub fn defaut() -> Cadre {
        Cadre::lire(XER2).expect("le cadre xer-2 par défaut se lit")
    }

    /// Les noms des panneaux d'une colonne, dans l'ordre.
    pub fn panneaux_de(&self, z: Zone) -> Vec<String> {
        let col = match z {
            Zone::Gauche => &self.gauche,
            Zone::Droite => &self.droite,
            _ => return Vec::new(),
        };
        col.as_ref().map(|c| c.enfants().iter().map(|e| etiquette(e).to_string()).collect()).unwrap_or_default()
    }
}

/// Les anneaux d'un glyphe : son `d` (le compte de `o`/`p`, le `~` de `k`/`x`/`X`), de 1 à 7.
fn anneaux(g: &Glyphe) -> u32 {
    g.d.map(|d| d.clamp(1.0, 7.0) as u32).unwrap_or(1)
}

fn cotes(g: &Glyphe) -> u32 {
    g.n.map(|n| n.clamp(0.0, 64.0) as u32).unwrap_or(0)
}

/// Les anneaux en plus selon la taille : 0 jusqu'à ~800 px de petit côté, puis un de plus tous les 260 px (3 au plus).
pub fn bonus_pour(w: f64, h: f64) -> u32 {
    (((w.min(h) - 560.0) / 260.0).floor()).clamp(0.0, 3.0) as u32
}

const ECLAT: f64 = 0.4;
const ECLAT_FOCUS: f64 = 1.0;

struct Trace<'a> {
    plan: &'a mut Plan,
    zone: Zone,
    base: f64,
}

impl Trace<'_> {
    fn eclat(&self, j: u32, total: u32) -> f64 {
        let t = if total <= 1 { 0.0 } else { j as f64 / (total - 1) as f64 };
        self.base * (1.0 - 0.42 * t)
    }
    fn ligne(&mut self, pts: Vec<P>, ferme: bool, eclat: f64) {
        if pts.len() >= 2 {
            self.plan.lignes.push(Ligne { pts, ferme, eclat, zone: self.zone });
        }
    }
}

fn rect_pts(r: &R) -> Vec<P> {
    vec![[r.x0, r.y0], [r.x1, r.y0], [r.x1, r.y1], [r.x0, r.y1]]
}

/// Un rectangle aux coins coupés à 45° : `coupe` = [haut gauche, haut droite, bas droite, bas gauche].
fn chanfrein(r: &R, c: f64, coupe: [bool; 4]) -> Vec<P> {
    let c = c.min(r.w() / 2.0).min(r.h()).max(0.0);
    let mut p = Vec::new();
    if coupe[0] {
        p.push([r.x0, r.y0 + c]);
        p.push([r.x0 + c, r.y0]);
    } else {
        p.push([r.x0, r.y0]);
    }
    if coupe[1] {
        p.push([r.x1 - c, r.y0]);
        p.push([r.x1, r.y0 + c]);
    } else {
        p.push([r.x1, r.y0]);
    }
    if coupe[2] {
        p.push([r.x1, r.y1 - c]);
        p.push([r.x1 - c, r.y1]);
    } else {
        p.push([r.x1, r.y1]);
    }
    if coupe[3] {
        p.push([r.x0 + c, r.y1]);
        p.push([r.x0, r.y1 - c]);
    } else {
        p.push([r.x0, r.y1]);
    }
    p
}

fn ellipse(r: &R, n: usize) -> Vec<P> {
    (0..n)
        .map(|k| {
            let a = k as f64 / n as f64 * std::f64::consts::TAU;
            [r.cx() + r.w() / 2.0 * a.cos(), r.cy() + r.h() / 2.0 * a.sin()]
        })
        .collect()
}

fn losange(r: &R) -> Vec<P> {
    vec![[r.cx(), r.y0], [r.x1, r.cy()], [r.cx(), r.y1], [r.x0, r.cy()]]
}

/// Un triangle mis à l'échelle autour de son centre inscrit (les côtés restent parallèles, l'écart est le même partout).
fn triangle_emboite(t: [P; 3], k: f64) -> Vec<P> {
    let l = |a: P, b: P| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let (a, b, c) = (l(t[1], t[2]), l(t[0], t[2]), l(t[0], t[1]));
    let s = a + b + c;
    let i = [(a * t[0][0] + b * t[1][0] + c * t[2][0]) / s, (a * t[0][1] + b * t[1][1] + c * t[2][1]) / s];
    t.iter().map(|p| [i[0] + (p[0] - i[0]) * k, i[1] + (p[1] - i[1]) * k]).collect()
}

/// Des triangles emboîtés : `n` contours, du plus grand au plus petit.
fn triangles(tr: &mut Trace, t: [P; 3], n: u32) {
    let n = n.max(1);
    for j in 0..n {
        let k = if n == 1 { 1.0 } else { 1.0 - 0.78 * j as f64 / (n - 1) as f64 };
        let e = tr.eclat(j, n);
        tr.ligne(triangle_emboite(t, k), true, e);
    }
}

/// Le koin d'un coin : un triangle rectangle, l'angle droit dans le coin `k` de `r` (0 haut gauche, 1 haut droite, 2 bas gauche,
/// 3 bas droite), ses côtés de longueur `l`.
fn koin_de_coin(r: &R, k: u8, l: f64) -> [P; 3] {
    match k {
        0 => [[r.x0, r.y0], [r.x0 + l, r.y0], [r.x0, r.y0 + l]],
        1 => [[r.x1, r.y0], [r.x1, r.y0 + l], [r.x1 - l, r.y0]],
        2 => [[r.x0, r.y1], [r.x0, r.y1 - l], [r.x0 + l, r.y1]],
        _ => [[r.x1, r.y1], [r.x1 - l, r.y1], [r.x1, r.y1 - l]],
    }
}

/// Les contours du codec (viewBox 100) mis dans le carré `r` : le glyphe dessiné par le codec lui-même.
fn codec_dans(tr: &mut Trace, n: &Noeud, r: &R) {
    let s = r.w().min(r.h());
    let (x0, y0) = (r.cx() - s / 2.0, r.cy() - s / 2.0);
    let m = |p: P| [x0 + p[0] / 100.0 * s, y0 + p[1] / 100.0 * s];
    let traits = trace::contours(n);
    let max_anneau = traits.iter().map(|t| t.anneau).max().unwrap_or(0) + 1;
    for t in &traits {
        if matches!(t.dessin, Dessin::Texte { .. }) {
            continue;
        }
        let e = tr.eclat(t.anneau, max_anneau) * (1.0 - 0.12 * t.profondeur.min(3) as f64);
        let pts: Vec<P> = t.contour(72).into_iter().map(m).collect();
        tr.ligne(pts, true, e);
    }
}

/// Le X du xer : deux arcs `)(` qui se touchent au centre, `n` arcs emboîtés de chaque côté, fermés aux pointes.
fn x_du_xer(tr: &mut Trace, cx: f64, cy: f64, s: f64, n: u32) {
    let n = n.max(1);
    let cap = s * 0.3;
    for cote in [-1.0, 1.0] {
        for j in 0..=n {
            let coef = s - cap * j as f64 / n as f64;
            let pts: Vec<P> = (0..=24)
                .map(|k| {
                    let t = -1.0 + k as f64 / 12.0;
                    [cx + cote * coef * t * t, cy + s * t]
                })
                .collect();
            let e = tr.eclat(j.min(n - 1), n);
            tr.ligne(pts, false, e);
        }
        for y in [cy - s, cy + s] {
            let e = tr.eclat(0, n);
            tr.ligne(vec![[cx + cote * s, y], [cx + cote * (s - cap), y]], false, e);
        }
    }
}

/// Un glyphe quelconque dans un rectangle, `n` anneaux : la forme dit le contour, les anneaux vont de `r` vers `dedans`.
/// `coupe` : les coins coupés d'un octogone. `pend` : les anneaux intérieurs s'ouvrent en haut (le bandeau du bas de xer-2).
fn anneaux_dans(tr: &mut Trace, g: &Glyphe, r: &R, dedans: &R, n: u32, coupe: [bool; 4], pend: bool) {
    let n = n.max(1);
    let forme = g.forme().unwrap_or(Forme::Portion);
    let k = cotes(g);
    let c0 = r.h().min(r.w()) * 0.62;
    let c1 = dedans.h().min(dedans.w()) * 0.32;
    for j in 0..n {
        let t = if n == 1 { 0.0 } else { j as f64 / (n - 1) as f64 };
        let rj = r.lerp(dedans, t);
        let e = tr.eclat(j, n);
        let pts = match (forme, k) {
            (Forme::Kion, k) if k >= 5 => chanfrein(&rj, c0 + (c1 - c0) * t, coupe),
            (Forme::Kion, 3) => {
                let s = rj.h() * 0.8;
                if pend {
                    vec![[rj.x0 + s, rj.y0], [rj.x1 - s, rj.y0], [rj.x1, rj.y1], [rj.x0, rj.y1]]
                } else {
                    vec![[rj.x0, rj.y0], [rj.x1, rj.y0], [rj.x1 - s, rj.y1], [rj.x0 + s, rj.y1]]
                }
            }
            (Forme::Wormion, _) => ellipse(&rj, 96),
            (Forme::Losange, _) => losange(&rj),
            _ => rect_pts(&rj),
        };
        let ouvert = pend && j > 0 && (matches!((forme, k), (Forme::Kion, k) if k >= 5) || forme == Forme::Portion);
        if ouvert {
            // la même forme sans son bord du haut : une ligne ouverte qui part du bord du haut et y revient
            let mut p = pts;
            let haut = rj.y0;
            let i = p.iter().position(|q| (q[1] - haut).abs() < 1e-9).unwrap_or(0);
            p.rotate_left(i);
            // p commence au premier point du bord du haut ; on retire le segment du haut (les deux points du haut aux extrémités)
            let fin = p.iter().rposition(|q| (q[1] - haut).abs() < 1e-9).unwrap_or(p.len() - 1);
            let mut l: Vec<P> = p[fin..].to_vec();
            l.extend_from_slice(&p[..1]);
            if l.len() < 3 {
                l = p.clone();
                l.push(p[0]);
            }
            tr.ligne(l, false, e);
        } else {
            tr.ligne(pts, true, e);
        }
        if forme == Forme::Kion && k == 4 && j == 0 {
            tr.ligne(vec![[rj.x0, rj.y0], [rj.x1, rj.y1]], false, e);
            tr.ligne(vec![[rj.x1, rj.y0], [rj.x0, rj.y1]], false, e);
        }
        if forme == Forme::Xer && j == 0 {
            tr.ligne(vec![[rj.x0, rj.y0], [rj.x1, rj.y1]], false, e * 0.6);
            tr.ligne(vec![[rj.x1, rj.y0], [rj.x0, rj.y1]], false, e * 0.6);
        }
    }
}

/// Un glyphe posé dans une case (une colonne) : l'ornement de la case.
fn case(tr: &mut Trace, g: &Glyphe, r: &R, bonus: u32) {
    let d = (anneaux(g) + bonus).min(7);
    match (g.forme(), cotes(g)) {
        (Some(Forme::Wormion), _) => {
            // un wormion posé dans un carré : le carré, un koin dans chaque coin, les cercles du codec
            let sq = r.carre_centre();
            let e = tr.eclat(0, 2);
            tr.ligne(rect_pts(&sq), true, e);
            let l = sq.w() * 0.24;
            for k in 0..4 {
                triangles(tr, koin_de_coin(&sq.retrait(2.0), k, l), 2);
            }
            codec_dans(tr, &Noeud::nu(Forme::Wormion, d as i32, 4, Vec::new()), &sq.retrait(sq.w() * 0.02));
        }
        (Some(Forme::Losange), _) => {
            codec_dans(tr, &Noeud::nu(Forme::Losange, d as i32, 4, Vec::new()), &r.carre_centre().retrait(-r.w().min(r.h()) * 0.04));
        }
        (Some(Forme::Kion), 2) => {
            // le sablier : deux koins pointe contre pointe, l'œil (l'enfant) au milieu
            let (cx, cy) = (r.cx(), r.cy());
            let b = r.retrait(3.0);
            triangles(tr, [[b.x0, b.y0], [b.x0, b.y1], [cx, cy]], d.max(3));
            triangles(tr, [[b.x1, b.y0], [b.x1, b.y1], [cx, cy]], d.max(3));
            if let Some(oeil) = g.enfants().first().and_then(|o| o.normalize().ok()) {
                let s = r.h() * 0.34;
                codec_dans(tr, &oeil, &R::new(cx - s / 2.0, cy - s / 2.0, cx + s / 2.0, cy + s / 2.0));
            }
        }
        (Some(Forme::Kion), _) => {
            let mut n = g.normalize().unwrap_or(Noeud::nu(Forme::Kion, 1, 4, Vec::new()));
            n.c.clear();
            codec_dans(tr, &n, &r.carre_centre());
        }
        (Some(Forme::Koin), _) => triangles(tr, koin_de_coin(r, 2, r.w().min(r.h())), d),
        (Some(Forme::Xer), _) => x_du_xer(tr, r.cx(), r.cy(), r.w().min(r.h()) * 0.4, d),
        _ => anneaux_dans(tr, g, r, &r.retrait(r.w().min(r.h()) * 0.3), d, [false; 4], false),
    }
}

/// Un panneau `p` : ses rectangles emboîtés (un de plus s'il a le focus) ; renvoie l'intérieur.
fn panneau_p(tr: &mut Trace, g: &Glyphe, r: &R, plus: u32) -> R {
    let n = anneaux(g) + plus;
    let pas = 4.0;
    for j in 0..n {
        let rj = r.retrait(j as f64 * pas);
        let e = tr.eclat(j, n);
        tr.ligne(rect_pts(&rj), true, e);
    }
    r.retrait((n - 1) as f64 * pas + 8.0)
}

/// Le curseur : une bande, sa glissière, et son bouton (l'enfant `o`) à la position `f` (0 en haut, 1 en bas).
fn curseur(tr: &mut Trace, g: &Glyphe, r: &R, f: Option<f64>) {
    let n = anneaux(g);
    for j in 0..n {
        let e = tr.eclat(j, n);
        tr.ligne(rect_pts(&r.retrait(j as f64 * 3.0)), true, e);
    }
    let pad = r.w() * 0.5;
    let (x, y0, y1) = (r.cx(), r.y0 + pad, r.y1 - pad);
    let e = tr.eclat(1, 2);
    tr.ligne(vec![[x, y0], [x, y1]], false, e);
    if let Some(f) = f {
        let y = y0 + (y1 - y0) * f.clamp(0.0, 1.0);
        let bouton = g.enfants().first().and_then(|o| o.normalize().ok()).unwrap_or(Noeud::nu(Forme::Wormion, 1, 4, Vec::new()));
        let s = r.w() * 0.62;
        codec_dans(tr, &bouton, &R::new(x - s / 2.0, y - s / 2.0, x + s / 2.0, y + s / 2.0));
    }
}

enum Morceau<'a> {
    Souple(&'a Glyphe),
    Bloc(Vec<&'a Glyphe>),
}

/// Une colonne : ses enfants s'empilent ; les `p` se partagent la place, les glyphes sont des cases (un bloc), le curseur une bande
/// à droite du bloc.
fn colonne(plan: &mut Plan, g: &Glyphe, r: &R, zone: Zone, e: &Etat, bonus: u32) {
    let focus = e.focus == Some(zone);
    let gap = 8.0;
    let mut morceaux: Vec<Morceau> = Vec::new();
    for c in g.enfants() {
        let est_case = c.forme() != Some(Forme::Portion) || etiquette(c) == "curseur";
        if est_case {
            if let Some(Morceau::Bloc(v)) = morceaux.last_mut() {
                v.push(c);
                continue;
            }
            morceaux.push(Morceau::Bloc(vec![c]));
        } else {
            morceaux.push(Morceau::Souple(c));
        }
    }
    // les anneaux autour de la colonne : d - 1
    let tour = anneaux(g).saturating_sub(1);
    let mut tr = Trace { plan, zone, base: if focus { ECLAT_FOCUS } else { ECLAT } };
    for j in 0..tour {
        let e = tr.eclat(j, tour.max(1));
        tr.ligne(rect_pts(&r.retrait(j as f64 * 4.0)), true, e);
    }
    let r = r.retrait(tour as f64 * 4.0 + if tour > 0 { 4.0 } else { 0.0 });
    let w = r.w();
    let haut_case = |c: &Glyphe, larg: f64| if c.forme() == Some(Forme::Kion) && cotes(c) == 2 { larg * 0.62 } else { larg };
    let blocs: Vec<f64> = morceaux
        .iter()
        .map(|m| match m {
            Morceau::Bloc(v) => {
                let a_curseur = v.iter().any(|c| etiquette(c) == "curseur");
                let larg = if a_curseur && v.len() > 1 { w * 0.62 } else { w * 0.8 };
                let cases: Vec<&&Glyphe> = v.iter().filter(|c| etiquette(c) != "curseur").collect();
                let h: f64 = cases.iter().map(|c| haut_case(c, larg)).sum::<f64>() + gap * (cases.len().saturating_sub(1)) as f64;
                if cases.is_empty() {
                    w * 1.2
                } else {
                    h
                }
            }
            Morceau::Souple(_) => 0.0,
        })
        .collect();
    let n_souples = morceaux.iter().filter(|m| matches!(m, Morceau::Souple(_))).count();
    let gaps = gap * (morceaux.len().saturating_sub(1)) as f64;
    let min_souple = 56.0;
    let total_blocs: f64 = blocs.iter().sum();
    let place = r.h() - gaps - min_souple * n_souples as f64;
    let echelle = if total_blocs > 0.0 && total_blocs > place { (place / total_blocs).clamp(0.25, 1.0) } else { 1.0 };
    let reste = (r.h() - gaps - total_blocs * echelle).max(0.0);
    let souple_h = if n_souples > 0 { reste / n_souples as f64 } else { 0.0 };
    let mut y = r.y0;
    for (m, bh) in morceaux.iter().zip(&blocs) {
        match m {
            Morceau::Souple(c) => {
                let rr = R::new(r.x0, y, r.x1, y + souple_h);
                let nom = etiquette(c).to_string();
                let actif = focus && e.actif.as_deref() == Some(nom.as_str());
                let plus = u32::from(focus) + u32::from(actif);
                tr.base = if actif || focus { ECLAT_FOCUS } else { ECLAT };
                let dedans = panneau_p(&mut tr, c, &rr, plus);
                tr.plan.panneaux.push(Panneau { nom, zone, rect: rr, dedans, forme: c.forme() });
                y += souple_h + gap;
            }
            Morceau::Bloc(v) => {
                let bh = bh * echelle;
                let a_curseur = v.iter().any(|c| etiquette(c) == "curseur") && v.len() > 1;
                // la place des cases : toute la largeur, moins la bande du curseur à droite
                let bande = if a_curseur { (w * 0.17).max(18.0) } else { 0.0 };
                let aire = w - if a_curseur { bande + 6.0 } else { 0.0 };
                let larg = if a_curseur { w * 0.62 } else { w * 0.8 };
                let mut yy = y;
                tr.base = if focus { ECLAT_FOCUS } else { ECLAT };
                for c in v.iter() {
                    if etiquette(c) == "curseur" {
                        let x0 = if a_curseur { r.x1 - bande } else { r.x0 };
                        let rr = R::new(x0, y, r.x1, y + bh);
                        curseur(&mut tr, c, &rr, e.curseur);
                        tr.plan.panneaux.push(Panneau { nom: "curseur".into(), zone, rect: rr, dedans: rr.retrait(3.0), forme: c.forme() });
                        continue;
                    }
                    let ch = haut_case(c, larg) * echelle;
                    let cw = larg * echelle.max(0.6);
                    let cx = r.x0 + aire / 2.0;
                    let rr = R::new(cx - cw / 2.0, yy, cx + cw / 2.0, yy + ch);
                    case(&mut tr, c, &rr, bonus);
                    let s = rr.w().min(rr.h());
                    let dedans = R::new(rr.cx() - s * 0.2, rr.cy() - s * 0.2, rr.cx() + s * 0.2, rr.cy() + s * 0.2);
                    tr.plan.panneaux.push(Panneau { nom: etiquette(c).to_string(), zone, rect: rr, dedans, forme: c.forme() });
                    yy += ch + gap * echelle;
                }
                y += bh + gap;
            }
        }
    }
}

/// Une planche dans le rectangle `r` (étirée à sa taille : la rangée lui donne déjà son ratio), ses miroirs ; ses touches en panneaux
/// `nom.touche`, celle qui est active avec deux anneaux de plus.
fn poser_planche(tr: &mut Trace, q: &Planche, p: &Pose, r: &R, e: &Etat, nom: &str) {
    let m = |pt: &[f64; 2]| {
        let x = if p.miroir_h { 100.0 - pt[0] } else { pt[0] };
        let y = if p.miroir_v { 100.0 - pt[1] } else { pt[1] };
        [r.x0 + x / 100.0 * r.w(), r.y0 + y / 100.0 * r.h()]
    };
    let base = tr.base;
    for t in &q.traits {
        tr.ligne(t.pts.iter().map(m).collect(), t.ferme, base);
    }
    for (tn, b) in &q.touches {
        let (a, c) = (m(&[b[0], b[1]]), m(&[b[2], b[3]]));
        let rt = R::new(a[0].min(c[0]), a[1].min(c[1]), a[0].max(c[0]), a[1].max(c[1]));
        let pn = format!("{nom}.{tn}");
        if e.actif.as_deref() == Some(pn.as_str()) {
            let d = (rt.w().min(rt.h()) * 0.14).max(1.5);
            tr.ligne(rect_pts(&R::new(rt.x0 - d, rt.y0 - d, rt.x1 + d, rt.y1 + d)), true, ECLAT_FOCUS);
            tr.ligne(rect_pts(&rt.retrait(d)), true, ECLAT_FOCUS);
        }
        tr.plan.panneaux.push(Panneau { nom: pn, zone: tr.zone, rect: rt, dedans: rt, forme: None });
    }
}

/// Un glyphe d'une rangée dans son rectangle : une planche, une pile, ou un glyphe du codec (le wormion avec son carré et ses koins,
/// comme dans une colonne) ; son panneau porte son étiquette.
#[allow(clippy::too_many_arguments)]
fn cellule(plan: &mut Plan, c: &Glyphe, rr: &R, zone: Zone, base: f64, e: &Etat, bonus: u32, gap: f64) {
    let nom = etiquette(c).to_string();
    if pose_de(c).is_none() && nom == "pile" {
        let kids = c.enfants();
        let s: f64 = kids.iter().map(|k| 1.0 / ratio_de(k)).sum::<f64>().max(1e-9);
        let hh = (rr.h() - gap * kids.len().saturating_sub(1) as f64).max(1.0);
        let mut y = rr.y0;
        for k in kids {
            let h = hh * (1.0 / ratio_de(k)) / s;
            let w = (h * ratio_de(k)).min(rr.w());
            cellule(plan, k, &R::new(rr.cx() - w / 2.0, y, rr.cx() + w / 2.0, y + h), zone, base, e, bonus, gap);
            y += h + gap;
        }
        return;
    }
    let mut tr = Trace { plan, zone, base };
    match pose_de(c) {
        Some(p) => match planches::planche(&p.nom) {
            Some(q) => poser_planche(&mut tr, q, &p, rr, e, &nom),
            // une planche qui n'existe pas : une trace visible, jamais une erreur
            None => tr.ligne(rect_pts(rr), true, base * 0.4),
        },
        None => match c.forme() {
            Some(Forme::Wormion) | Some(Forme::Koin) => case(&mut tr, c, rr, bonus),
            _ => {
                if let Ok(n) = c.normalize() {
                    codec_dans(&mut tr, &n, rr);
                }
            }
        },
    }
    let s = rr.w().min(rr.h()) * 0.2;
    tr.plan.panneaux.push(Panneau { nom, zone, rect: *rr, dedans: rr.retrait(s), forme: c.forme() });
}

/// Les hauteurs naturelles des rangées d'un bandeau à la largeur `w` (chaque rangée remplit la largeur).
fn rangees_hauteurs(g: &Glyphe, w: f64, gap: f64) -> Vec<f64> {
    g.enfants()
        .iter()
        .filter(|r| etiquette(r) == "rangee")
        .map(|r| {
            let n = r.enfants().len().max(1);
            let s: f64 = r.enfants().iter().map(ratio_de).sum::<f64>().max(0.1);
            ((w - gap * (n - 1) as f64) / s).max(1.0)
        })
        .collect()
}

/// Les rangées d'un bandeau dans `r`, de haut en bas, chacune centrée, à `echelle` de leur taille naturelle.
#[allow(clippy::too_many_arguments)]
fn rangees(plan: &mut Plan, g: &Glyphe, zone: Zone, r: &R, hs: &[f64], echelle: f64, gap: f64, e: &Etat, bonus: u32) {
    let base = if e.focus == Some(zone) { ECLAT_FOCUS } else { ECLAT };
    let gw = gap * echelle;
    let mut y = r.y0;
    for (row, h0) in g.enfants().iter().filter(|x| etiquette(x) == "rangee").zip(hs) {
        let h = h0 * echelle;
        let cells = row.enfants();
        let largeur = cells.iter().map(|c| ratio_de(c) * h).sum::<f64>() + gw * cells.len().saturating_sub(1) as f64;
        let mut x = r.cx() - largeur / 2.0;
        for c in cells {
            let cw = ratio_de(c) * h;
            cellule(plan, c, &R::new(x, y, x + cw, y + h), zone, base, e, bonus, gw);
            x += cw + gw;
        }
        y += h + gw;
    }
}

/// Le X du xer seul, centré en (`cx`, `cy`), demi-largeur `s`, `n` arcs : le glyphe du mode xeroction, en icône.
pub fn x_seul(cx: f64, cy: f64, s: f64, n: u32, eclat: f64) -> Vec<Ligne> {
    let mut plan = Plan::default();
    let mut tr = Trace { plan: &mut plan, zone: Zone::Centre, base: eclat };
    x_du_xer(&mut tr, cx, cy, s, n);
    plan.lignes
}

/// Un glyphe du codec (une notation) mis dans le carré `r`, en lignes : une icône dessinée par le codec lui-même.
pub fn glyphe_seul(n: &Noeud, r: R, eclat: f64) -> Vec<Ligne> {
    let mut plan = Plan::default();
    let mut tr = Trace { plan: &mut plan, zone: Zone::Centre, base: eclat };
    codec_dans(&mut tr, n, &r);
    plan.lignes
}

/// Le cadre à la taille `w` × `h` (en points, l'origine en haut à gauche).
pub fn disposer(c: &Cadre, w: f64, h: f64, e: &Etat) -> Plan {
    let mut plan = Plan { bonus: e.bonus.unwrap_or_else(|| bonus_pour(w, h)), ..Default::default() };
    let bonus = plan.bonus;
    let m = 6.0;
    let gap = 8.0;
    let fen = R::new(m, m, w - m, h - m);
    let petit = w.min(h);
    // en portrait (le téléphone, le format de ses dessins), les bandeaux prennent un cinquième de la hauteur chacun, comme dans xer-2
    let portrait = h > w * 1.25;
    let mut h_haut = if c.haut.is_none() { 0.0 } else if portrait { h * 0.2 } else { (h * 0.13).clamp(54.0, 124.0) };
    let mut h_bas = if c.bas.is_none() { 0.0 } else if portrait { h * 0.21 } else { (h * 0.115).clamp(50.0, 112.0) };
    // les bandeaux en rangées (ses téléphones) : leur hauteur naturelle à la largeur de la fenêtre, réduite ensemble s'il manque de la
    // place (le centre, s'il y en a un, garde un cinquième de la hauteur)
    let pile_haut = c.haut.as_ref().filter(|g| est_pile(g));
    let pile_bas = c.bas.as_ref().filter(|g| est_pile(g));
    let gap_r = (fen.w() * 0.012).clamp(2.0, 8.0);
    let hs_haut = pile_haut.map(|g| rangees_hauteurs(g, fen.w(), gap_r)).unwrap_or_default();
    let hs_bas = pile_bas.map(|g| rangees_hauteurs(g, fen.w(), gap_r)).unwrap_or_default();
    let naturel = |hs: &[f64]| if hs.is_empty() { 0.0 } else { hs.iter().sum::<f64>() + gap_r * (hs.len() - 1) as f64 };
    let (nh, nb) = (naturel(&hs_haut), naturel(&hs_bas));
    let mut echelle_r = 1.0;
    if nh + nb > 0.0 {
        let fixe = (if c.haut.is_some() { gap } else { 0.0 })
            + (if c.bas.is_some() { gap } else { 0.0 })
            + (if pile_haut.is_none() { h_haut } else { 0.0 })
            + (if pile_bas.is_none() { h_bas } else { 0.0 })
            + (if c.centre.is_some() { fen.h() * 0.2 } else { 0.0 });
        echelle_r = ((fen.h() - fixe).max(0.0) / (nh + nb)).min(1.0);
        if pile_haut.is_some() {
            h_haut = nh * echelle_r;
        }
        if pile_bas.is_some() {
            h_bas = nb * echelle_r;
        }
    }
    let l_col = (w * 0.17).clamp(132.0, 270.0);
    let y_mil0 = fen.y0 + if h_haut > 0.0 { h_haut + gap } else { 0.0 };
    let y_mil1 = (fen.y1 - if h_bas > 0.0 { h_bas + gap } else { 0.0 }).max(y_mil0);

    // les bandeaux et les coins
    let coin_l = |hb: f64| (hb * 0.86).min(petit * if portrait { 0.25 } else { 0.16 });
    for (bande, zone, hb, haut) in [(&c.haut, Zone::Haut, h_haut, true), (&c.bas, Zone::Bas, h_bas, false)] {
        let Some(g) = bande else { continue };
        if est_pile(g) {
            continue;
        }
        let focus = e.focus == Some(zone);
        let mut tr = Trace { plan: &mut plan, zone, base: if focus { ECLAT_FOCUS } else { ECLAT } };
        let octo = g.forme() == Some(Forme::Kion) && cotes(g) >= 5;
        let l = coin_l(hb);
        // un octogone laisse la place des coins dans ses coins coupés ; une autre forme s'écarte des coins
        let ecart = if octo || c.coins.is_empty() { 0.0 } else { l + gap };
        let r = if haut { R::new(fen.x0 + ecart, fen.y0, fen.x1 - ecart, fen.y0 + hb) } else { R::new(fen.x0 + ecart, fen.y1 - hb, fen.x1 - ecart, fen.y1) };
        let (iw, ih) = (r.w() * 0.44, (r.h() * 0.5).max(30.0).min(r.h() - 8.0));
        let dedans = if haut {
            R::new(r.cx() - iw / 2.0, r.cy() - ih / 2.0, r.cx() + iw / 2.0, r.cy() + ih / 2.0)
        } else {
            R::new(r.cx() - iw / 2.0, r.y0, r.cx() + iw / 2.0, r.y0 + ih)
        };
        let coupe = if haut { [true, true, false, false] } else { [false, false, true, true] };
        let n = (anneaux(g) + bonus + u32::from(focus)).min(9);
        // l'octogone : la coupe passe à `gap` de l'hypoténuse du koin du coin
        let mut gg = g.clone();
        if octo {
            gg.n = Some(8.0);
        }
        let c_oct = l + gap * std::f64::consts::SQRT_2;
        if octo {
            // le premier anneau avec la coupe exacte des coins, les suivants vers l'intérieur
            let pts0 = chanfrein(&r, c_oct, coupe);
            let e0 = tr.eclat(0, n);
            tr.ligne(pts0, true, e0);
            if n > 1 {
                let r1 = r.lerp(&dedans, 1.0 / n as f64);
                let mut sous = Trace { plan: tr.plan, zone, base: tr.base * (1.0 - 0.42 / n as f64) };
                anneaux_dans(&mut sous, &gg, &r1, &dedans, n - 1, coupe, !haut);
            }
        } else {
            anneaux_dans(&mut tr, &gg, &r, &dedans, n, coupe, !haut);
        }
        plan.panneaux.push(Panneau { nom: if haut { "haut".into() } else { "bas".into() }, zone, rect: r, dedans: dedans.retrait(2.0), forme: g.forme() });
        // les koins de ce bandeau
        for (k, g) in c.coins.iter().enumerate() {
            let k = k as u8;
            if (k < 2) != haut {
                continue;
            }
            let zone = Zone::Coin(k);
            let mut tr = Trace { plan: &mut plan, zone, base: ECLAT * 1.15 };
            let n = (anneaux(g) + bonus).min(8);
            let t = koin_de_coin(&fen, k, l);
            match g.forme() {
                Some(Forme::Koin) | None => triangles(&mut tr, t, n),
                _ => {
                    let s = l * 0.8;
                    let (x, y) = (if k % 2 == 0 { fen.x0 } else { fen.x1 - s }, if k < 2 { fen.y0 } else { fen.y1 - s });
                    case(&mut tr, g, &R::new(x, y, x + s, y + s), bonus);
                }
            }
        }
    }
    // les koins sans bandeau (un bandeau en rangées n'en est pas un : ses koins sont ceux d'un téléphone, plus grands)
    let haut_b = c.haut.is_some() && pile_haut.is_none();
    let bas_b = c.bas.is_some() && pile_bas.is_none();
    if !haut_b || !bas_b {
        let l = if pile_haut.is_some() || pile_bas.is_some() { (fen.w() * 0.15).min(fen.h() * 0.12) } else { petit * 0.08 };
        for (k, g) in c.coins.iter().enumerate() {
            let k = k as u8;
            if (k < 2 && haut_b) || (k >= 2 && bas_b) {
                continue;
            }
            let mut tr = Trace { plan: &mut plan, zone: Zone::Coin(k), base: ECLAT };
            triangles(&mut tr, koin_de_coin(&fen, k, l), (anneaux(g) + bonus).min(8));
        }
    }
    // les bandeaux en rangées
    for (g, zone, r, hs) in [
        (pile_haut, Zone::Haut, R::new(fen.x0, fen.y0, fen.x1, fen.y0 + h_haut), &hs_haut),
        (pile_bas, Zone::Bas, R::new(fen.x0, fen.y1 - h_bas, fen.x1, fen.y1), &hs_bas),
    ] {
        if let Some(g) = g {
            rangees(&mut plan, g, zone, &r, hs, echelle_r, gap_r, e, bonus);
        }
    }

    // les colonnes
    let x_mil0 = fen.x0 + if c.gauche.is_some() { l_col + gap } else { 0.0 };
    let x_mil1 = fen.x1 - if c.droite.is_some() { l_col + gap } else { 0.0 };
    if let Some(g) = &c.gauche {
        colonne(&mut plan, g, &R::new(fen.x0, y_mil0, fen.x0 + l_col, y_mil1), Zone::Gauche, e, bonus);
    }
    if let Some(g) = &c.droite {
        colonne(&mut plan, g, &R::new(fen.x1 - l_col, y_mil0, fen.x1, y_mil1), Zone::Droite, e, bonus);
    }

    // le centre
    let centre = R::new(x_mil0, y_mil0, x_mil1, y_mil1);
    let focus = e.focus == Some(Zone::Centre);
    let mut tr = Trace { plan: &mut plan, zone: Zone::Centre, base: if focus { ECLAT_FOCUS } else { ECLAT } };
    let g = c.centre.clone().unwrap_or_default();
    let koins: Vec<&Glyphe> = g.enfants().iter().filter(|k| k.forme() == Some(Forme::Koin)).collect();
    let lk = (centre.w().min(centre.h()) * 0.075).clamp(14.0, 58.0);
    for (k, kg) in koins.iter().take(4).enumerate() {
        triangles(&mut tr, koin_de_coin(&centre.retrait(2.0), k as u8, lk), (anneaux(kg) + bonus).min(6));
    }
    let mut dedans = centre.retrait(if koins.is_empty() { 6.0 } else { lk * 0.5 + 6.0 });
    if e.centre_ouvert {
        let n = 1 + u32::from(focus) + u32::from(focus && e.actif.is_some());
        for j in 0..n {
            let ej = tr.eclat(j, n);
            tr.ligne(rect_pts(&dedans.retrait(j as f64 * 4.0)), true, ej);
        }
        dedans = dedans.retrait((n - 1) as f64 * 4.0 + 8.0);
    } else if c.centre.is_some() {
        let s = centre.w().min(centre.h()) * 0.14;
        match g.forme() {
            Some(Forme::Xer) | None => x_du_xer(&mut tr, centre.cx(), centre.cy(), s, (anneaux(&g) + bonus + u32::from(focus)).min(7)),
            // un centre en portion : l'écran vide de ses téléphones (le contenu s'y pose quand il s'ouvre)
            Some(Forme::Portion) => {}
            Some(_) => {
                let mut n = g.normalize().unwrap_or(Noeud::nu(Forme::Xer, 1, 4, Vec::new()));
                n.c.retain(|k| k.g != Forme::Koin);
                n.d = (n.d + bonus as i32 + i32::from(focus)).min(7);
                codec_dans(&mut tr, &n, &R::new(centre.cx() - s * 1.6, centre.cy() - s * 1.6, centre.cx() + s * 1.6, centre.cy() + s * 1.6));
            }
        }
    }
    plan.panneaux.push(Panneau { nom: "centre".into(), zone: Zone::Centre, rect: centre, dedans, forme: g.forme() });
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_cadre_par_defaut_se_lit() {
        let c = Cadre::defaut();
        assert!(c.notes.is_empty(), "{:?}", c.notes);
        assert!(c.haut.is_some() && c.bas.is_some() && c.gauche.is_some() && c.droite.is_some() && c.centre.is_some());
        assert_eq!(c.coins.len(), 4);
        assert_eq!(c.panneaux_de(Zone::Gauche), ["koins", "wormion", "journal"]);
        assert_eq!(c.panneaux_de(Zone::Droite), ["ploxions", "sablier", "curseur", "ploxion", "fiche"]);
    }

    #[test]
    fn plus_grand_plus_d_anneaux_et_le_focus_en_ajoute_un() {
        let c = Cadre::defaut();
        let petit = disposer(&c, 900.0, 600.0, &Etat::default());
        let grand = disposer(&c, 1440.0, 900.0, &Etat::default());
        assert!(grand.bonus > petit.bonus);
        assert!(grand.lignes.len() > petit.lignes.len());
        let compte = |p: &Plan, z: Zone| p.lignes.iter().filter(|l| l.zone == z).count();
        let f = disposer(&c, 1440.0, 900.0, &Etat { focus: Some(Zone::Gauche), ..Default::default() });
        assert!(compte(&f, Zone::Gauche) > compte(&grand, Zone::Gauche));
        assert!(f.lignes.iter().filter(|l| l.zone == Zone::Gauche).map(|l| l.eclat).fold(0.0, f64::max) > 0.9);
        // tout est dans la fenêtre
        for l in &grand.lignes {
            for p in &l.pts {
                assert!(p[0] >= -0.01 && p[0] <= 1440.01 && p[1] >= -0.01 && p[1] <= 900.01, "{p:?} hors de la fenêtre ({:?})", l.zone);
            }
        }
        for nom in ["haut", "bas", "koins", "wormion", "journal", "ploxions", "sablier", "curseur", "ploxion", "fiche", "centre"] {
            let p = grand.panneau(nom).unwrap_or_else(|| panic!("{nom}"));
            assert!(p.dedans.w() > 0.0 && p.dedans.h() > 0.0, "{nom}");
        }
    }

    #[test]
    fn les_cadres_livres_se_lisent() {
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("cadres");
        let mut n = 0;
        for f in std::fs::read_dir(&d).unwrap() {
            let f = f.unwrap().path();
            if f.extension().and_then(|e| e.to_str()) == Some("glyphes") {
                let c = Cadre::lire(&std::fs::read_to_string(&f).unwrap()).unwrap_or_else(|e| panic!("{} : {e}", f.display()));
                assert!(c.notes.is_empty(), "{} : {:?}", f.display(), c.notes);
                let p = disposer(&c, 1440.0, 900.0, &Etat::default());
                assert!(p.lignes.len() > 40 && p.panneau("centre").is_some());
                n += 1;
            }
        }
        assert!(n >= 2);
    }

    #[test]
    fn un_autre_rice_change_le_cadre() {
        let a = disposer(&Cadre::defaut(), 1440.0, 900.0, &Etat::default());
        let c = Cadre::lire("# un autre\nX[p3:haut o3 o3 o3 o3 p2:gauche[o4:wormion p1:koins] x~5:centre p1:droite[p1:ploxions] k3:bas~4]").unwrap();
        assert!(c.notes.is_empty(), "{:?}", c.notes);
        let b = disposer(&c, 1440.0, 900.0, &Etat::default());
        assert_ne!(a.lignes, b.lignes);
        assert!(b.panneau("sablier").is_none() && b.panneau("koins").is_some());
        assert!(Cadre::lire("k4").is_err());
        assert!(Cadre::lire("X[k8:haut~3").is_err());
        let n = Cadre::lire("X[p1:nimporte k k k k k]").unwrap().notes;
        assert_eq!(n.len(), 2, "{n:?}");
    }
}
