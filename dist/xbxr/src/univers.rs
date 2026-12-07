//! Le monde procédural selon le boson de Higgs (RS-7, lore de 2020 : « le boson de Higgs définit le NUMÉRO de l'univers » ; Rosa :
//! « vous vous déplacez de l'univers H702 à l'univers A304 » ; « Higgs nul = pas de masse = seule voie : la vitesse de la lumière »).
//!
//! Un univers a un code : une lettre + 3 chiffres (« H702 »). Le nombre n (0 à 999) donne le facteur de Higgs h = v / v_nous, où v est la
//! valeur dans le vide du champ de Higgs (v_nous ≈ 246 GeV dans notre univers). La lettre choisit la famille de mécanique (v0 : toutes
//! « cubique ») et entre dans la graine du bruit. Le même code donne toujours le même monde, bloc par bloc.
//!
//! Ce module n'utilise pas Bevy : il se teste seul (`cargo test --lib --no-default-features`) et sert aussi l'aperçu (src/bin/apercu.rs).
//!
//! Deux sortes de commentaires, séparées exprès :
//!   ● RÉEL : de la physique (avec, quand c'est un ordre de grandeur ou un modèle jouet, la mention « à vérifier ») ;
//!   ◇ JEU : une invention de jeu, assumée, qui traduit le réel en règles jouables.
//!
//! 1 bloc = 1 bion de 16 mm dans le lore.

use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};

/* ------------------------------------------------------------------ les constantes du réel */

/// ● RÉEL : la valeur dans le vide du champ de Higgs dans notre univers, v ≈ 246,22 GeV.
pub const V_NOUS_GEV: f64 = 246.22;
/// ● RÉEL : la masse de l'électron, 0,511 MeV. Elle vient du couplage de Yukawa au Higgs : m_e = y_e · v / √2, donc m_e ∝ v.
pub const M_ELECTRON_MEV: f64 = 0.510_999;
/// ● RÉEL : le rayon de Bohr a₀ = ħ / (m_e · c · α) ≈ 52,9 pm : la taille d'un atome d'hydrogène. a₀ ∝ 1 / m_e ∝ 1 / v.
pub const RAYON_BOHR_PM: f64 = 52.918;
/// ● RÉEL : la masse du proton, 938,27 MeV. Elle vient SURTOUT de la force forte (l'énergie des gluons et du confinement, échelle
/// Λ_QCD), pas du Higgs : les quarks u et d n'y comptent que pour quelques pour cent.
pub const M_PROTON_MEV: f64 = 938.272;
/// ● RÉEL (ordre de grandeur, à vérifier) : la part du proton qui vient des masses des quarks u, d (le « terme sigma » pion-nucléon),
/// σ_πN ≈ 40 à 60 MeV. C'est la seule part du proton qui suit le Higgs.
pub const SIGMA_PI_N_MEV: f64 = 50.0;

/// Le seuil bas de la fenêtre « habitable » (voir `delta_np_mev`) : en dessous, le proton est plus lourd que le neutron (à vérifier).
pub const SEUIL_NEUTRONS: f64 = 0.4;
/// Le seuil haut : au-dessus, les neutrons, même liés dans les noyaux, se désintègrent (à vérifier).
pub const SEUIL_HYDROGENE: f64 = 5.0;

/// ● RÉEL (modèle jouet, à vérifier) : la différence de masse neutron moins proton, en MeV, selon h.
///
/// Δ = m_n − m_p ≈ 1,293 MeV aujourd'hui = une part « quarks » (m_d − m_u, qui suit le Higgs : ≈ +2,3 MeV × h) moins une part
/// électromagnétique (le proton est chargé, ça le rend plus lourd : ≈ −1,0 MeV, qui ne dépend pas du Higgs). Les deux parts viennent de
/// calculs sur réseau (ordres de grandeur ; à vérifier, par ex. BMW 2015, Science 347, 1452).
///
/// Ce que ça dit, d'après Agrawal, Barr, Donoghue, Seckel, « The anthropic principle and the mass scale of the Standard Model »,
/// Phys. Rev. D 57, 5480 (1998) (les chiffres sont des ordres de grandeur, À VÉRIFIER dans l'article) :
///   ● h petit : Δ devient négatif (ici vers h ≈ 0,44), le proton devient plus lourd que le neutron ; un peu avant déjà (ici vers
///     h ≈ 0,56, quand Δ < m_e), l'atome d'hydrogène capture son électron (p + e → n + ν) : plus d'hydrogène, un monde de neutrons,
///     sans chimie. Le jeu prend le seuil rond h ≈ 0,4 (`SEUIL_NEUTRONS`).
///   ● h grand : Δ grandit ; quand il dépasse l'énergie de liaison des neutrons dans les noyaux (quelques MeV, ~8 MeV par nucléon dans
///     les noyaux moyens ; ici vers h ≈ 4 à 5), même les neutrons liés se désintègrent en protons : il ne reste que l'hydrogène, pas de
///     chimie complexe. Le jeu prend h ≈ 5 (`SEUIL_HYDROGENE`).
pub fn delta_np_mev(h: f64) -> f64 { 2.29 * h - 1.0 }

