//! ⁂ xb fractale (12.12.2026). RS-7 : « le but, c'est de trouver la fractale d'un moment dans le temps : pas le répliquer, mais compresser
//! l'information qu'il contient pour pouvoir retrouver tout ce que ce moment contient, sans avoir besoin de l'avoir vécu ». La v0, mesurée
//! sur la balle d'une partie de baby-foot (ses points [t, u, v, zone, équipe], la table de 121,7 × 68 cm) :
//!   · la dimension fractale du chemin de la balle (le comptage de boîtes, de 32 à 1 cm) : 1 = une ligne, 2 = elle remplit la table ;
//!   · l'exposant de Hurst de son mouvement (R/S) : 0,5 = au hasard, plus haut = le mouvement se ressemble d'une échelle à l'autre ;
//!   · la compression : le moment découpé en morceaux droits, coupés en deux tant qu'ils s'écartent de plus de ε (2 cm par défaut) :
//!     combien de morceaux suffisent pour le retrouver, et le rapport avec les points bruts.
//!   xb fractale <traces.jsonl> [--debut ms] [--fin ms] [--epsilon 2] [--vmax 12] [--json]
use crate::term;

fn points(fichier: &str, debut: i64, fin: i64) -> Vec<(f64, f64, f64)> {
    let mut v = vec![];
    let Ok(t) = std::fs::read_to_string(fichier) else { return v };
    for l in t.lines() {
        let Ok(j) = serde_json::from_str::<serde_json::Value>(l) else { continue };
        let long_v = j["long"].as_str() == Some("v");
        for p in j["pts"].as_array().into_iter().flatten() {
            let (Some(t), Some(u), Some(w)) = (p[0].as_i64(), p[1].as_f64(), p[2].as_f64()) else { continue };
            if t < debut || t > fin { continue; }
            // l'axe long de la table (121,7 cm) : u, ou v quand la caméra la voit en hauteur
            let (x, y) = if long_v { (w * 121.7, u * 68.0) } else { (u * 121.7, w * 68.0) };
            v.push((t as f64 / 1000.0, x, y));
        }
    }
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    v.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4);
    v
}

/// les sauts de détection : un point qui demanderait plus de `vmax` m/s depuis le dernier gardé est écarté (la balle ne se téléporte pas)
fn sans_sauts(p: Vec<(f64, f64, f64)>, vmax: f64) -> (Vec<(f64, f64, f64)>, usize) {
    let mut out: Vec<(f64, f64, f64)> = Vec::with_capacity(p.len());
    let mut ecartes = 0;
    for q in p {
        if let Some(d) = out.last() { let dt = (q.0 - d.0).max(1e-3); let v = ((q.1 - d.1).powi(2) + (q.2 - d.2).powi(2)).sqrt() / 100.0 / dt; if v > vmax { ecartes += 1; continue; } }
        out.push(q);
    }
    (out, ecartes)
}

/// la pente des moindres carrés de y en fonction de x
fn pente(xy: &[(f64, f64)]) -> f64 {
    let n = xy.len() as f64;
    if n < 2.0 { return f64::NAN; }
    let (mx, my) = (xy.iter().map(|p| p.0).sum::<f64>() / n, xy.iter().map(|p| p.1).sum::<f64>() / n);
    let (num, den) = xy.iter().fold((0.0, 0.0), |(a, b), p| (a + (p.0 - mx) * (p.1 - my), b + (p.0 - mx).powi(2)));
    num / den
}

/// la dimension du chemin : le nombre de boîtes de côté ε touchées par le chemin (échantillonné tous les 0,5 cm)
fn dimension(p: &[(f64, f64, f64)]) -> f64 {
    let mut chemin = vec![];
    for w in p.windows(2) {
        let (dx, dy) = (w[1].1 - w[0].1, w[1].2 - w[0].2);
        let n = ((dx * dx + dy * dy).sqrt() / 0.5).ceil().max(1.0) as usize;
        for k in 0..n { let f = k as f64 / n as f64; chemin.push((w[0].1 + dx * f, w[0].2 + dy * f)); }
    }
    let mut xy = vec![];
    for eps in [32.0, 16.0, 8.0, 4.0, 2.0, 1.0] {
        let boites: std::collections::HashSet<(i64, i64)> = chemin.iter().map(|q| ((q.0 / eps).floor() as i64, (q.1 / eps).floor() as i64)).collect();
        xy.push(((1.0f64 / eps).ln(), (boites.len() as f64).ln()));
    }
    pente(&xy)
}

