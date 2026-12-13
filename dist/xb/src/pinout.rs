//! xb pinout [carte|broche] (08.12.2026). RS-7 : « il faut avoir tous les pinout de chaque truc ». Les mêmes données que le ploxion
//! natif pinout (le bion brochages de dist/ploxions-natifs, inclus tel quel) : xb pinout (les cartes), xb pinout pico (son brochage),
//! xb pinout gpio17 (cette broche sur toutes les cartes). Alias : xb gpio, xb raspi, xb ardu, xb esp.
#[path = "../../ploxions-natifs/src/bions/brochages.rs"]
#[allow(dead_code)]
mod brochages;
use serde_json::json;

fn nom(b: &brochages::Broche) -> String {
    if b.n > 0 { format!("{:>2} {}", b.n, b.nom) } else { b.nom.to_string() }
}

pub fn lancer(q: Option<&str>, famille: Option<&str>, json_out: bool) -> i32 {
    let cartes = brochages::cartes();
    match q {
        None => {
            let l: Vec<_> = cartes.iter().filter(|c| famille.map(|f| c.famille == f).unwrap_or(true)).collect();
            if json_out {
                println!("{}", json!(l.iter().map(|c| json!({"id": c.id, "nom": c.nom, "famille": c.famille})).collect::<Vec<_>>()));
                return 0;
            }
            for c in l {
                println!("  {:<22} {}  ({})", c.id, c.nom, c.famille);
            }
            println!("\n  xb pinout <carte> : son brochage · xb pinout <broche> (gpio17, sda, led1) : sur toutes les cartes");
            0
        }
        Some(q) => {
            if let Some(c) = brochages::carte(q) {
                if json_out {
                    let f = |v: &[brochages::Broche]| v.iter().map(|b| json!({"n": b.n, "nom": b.nom, "xion": b.xion})).collect::<Vec<_>>();
                    println!("{}", json!({"id": c.id, "nom": c.nom, "logique": c.logique, "haut": c.haut, "gauche": f(c.gauche), "droite": f(c.droite), "note": c.note}));
                    return 0;
                }
                println!("⊞ {}  (logique {})", c.nom, c.logique);
                if !c.haut.is_empty() { println!("  vue de dessus : {}", c.haut); }
                let n = c.gauche.len().max(c.droite.len());
                for i in 0..n {
                    let g = c.gauche.get(i);
                    let d = c.droite.get(i);
                    let gx = g.map(|b| b.xion).unwrap_or("");
                    let dx = d.map(|b| b.xion).unwrap_or("");
                    println!("  {:>30} {:<20} ●  ● {:<20} {}", gx, g.map(nom).unwrap_or_default(), d.map(nom).unwrap_or_default(), dx);
                }
                println!("  ◇ {}", c.note);
                return 0;
            }
            let r = brochages::chercher(q);
            if json_out {
                println!("{}", json!(r.iter().map(|(c, b)| json!({"carte": c.id, "n": b.n, "nom": b.nom, "xion": b.xion})).collect::<Vec<_>>()));
                return 0;
            }
            if r.is_empty() {
                println!("  ◌ ni carte ni broche « {q} » (xb pinout : la liste)");
                return 1;
            }
            for (c, b) in r {
                println!("  {:<38} {:<22} {}", c.nom, nom(&b), b.xion);
            }
            0
        }
    }
}