/* ------------------------------------------------------------------ les régimes, les familles, les blocs */

/// Ce que devient la matière selon h (● la frontière est réelle, à l'ordre de grandeur près ; ◇ ce qu'on en voit est du jeu).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Regime {
    /// h = 0 : aucune particule élémentaire n'a de masse ; tout va à la vitesse de la lumière. ◇ des rubans de lumière, pas de sol, pas de
    /// gravité ; le joueur flotte à vitesse fixe (il ne peut pas s'arrêter : la seule voie est la vitesse de la lumière).
    Lumiere,
    /// 0 < h < 0,4 : le proton est plus lourd que le neutron, l'hydrogène ne tient pas ; un monde de neutrons, sans chimie.
    /// ◇ un terrain sombre, très dense, presque plat, aucune eau.
    Neutrons,
    /// 0,4 ≤ h ≤ 5 : la fenêtre habitable : la chimie, l'eau, la vie. ◇ des continents, des mers, des biomes, des grottes.
    Chimie,
    /// h > 5 : les neutrons liés se désintègrent ; l'hydrogène seul. ◇ des nuages et des îles de glace dans le vide.
    Hydrogene,
}

impl Regime {
    pub fn depuis_h(h: f64) -> Regime {
        if h <= 0.0 { Regime::Lumiere } else if h < SEUIL_NEUTRONS { Regime::Neutrons } else if h <= SEUIL_HYDROGENE { Regime::Chimie } else { Regime::Hydrogene }
    }
    pub fn nom(self) -> &'static str {
        match self { Regime::Lumiere => "lumière", Regime::Neutrons => "neutrons", Regime::Chimie => "chimie", Regime::Hydrogene => "hydrogène" }
    }
    /// un glyphe (jamais d'emoji) : des contours, sans remplissage
    pub fn signe(self) -> &'static str {
        match self { Regime::Lumiere => "✧", Regime::Neutrons => "⊙", Regime::Chimie => "◎", Regime::Hydrogene => "○" }
    }
}

/// ◇ JEU : la famille de mécanique d'un univers, choisie par la lettre du code (le lore : chaque univers a SA mécanique : sans masse,
/// sans lumière, sans son, cubique, fractal, 2D…). La table est extensible : v0 n'a que « cubique » (toutes les lettres y tombent),
/// mais la lettre entre déjà dans la graine, donc A500 et B500 sont deux mondes différents de la même physique.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Famille {
    /// des blocs, comme Minecraft (v0)
    Cubique,
    // à venir (chaque famille changera le rendu ou les règles, pas la physique de h) :
    // SansLumiere (on voit au son, à l'écho), SansSon, Fractal (des blocs dans les blocs : le cubion 3 × 3 × 3), Plat2D (une seule couche),
    // SansMasse (la mécanique de Lumière, mais pour toute la lettre)
}

impl Famille {
    pub fn depuis_lettre(lettre: char) -> Famille {
        match lettre {
            /* v0 : toutes les lettres ; la table se remplira lettre par lettre */
            _ => Famille::Cubique,
        }
    }
    pub fn nom(self) -> &'static str { match self { Famille::Cubique => "cubique" } }
}

/// Un bloc du monde (1 bloc = 1 bion de 16 mm).
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Bloc {
    #[default]
    Vide = 0,
    Roche,
    Terre,
    Herbe,
    Sable,
    Neige,
    Glace,
    Eau,
    Nuage,
    Neutronium,
    Lumiere,
}

