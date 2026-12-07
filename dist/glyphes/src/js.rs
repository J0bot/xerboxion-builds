//! Les nombres comme JavaScript les calcule et les écrit : `Math.round`, `x | 0` (ToInt32) et `Number.prototype.toString`.
//! Le codec JavaScript écrit ses coordonnées par `(Math.round(v * 100) / 100).toString()` : pour produire le même SVG au caractère
//! près, il faut les mêmes trois opérations.

/// `Math.round` : l'entier le plus proche, la moitié vers +∞ (`Math.round(-2.5) = -2`, alors que `f64::round` donne -3).
/// `x - x.floor()` est exact pour tout flottant (Sterbenz), donc la comparaison à 0.5 aussi.
pub fn round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// `x | 0` (ToInt32) : NaN et ±∞ donnent 0, sinon la troncature, ramenée modulo 2³² dans les entiers signés.
pub fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    let m = if m >= 2147483648.0 { m - 4294967296.0 } else { m };
    m as i32
}

/// `String(x)` : le plus court nombre de chiffres qui relit le même flottant (le même algorithme que Rust, `{}` et `{:e}`), avec
/// les règles d'écriture de JavaScript : pas d'exposant entre 1e-6 et 1e21, sinon `1e+21`, `1.5e-7` ; `-0` s'écrit `0`.
pub fn nombre(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x == 0.0 {
        return "0".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    let a = x.abs();
    if !(1e-6..1e21).contains(&a) {
        let s = format!("{x:e}");
        return match s.split_once('e') {
            Some((m, e)) if e.starts_with('-') => format!("{m}e{e}"),
            Some((m, e)) => format!("{m}e+{e}"),
            None => s,
        };
    }
    format!("{x}")
}

/// `(Math.round(v * 100) / 100).toString()` : la coordonnée telle que le codec l'écrit dans le SVG.
pub fn fmt2(v: f64) -> String {
    nombre(round(v * 100.0) / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comme_javascript() {
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(0.49999999999999994), 0.0);
        assert_eq!(round(-0.5), 0.0);
        assert_eq!(to_int32(2.7), 2);
        assert_eq!(to_int32(-2.7), -2);
        assert_eq!(to_int32(f64::NAN), 0);
        assert_eq!(to_int32(4294967297.0), 1);
        assert_eq!(to_int32(2147483648.0), -2147483648);
        assert_eq!(nombre(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(nombre(1e21), "1e+21");
        assert_eq!(nombre(1.5e-7), "1.5e-7");
        assert_eq!(nombre(0.000001), "0.000001");
        assert_eq!(nombre(-0.0), "0");
        assert_eq!(nombre(100.0), "100");
        assert_eq!(nombre(2.2), "2.2");
        assert_eq!(fmt2(12.345), "12.35");
        assert_eq!(fmt2(-0.001), "0");
    }
}
