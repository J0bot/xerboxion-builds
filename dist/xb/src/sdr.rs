//! ⌁ xb sdr (07.12.2026 ; en Rust le 12.12.2026). RS-7 (12.12, après « xb sdr spectre : rtl_power introuvable », « GNU Radio n'est pas
//! installé ») : « ça capte rien pour l'instant, on doit avoir les tsoins sdr ». Sa règle : « it has to work out of the box », rien à
//! installer à côté, pas de Zadig, pas de Node, nos propres pilotes. La clé (RTL2832U + R820T/R828D, USB 0bda:2838 ou 0bda:2832) est
//! pilotée ici en pur Rust par rs-rtl (nusb) : ni librtlsdr, ni libusb, ni rtl_power. La FFT : rustfft.
//!   xb sdr spectre [fm | 88:108] [--bande fm|avions|radioamateurs|marine|ism433|pmr446|ism868] [--de 88e6 --a 108e6] [--pas 100k]
//!                  [--gain 40|auto] [--ppm 0] [--une-fois] [--json] [--sans-tsoin] [--max]
//!       le balayage comme rtl_power : par sauts de 80 % de la bande, une FFT de 1024 (fenêtre de Hann), la puissance (dBFS) dans
//!       chaque case de « pas ». Servi sur 127.0.0.1:8742/spectre {"de": MHz, "a": MHz, "t": ms, "db": [...]} : ce que lit le ploxion ⌁ le SDR (p/sdr.rs),
//!       qui fait une ligne de cascade quand « t » change. Un deuxième xb sdr spectre ne se bat pas pour la clé : il demande au premier de
//!       changer de bande (/regler). Sans clé, il attend qu'elle arrive et dit pourquoi dans « erreur ».
//!       Le tsoin : <xerboxion>/tsoins/sdr-<machine>-<AAAAMMJJ>-<HH>.jsonl (un par heure UTC), une ligne {"t": ms, "de": Hz, "a": Hz,
//!       "db": [...]} (0,1 dB) au plus par seconde ; rien en mode chill. Sobre : un passage par seconde au plus (--max : sans pause).
//!   xb sdr pilote [--retirer]   Windows : WinUSB (le pilote USB de Windows, signé Microsoft, déjà sur le PC) lié à l'interface 0 de la
//!       clé, comme Zadig mais sans Zadig ni certificat : un clic UAC, une fois par PC. Linux : le module TNT et les droits (les commandes).
//!   xb sdr diagnostic [--json]  la clé vue, son tuner, son pilote, un essai de réception
//!   xb sdr ecouter · xb sdr gnuradio : encore le xb JS (rtl_fm, ffplay ; GNU Radio)

use crate::{conf, term};
use rs_rtl::rtlsdr::TryRecv;
use rs_rtl::{DeviceDescriptors, DeviceId, RtlSdr};
use rustfft::num_complex::Complex32;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TAUX: u32 = 2_048_000;
const N_FFT: usize = 1024;
/// les FFT moyennées à chaque saut (48 × 1024 échantillons : 24 ms)
const MOYENNES: usize = 48;
/// les blocs jetés après chaque accord, le temps que le PLL se cale (6 × 16 Kio : 48 ms)
const JETES: usize = 6;
/// octets par transfert USB (un multiple de 512)
const BLOC: usize = 16_384;
const PORT: &str = "127.0.0.1:8742";

/// (le nom, ce que c'est, de, à en MHz) : les mêmes que les boutons du ploxion ⌁ le SDR
const BANDES: &[(&str, &str, f64, f64)] = &[
    ("fm", "la radio FM", 88.0, 108.0),
    ("avions", "les avions (la voix, en AM)", 118.0, 137.0),
    ("radioamateurs", "les radioamateurs (2 m)", 144.0, 146.0),
    ("marine", "la marine (VHF)", 156.0, 162.0),
    ("ism433", "ISM 433 (capteurs, télécommandes)", 433.0, 435.0),
    ("pmr446", "PMR 446 (talkies-walkies)", 446.0, 446.2),
    ("ism868", "ISM 868 (LoRa, capteurs)", 863.0, 870.0),
];

fn ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn machine() -> String {
    let m = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into());
    m.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

// ── les options ─────────────────────────────────────────────────────────────

#[derive(Default)]
struct Opts {
    pos: Vec<String>,
    de: Option<String>,
    a: Option<String>,
    bande: Option<String>,
    pas: Option<String>,
    gain: Option<String>,
    ppm: Option<String>,
    une_fois: bool,
    json: bool,
    sans_tsoin: bool,
    max: bool,
    eleve: bool,
    retirer: bool,
}

impl Opts {
    fn lire(args: &[String]) -> Opts {
        let mut o = Opts::default();
        let mut i = 0;
        while i < args.len() {
            let s = args[i].as_str();
            if let Some(nom) = s.strip_prefix("--").filter(|n| !n.is_empty()) {
                let (k, v) = match nom.split_once('=') { Some((k, v)) => (k, Some(v.to_string())), None => (nom, None) };
                let v = if v.is_none() && matches!(k, "de" | "a" | "à" | "bande" | "pas" | "gain" | "ppm") && i + 1 < args.len() { i += 1; Some(args[i].clone()) } else { v };
                match k {
                    "de" => o.de = v,
                    "a" | "à" => o.a = v,
                    "bande" => o.bande = v,
                    "pas" => o.pas = v,
                    "gain" => o.gain = v,
                    "ppm" => o.ppm = v,
                    "une-fois" => o.une_fois = true,
                    "json" => o.json = true,
                    "sans-tsoin" => o.sans_tsoin = true,
                    "max" => o.max = true,
                    "eleve" => o.eleve = true,
                    "retirer" => o.retirer = true,
                    _ => {}
                }
            } else {
                o.pos.push(s.to_string());
            }
            i += 1;
        }
        o
    }
}

/// « 88e6 », « 88M », « 88 MHz », « 100k » : (le nombre, le multiplicateur s'il est écrit)
fn nombre(s: &str) -> Option<(f64, Option<f64>)> {
    let t = s.trim().to_lowercase().replace(',', ".");
    let t = t.strip_suffix("hz").unwrap_or(&t).trim().to_string();
    let (n, m) = match t.chars().last()? {
        'g' => (&t[..t.len() - 1], Some(1e9)),
        'm' => (&t[..t.len() - 1], Some(1e6)),
        'k' => (&t[..t.len() - 1], Some(1e3)),
        _ => (&t[..], None),
    };
    let v: f64 = n.trim().parse().ok()?;
    (v.is_finite() && v > 0.0).then_some((v, m))
}

/// une fréquence en Hz ; un nombre nu sous 100 000 : des MHz (88 → 88 MHz)
fn frequence(s: &str) -> Option<f64> {
    let (v, m) = nombre(s)?;
    Some(match m { Some(m) => v * m, None if v < 1e5 => v * 1e6, None => v })
}

/// la largeur d'une case en Hz ; un nombre nu sous 1000 : des kHz (100 → 100 kHz)
fn pas_de(s: &str) -> Option<f64> {
    let (v, m) = nombre(s)?;
    Some(match m { Some(m) => v * m, None if v < 1000.0 => v * 1e3, None => v })
}

fn bande_nommee(b: &str) -> Option<(f64, f64)> {
    let n = match b.trim().to_lowercase().as_str() {
        "fm" | "radio" => "fm",
        "avions" | "avion" | "air" | "aviation" => "avions",
        "radioamateurs" | "radioamateur" | "2m" | "ham" => "radioamateurs",
        "marine" | "bateaux" => "marine",
        "ism433" | "433" => "ism433",
        "pmr446" | "pmr" | "446" => "pmr446",
        "ism868" | "868" | "lora" => "ism868",
        _ => return None,
    };
    BANDES.iter().find(|x| x.0 == n).map(|x| (x.2 * 1e6, x.3 * 1e6))
}

fn noms_des_bandes() -> String {
    BANDES.iter().map(|b| b.0).collect::<Vec<_>>().join(", ")
}

/// (de, à) en Hz : --bande, sinon « 88:108 » ou un nom de bande en position, puis --de / --a par-dessus ; la FM par défaut
fn plage(o: &Opts) -> Result<(f64, f64), String> {
    let mut p = bande_nommee("fm").unwrap();
    if let Some(b) = &o.bande {
        p = bande_nommee(b).ok_or_else(|| format!("la bande « {b} » : je ne la connais pas ({})", noms_des_bandes()))?;
    } else if let Some(x) = o.pos.get(1) {
        if let Some((d, a)) = x.split_once(':') {
            p = (frequence(d).ok_or(format!("« {d} » : pas une fréquence"))?, frequence(a).ok_or(format!("« {a} » : pas une fréquence"))?);
        } else if let Some(b) = bande_nommee(x) {
            p = b;
        } else {
            // une fréquence seule (98.2) : 1 MHz de chaque côté
            let f = frequence(x).ok_or_else(|| format!("« {x} » : ni une bande ({}), ni une plage (88:108), ni une fréquence (98.2)", noms_des_bandes()))?;
            p = ((f - 1e6).max(0.5e6), f + 1e6);
        }
    }
    if let Some(d) = &o.de { p.0 = frequence(d).ok_or(format!("--de {d} : pas une fréquence"))?; }
    if let Some(a) = &o.a { p.1 = frequence(a).ok_or(format!("--a {a} : pas une fréquence"))?; }
    if p.1 <= p.0 + 10e3 { return Err(format!("de {:.3} à {:.3} MHz : la fin doit être au-dessus du début", p.0 / 1e6, p.1 / 1e6)); }
    if p.0 < 0.5e6 || p.1 > 1.766e9 { return Err("la clé capte de 24 MHz à 1766 MHz (la V4 : dès 0,5 MHz)".into()); }
    Ok(p)
}