/// la position rééchantillonnée à 10 Hz (linéaire entre les points vus)
fn reechantillonner(p: &[(f64, f64, f64)]) -> Vec<(f64, f64)> {
    let mut v = vec![];
    if p.len() < 2 { return v; }
    let (mut t, mut i) = (p[0].0, 0);
    while t <= p[p.len() - 1].0 {
        while i + 1 < p.len() - 1 && p[i + 1].0 < t { i += 1; }
        let (a, b) = (p[i], p[i + 1]);
        let f = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
        v.push((a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f));
        t += 0.1;
    }
    v
}

/// l'exposant de Hurst (R/S) des pas de la balle le long de la table
fn hurst(s: &[(f64, f64)]) -> f64 {
    let pas: Vec<f64> = s.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let mut xy = vec![];
    let mut n = 16;
    while n <= pas.len() / 4 {
        let mut rs = vec![];
        for bloc in pas.chunks(n).filter(|c| c.len() == n) {
            let m = bloc.iter().sum::<f64>() / n as f64;
            let mut cum = 0.0; let (mut lo, mut hi) = (0.0f64, 0.0f64);
            for x in bloc { cum += x - m; lo = lo.min(cum); hi = hi.max(cum); }
            let sd = (bloc.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n as f64).sqrt();
            if sd > 1e-9 { rs.push((hi - lo) / sd); }
        }
        if !rs.is_empty() { xy.push(((n as f64).ln(), (rs.iter().sum::<f64>() / rs.len() as f64).ln())); }
        n *= 2;
    }
    pente(&xy)
}

/// le découpage : un morceau droit [a, b] est gardé s'il reste à ε de chaque point, sinon il est coupé en deux
fn morceaux(s: &[(f64, f64)], a: usize, b: usize, eps: f64, out: &mut Vec<usize>) {
    let ecart = (a + 1..b).map(|k| { let f = (k - a) as f64 / (b - a) as f64; let (x, y) = (s[a].0 + (s[b].0 - s[a].0) * f, s[a].1 + (s[b].1 - s[a].1) * f); ((s[k].0 - x).powi(2) + (s[k].1 - y).powi(2)).sqrt() }).fold(0.0, f64::max);
    if ecart > eps && b - a > 1 { let m = (a + b) / 2; morceaux(s, a, m, eps, out); morceaux(s, m, b, eps, out); } else { out.push(b); }
}

/// (12.12, RS-7 relu : « garder le début et la fin, recalculer le reste » (17.06) ; « on envoie la coordonnée, l'autre machine régénère »
/// (26.06)) : la v1, la vraie fractale du moment : on PRÉDIT (la balle continue à sa vitesse : p̂ = 2·p[n-1] − p[n-2], sur ce que l'autre
/// côté a déjà reconstruit), on ne garde que le RÉSIDU, arrondi à ε près (un pas de 2ε : l'erreur ne dépasse jamais ε), et ce résidu passe
/// dans la bibliothèque de Babel (tsoin-codec : le codage arithmétique, un modèle qui apprend en route). Rend (octets, erreur max en cm),
/// et vérifie que le décodage redonne exactement la même chose.
fn babel(s: &[(f64, f64)], eps: f64) -> (usize, f64) {
    // chaque axe à ε/√2 près : la distance sur la table reste sous ε
    let q = 2.0 * eps / std::f64::consts::SQRT_2;
    const A: usize = 256; const ESC: usize = 255;
    let zig = |k: i64| -> u64 { if k >= 0 { (k as u64) << 1 } else { (((-k) as u64) << 1) - 1 } };
    let mut symboles: Vec<usize> = vec![];
    let mut rec: Vec<(f64, f64)> = vec![];
    let mut err = 0.0f64;
    for (n, p) in s.iter().enumerate() {
        let pred = match n { 0 => (0.0, 0.0), 1 => rec[0], _ => (2.0 * rec[n - 1].0 - rec[n - 2].0, 2.0 * rec[n - 1].1 - rec[n - 2].1) };
        let mut r = (0.0, 0.0);
        for (c, (v, pv)) in [(p.0, pred.0), (p.1, pred.1)].into_iter().enumerate() {
            let k = ((v - pv) / q).round() as i64;
            let z = zig(k);
            if z < ESC as u64 { symboles.push(z as usize); } else { symboles.push(ESC); let z = z.min(0xFFFF); symboles.push((z >> 8) as usize); symboles.push((z & 0xFF) as usize); }
            let val = pv + k as f64 * q;
            if c == 0 { r.0 = val; } else { r.1 = val; }
        }
        err = err.max(((p.0 - r.0).powi(2) + (p.1 - r.1).powi(2)).sqrt());
        rec.push(r);
    }
    let bits = tsoin_codec::encode(&symboles, &mut tsoin_codec::Order0::new(A));
    // l'autre machine : la même bibliothèque, elle régénère
    let retour = tsoin_codec::decode(&bits, symboles.len(), &mut tsoin_codec::Order0::new(A));
    if retour != symboles { return (usize::MAX, err); }
    (tsoin_codec::pack(&bits).len(), err)
}