impl Bloc {
    pub const TOUS: [Bloc; 11] = [Bloc::Vide, Bloc::Roche, Bloc::Terre, Bloc::Herbe, Bloc::Sable, Bloc::Neige, Bloc::Glace, Bloc::Eau, Bloc::Nuage,
        Bloc::Neutronium, Bloc::Lumiere];
    pub fn depuis_u8(b: u8) -> Bloc { Bloc::TOUS.get(b as usize).copied().unwrap_or(Bloc::Vide) }
    /// on s'y cogne (l'eau, les nuages, la lumière se traversent)
    pub fn solide(self) -> bool { !matches!(self, Bloc::Vide | Bloc::Eau | Bloc::Nuage | Bloc::Lumiere) }
    /// on ne voit pas à travers (le maillage cache les faces entre deux blocs opaques)
    pub fn opaque(self) -> bool { !matches!(self, Bloc::Vide | Bloc::Eau | Bloc::Nuage) }
    /// dessiné à part, en transparence
    pub fn translucide(self) -> bool { matches!(self, Bloc::Eau | Bloc::Nuage) }
    pub fn nom(self) -> &'static str {
        match self { Bloc::Vide => "vide", Bloc::Roche => "roche", Bloc::Terre => "terre", Bloc::Herbe => "herbe", Bloc::Sable => "sable",
            Bloc::Neige => "neige", Bloc::Glace => "glace", Bloc::Eau => "eau", Bloc::Nuage => "nuage", Bloc::Neutronium => "neutronium",
            Bloc::Lumiere => "lumière" }
    }
    /// la teinte des traits (chill-tekk : des traits pâles sur fond noir ; la face elle-même reste sombre), RGBA 0..1
    pub fn teinte(self) -> [f32; 4] {
        match self {
            Bloc::Vide => [0.0, 0.0, 0.0, 0.0],
            Bloc::Roche => [0.62, 0.64, 0.72, 1.0],
            Bloc::Terre => [0.78, 0.62, 0.46, 1.0],
            Bloc::Herbe => [0.40, 0.95, 0.72, 1.0],
            Bloc::Sable => [0.96, 0.86, 0.60, 1.0],
            Bloc::Neige => [0.92, 0.95, 1.0, 1.0],
            Bloc::Glace => [0.60, 0.86, 1.0, 1.0],
            Bloc::Eau => [0.30, 0.58, 1.0, 0.55],
            Bloc::Nuage => [0.86, 0.88, 0.96, 0.30],
            Bloc::Neutronium => [0.50, 0.42, 0.78, 1.0],
            Bloc::Lumiere => [1.0, 0.97, 0.82, 1.0],
        }
    }
}

/* ------------------------------------------------------------------ les règles de jeu dérivées de h */

/// ◇ JEU : les règles du monde, dérivées de h. Toutes les longueurs sont en blocs.
#[derive(Clone, Debug)]
pub struct Regles {
    /// la gravité, en blocs / s² (0 dans Lumière)
    pub gravite: f32,
    /// la vitesse du saut, en blocs / s
    pub saut: f32,
    /// la densité de la matière, relative à la nôtre
    pub densite: f64,
    /// l'échelle horizontale des structures (la taille d'une colline), en blocs
    pub echelle: f64,
    /// le relief : l'écart de hauteur typique, en blocs
    pub relief: f64,
    /// le niveau de la mer (Chimie seulement)
    pub mer: Option<i64>,
    /// 0..1 : combien d'îles flottantes au-dessus du terrain (Chimie, quand h descend sous 1)
    pub iles: f64,
    /// la vitesse fixe du vol dans Lumière, en blocs / s (le « c » du jeu)
    pub vitesse_lumiere: f32,
}

/// ◇ JEU : la gravité de notre univers (h = 1), en blocs / s² (Minecraft est vers 32 ; un peu plus doux ici).
pub const GRAVITE_NOUS: f32 = 24.0;
/// ◇ JEU : la hauteur d'un saut dans notre univers, en blocs.
pub const SAUT_NOUS: f32 = 1.25;

impl Regles {
    pub fn depuis(h: f64, regime: Regime) -> Regles {
        /* ◇ JEU : la gravité ∝ h, bornée (0,25 à 2,5 fois la nôtre).
           ● RÉEL, à l'opposé : la masse de la matière ordinaire vient surtout des protons et des neutrons, donc de la force forte ;
           la gravité d'une planète ne changerait presque pas avec h. Le jeu exagère exprès pour qu'on SENTE le Higgs. */
        let gravite = if regime == Regime::Lumiere { 0.0 } else { GRAVITE_NOUS * (h as f32).clamp(0.25, 2.5) };
        /* ◇ JEU : le saut monte moins haut quand la gravité est forte, mais pas autant que la physique le dirait (sinon on ne
           sortirait plus d'un trou) : H = 1,25 × √(g_nous / g) ; v = √(2 g H). */
        let saut = if gravite > 0.0 { let hs = SAUT_NOUS * (GRAVITE_NOUS / gravite).sqrt(); (2.0 * gravite * hs).sqrt() } else { 0.0 };
        /* ● RÉEL : la taille des atomes (rayon de Bohr) ∝ 1/h ; la densité de la matière ordinaire ∝ m_p / a₀³, donc elle croît avec h
           (presque comme h³, puisque m_p bouge peu). ◇ JEU : on garde « densité ∝ h » (le cube serait injouable). */
        let densite = h;
        /* ◇ JEU : l'échelle des structures ∝ 1/h (des atomes plus grands, des collines plus larges) ; le relief ∝ 1/√h (plus haut, plus
           aéré quand h descend ; plus plat, plus compact quand h monte). */
        let echelle = if h > 0.0 { (96.0 / h).clamp(12.0, 400.0) } else { 40.0 };
        let relief = match regime {
            Regime::Chimie => (28.0 / h.sqrt()).clamp(8.0, 64.0),
            /* ◇ JEU : le monde de neutrons s'effondre : presque plat, quel que soit h */
            Regime::Neutrons => 3.0,
            _ => 0.0,
        };
        let mer = if regime == Regime::Chimie { Some(0) } else { None };
        let iles = if regime == Regime::Chimie { ((1.0 - h) / 0.6).clamp(0.0, 1.0) } else { 0.0 };
        Regles { gravite, saut, densite, echelle, relief, mer, iles, vitesse_lumiere: 12.0 }
    }
}