/// la largeur d'une case : celle demandée, sinon environ 200 cases (au plus 100 kHz) ; jamais plus fine qu'une raie de la FFT (2 kHz),
/// jamais plus de 2000 cases
fn pas_pour(de: f64, a: f64, demande: Option<f64>) -> f64 {
    let raie = TAUX as f64 / N_FFT as f64;
    demande.unwrap_or(((a - de) / 200.0).min(100e3)).max(raie).max((a - de) / 2000.0)
}

// ── la clé ──────────────────────────────────────────────────────────────────

/// pourquoi la clé ne s'ouvre pas, dit simplement
enum Souci {
    Absente,
    Pilote(String),
    Droits(String),
    Prise(String),
    Autre(String),
}

impl Souci {
    fn de(e: &rs_rtl::Error) -> Souci {
        match e {
            rs_rtl::Error::DeviceNotFound => Souci::Absente,
            rs_rtl::Error::OpenFailed(n) | rs_rtl::Error::ClaimFailed(n) => match n.kind() {
                nusb::ErrorKind::Unsupported => Souci::Pilote(n.to_string()),
                nusb::ErrorKind::PermissionDenied if !cfg!(windows) => Souci::Droits(n.to_string()),
                nusb::ErrorKind::PermissionDenied | nusb::ErrorKind::Busy => Souci::Prise(n.to_string()),
                nusb::ErrorKind::NotFound | nusb::ErrorKind::Disconnected => Souci::Absente,
                _ => Souci::Autre(e.to_string()),
            },
            rs_rtl::Error::TunerNotFound => Souci::Autre("la clé répond, mais son tuner n'est pas un R820T/R828D (E4000, FC0012… : pas encore)".into()),
            e => Souci::Autre(e.to_string()),
        }
    }
    fn message(&self) -> String {
        match self {
            Souci::Absente => "pas de clé RTL-SDR branchée (USB 0bda:2838 ou 0bda:2832) : branche-la (un port USB 2 ou 3, sans hub passif)".into(),
            Souci::Pilote(d) if cfg!(windows) => format!("la clé est là, mais Windows ne lui a pas donné de pilote utilisable ({d}) : xb sdr pilote, dans un terminal (un clic UAC, une fois pour ce PC)"),
            Souci::Pilote(d) => format!("la clé est là, mais son pilote ne laisse pas xb l'ouvrir ({d}) : xb sdr diagnostic"),
            Souci::Droits(d) => format!("pas le droit d'ouvrir la clé ({d}) : xb sdr pilote (la règle udev, une fois)"),
            Souci::Prise(d) => format!("la clé est prise par un autre programme ({d}) : SDR#, SDR++, rtl_fm, un autre xb sdr ; sous Linux le module TNT (xb sdr pilote)"),
            Souci::Autre(d) => format!("la clé : {d}"),
        }
    }
}

/// (relecture du 12.12) sous Linux, rs-rtl détache le pilote de l'interface 0 sans regarder lequel c'est (USBDEVFS_DISCONNECT) : si un
/// programme tient déjà la clé (usbfs : SDR++, rtl_fm, un autre xb sdr spectre), xb la lui arracherait au milieu de son flux. libusb, lui,
/// ne détache jamais usbfs ; xb non plus : il le voit dans /sys et dit que la clé est prise.
fn ouvrir(gain: Option<f64>) -> Result<RtlSdr, Souci> {
    if linux::cles().first().and_then(|n| n.pilote.as_deref()) == Some("usbfs") {
        return Err(Souci::Prise("un programme a déjà ouvert son interface 0 (usbfs)".into()));
    }
    let regler = |s: &mut RtlSdr| -> Result<(), rs_rtl::Error> {
        s.set_sample_rate(TAUX)?;
        match gain {
            Some(g) => s.set_gain_manual((g * 10.0).round() as i32),
            None => s.set_gain_auto(),
        }
    };
    let mut s = RtlSdr::open(DeviceId::Index(0)).map_err(|e| Souci::de(&e))?;
    regler(&mut s).map_err(|e| Souci::de(&e))?;
    Ok(s)
}

/// `octets` d'IQ (u8 entrelacés I, Q) à `f` Hz : un flux court par saut ; on jette d'abord ce qui précède l'accord
fn lire_iq(sdr: &mut RtlSdr, f: u32, octets: usize) -> Result<Vec<u8>, rs_rtl::Error> {
    sdr.set_center_freq(f)?;
    let flux = sdr.start_streaming_with(8, BLOC, 4)?;
    let mut v = Vec::with_capacity(octets);
    let (mut jetes, fin) = (0, Instant::now() + Duration::from_secs(3));
    while v.len() < octets {
        match flux.try_recv()? {
            TryRecv::Item(b) => {
                if jetes < JETES { jetes += 1; } else { v.extend_from_slice(&b); }
            }
            TryRecv::Empty => {
                if Instant::now() > fin { return Err(rs_rtl::Error::Timeout); }
                std::thread::sleep(Duration::from_millis(1));
            }
            TryRecv::End => break,
        }
    }
    v.truncate(octets);
    Ok(v) // le flux lâché ici : son fil s'arrête, la clé reste ouverte pour le saut suivant
}

struct Balayeur {
    fft: Arc<dyn rustfft::Fft<f32>>,
    fenetre: Vec<f32>,
    /// Σ w², pour ramener la puissance d'une raie à celle du signal
    s2: f64,
    tampon: Vec<Complex32>,
    brouillon: Vec<Complex32>,
}

impl Balayeur {
    fn new() -> Balayeur {
        let fft = rustfft::FftPlanner::<f32>::new().plan_fft_forward(N_FFT);
        let fenetre: Vec<f32> = (0..N_FFT).map(|k| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * k as f32 / N_FFT as f32).cos()).collect();
        let s2 = fenetre.iter().map(|w| (*w as f64) * (*w as f64)).sum();
        let brouillon = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        Balayeur { fft, fenetre, s2, tampon: vec![Complex32::default(); N_FFT], brouillon }
    }

    /// un passage de `de` à `a` (Hz) : la puissance en dB par case de `pas` Hz
    fn passer(&mut self, sdr: &mut RtlSdr, de: f64, a: f64, pas: f64, ppm: f64) -> Result<Vec<f32>, rs_rtl::Error> {
        let cases = (((a - de) / pas).ceil() as usize).max(1);
        let (mut somme, mut nb) = (vec![0f64; cases], vec![0u32; cases]);
        let utile = TAUX as f64 * 0.8;
        let largeur = a - de;
        // une bande étroite (PMR 446) : un seul saut, posé juste au-dessus d'elle (la pointe du continu tombe à côté) ; sinon des sauts
        // centrés sur la bande, ses bords loin du bord du filtre
        let (mut fc, sauts) = if largeur + 100e3 < utile / 2.0 {
            (a + 50e3, 1usize)
        } else {
            let n = (largeur / utile).ceil().max(1.0);
            (de - (n * utile - largeur) / 2.0 + utile / 2.0, n as usize)
        };
        for _ in 0..sauts {
            // --ppm : le quartz de la clé dérive ; on demande la fréquence qui tombe juste
            let demande = (fc / (1.0 + ppm * 1e-6)).round().clamp(0.0, u32::MAX as f64) as u32;
            let iq = match lire_iq(sdr, demande, N_FFT * 2 * MOYENNES) {
                Ok(v) => v,
                Err(rs_rtl::Error::PllLockFailed { .. }) => {
                    fc += utile;
                    continue; // une fréquence que le tuner n'atteint pas : ce saut reste vide
                }
                Err(e) => return Err(e),
            };
            self.ajouter(&iq, fc, de, a, pas, &mut somme, &mut nb);
            fc += utile;
        }
        Ok(self.finir(&somme, &nb, pas))
    }

    /// un saut centré sur `fc` : ses FFT moyennées, rangées dans les cases (les 80 % du milieu de la bande, sans la pointe du continu)
    fn ajouter(&mut self, iq: &[u8], fc: f64, de: f64, a: f64, pas: f64, somme: &mut [f64], nb: &mut [u32]) {
        let utile = TAUX as f64 * 0.8;
        let raie = TAUX as f64 / N_FFT as f64;
        let mut pw = vec![0f64; N_FFT];
        let mut blocs = 0usize;
        for bloc in iq.chunks_exact(N_FFT * 2) {
            for (k, c) in bloc.chunks_exact(2).enumerate() {
                let w = self.fenetre[k];
                self.tampon[k] = Complex32::new((c[0] as f32 - 127.5) / 127.5 * w, (c[1] as f32 - 127.5) / 127.5 * w);
            }
            self.fft.process_with_scratch(&mut self.tampon, &mut self.brouillon);
            for (k, x) in self.tampon.iter().enumerate() {
                pw[k] += x.norm_sqr() as f64;
            }
            blocs += 1;
        }
        let blocs = blocs.max(1) as f64;
        for j in 0..N_FFT {
            let d = j as i64 - (N_FFT / 2) as i64; // j : de bas en haut de la bande (fftshift)
            if d.abs() <= 2 {
                continue; // la pointe du continu, au centre
            }
            let f = fc + d as f64 * raie;
            if (f - fc).abs() > utile / 2.0 || f < de || f >= a {
                continue;
            }
            let c = ((f - de) / pas) as usize;
            if c < somme.len() {
                somme[c] += pw[(j + N_FFT / 2) % N_FFT] / blocs;
                nb[c] += 1;
            }
        }
    }

    /// la puissance dans chaque case, en dB (0 dB : une porteuse à pleine échelle), comme rtl_power : la moyenne des raies de la case
    /// fois le nombre de raies qu'elle contient (une case à cheval sur deux sauts n'est pas comptée deux fois)
    fn finir(&self, somme: &[f64], nb: &[u32], pas: f64) -> Vec<f32> {
        let norme = N_FFT as f64 * self.s2 / (pas * N_FFT as f64 / TAUX as f64).max(1.0);
        combler(somme.iter().zip(nb).map(|(s, n)| (*n > 0).then(|| (10.0 * (s / *n as f64 / norme).max(1e-20).log10()) as f32)).collect())
    }
}