pub fn lancer(args: &[String], json_out: bool) -> i32 {
    let v = |k: &str| args.iter().position(|x| x == k).and_then(|i| args.get(i + 1)).cloned();
    let Some(f) = args.iter().find(|a| !a.starts_with("--") && v("--debut").as_ref() != Some(a) && v("--fin").as_ref() != Some(a) && v("--epsilon").as_ref() != Some(a) && v("--vmax").as_ref() != Some(a)) else { println!("  xb fractale <traces.jsonl> [--debut ms] [--fin ms] [--epsilon 2] : la fractale d'un moment (la balle du baby-foot)"); return 1; };
    let (debut, fin) = (v("--debut").and_then(|s| s.parse().ok()).unwrap_or(i64::MIN), v("--fin").and_then(|s| s.parse().ok()).unwrap_or(i64::MAX));
    let eps: f64 = v("--epsilon").and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let vmax: f64 = v("--vmax").and_then(|s| s.parse().ok()).unwrap_or(12.0);
    let (p, ecartes) = sans_sauts(points(f, debut, fin), vmax);
    if p.len() < 50 { println!("  ✗ trop peu de points ({})", p.len()); return 1; }
    let s = reechantillonner(&p);
    let mut coupes = vec![];
    morceaux(&s, 0, s.len() - 1, eps, &mut coupes);
    let duree = p[p.len() - 1].0 - p[0].0;
    let distance: f64 = p.windows(2).map(|w| ((w[1].1 - w[0].1).powi(2) + (w[1].2 - w[0].2).powi(2)).sqrt()).sum();
    let (d, h) = (dimension(&p), hurst(&s));
    // la taille : un point brut = 5 nombres ; un morceau = 3 (son instant de fin, x, y)
    let (brut, compresse) = (p.len() * 5, coupes.len() * 3 + 3);
    // la v1 : prédire, ne garder que le résidu, la bibliothèque de Babel ; la taille brute en octets : les points JSON tels quels
    let brut_octets: usize = p.len() * 5 * 8;
    let (v1, err1) = babel(&s, eps);
    let r = serde_json::json!({ "points": p.len(), "duree_s": duree, "distance_m": distance / 100.0, "dimension": d, "hurst": h, "epsilon_cm": eps, "morceaux": coupes.len(), "rapport": brut as f64 / compresse as f64, "sauts_ecartes": ecartes, "vmax_m_s": vmax, "v1_octets": v1, "v1_erreur_max_cm": err1, "v1_rapport": brut_octets as f64 / v1.max(1) as f64 });
    if json_out { println!("{r}"); return 0; }
    println!("  {} la fractale du moment : {} points, {:.0} s, la balle a parcouru {:.1} m ({ecartes} sauts de détection écartés, au-delà de {vmax} m/s)", term::vert("⁂"), p.len(), duree, distance / 100.0);
    println!("    dimension du chemin  {:.2}   (1 = une ligne, 2 = toute la table)", d);
    println!("    exposant de Hurst    {:.2}   (0,5 = au hasard ; plus haut = le mouvement se ressemble d'une échelle à l'autre)", h);
    println!("    compression à {eps} cm : {} morceaux droits au lieu de {} points : {:.1} fois plus petit", coupes.len(), p.len(), brut as f64 / compresse as f64);
    if v1 == usize::MAX { println!("    {} v1 : le décodage ne redonne pas la même chose (à corriger)", term::jaune("△")); }
    else { println!("    v1 (prédire, garder le résidu, Babel) à {eps} cm : {} octets au lieu de {} ({:.0} fois plus petit), erreur max {:.2} cm, le décodage redonne tout", v1, brut_octets, brut_octets as f64 / v1.max(1) as f64, err1); }
    0
}