/* ------------------------------------------------------------------ l'univers */

/// Ce qu'une colonne (x, z) sait d'avance : sa surface et son climat (calculés une fois pour toute la colonne).
#[derive(Clone, Copy, Debug)]
pub struct Colonne {
    /// la hauteur du dernier bloc du sol (None : pas de sol, dans Lumière et Hydrogène)
    pub sol: Option<i64>,
    /// -1 froid .. +1 chaud (Chimie)
    pub climat: f32,
    /// une île de glace dans le vide (Hydrogène) : du bas au haut, en lentille (le dessus presque plat, le dessous en pointe)
    pub ile: Option<(i64, i64)>,
}

pub struct Univers {
    /// le code normalisé : une lettre majuscule + 3 chiffres
    pub code: String,
    pub lettre: char,
    pub n: u16,
    /// le facteur de Higgs h = v / v_nous
    pub h: f64,
    pub regime: Regime,
    pub famille: Famille,
    /// la graine du bruit : un hachage stable du code
    pub graine: u64,
    pub regles: Regles,
    relief: FastNoiseLite,
    continent: FastNoiseLite,
    climat: FastNoiseLite,
    grotte_a: FastNoiseLite,
    grotte_b: FastNoiseLite,
    iles: FastNoiseLite,
    nuages: FastNoiseLite,
    ruban_a: FastNoiseLite,
    ruban_b: FastNoiseLite,
}

/// ◇ JEU : h selon n, sur une échelle logarithmique : h = 10^((n − 500) / 250), et h = 0 exactement pour n = 000.
/// n = 500 → h = 1 (notre univers) ; n = 250 → 0,1 ; n = 750 → 10 ; n = 001 → ≈ 0,01 ; n = 999 → ≈ 99. Monotone.
/// Les seuils : h < 0,4 ⇔ n ≤ 400 ; h > 5 ⇔ n ≥ 675.
pub fn h_depuis_n(n: u16) -> f64 {
    if n == 0 { 0.0 } else { 10f64.powf((n as f64 - 500.0) / 250.0) }
}

/// FNV-1a 64 bits : stable d'une version à l'autre, d'une machine à l'autre (la même que les recettes du jeu)
pub fn hache(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() { h ^= b as u64; h = h.wrapping_mul(0x0100_0000_01b3); }
    h
}