/// les cases sans raie : un trou de 1 ou 2 prend ses voisines, un plus grand (un saut que le tuner n'atteint pas) le plancher du passage
fn combler(v: Vec<Option<f32>>) -> Vec<f32> {
    let plancher = v.iter().flatten().fold(f32::MAX, |m, x| m.min(*x));
    let plancher = if plancher == f32::MAX { -120.0 } else { plancher };
    let n = v.len();
    let mut out = vec![plancher; n];
    let mut i = 0;
    while i < n {
        if let Some(x) = v[i] {
            out[i] = x;
            i += 1;
            continue;
        }
        let debut = i;
        while i < n && v[i].is_none() {
            i += 1;
        }
        if i - debut <= 2 {
            let (g, d) = (debut.checked_sub(1).and_then(|k| v[k]), v.get(i).copied().flatten());
            let x = match (g, d) { (Some(g), Some(d)) => Some((g + d) / 2.0), (g, d) => g.or(d) };
            if let Some(x) = x {
                out[debut..i].iter_mut().for_each(|c| *c = x);
            }
        }
    }
    out
}

/// les pics les plus forts : (MHz, dB), au moins 6 dB au-dessus de la médiane
fn plus_forts(de: f64, a: f64, db: &[f64], n: usize) -> Vec<(f64, f64)> {
    if db.len() < 3 {
        return vec![];
    }
    let mut tri = db.to_vec();
    tri.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let mediane = tri[tri.len() / 2];
    let mut pics: Vec<(usize, f64)> = (0..db.len()).filter(|&i| db[i] > mediane + 6.0 && (i == 0 || db[i] >= db[i - 1]) && (i + 1 == db.len() || db[i] >= db[i + 1])).map(|i| (i, db[i])).collect();
    pics.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut garde: Vec<(usize, f64)> = vec![];
    for p in pics {
        if garde.iter().all(|g| (g.0 as i64 - p.0 as i64).abs() > 2) {
            garde.push(p);
        }
        if garde.len() >= n {
            break;
        }
    }
    let largeur = (a - de) / db.len() as f64;
    garde.into_iter().map(|(i, v)| ((de + largeur * (i as f64 + 0.5)) / 1e6, v)).collect()
}

/// le spectre en une ligne de marches (le plus fort de chaque colonne)
fn courbe(db: &[f64], largeur: usize) -> String {
    if db.is_empty() {
        return String::new();
    }
    let l = largeur.min(db.len()).max(1);
    let (min, max) = db.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let marches: [char; 8] = if term::t().utf8 { ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'] } else { ['.', ':', '-', '=', '+', '*', '#', '@'] };
    (0..l)
        .map(|k| {
            let i0 = k * db.len() / l;
            let i1 = ((k + 1) * db.len() / l).max(i0 + 1);
            let v = db[i0..i1].iter().cloned().fold(f64::MIN, f64::max);
            let x = ((v - min) / (max - min).max(1.0)).clamp(0.0, 1.0);
            marches[((x * 7.0).round() as usize).min(7)]
        })
        .collect()
}

// ── le tsoin ────────────────────────────────────────────────────────────────

/// <xerboxion>/tsoins/sdr-<machine>-<AAAAMMJJ>-<HH>.jsonl (l'heure UTC) : au plus une ligne par seconde, rien en mode chill (relu toutes
/// les 10 s). Un fichier par heure (au plus ~4 Mo) : xb tsoin pousser renvoie un fichier entier quand il grandit, et la frise relit celui
/// qui change ; un fichier du jour ferait ~100 Mo, renvoyé et relu sans cesse.
struct Tsoin {
    actif: bool,
    derniere_seconde: u64,
    mode_lu: Option<Instant>,
    chill: bool,
    fichier: Option<(String, std::fs::File)>,
}

impl Tsoin {
    fn new(actif: bool) -> Tsoin {
        Tsoin { actif, derniere_seconde: 0, mode_lu: None, chill: false, fichier: None }
    }

    fn chemin(heure: &str) -> std::path::PathBuf {
        conf::home().join("tsoins").join(format!("sdr-{}-{heure}.jsonl", machine()))
    }

    /// « AAAAMMJJ-HH » (UTC)
    fn jour(t: u64) -> String {
        let iso = conf::iso(t / 1000);
        format!("{}-{}", iso[..10].replace('-', ""), &iso[11..13])
    }

    /// vrai si la ligne est écrite
    fn ecrire(&mut self, t: u64, de: f64, a: f64, db: &[f64]) -> bool {
        if !self.actif || t / 1000 == self.derniere_seconde {
            return false;
        }
        if self.mode_lu.map(|d| d.elapsed() > Duration::from_secs(10)).unwrap_or(true) {
            self.chill = crate::modes::niveau_de(&conf::lire()) == "chill";
            self.mode_lu = Some(Instant::now());
        }
        if self.chill {
            return false;
        }
        let jour = Tsoin::jour(t);
        if self.fichier.as_ref().map(|(j, _)| *j != jour).unwrap_or(true) {
            let p = Tsoin::chemin(&jour);
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            self.fichier = std::fs::OpenOptions::new().create(true).append(true).open(&p).ok().map(|f| (jour, f));
        }
        let Some((_, f)) = self.fichier.as_mut() else { return false };
        // « t » d'abord : la frise de la machine à tsoins le lit sans tout décoder
        let valeurs: Vec<String> = db.iter().map(|x| format!("{x:.1}")).collect();
        let ligne = format!("{{\"t\":{t},\"de\":{},\"a\":{},\"db\":[{}]}}", de.round() as u64, a.round() as u64, valeurs.join(","));
        if f.write_all(format!("{ligne}\n").as_bytes()).is_err() {
            self.fichier = None;
            return false;
        }
        self.derniere_seconde = t / 1000;
        true
    }
}

// ── le spectre servi au ploxion ─────────────────────────────────────────────

#[derive(Default)]
struct Partage {
    json: String,
    /// une autre bande demandée par /regler : (de, à, pas) en Hz
    demande: Option<(f64, f64, Option<f64>)>,
}

fn etat_json(de: f64, a: f64, t: u64, db: &[f64], pas: f64, erreur: Option<&str>) -> String {
    let mut j = json!({ "de": de / 1e6, "a": a / 1e6, "t": t, "db": db, "pas": pas.round() });
    if let Some(e) = erreur {
        j["erreur"] = json!(e);
    }
    j.to_string()
}

fn servir(l: TcpListener, p: Arc<Mutex<Partage>>) {
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            repondre(s, &p);
        }
    });
}

fn repondre(mut s: TcpStream, p: &Mutex<Partage>) {
    let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    let mut q = Vec::new();
    let mut b = [0u8; 1024];
    while q.len() < 8192 {
        match s.read(&mut b) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                q.extend_from_slice(&b[..n]);
                if q.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
        }
    }
    let t = String::from_utf8_lossy(&q);
    let mut l = t.lines().next().unwrap_or("").split_whitespace();
    let (methode, chemin) = (l.next().unwrap_or(""), l.next().unwrap_or("/"));
    // le ploxion (et une page du labo sur cet appareil) lisent /spectre ; /regler ne s'ouvre pas aux pages web
    let cors = "Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Private-Network: true\r\n";
    let (code, entetes, corps) = if methode == "OPTIONS" {
        ("204 No Content", if chemin.starts_with("/spectre") { cors } else { "" }, String::new())
    } else if chemin.starts_with("/spectre") {
        ("200 OK", cors, p.lock().map(|x| x.json.clone()).unwrap_or_default())
    } else if let Some(r) = chemin.strip_prefix("/regler") {
        let (mut de, mut a, mut pas) = (None, None, None);
        for kv in r.trim_start_matches('?').split('&') {
            match kv.split_once('=') {
                Some(("de", v)) => de = frequence(v),
                Some(("a", v)) => a = frequence(v),
                Some(("pas", v)) => pas = pas_de(v),
                _ => {}
            }
        }
        match (de, a) {
            (Some(d), Some(x)) if x > d + 10e3 && d >= 0.5e6 && x <= 1.766e9 => {
                if let Ok(mut g) = p.lock() {
                    g.demande = Some((d, x, pas));
                }
                ("200 OK", "", json!({ "ok": true, "de": d / 1e6, "a": x / 1e6 }).to_string())
            }
            _ => ("400 Bad Request", "", json!({ "ok": false, "erreur": "/regler?de=88&a=108[&pas=100k]" }).to_string()),
        }
    } else {
        ("404 Not Found", "", String::new())
    };
    let _ = write!(s, "HTTP/1.0 {code}\r\nContent-Type: application/json\r\n{entetes}Content-Length: {}\r\nConnection: close\r\n\r\n{corps}", corps.len());
}