/// splitmix64 : une graine par bruit, tirée de la graine de l'univers
fn melange(graine: u64, k: u64) -> u64 {
    let mut z = graine.wrapping_add(k.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn bruit(graine: u64, k: u64, octaves: i32) -> FastNoiseLite {
    let mut n = FastNoiseLite::with_seed(melange(graine, k) as i32);
    n.set_noise_type(Some(NoiseType::OpenSimplex2));
    /* la fréquence reste 1 : les coordonnées sont divisées à la main, en f64 (la précision loin de l'origine) */
    n.set_frequency(Some(1.0));
    if octaves > 1 {
        n.set_fractal_type(Some(FractalType::FBm));
        n.set_fractal_octaves(Some(octaves));
    }
    n
}

impl Univers {
    /// « H702 » (ou « h702 », espaces autour permis) : une lettre + 3 chiffres.
    pub fn depuis_code(code: &str) -> Result<Univers, String> {
        let c: Vec<char> = code.trim().chars().collect();
        if c.len() != 4 { return Err(format!("« {} » : une lettre + 3 chiffres", code.trim())); }
        let lettre = c[0].to_ascii_uppercase();
        if !lettre.is_ascii_uppercase() { return Err(format!("« {} » : d'abord une lettre", code.trim())); }
        let mut n: u16 = 0;
        for d in &c[1..] {
            let Some(v) = d.to_digit(10) else { return Err(format!("« {} » : 3 chiffres après la lettre", code.trim())) };
            n = n * 10 + v as u16;
        }
        Ok(Univers::depuis(lettre, n))
    }

    /// un univers par sa lettre (A à Z) et son nombre (0 à 999)
    pub fn depuis(lettre: char, n: u16) -> Univers {
        let lettre = lettre.to_ascii_uppercase();
        let n = n.min(999);
        let code = format!("{}{:03}", lettre, n);
        let h = h_depuis_n(n);
        let regime = Regime::depuis_h(h);
        let graine = hache(&code);
        let regles = Regles::depuis(h, regime);
        Univers {
            famille: Famille::depuis_lettre(lettre),
            relief: bruit(graine, 1, 5),
            continent: bruit(graine, 2, 3),
            climat: bruit(graine, 3, 2),
            grotte_a: bruit(graine, 4, 1),
            grotte_b: bruit(graine, 5, 1),
            iles: bruit(graine, 6, 3),
            nuages: bruit(graine, 7, 3),
            ruban_a: bruit(graine, 8, 1),
            ruban_b: bruit(graine, 9, 1),
            code, lettre, n, h, regime, graine, regles,
        }
    }

    /// un code au hasard, tiré d'un nombre quelconque (le « cocon » du jeu)
    pub fn au_hasard(sel: u64) -> Univers {
        let z = melange(sel, 0xc0c0);
        Univers::depuis((b'A' + (z % 26) as u8) as char, ((z >> 16) % 1000) as u16)
    }

    /// notre univers (h = 1)
    pub fn nous() -> Univers { Univers::depuis('M', 500) }

    /* ---------------------------------------------- le réel, chiffré (pour le HUD et HIGGS.md) */

    /// ● RÉEL : v dans cet univers, en GeV
    pub fn v_gev(&self) -> f64 { V_NOUS_GEV * self.h }
    /// ● RÉEL : la masse de l'électron ∝ v
    pub fn masse_electron_mev(&self) -> f64 { M_ELECTRON_MEV * self.h }
    /// ● RÉEL : la taille d'un atome ∝ 1 / m_e ; infinie quand h = 0 (pas d'atome du tout)
    pub fn rayon_bohr_pm(&self) -> f64 { if self.h > 0.0 { RAYON_BOHR_PM / self.h } else { f64::INFINITY } }
    /// ● RÉEL (ordre de grandeur, à vérifier) : le proton bouge à peine : seule sa part « quarks » (σ_πN) suit h
    pub fn masse_proton_mev(&self) -> f64 { M_PROTON_MEV + SIGMA_PI_N_MEV * (self.h - 1.0) }

    /* ---------------------------------------------- le monde, bloc par bloc */

    /// la tranche de hauteurs où quelque chose peut exister (hors d'elle : du vide). i64::MIN : la roche descend sans fin.
    pub fn plage_y(&self) -> (i64, i64) {
        match self.regime {
            Regime::Chimie => {
                let haut = self.regles.relief.ceil() as i64 + 2;
                (i64::MIN, if self.regles.iles > 0.0 { self.bande_iles().1 } else { haut })
            }
            Regime::Neutrons => (i64::MIN, 8),
            Regime::Hydrogene => (-48, 72),
            Regime::Lumiere => (-160, 160),
        }
    }

    /// la bande des îles flottantes de Chimie : (bas, haut)
    fn bande_iles(&self) -> (i64, i64) {
        let bas = self.regles.relief.ceil() as i64 + 12;
        (bas, bas + 36)
    }

    /// ce que la colonne (x, z) sait d'avance
    pub fn colonne(&self, x: i64, z: i64) -> Colonne {
        let (xf, zf) = (x as f64, z as f64);
        let e = self.regles.echelle;
        match self.regime {
            Regime::Chimie => {
                /* les continents (grands) et les collines (fbm) ; un peu plus de terre que de mer */
                let c = self.continent.get_noise_2d(xf / (e * 5.0), zf / (e * 5.0)) as f64;
                let r = self.relief.get_noise_2d(xf / e, zf / e) as f64;
                let mut v = 0.6 * c + 0.55 * r + 0.12;
                if v > 0.0 { v = v.powf(1.25); }
                let sol = (self.regles.mer.unwrap_or(0) as f64 + v * self.regles.relief).floor() as i64;
                let climat = self.climat.get_noise_2d(xf / (e * 7.0), zf / (e * 7.0));
                Colonne { sol: Some(sol), climat, ile: None }
            }
            Regime::Neutrons => {
                let r = self.relief.get_noise_2d(xf / e, zf / e) as f64;
                Colonne { sol: Some((r * self.regles.relief).round() as i64), climat: 0.0, ile: None }
            }
            Regime::Hydrogene => {
                /* des îles de glace, rares, en lentilles : plus petites quand h monte (◇ l'échelle ∝ 1/h), à des hauteurs qui varient */
                let s = (160.0 / self.h).clamp(10.0, 40.0);
                let m = self.continent.get_noise_2d(xf / s, zf / s) as f64;
                let ile = if m > 0.22 {
                    let k = m - 0.22;
                    let yc = (22.0 * self.relief.get_noise_2d(xf / (s * 6.0), zf / (s * 6.0)) as f64).round() as i64;
                    Some((yc - (k * 60.0) as i64, yc + (k * 10.0) as i64))
                } else { None };
                Colonne { sol: None, climat: 0.0, ile }
            }
            Regime::Lumiere => Colonne { sol: None, climat: 0.0, ile: None },
        }
    }

    /// le bloc en (x, y, z) : déterministe (le même code donne toujours le même bloc)
    pub fn bloc(&self, x: i64, y: i64, z: i64) -> Bloc {
        let (bas, haut) = self.plage_y();
        if y > haut || y < bas { return Bloc::Vide; }
        let col = self.colonne(x, z);
        self.bloc_colonne(&col, x, y, z)
    }

    /// le bloc en (x, y, z) quand la colonne est déjà connue (la génération des morceaux calcule la colonne une fois)
    pub fn bloc_colonne(&self, col: &Colonne, x: i64, y: i64, z: i64) -> Bloc {
        let (bas, haut) = self.plage_y();
        if y > haut || y < bas { return Bloc::Vide; }
        let (xf, yf, zf) = (x as f64, y as f64, z as f64);
        match self.regime {
            Regime::Chimie => {
                let sol = col.sol.unwrap_or(0);
                let mer = self.regles.mer.unwrap_or(0);
                if y > sol {
                    if y <= mer { return if y == mer && col.climat < -0.35 { Bloc::Glace } else { Bloc::Eau }; }
                    if self.regles.iles > 0.0 && self.ile(x, y, z) {
                        return if self.ile(x, y + 1, z) { Bloc::Roche } else { Bloc::Herbe };
                    }
                    return Bloc::Vide;
                }
                /* les grottes : là où deux bruits passent tous deux par zéro, des tunnels ; ● la matière moins dense quand h descend :
                   ◇ des grottes plus larges */
                if y < sol - 4 {
                    let s = (0.05 / self.h.sqrt()).clamp(0.035, 0.08) as f32;
                    let a = self.grotte_a.get_noise_3d(xf / 28.0, yf / 18.0, zf / 28.0);
                    if a.abs() < s {
                        let b = self.grotte_b.get_noise_3d(xf / 28.0, yf / 18.0, zf / 28.0);
                        if b.abs() < s { return Bloc::Vide; }
                    }
                }
                let desert = col.climat > 0.35;
                let froid = col.climat < -0.35 || sol as f64 > mer as f64 + self.regles.relief * 0.72;
                if y == sol {
                    if sol < mer { return Bloc::Sable; }
                    if sol <= mer + 1 || desert { return Bloc::Sable; }
                    if froid { return Bloc::Neige; }
                    return Bloc::Herbe;
                }
                if y > sol - 4 { return if desert || sol <= mer + 1 { Bloc::Sable } else { Bloc::Terre }; }
                Bloc::Roche
            }
            Regime::Neutrons => {
                if y <= col.sol.unwrap_or(0) { Bloc::Neutronium } else { Bloc::Vide }
            }
            Regime::Hydrogene => {
                if let Some((b, t)) = col.ile { if (b..=t).contains(&y) { return Bloc::Glace; } }
                /* des nuages : larges, plats, entre 24 et 72 */
                if (24..=72).contains(&y) {
                    let g = 1.0 - ((yf - 48.0) / 24.0).abs();
                    let n = self.nuages.get_noise_3d(xf / 64.0, yf / 12.0, zf / 64.0) as f64;
                    if n > 0.72 - 0.24 * g { return Bloc::Nuage; }
                }
                Bloc::Vide
            }
            Regime::Lumiere => {
                /* des rubans : là où deux bruits 3D passent ensemble par zéro, une courbe ; épaissie en ruban */
                let s = 72.0;
                let e = 0.032f32;
                let a = self.ruban_a.get_noise_3d(xf / s, yf / s, zf / s);
                if a.abs() < e {
                    let b = self.ruban_b.get_noise_3d(xf / s, yf / s, zf / s);
                    if b.abs() < e { return Bloc::Lumiere; }
                }
                Bloc::Vide
            }
        }
    }

    /// une île flottante de Chimie en (x, y, z) ?
    fn ile(&self, x: i64, y: i64, z: i64) -> bool {
        let (bas, haut) = self.bande_iles();
        if y < bas || y > haut { return false; }
        let milieu = (bas + haut) as f64 / 2.0;
        let demi = (haut - bas) as f64 / 2.0;
        let f = 1.0 - ((y as f64 - milieu) / demi).abs();
        let d = self.iles.get_noise_3d(x as f64 / 40.0, y as f64 / 14.0, z as f64 / 40.0) as f64;
        d * f > 0.5 - 0.2 * self.regles.iles
    }

    /// le bloc le plus haut de la colonne (x, z) qui n'est pas du vide, et sa hauteur (None : rien dans la plage)
    pub fn dessus(&self, x: i64, z: i64) -> Option<(i64, Bloc)> {
        self.dessus_filtre(x, z, self.plage_y(), |b| b != Bloc::Vide)
    }

    /// le bloc le plus haut de la colonne (x, z), entre les hauteurs `tranche`, qui passe le filtre `garder`
    pub fn dessus_filtre(&self, x: i64, z: i64, tranche: (i64, i64), garder: impl Fn(Bloc) -> bool) -> Option<(i64, Bloc)> {
        let col = self.colonne(x, z);
        let (bas, haut) = self.plage_y();
        let fond = match col.sol { Some(s) => s.min(self.regles.mer.unwrap_or(s)), None => bas }.max(tranche.0);
        let mut y = haut.min(tranche.1);
        while y >= fond {
            let b = self.bloc_colonne(&col, x, y, z);
            if garder(b) { return Some((y, b)); }
            y -= 1;
        }
        None
    }

    /// le bloc solide le plus haut de la colonne (x, z), sans compter l'eau ni les nuages
    pub fn sol_solide(&self, x: i64, z: i64) -> Option<i64> {
        let col = self.colonne(x, z);
        let (bas, haut) = self.plage_y();
        let fond = col.sol.map(|s| s - 8).unwrap_or(bas);
        let mut y = haut;
        while y >= fond {
            if self.bloc_colonne(&col, x, y, z).solide() { return Some(y); }
            y -= 1;
        }
        None
    }

    /// là où le joueur apparaît : sur la terre ferme la plus proche de (0, 0), au-dessus de la mer ; (x, y, z) du bas du joueur
    pub fn point_de_depart(&self) -> [f64; 3] {
        if self.regime == Regime::Lumiere { return [0.5, 0.5, 0.5]; }
        let mer = self.regles.mer.unwrap_or(i64::MIN);
        for r in 0..=64i64 {
            for k in 0..(8 * r).max(1) {
                /* une spirale grossière par anneaux de 6 blocs */
                let a = k as f64 / (8 * r).max(1) as f64 * std::f64::consts::TAU;
                let (x, z) = ((a.cos() * r as f64 * 6.0).round() as i64, (a.sin() * r as f64 * 6.0).round() as i64);
                if let Some(y) = self.sol_solide(x, z) {
                    if y >= mer && !self.bloc(x, y + 1, z).solide() && !self.bloc(x, y + 2, z).solide() {
                        return [x as f64 + 0.5, y as f64 + 1.0, z as f64 + 0.5];
                    }
                }
            }
        }
        [0.5, self.plage_y().1.min(64) as f64 + 2.0, 0.5]
    }
}

/* ------------------------------------------------------------------ les tests */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n_500_est_notre_univers() {
        assert!((h_depuis_n(500) - 1.0).abs() < 1e-12);
        let u = Univers::depuis_code("M500").unwrap();
        assert_eq!(u.regime, Regime::Chimie);
        assert!((u.regles.gravite - GRAVITE_NOUS).abs() < 1e-4);
        assert!((u.masse_electron_mev() - M_ELECTRON_MEV).abs() < 1e-9);
        assert!((u.masse_proton_mev() - M_PROTON_MEV).abs() < 1e-9);
        assert!((delta_np_mev(1.0) - 1.29).abs() < 0.01, "Δ(1) ≈ 1,293 MeV");
    }

    #[test]
    fn n_000_est_la_lumiere() {
        assert_eq!(h_depuis_n(0), 0.0);
        let u = Univers::depuis_code("A000").unwrap();
        assert_eq!(u.regime, Regime::Lumiere);
        assert_eq!(u.regles.gravite, 0.0);
        assert!(u.rayon_bohr_pm().is_infinite());
        assert_eq!(u.point_de_depart(), [0.5, 0.5, 0.5]);
    }

    #[test]
    fn h_monte_avec_n() {
        let mut avant = -1.0;
        for n in 0..=999u16 { let h = h_depuis_n(n); assert!(h > avant, "n = {n}"); avant = h; }
        assert!((h_depuis_n(250) - 0.1).abs() < 1e-12);
        assert!((h_depuis_n(750) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn les_seuils() {
        /* h < 0,4 ⇔ n ≤ 400 ; h > 5 ⇔ n ≥ 675 */
        assert_eq!(Univers::depuis('A', 1).regime, Regime::Neutrons);
        assert_eq!(Univers::depuis('A', 400).regime, Regime::Neutrons);
        assert_eq!(Univers::depuis('A', 401).regime, Regime::Chimie);
        assert_eq!(Univers::depuis('A', 674).regime, Regime::Chimie);
        assert_eq!(Univers::depuis('A', 675).regime, Regime::Hydrogene);
        assert_eq!(Univers::depuis_code("A304").unwrap().regime, Regime::Neutrons);
        assert_eq!(Univers::depuis_code("H702").unwrap().regime, Regime::Hydrogene);
        assert_eq!(Univers::depuis_code("B620").unwrap().regime, Regime::Chimie);
        assert_eq!(Univers::depuis_code("Z999").unwrap().regime, Regime::Hydrogene);
        assert_eq!(Regime::depuis_h(SEUIL_NEUTRONS), Regime::Chimie);
        assert_eq!(Regime::depuis_h(SEUIL_HYDROGENE), Regime::Chimie);
        /* le modèle jouet place la bascule proton / neutron près du seuil du jeu */
        let zero = (1.0 / 2.29) as f64;
        assert!(delta_np_mev(zero).abs() < 1e-9 && (0.3..0.6).contains(&zero));
        assert!(delta_np_mev(SEUIL_HYDROGENE) > 8.0);
    }

    #[test]
    fn le_code() {
        assert_eq!(Univers::depuis_code(" h702 ").unwrap().code, "H702");
        assert!(Univers::depuis_code("H72").is_err());
        assert!(Univers::depuis_code("7702").is_err());
        assert!(Univers::depuis_code("HX02").is_err());
        assert!(Univers::depuis_code("É702").is_err());
        /* la lettre entre dans la graine : même h, autre monde */
        let (a, b) = (Univers::depuis_code("A500").unwrap(), Univers::depuis_code("B500").unwrap());
        assert_eq!(a.h, b.h);
        assert_ne!(a.graine, b.graine);
        let diff = (0..64).any(|i| a.colonne(i * 37, i * 11).sol != b.colonne(i * 37, i * 11).sol);
        assert!(diff);
        let c = Univers::au_hasard(42);
        assert_eq!(Univers::depuis_code(&c.code).unwrap().graine, c.graine);
    }

    #[test]
    fn deterministe() {
        for code in ["A000", "A304", "M500", "B620", "H702", "Z999"] {
            let (u, v) = (Univers::depuis_code(code).unwrap(), Univers::depuis_code(code).unwrap());
            assert_eq!(u.graine, hache(code));
            for i in 0..400i64 {
                let (x, y, z) = (i * 7919 % 513 - 256, (i * 31) % 120 - 60, i * 104_729 % 1021 - 510);
                assert_eq!(u.bloc(x, y, z), v.bloc(x, y, z), "{code} {x} {y} {z}");
            }
            /* loin de l'origine aussi (le f64 garde la précision) */
            assert_eq!(u.bloc(10_000_000, 3, -7_000_000), v.bloc(10_000_000, 3, -7_000_000));
        }
        /* la graine ne bouge pas d'une version à l'autre : FNV-1a du code */
        assert_eq!(hache(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hache("a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn chaque_regime_montre_son_monde() {
        let compte = |u: &Univers, b: Bloc| {
            let mut n = 0;
            for x in (-128..128).step_by(8) { for z in (-128..128).step_by(8) {
                let (bas, haut) = u.plage_y();
                for y in bas.max(-64)..=haut.min(80) { if u.bloc(x, y, z) == b { n += 1; } }
            } }
            n
        };
        let nous = Univers::nous();
        assert!(compte(&nous, Bloc::Eau) > 0 && compte(&nous, Bloc::Herbe) + compte(&nous, Bloc::Sable) > 0);
        let neutrons = Univers::depuis_code("A304").unwrap();
        assert_eq!(compte(&neutrons, Bloc::Eau), 0);
        assert!(compte(&neutrons, Bloc::Neutronium) > 0);
        let hydro = Univers::depuis_code("H702").unwrap();
        assert!(hydro.colonne(0, 0).sol.is_none());
        assert!(compte(&hydro, Bloc::Glace) > 0);
        let lum = Univers::depuis_code("A000").unwrap();
        assert!(compte(&lum, Bloc::Lumiere) > 0);
        assert_eq!(compte(&lum, Bloc::Roche), 0);
    }

    #[test]
    fn neutrons_presque_plat_chimie_plus_haute_quand_h_descend() {
        let ecart = |u: &Univers| {
            let h: Vec<i64> = (0..200).map(|i| u.colonne(i * 13 - 1300, i * 7 - 700).sol.unwrap()).collect();
            h.iter().max().unwrap() - h.iter().min().unwrap()
        };
        assert!(ecart(&Univers::depuis_code("A304").unwrap()) <= 6);
        assert!(Univers::depuis('C', 420).regles.relief > Univers::depuis('C', 650).regles.relief);
        assert!(Univers::depuis('C', 420).regles.echelle > Univers::depuis('C', 650).regles.echelle);
        assert!(Univers::depuis('C', 420).regles.gravite < Univers::depuis('C', 650).regles.gravite);
    }

    #[test]
    fn on_apparait_sur_du_solide() {
        for code in ["A304", "M500", "B620", "H702"] {
            let u = Univers::depuis_code(code).unwrap();
            let [x, y, z] = u.point_de_depart();
            let (bx, by, bz) = (x.floor() as i64, y.floor() as i64, z.floor() as i64);
            assert!(u.bloc(bx, by - 1, bz).solide(), "{code} : le sol sous les pieds");
            assert!(!u.bloc(bx, by, bz).solide(), "{code} : les pieds libres");
        }
    }
}