/// GET sur le spectre qui tourne ici : Some(réponse) s'il répond
fn demander_ici(chemin: &str) -> Option<String> {
    let mut s = TcpStream::connect_timeout(&PORT.parse().ok()?, Duration::from_millis(400)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    write!(s, "GET {chemin} HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n").ok()?;
    let mut t = String::new();
    let _ = s.read_to_string(&mut t);
    (!t.is_empty()).then_some(t)
}

fn spectre_qui_tourne() -> Option<Value> {
    let t = demander_ici("/spectre")?;
    serde_json::from_str(t.split_once("\r\n\r\n")?.1).ok().filter(|v: &Value| v.get("db").is_some())
}

// ── xb sdr spectre ──────────────────────────────────────────────────────────

fn spectre(o: &Opts, json_global: bool) -> i32 {
    let (mut de, mut a) = match plage(o) {
        Ok(x) => x,
        Err(e) => {
            println!("  ✗ {e}");
            return 1;
        }
    };
    let pas_demande = match o.pas.as_deref() {
        Some(p) => match pas_de(p) {
            Some(x) => Some(x),
            None => {
                println!("  ✗ --pas {p} : une largeur, comme 100k ou 25e3");
                return 1;
            }
        },
        None => None,
    };
    let mut pas = pas_pour(de, a, pas_demande);
    // le gain : 40 dB fixes par défaut (comme le xb JS : le même niveau d'un saut à l'autre), --gain auto pour l'AGC du tuner
    let gain = match o.gain.as_deref().map(|g| g.trim().to_lowercase()) {
        Some(g) if g == "auto" || g == "agc" => None,
        Some(g) => match g.trim_end_matches("db").trim().replace(',', ".").parse::<f64>() {
            Ok(v) if (0.0..=50.0).contains(&v) => Some(v),
            _ => {
                println!("  ✗ --gain {g} : de 0 à 49.6 (dB), ou auto");
                return 1;
            }
        },
        None => Some(40.0),
    };
    let ppm = o.ppm.as_deref().and_then(|p| p.replace(',', ".").parse::<f64>().ok()).filter(|p| p.abs() < 500.0).unwrap_or(0.0);
    let json = o.json || json_global;
    let interactif = term::interactif() && !json;
    let partage = Arc::new(Mutex::new(Partage::default()));

    if !o.une_fois {
        // le port du ploxion ; pris par un autre xb sdr spectre : on lui demande de changer de bande, sans se battre pour la clé
        let mut ecoute = None;
        for _ in 0..8 {
            match TcpListener::bind(PORT) {
                Ok(l) => {
                    ecoute = Some(l);
                    break;
                }
                Err(_) => {
                    // le pas en kHz écrits (« 0.5k ») : un nombre nu sous 1000 serait lu en kHz par /regler (500 Hz → 500 kHz)
                    let pas_q = pas_demande.map(|p| format!("&pas={}k", p / 1e3)).unwrap_or_default();
                    if let Some(r) = demander_ici(&format!("/regler?de={de}&a={a}{pas_q}")) {
                        if r.starts_with("HTTP/1.0 200") && r.contains("\"ok\":true") {
                            println!("  {} le spectre qui tourne déjà sur cet appareil passe à {:.3}-{:.3} MHz", term::cyan("◈"), de / 1e6, a / 1e6);
                            return 0;
                        }
                        println!("  ✗ {PORT} est pris par autre chose (un ancien xb sdr spectre, en JS ? arrête-le, puis relance)");
                        return 1;
                    }
                    std::thread::sleep(Duration::from_millis(300));
                }
            }
        }
        let Some(ecoute) = ecoute else {
            println!("  ✗ {PORT} : impossible de l'ouvrir");
            return 1;
        };
        if let Ok(mut p) = partage.lock() {
            p.json = etat_json(de, a, 0, &[], pas, None);
        }
        servir(ecoute, partage.clone());
    }

    let mut tsoin = Tsoin::new(!o.sans_tsoin);
    let mut bal = Balayeur::new();
    let mut pilote_essaye = false;
    let mut dit = String::new();
    let mut passages = 0u64;
    let mut chill_dit = false;
    loop {
        // ouvrir la clé ; sans elle, on attend qu'elle arrive (et le ploxion lit pourquoi dans « erreur »)
        let mut sdr = match ouvrir(gain) {
            Ok(s) => s,
            Err(souci) => {
                // Windows, sans pilote : la pose de WinUSB, annoncée puis un clic UAC (jamais en silence : seulement dans un terminal)
                if matches!(souci, Souci::Pilote(_)) && cfg!(windows) && interactif && !pilote_essaye {
                    pilote_essaye = true;
                    if poser_pilote() {
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                }
                let m = souci.message();
                if o.une_fois {
                    if json { println!("{}", json!({ "ok": false, "erreur": m })); } else { println!("  ✗ {m}"); }
                    return 1;
                }
                if m != dit {
                    if !json {
                        println!("  ✗ {m}");
                        println!("    {}", term::pale("j'attends : xb réessaie toutes les 3 s (Ctrl+C pour arrêter)"));
                    }
                    dit = m.clone();
                }
                if let Ok(mut p) = partage.lock() {
                    p.json = etat_json(de, a, 0, &[], pas, Some(&m));
                }
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
        };
        dit.clear();
        let tuner = format!("{:?}{}", sdr.tuner_type(), if sdr.board_variant() == rs_rtl::BoardVariant::RtlSdrBlogV4 { " (Blog V4)" } else { "" });
        let entete = |de: f64, a: f64, pas: f64| {
            format!(
                "  {} {:.3} à {:.3} MHz · {} cases de {} · {tuner} · gain {}{}",
                term::cyan("⌁"),
                de / 1e6,
                a / 1e6,
                ((a - de) / pas).ceil() as u64,
                if pas >= 1e3 { format!("{:.1} kHz", pas / 1e3) } else { format!("{pas:.0} Hz") },
                gain.map(|g| format!("{g} dB")).unwrap_or("auto".into()),
                if ppm != 0.0 { format!(" · {ppm} ppm") } else { String::new() }
            )
        };
        if !json {
            println!("{}", entete(de, a, pas));
            if !o.une_fois {
                println!("    {}", term::pale(&format!("servi sur {PORT}/spectre (le ploxion ⌁ le SDR) ; Ctrl+C pour arrêter")));
                if !o.sans_tsoin {
                    println!("    {}", term::pale(&format!("le tsoin : {}", Tsoin::chemin(&Tsoin::jour(ms())).display())));
                }
            }
        }
        loop {
            // une autre bande demandée (le ploxion, ou un autre xb sdr spectre)
            if let Some((d2, a2, p2)) = partage.lock().ok().and_then(|mut p| p.demande.take()) {
                de = d2;
                a = a2;
                pas = pas_pour(de, a, p2);
                if interactif {
                    eprint!("\r\x1b[K");
                    println!("{}", entete(de, a, pas));
                }
            }
            let debut = Instant::now();
            let db = match bal.passer(&mut sdr, de, a, pas, ppm) {
                Ok(v) => v,
                Err(e) => {
                    let m = format!("la clé ne répond plus ({e}) : débranchée ?");
                    if o.une_fois {
                        if json { println!("{}", json!({ "ok": false, "erreur": m })); } else { println!("  ✗ {m}"); }
                        return 1;
                    }
                    if !json {
                        eprint!("\r\x1b[K");
                        println!("  ✗ {m}");
                    }
                    dit = m.clone();
                    if let Ok(mut p) = partage.lock() {
                        p.json = etat_json(de, a, 0, &[], pas, Some(&m));
                    }
                    break;
                }
            };
            let t = ms();
            let db: Vec<f64> = db.iter().map(|x| ((*x as f64) * 10.0).round() / 10.0).collect();
            let j = etat_json(de, a, t, &db, pas, None);
            if let Ok(mut p) = partage.lock() {
                p.json = j.clone();
            }
            let ecrit = tsoin.ecrire(t, de, a, &db);
            if tsoin.chill && !chill_dit && !json {
                println!("    {}", term::pale("◌ mode chill : pas de tsoin sdr (rien ne s'enregistre)"));
                chill_dit = true;
            }
            passages += 1;
            let forts = plus_forts(de, a, &db, 5);
            if json {
                println!("{j}");
            } else if o.une_fois {
                println!("    {}", courbe(&db, term::colonnes().saturating_sub(6).max(20)));
                if forts.is_empty() {
                    println!("    ◌ rien ne dépasse le bruit (l'antenne est branchée ? essaie --gain 49.6, ou près d'une fenêtre)");
                } else {
                    let l: Vec<String> = forts.iter().map(|(f, v)| format!("{f:.2} MHz ({v:.1} dB)")).collect();
                    println!("    {} les plus forts : {}", term::cyan("◈"), l.join(" · "));
                }
            } else if interactif {
                let fort = forts.first().map(|(f, v)| format!(" · le plus fort {f:.2} MHz ({v:.1} dB)")).unwrap_or_default();
                eprint!("\r  {} passage {passages}{fort}{}\x1b[K", term::cyan("◈"), if ecrit { " · tsoin ✓" } else { "" });
                let _ = std::io::stderr().flush();
            }
            if o.une_fois {
                return 0;
            }
            // sobre : un passage par seconde au plus (--max : sans pause)
            if !o.max {
                std::thread::sleep(Duration::from_secs(1).saturating_sub(debut.elapsed()));
            }
        }
        drop(sdr);
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// la pose du pilote, depuis xb sdr spectre (Windows) ; ailleurs, rien à poser
fn poser_pilote() -> bool {
    #[cfg(windows)]
    {
        return pilote::poser();
    }
    #[cfg(not(windows))]
    {
        false
    }
}

// ── xb sdr pilote ───────────────────────────────────────────────────────────

fn commande_pilote(o: &Opts) -> i32 {
    #[cfg(windows)]
    {
        if o.eleve {
            return pilote::eleve(o.retirer);
        }
        if o.retirer {
            return pilote::retirer();
        }
        println!();
        return if pilote::poser() { 0 } else { 1 };
    }
    #[cfg(not(windows))]
    {
        let _ = o;
        println!();
        if cfg!(target_os = "macos") {
            println!("  {} macOS : xb ouvre la clé tel quel, il n'y a pas de pilote à poser", term::vert("✓"));
            println!();
            return 0;
        }
        println!("  {} Linux : xb pilote la clé lui-même (en Rust), il n'y a pas de pilote à poser ; deux choses à régler une fois :", term::cyan("⌁"));
        let tnt = std::fs::read_to_string("/proc/modules").map(|m| m.lines().any(|l| l.starts_with("dvb_usb_rtl28xxu "))).unwrap_or(false);
        if tnt {
            println!("    {} le module TNT dvb_usb_rtl28xxu est chargé : xb le détache à chaque ouverture, mais il reprend la clé à chaque branchement ; le retirer :", term::jaune("◇"));
        } else {
            println!("    {} le module TNT dvb_usb_rtl28xxu n'est pas chargé ; pour qu'il ne prenne jamais la clé :", term::vert("✓"));
        }
        println!("        echo 'blacklist dvb_usb_rtl28xxu' | sudo tee /etc/modprobe.d/xb-rtl-sdr.conf ; sudo rmmod dvb_usb_rtl28xxu");
        let noeuds = linux::cles();
        let ferme = noeuds.iter().any(|n| !n.ecriture);
        if noeuds.is_empty() || ferme {
            println!("    {} les droits{} : sans eux, seul root ouvre la clé ; une fois pour cette machine :", term::jaune("◇"), if ferme { format!(" ({} fermé)", noeuds.iter().filter(|n| !n.ecriture).map(|n| n.dev.as_str()).collect::<Vec<_>>().join(", ")) } else { String::new() });
        } else {
            println!("    {} les droits : {} s'ouvre sans sudo", term::vert("✓"), noeuds.iter().map(|n| n.dev.as_str()).collect::<Vec<_>>().join(", "));
            println!("      {}", term::pale("(sur une autre machine Linux, la même règle :)"));
        }
        println!("        echo 'SUBSYSTEM==\"usb\", ATTRS{{idVendor}}==\"0bda\", ATTRS{{idProduct}}==\"283[28]\", MODE=\"0666\"' | sudo tee /etc/udev/rules.d/60-xb-rtl-sdr.rules ; sudo udevadm control --reload && sudo udevadm trigger");
        println!("    {}", term::pale("puis rebranche la clé ; xb sdr diagnostic pour vérifier"));
        println!();
        0
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use nusb::MaybeFuture;

    pub struct Noeud {
        pub dev: String,
        pub ecriture: bool,
        /// le pilote de l'interface 0 (dvb_usb_rtl28xxu : le module TNT ; usbfs : un programme la tient)
        pub pilote: Option<String>,
    }

    pub fn cles() -> Vec<Noeud> {
        let Ok(l) = nusb::list_devices().wait() else { return vec![] };
        l.filter(|d| d.vendor_id() == 0x0bda && matches!(d.product_id(), 0x2832 | 0x2838))
            .map(|d| {
                let dev = format!("/dev/bus/usb/{:03}/{:03}", d.busnum(), d.device_address());
                let ecriture = std::fs::OpenOptions::new().read(true).write(true).open(&dev).is_ok();
                let nom = d.sysfs_path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let pilote = std::fs::read_link(d.sysfs_path().join(format!("{nom}:1.0")).join("driver")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()));
                Noeud { dev, ecriture, pilote }
            })
            .collect()
    }
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
mod linux {
    pub struct Noeud {
        pub dev: String,
        pub ecriture: bool,
        pub pilote: Option<String>,
    }
    pub fn cles() -> Vec<Noeud> {
        vec![]
    }
}

/// ◈ Windows : WinUSB lié à l'interface 0 de la clé, sans Zadig, sans certificat, sans .inf à signer. On choisit « WinUsb Device » dans le
/// winusb.inf de Windows (fourni et signé par Microsoft) : le geste « Mettre à jour le pilote › Choisir › Périphériques USB › WinUsb Device »
/// du Gestionnaire, fait par code (SetupAPI, newdev). Microsoft dit que ce chemin n'enregistre pas d'interface : xb écrit donc lui-même
/// DeviceInterfaceGUIDs dans « Device Parameters » de l'interface, ce que nusb (et libusb) lisent pour l'ouvrir. Un clic UAC, une fois par PC
/// (ou par port, si la clé n'a pas de numéro de série). Le xb élevé ne prend aucun argument d'ailleurs : il cherche la clé lui-même et ne
/// rend qu'un code de sortie.
#[cfg(windows)]
mod pilote {
    use crate::term;
    use std::ptr::{null, null_mut};
    use std::time::Duration;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED};
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegDeleteValueW, RegQueryValueExW, RegSetValueExW, KEY_READ, KEY_SET_VALUE, REG_MULTI_SZ};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

    /// l'interface que WinUSB publie pour la clé (fixe, née une fois pour xb)
    const GUID_XB: &str = "{1EAC5436-CF13-4026-9843-36E8E0FC36D9}";
    /// la classe « Périphériques USB » (USBDevice) de winusb.inf
    const CLASSE_USBDEVICE: &str = "{88BAE032-5A81-49F0-BC3D-A4FF138216D6}";
    const CLES: [&str; 2] = ["USB\\VID_0BDA&PID_2838", "USB\\VID_0BDA&PID_2832"];
    // les codes de sortie du xb élevé ; un échec : (étape << 16) | l'erreur de Windows ramenée sur 16 bits
    const OK: u32 = 0;
    const OK_REDEMARRER: u32 = 10;
    const AUCUNE: u32 = 11;
    const PAS_ADMIN: u32 = 12;

    pub struct Noeud {
        pub instance: String,
        pub service: String,
        pub guids: bool,
        pub probleme: u32,
        /// « 00 » pour l'interface 0 d'une clé composite ; None : le périphérique entier
        pub mi: Option<String>,
    }

    impl Noeud {
        pub fn pret(&self) -> bool {
            self.service.eq_ignore_ascii_case("winusb") && (self.mi.is_none() || self.guids)
        }
        pub fn dire(&self) -> String {
            if self.service.is_empty() {
                format!("aucun pilote{}", if self.probleme != 0 { format!(", problème {}", self.probleme) } else { String::new() })
            } else if self.service.eq_ignore_ascii_case("winusb") {
                if self.pret() { "WinUSB".into() } else { "WinUSB, mais sans DeviceInterfaceGUIDs".into() }
            } else {
                format!("le pilote « {} »", self.service)
            }
        }
        pub fn quoi(&self) -> String {
            match &self.mi {
                Some(m) => format!("interface {}", m.trim_start_matches('0').parse::<u32>().unwrap_or(0)),
                None => "la clé entière".into(),
            }
        }
    }

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Ensemble(HDEVINFO);
    impl Drop for Ensemble {
        fn drop(&mut self) {
            unsafe {
                SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }

    fn ensemble() -> Option<Ensemble> {
        let usb = w("USB");
        let h = unsafe { SetupDiGetClassDevsW(null(), usb.as_ptr(), null_mut(), DIGCF_ALLCLASSES | DIGCF_PRESENT) };
        (h != -1 && h != 0).then_some(Ensemble(h))
    }

    fn propriete(e: &Ensemble, d: &SP_DEVINFO_DATA, p: u32) -> Vec<String> {
        let mut buf = vec![0u16; 2048];
        let mut taille = 0u32;
        let ok = unsafe { SetupDiGetDeviceRegistryPropertyW(e.0, d, p, null_mut(), buf.as_mut_ptr() as *mut u8, (buf.len() * 2) as u32, &mut taille) };
        if ok == 0 {
            return vec![];
        }
        let n = (taille as usize / 2).min(buf.len());
        String::from_utf16_lossy(&buf[..n]).split('\0').filter(|s| !s.is_empty()).map(String::from).collect()
    }

    fn a_des_guids(e: &Ensemble, d: &SP_DEVINFO_DATA) -> bool {
        unsafe {
            let k = SetupDiOpenDevRegKey(e.0, d, DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_READ);
            if k.is_null() || k as isize == -1 {
                return false;
            }
            let mut taille = 0u32;
            let r1 = RegQueryValueExW(k, w("DeviceInterfaceGUIDs").as_ptr(), null(), null_mut(), null_mut(), &mut taille);
            let r2 = RegQueryValueExW(k, w("DeviceInterfaceGUID").as_ptr(), null(), null_mut(), null_mut(), &mut taille);
            RegCloseKey(k);
            r1 == 0 || r2 == 0
        }
    }

    fn noeuds_de(e: &Ensemble) -> Vec<(SP_DEVINFO_DATA, Noeud)> {
        let mut out = vec![];
        for i in 0u32..4096 {
            let mut d: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            d.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if unsafe { SetupDiEnumDeviceInfo(e.0, i, &mut d) } == 0 {
                break;
            }
            let hw: Vec<String> = propriete(e, &d, SPDRP_HARDWAREID).into_iter().map(|s| s.to_uppercase()).collect();
            if !hw.iter().any(|h| CLES.iter().any(|c| h.starts_with(c))) {
                continue;
            }
            let service = propriete(e, &d, SPDRP_SERVICE).into_iter().next().unwrap_or_default();
            let mut b = [0u16; 512];
            let mut n = 0u32;
            let instance = if unsafe { SetupDiGetDeviceInstanceIdW(e.0, &d, b.as_mut_ptr(), b.len() as u32, &mut n) } != 0 {
                String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1).min(b.len())])
            } else {
                String::new()
            };
            let (mut statut, mut prob) = (0u32, 0u32);
            let probleme = if unsafe { CM_Get_DevNode_Status(&mut statut, &mut prob, d.DevInst, 0) } == CR_SUCCESS && statut & DN_HAS_PROBLEM != 0 { prob } else { 0 };
            let mi = hw.iter().find_map(|h| h.split("&MI_").nth(1).map(|x| x.chars().take(2).collect::<String>()));
            let guids = a_des_guids(e, &d);
            out.push((d, Noeud { instance, service, guids, probleme, mi }));
        }
        out
    }

    /// les nœuds de la clé que Windows voit (la clé, ses interfaces), sans droits
    pub fn noeuds() -> Vec<Noeud> {
        ensemble().map(|e| noeuds_de(&e).into_iter().map(|x| x.1).collect()).unwrap_or_default()
    }

    /// celui qui doit porter WinUSB : l'interface 0 d'une clé composite (le cas habituel), sinon la clé entière
    pub fn cible(n: &[Noeud]) -> Option<&Noeud> {
        n.iter().find(|x| x.mi.as_deref() == Some("00")).or_else(|| n.iter().find(|x| x.mi.is_none()))
    }

    fn code(etape: u32, err: u32) -> u32 {
        let e = if err & 0xE000_0000 == 0xE000_0000 { 0x8000 | (err & 0x7FFF) } else { err & 0x7FFF };
        (etape << 16) | e
    }

    fn expliquer(c: u32) -> String {
        match c {
            AUCUNE => "Windows ne voit plus la clé (débranchée ?)".into(),
            PAS_ADMIN => "le xb lancé pour Windows n'avait pas les droits d'administrateur".into(),
            1 => "le xb élevé s'est arrêté avant (xb est verrouillé ? xb unlock)".into(),
            _ => {
                let (etape, e) = (c >> 16, c & 0xFFFF);
                let err = if e & 0x8000 != 0 { 0xE000_0000 | (e & 0x7FFF) } else { e };
                let quoi = match etape {
                    1 => "lister les périphériques USB",
                    2 => "noter l'interface de WinUSB (DeviceInterfaceGUIDs)",
                    3 => "ranger la clé dans les périphériques USB",
                    4 => "préparer winusb.inf",
                    5 => "winusb.inf ne propose pas « WinUsb Device » pour la clé",
                    6 => "poser le pilote (DiInstallDevice)",
                    7 => "retirer le pilote (DiUninstallDevice)",
                    _ => "le xb élevé",
                };
                let pourquoi = match err {
                    0xE000_0247 | 0xE000_0248 => " : refusé par la stratégie de la machine (un PC géré : école, entreprise)",
                    5 => " : accès refusé",
                    _ => "",
                };
                format!("{quoi} (étape {etape}, erreur 0x{err:08X}){pourquoi}")
            }
        }
    }

    /// lance ce même xb en administrateur (le seul clic UAC) et attend son code de sortie
    fn elever(params: &str) -> Result<u32, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let (verbe, f, a) = (w("runas"), w(&exe.to_string_lossy()), w(params));
        unsafe {
            let mut si: SHELLEXECUTEINFOW = std::mem::zeroed();
            si.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            si.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
            si.lpVerb = verbe.as_ptr();
            si.lpFile = f.as_ptr();
            si.lpParameters = a.as_ptr();
            si.nShow = 0; // SW_HIDE : pas de deuxième console
            if ShellExecuteExW(&mut si) == 0 {
                let e = GetLastError();
                return Err(if e == ERROR_CANCELLED { "tu as dit non à Windows (UAC) : rien n'a changé".into() } else { format!("Windows n'a pas lancé xb en administrateur (erreur {e})") });
            }
            if si.hProcess.is_null() {
                return Err("Windows n'a pas rendu le xb élevé".into());
            }
            WaitForSingleObject(si.hProcess, INFINITE);
            let mut c = 1u32;
            GetExitCodeProcess(si.hProcess, &mut c);
            CloseHandle(si.hProcess);
            Ok(c)
        }
    }

    /// xb sdr pilote (et xb sdr spectre qui l'appelle) : dire, demander l'UAC, poser, vérifier
    pub fn poser() -> bool {
        let n = noeuds();
        let Some(c) = cible(&n) else {
            println!("  ✗ pas de clé RTL-SDR branchée (USB 0bda:2838 ou 0bda:2832) : branche-la, puis xb sdr pilote");
            return false;
        };
        if c.pret() {
            println!("  {} la clé est déjà sur WinUSB ({}) : rien à poser ; si xb ne l'ouvre toujours pas, débranche-la et rebranche-la", term::vert("✓"), c.quoi());
            return true;
        }
        println!("  {} la clé RTL-SDR est là, sans pilote utilisable ({} : {})", term::jaune("◇"), c.quoi(), c.dire());
        println!("  {} xb lui donne WinUSB, le pilote USB de Windows (signé Microsoft, déjà sur ce PC) : rien n'est téléchargé, aucun certificat n'est ajouté", term::cyan("◈"));
        println!("    {}", term::pale("une seule fois pour ce PC : Windows va demander l'autorisation (UAC : « xb.exe », éditeur inconnu) ; pour défaire : xb sdr pilote --retirer"));
        let r = match elever("sdr pilote --eleve") {
            Ok(r) => r,
            Err(m) => {
                println!("  ✗ {m}");
                return false;
            }
        };
        if r != OK && r != OK_REDEMARRER {
            println!("  ✗ {}", expliquer(r));
            println!("    {}", term::pale("en attendant (une fois) : Zadig, zadig.akeo.ie › Options › List All Devices › « Bulk-In, Interface (Interface 0) » › WinUSB › Replace Driver ; xb s'en sert pareil"));
            return false;
        }
        // la clé redémarre sur WinUSB : on attend qu'elle l'annonce
        for _ in 0..12 {
            if cible(&noeuds()).map(|c| c.pret()).unwrap_or(false) {
                println!("  {} WinUSB est posé sur la clé ; elle est prête{}", term::vert("✓"), if r == OK_REDEMARRER { " (Windows demande un redémarrage)" } else { "" });
                return true;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        println!("  {} WinUSB est posé, mais la clé ne l'annonce pas encore : débranche-la et rebranche-la", term::jaune("◇"));
        true
    }

    /// xb sdr pilote --retirer : la clé revient sans pilote (ou au pilote TNT, s'il est dans le magasin de Windows)
    pub fn retirer() -> i32 {
        println!();
        let n = noeuds();
        if n.is_empty() {
            // Windows ne liste que les périphériques branchés : le pilote d'une clé absente reste lié à elle
            println!("  ◌ pas de clé RTL-SDR branchée : branche-la, puis xb sdr pilote --retirer");
            return 1;
        }
        if !n.iter().any(|x| x.service.eq_ignore_ascii_case("winusb")) {
            println!("  ◌ aucune clé RTL-SDR sur WinUSB ici : rien à retirer");
            return 0;
        }
        println!("  {} xb retire WinUSB de la clé (elle revient sans pilote) : Windows va demander l'autorisation (UAC)", term::cyan("◈"));
        match elever("sdr pilote --eleve --retirer") {
            Ok(r) if r == OK || r == OK_REDEMARRER => {
                println!("  {} WinUSB est retiré{}", term::vert("✓"), if r == OK_REDEMARRER { " (Windows demande un redémarrage)" } else { "" });
                0
            }
            Ok(r) => {
                println!("  ✗ {}", expliquer(r));
                1
            }
            Err(m) => {
                println!("  ✗ {m}");
                1
            }
        }
    }

    /// le xb élevé (xb sdr pilote --eleve [--retirer]) : rien d'autre que la clé, un code de sortie
    pub fn eleve(retirer: bool) -> i32 {
        if unsafe { IsUserAnAdmin() } == 0 {
            return PAS_ADMIN as i32;
        }
        let Some(e) = ensemble() else { return code(1, unsafe { GetLastError() }) as i32 };
        let liste = noeuds_de(&e);
        (if retirer { retirer_ici(&e, &liste) } else { poser_ici(&e, &liste) }) as i32
    }

    fn poser_ici(e: &Ensemble, liste: &[(SP_DEVINFO_DATA, Noeud)]) -> u32 {
        let choix = liste.iter().position(|(_, n)| n.mi.as_deref() == Some("00")).or_else(|| liste.iter().position(|(_, n)| n.mi.is_none()));
        let Some(i) = choix else { return AUCUNE };
        let mut d = liste[i].0;
        // (relecture du 12.12) ce qu'il y avait avant : une pose qui échoue en route le remet (la classe, le GUID), sinon la clé resterait
        // rangée dans USBDevice avec son ancien pilote, et xb sdr pilote --retirer ne la verrait pas (il ne regarde que WinUSB)
        let classe_avant = propriete(e, &d, SPDRP_CLASSGUID).into_iter().next();
        let guids_avant = liste[i].1.guids;
        let r = poser_etapes(e, &mut d);
        if r != OK && r != OK_REDEMARRER {
            remettre(e, &mut d, classe_avant.as_deref(), guids_avant);
        }
        r
    }

    /// défaire une pose qui n'a pas abouti : la classe d'avant (ou aucune), et le GUID de xb s'il n'y en avait pas
    fn remettre(e: &Ensemble, d: &mut SP_DEVINFO_DATA, classe: Option<&str>, guids_avant: bool) {
        unsafe {
            if !guids_avant {
                let k = SetupDiOpenDevRegKey(e.0, &*d, DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_SET_VALUE);
                if !k.is_null() && k as isize != -1 {
                    RegDeleteValueW(k, w("DeviceInterfaceGUIDs").as_ptr());
                    RegCloseKey(k);
                }
            }
            match classe {
                Some(c) => {
                    let c = w(c);
                    SetupDiSetDeviceRegistryPropertyW(e.0, &mut *d, SPDRP_CLASSGUID, c.as_ptr() as *const u8, (c.len() * 2) as u32);
                }
                None => {
                    SetupDiSetDeviceRegistryPropertyW(e.0, &mut *d, SPDRP_CLASSGUID, null(), 0);
                }
            }
        }
    }

    fn poser_etapes(e: &Ensemble, d: &mut SP_DEVINFO_DATA) -> u32 {
        unsafe {
            // 1. l'interface que WinUSB publiera (ce qu'écrit le .inf de Zadig : HKR,,DeviceInterfaceGUIDs), avant la pose
            let k = SetupDiCreateDevRegKeyW(e.0, &*d, DICS_FLAG_GLOBAL, 0, DIREG_DEV, null(), null());
            if k.is_null() || k as isize == -1 {
                return code(2, GetLastError());
            }
            let mut v = w(GUID_XB);
            v.push(0); // REG_MULTI_SZ : un double zéro à la fin
            let r = RegSetValueExW(k, w("DeviceInterfaceGUIDs").as_ptr(), 0, REG_MULTI_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
            RegCloseKey(k);
            if r != 0 {
                return code(2, r);
            }
            // 2. la classe USBDevice, pour que winusb.inf soit candidat
            let c = w(CLASSE_USBDEVICE);
            if SetupDiSetDeviceRegistryPropertyW(e.0, &mut *d, SPDRP_CLASSGUID, c.as_ptr() as *const u8, (c.len() * 2) as u32) == 0 {
                return code(3, GetLastError());
            }
            // 3. les pilotes de ce seul .inf : %WINDIR%\INF\winusb.inf (même ceux qu'on ne propose pas d'habitude)
            let mut p: SP_DEVINSTALL_PARAMS_W = std::mem::zeroed();
            p.cbSize = std::mem::size_of::<SP_DEVINSTALL_PARAMS_W>() as u32;
            if SetupDiGetDeviceInstallParamsW(e.0, &*d, &mut p) == 0 {
                return code(4, GetLastError());
            }
            p.Flags |= DI_ENUMSINGLEINF;
            p.FlagsEx |= DI_FLAGSEX_ALLOWEXCLUDEDDRVS;
            let windir = std::env::var("WINDIR").or_else(|_| std::env::var("SystemRoot")).unwrap_or_else(|_| "C:\\Windows".into());
            let inf = w(&format!("{windir}\\INF\\winusb.inf"));
            if inf.len() > p.DriverPath.len() {
                return code(4, 0);
            }
            p.DriverPath = [0; 260];
            p.DriverPath[..inf.len()].copy_from_slice(&inf);
            if SetupDiSetDeviceInstallParamsW(e.0, &*d, &p) == 0 {
                return code(4, GetLastError());
            }
            // 4. « WinUsb Device »
            if SetupDiBuildDriverInfoList(e.0, &mut *d, SPDIT_CLASSDRIVER) == 0 {
                return code(5, GetLastError());
            }
            let mut choisi: Option<SP_DRVINFO_DATA_V2_W> = None;
            for j in 0u32..64 {
                let mut drv: SP_DRVINFO_DATA_V2_W = std::mem::zeroed();
                drv.cbSize = std::mem::size_of::<SP_DRVINFO_DATA_V2_W>() as u32;
                if SetupDiEnumDriverInfoW(e.0, &*d, SPDIT_CLASSDRIVER, j, &mut drv) == 0 {
                    break;
                }
                let bon = String::from_utf16_lossy(&drv.Description).to_lowercase().contains("winusb");
                if choisi.is_none() || bon {
                    choisi = Some(drv);
                }
                if bon {
                    break;
                }
            }
            let Some(mut drv) = choisi else { return code(5, GetLastError()) };
            if SetupDiSetSelectedDriverW(e.0, &mut *d, &mut drv) == 0 {
                return code(5, GetLastError());
            }
            // 5. la pose (newdev.dll), même par-dessus un pilote TNT de Realtek
            let mut redemarrer = 0;
            if DiInstallDevice(null_mut(), e.0, &*d, &drv, DIIDFLAG_NOFINISHINSTALLUI, &mut redemarrer) == 0 {
                return code(6, GetLastError());
            }
            if redemarrer != 0 { OK_REDEMARRER } else { OK }
        }
    }

    fn retirer_ici(e: &Ensemble, liste: &[(SP_DEVINFO_DATA, Noeud)]) -> u32 {
        let (mut faits, mut redemarrer) = (0, false);
        for (d, n) in liste {
            if !n.service.eq_ignore_ascii_case("winusb") {
                continue;
            }
            unsafe {
                let k = SetupDiOpenDevRegKey(e.0, d, DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_SET_VALUE);
                if !k.is_null() && k as isize != -1 {
                    RegDeleteValueW(k, w("DeviceInterfaceGUIDs").as_ptr());
                    RegCloseKey(k);
                }
                let mut r = 0;
                if DiUninstallDevice(null_mut(), e.0, d, 0, &mut r) == 0 {
                    return code(7, GetLastError());
                }
                redemarrer |= r != 0;
            }
            faits += 1;
        }
        if faits == 0 {
            return AUCUNE;
        }
        // la clé revient (sans pilote) : Windows relit le bus
        unsafe {
            let mut racine = 0u32;
            if CM_Locate_DevNodeW(&mut racine, null(), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS {
                CM_Reenumerate_DevNode(racine, CM_REENUMERATE_NORMAL);
            }
        }
        if redemarrer { OK_REDEMARRER } else { OK }
    }
}

// ── xb sdr diagnostic ───────────────────────────────────────────────────────

fn la(outil: &str) -> bool {
    let nom = if cfg!(windows) { format!("{outil}.exe") } else { outil.to_string() };
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(&nom).is_file())).unwrap_or(false)
}

pub fn diagnostic(json_out: bool) -> i32 {
    let mut rapport = serde_json::Map::new();
    let dire = |s: String| {
        if !json_out {
            println!("{s}");
        }
    };
    dire(String::new());
    dire(format!("  {} le SDR, ici  {}", term::cyan("⌁"), term::pale("(la clé pilotée par xb lui-même, en Rust : ni rtl-sdr, ni libusb, ni Zadig)")));
    // 0. un xb sdr spectre qui tourne tient la clé
    let tourne = spectre_qui_tourne();
    // 1. la clé
    let cles: Vec<Value> = match DeviceDescriptors::new() {
        Ok(l) => l
            .iter()
            .map(|d| json!({ "vid_pid": format!("{:04x}:{:04x}", d.vendor_id, d.product_id), "fabricant": d.manufacturer, "produit": d.product, "serie": d.serial, "v4": d.board_variant == rs_rtl::BoardVariant::RtlSdrBlogV4 }))
            .collect(),
        Err(e) => {
            dire(format!("    ✗ la liste des périphériques USB : {e}"));
            vec![]
        }
    };
    for c in &cles {
        let nom = [c["fabricant"].as_str(), c["produit"].as_str()].iter().flatten().cloned().collect::<Vec<_>>().join(" ");
        dire(format!("    {} la clé RTL-SDR est branchée  {}", term::vert("✓"), term::pale(&format!("{} · {}{}", if nom.is_empty() { "?" } else { &nom }, c["vid_pid"].as_str().unwrap_or(""), c["serie"].as_str().map(|s| format!(" · série {s}")).unwrap_or_default()))));
    }
    if cles.is_empty() {
        dire("    ✗ pas de clé RTL-SDR (USB 0bda:2838 ou 0bda:2832) : branche-la (un port USB 2 ou 3, sans hub passif), puis relance".into());
    }
    rapport.insert("cles".into(), json!(cles));
    // 2. son pilote
    #[allow(unused_mut)] // (ailleurs que sous Windows, rien ne le change)
    let mut pilote_pret = true;
    #[cfg(windows)]
    {
        let n = pilote::noeuds();
        if let Some(c) = pilote::cible(&n) {
            pilote_pret = c.pret();
            if c.pret() {
                dire(format!("    {} son pilote : WinUSB ({})  {}", term::vert("✓"), c.quoi(), term::pale(&c.instance)));
            } else {
                dire(format!("    {} son pilote : {} ({}) : xb sdr pilote (un clic UAC, une fois pour ce PC)", term::jaune("◇"), c.dire(), c.quoi()));
            }
            rapport.insert("pilote".into(), json!({ "instance": c.instance, "service": c.service, "interface_guids": c.guids, "probleme": c.probleme, "pret": c.pret() }));
        }
    }
    #[cfg(not(windows))]
    {
        let n = linux::cles();
        for x in &n {
            if x.ecriture {
                dire(format!("    {} {} s'ouvre sans sudo", term::vert("✓"), x.dev));
            } else {
                dire(format!("    {} {} : pas le droit de l'ouvrir : xb sdr pilote (la règle udev, une fois)", term::jaune("◇"), x.dev));
            }
            match x.pilote.as_deref() {
                Some("dvb_usb_rtl28xxu") => dire(format!("    {} le module TNT dvb_usb_rtl28xxu tient la clé : xb le détache à chaque ouverture ; pour qu'il ne la reprenne plus : xb sdr pilote", term::jaune("◇"))),
                Some("usbfs") => dire(format!("    {} un programme tient déjà la clé (usbfs)", term::jaune("◇"))),
                _ => {}
            }
        }
        rapport.insert("pilote".into(), json!(n.iter().map(|x| json!({ "dev": x.dev, "ecriture": x.ecriture, "interface0": x.pilote })).collect::<Vec<_>>()));
    }
    // 3. le tuner, et un essai de réception (pas si un spectre tient la clé)
    let mut ok = !cles.is_empty();
    if let Some(s) = &tourne {
        dire(format!("    {} xb sdr spectre tourne ici (il tient la clé) : {:.1} à {:.1} MHz, {} cases{}", term::cyan("◈"), s["de"].as_f64().unwrap_or(0.0), s["a"].as_f64().unwrap_or(0.0), s["db"].as_array().map(|a| a.len()).unwrap_or(0), s["erreur"].as_str().map(|e| format!(" ; {e}")).unwrap_or_default()));
        rapport.insert("spectre".into(), s.clone());
    } else if !cles.is_empty() && !pilote_pret {
        ok = false;
    } else if !cles.is_empty() {
        match ouvrir(None) {
            Ok(mut sdr) => {
                let v4 = sdr.board_variant() == rs_rtl::BoardVariant::RtlSdrBlogV4;
                dire(format!("    {} le tuner : {:?}{} · {} gains (0 à {:.1} dB)", term::vert("✓"), sdr.tuner_type(), if v4 { " · RTL-SDR Blog V4" } else { "" }, sdr.gains().len(), sdr.gains().last().copied().unwrap_or(0) as f64 / 10.0));
                rapport.insert("tuner".into(), json!(format!("{:?}", sdr.tuner_type())));
                let debut = Instant::now();
                match lire_iq(&mut sdr, 100_000_000, BLOC * 16) {
                    Ok(iq) => {
                        let p = iq.chunks_exact(2).map(|c| { let (i, q) = ((c[0] as f64 - 127.5) / 127.5, (c[1] as f64 - 127.5) / 127.5); i * i + q * q }).sum::<f64>() / (iq.len() / 2).max(1) as f64;
                        dire(format!("    {} la clé envoie ses échantillons : {} Kio à 100 MHz en {} ms, niveau {:.1} dBFS", term::vert("✓"), iq.len() / 1024, debut.elapsed().as_millis(), 10.0 * p.max(1e-20).log10()));
                        rapport.insert("reception".into(), json!({ "octets": iq.len(), "dbfs": (10.0 * p.max(1e-20).log10() * 10.0).round() / 10.0 }));
                    }
                    Err(e) => {
                        dire(format!("    ✗ la clé s'ouvre mais n'envoie rien : {e}"));
                        ok = false;
                    }
                }
            }
            Err(souci) => {
                dire(format!("    ✗ {}", souci.message()));
                rapport.insert("erreur".into(), json!(souci.message()));
                ok = false;
            }
        }
    }
    rapport.insert("ok".into(), json!(ok));
    if json_out {
        println!("{}", Value::Object(rapport));
        return if ok { 0 } else { 1 };
    }
    println!();
    println!("  {}", term::cyan("à côté (facultatif)"));
    for (o, pour) in [("rtl_fm", "xb sdr ecouter (encore le xb JS)"), ("ffplay", "le son de xb sdr ecouter (ffmpeg)"), ("rtl_433", "décoder les capteurs 433 MHz (météo, prises, sonnettes)"), ("dump1090", "décoder les avions (ADS-B, 1090 MHz)")] {
        println!("    {} {o}  {}", if la(o) { term::vert("✓") } else { "◌".to_string() }, term::pale(pour));
    }
    println!();
    println!("  {}", term::cyan("les tests, dans l'ordre"));
    println!("    1. xb sdr spectre fm --une-fois     les stations FM autour (la clé, le pilote et l'antenne marchent)");
    println!("    2. xb sdr spectre fm                le spectre en continu : le ploxion ⌁ le SDR dans xb labo, et le tsoin sdr");
    println!("    3. xb sdr spectre ism433            les capteurs 433 MHz autour");
    println!("    4. xb sdr spectre avions            les avions (118 à 137 MHz ; l'antenne dehors ou près d'une fenêtre)");
    println!("    5. xb sdr ecouter 98.2              une radio FM au son (encore le xb JS : rtl_fm et ffplay)");
    println!("    {}", term::pale("écouter seulement : en Suisse, recevoir est libre ; émettre demande une licence (OFCOM)"));
    println!();
    if ok { 0 } else { 1 }
}

// ── l'entrée ────────────────────────────────────────────────────────────────

fn aide() {
    println!();
    println!("  {}  {}", term::cyan("⌁ xb sdr"), term::pale("la clé RTL-SDR (RTL2832U + R820T/R828D), pilotée par xb en Rust : rien à installer à côté"));
    for (c, d) in [
        ("xb sdr spectre [fm | 88:108]", "le spectre en continu : le ploxion ⌁ le SDR, le tsoin sdr"),
        ("  --bande <nom>", &format!("{} ; ou --de 88e6 --a 108e6", noms_des_bandes())),
        ("  --pas 100k --gain 40|auto --ppm 0", "la largeur d'une case, le gain, la dérive du quartz"),
        ("  --une-fois --json --sans-tsoin --max", "un seul passage ; en JSON ; sans tsoin ; sans pause"),
        ("xb sdr pilote [--retirer]", "Windows : WinUSB sur la clé, un clic UAC une fois (sans Zadig) ; Linux : le module TNT, les droits"),
        ("xb sdr diagnostic [--json]", "la clé, son tuner, son pilote, un essai de réception"),
        ("xb sdr ecouter 98.2 · gnuradio", "encore le xb JS (rtl_fm et ffplay ; GNU Radio)"),
    ] {
        println!("    {:<40} {}", term::cyan(c), d);
    }
    println!();
}

/// xb sdr <…> : `args` = ce qui suit « sdr »
pub fn lancer(args: &[String], json_out: bool) -> i32 {
    let o = Opts::lire(args);
    match o.pos.first().map(|s| s.as_str()) {
        Some("spectre" | "spectrum" | "balayer") => spectre(&o, json_out),
        Some("pilote" | "driver" | "pilotes") => commande_pilote(&o),
        Some("diagnostic" | "diag" | "installer" | "test" | "doctor") => diagnostic(json_out || o.json),
        Some("liste" | "list") => {
            match DeviceDescriptors::new() {
                Ok(l) if !l.is_empty() => {
                    for d in l.iter() {
                        println!("  {} #{} {} {} · {:04x}:{:04x}{}", term::cyan("⌁"), d.index, d.manufacturer.as_deref().unwrap_or("?"), d.product.as_deref().unwrap_or("?"), d.vendor_id, d.product_id, d.serial.as_deref().map(|s| format!(" · série {s}")).unwrap_or_default());
                    }
                    0
                }
                Ok(_) => {
                    println!("  ◌ pas de clé RTL-SDR branchée");
                    1
                }
                Err(e) => {
                    println!("  ✗ {e}");
                    1
                }
            }
        }
        _ => {
            aide();
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_frequences() {
        assert_eq!(frequence("88"), Some(88e6));
        assert_eq!(frequence("88e6"), Some(88e6));
        assert_eq!(frequence("433.92M"), Some(433.92e6));
        assert_eq!(frequence("108 MHz"), Some(108e6));
        assert_eq!(pas_de("100k"), Some(100e3));
        assert_eq!(pas_de("100"), Some(100e3));
        assert_eq!(pas_de("25e3"), Some(25e3));
        assert_eq!(frequence("x"), None);
    }

    #[test]
    fn les_plages() {
        let o = Opts::lire(&["spectre".into(), "88:108".into()]);
        assert_eq!(plage(&o), Ok((88e6, 108e6)));
        let o = Opts::lire(&["spectre".into(), "--bande".into(), "ism433".into()]);
        assert_eq!(plage(&o), Ok((433e6, 435e6)));
        let o = Opts::lire(&["spectre".into(), "--de".into(), "144e6".into(), "--a=146e6".into()]);
        assert_eq!(plage(&o), Ok((144e6, 146e6)));
        let o = Opts::lire(&["spectre".into(), "pmr".into()]);
        assert!(plage(&o).is_ok());
        assert_eq!(plage(&Opts::lire(&["spectre".into(), "98.2".into()])), Ok((97.2e6, 99.2e6)));
        assert!(plage(&Opts::lire(&["spectre".into(), "108:88".into()])).is_err());
        assert_eq!(pas_pour(88e6, 108e6, None), 100e3);
        assert_eq!(pas_pour(446e6, 446.2e6, None), 2000.0);
    }

    #[test]
    fn combler_les_trous() {
        assert_eq!(combler(vec![Some(-10.0), None, Some(-20.0)]), vec![-10.0, -15.0, -20.0]);
        assert_eq!(combler(vec![Some(-10.0), None, None, None, Some(-30.0)]), vec![-10.0, -30.0, -30.0, -30.0, -30.0]);
    }

    /// une porteuse à fc + 300 kHz doit tomber dans la case de cette fréquence (le sens de la FFT, le fftshift)
    #[test]
    fn une_porteuse() {
        let mut b = Balayeur::new();
        let (fc, df): (f64, f64) = (100e6, 300e3);
        let iq: Vec<u8> = (0..N_FFT * MOYENNES)
            .flat_map(|n| {
                let ph = 2.0 * std::f64::consts::PI * df * n as f64 / TAUX as f64;
                [(127.5 + 60.0 * ph.cos()).round() as u8, (127.5 + 60.0 * ph.sin()).round() as u8]
            })
            .collect();
        let (de, a, pas): (f64, f64, f64) = (99.2e6, 100.8e6, 50e3);
        let cases = ((a - de) / pas).ceil() as usize;
        let (mut somme, mut nb) = (vec![0f64; cases], vec![0u32; cases]);
        b.ajouter(&iq, fc, de, a, pas, &mut somme, &mut nb);
        let db = b.finir(&somme, &nb, pas);
        let fort = (0..db.len()).max_by(|x, y| db[*x].partial_cmp(&db[*y]).unwrap()).unwrap();
        assert_eq!(fort, ((fc + df - de) / pas) as usize);
        assert!(db[fort] > -15.0 && db[fort] - db[2] > 30.0, "{db:?}");
    }

    #[test]
    fn le_fichier_de_l_heure() {
        // 1 797 000 000 s = 2026-12-11T14:40:00Z
        assert_eq!(Tsoin::jour(1_797_000_000_000), "20261211-14");
        // le pas passé à /regler revient tel quel, même sous 1 kHz
        assert_eq!(pas_de(&format!("{}k", 500.0 / 1e3)), Some(500.0));
        let o = Opts::lire(&["spectre".into(), "--de".into(), "144".into(), "--à".into(), "146".into()]);
        assert_eq!(plage(&o), Ok((144e6, 146e6)));
    }

    #[test]
    fn les_pics() {
        let mut db = vec![-50.0; 200];
        db[102] = -10.0;
        let p = plus_forts(88e6, 108e6, &db, 3);
        assert_eq!(p.len(), 1);
        assert!((p[0].0 - 98.25).abs() < 0.01);
    }
}
