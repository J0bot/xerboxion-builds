//! xb affiche quetes [--format a0|a1] [--vers fichier.svg] (07.12.2026).
//! RS-7 : « une affiche A0 ou A1 en paysage de toutes les missions, un QR pour chaque quête, un énorme tableau où on coche dès que
//! c'est fait ; rangée selon les sous-ensembles du lexique : ion, puis xion dedans, boxion dans xion, xerboxion dans boxion ; au milieu,
//! une place de 128 × 128 mm pour la face d'un cubion, un écran qui montre le pourcentage en direct et la quête qu'on vient de scanner ».
//!
//! Les quêtes viennent de <labo>/px/quetes.json. Chaque carte : la case à cocher, le glyphe, l'id, le nom, le QR vers <labo>/q/<id>.
//! Les cadres sont emboîtés : ion (le plus grand) ⊃ xion ⊃ boxion ⊃ xerboxion (au centre, avec la place de l'écran).

use crate::{conf, term};
use qrcodegen::{QrCode, QrCodeEcc};

struct Carte {
    id: String,
    nom: String,
    fait: bool,
    en_cours: bool,
}

/// Une mission qui construit le xerboxion : sa famille (un mot du lexique), son anneau, le glyphe du trikion qui la dessine.
/// L'anneau 0 = xerboxion (tout autour), 1 = boxion, 2 = xion, 3 = ion (la barrière autour de l'écran). Les quêtes du jeu (les
/// découvertes, les quêtes d'entrée, la ligne principale) n'y sont pas : RS-7, 07.12 : « les quêtes, c'est dans le jeu ; là, c'est les
/// missions pour construire le xerboxion ».
fn famille(q: &serde_json::Value) -> Option<(&'static str, usize, &'static str)> {
    let l = q["ligne"].as_str().unwrap_or("");
    let t = q["type"].as_str().unwrap_or("");
    // (07.12, RS-7 : « je veux pas des trucs genre lire la spec ; que des vraies missions de xeroction : faire un bion, ajouter un bion au
    // xion, améliorer un ploxion ») : ni les lignes d'apprentissage (le space-cubion, les visiteurs, le septax), ni les courses du cubion
    // labo (mesurer, photographier, récupérer), ni une mission qui commence par lire ou comprendre
    if matches!(l, "space-cubion" | "cubion-visiteurs" | "cubion-labo" | "septax") {
        return None;
    }
    let nom = q["nom"].as_str().unwrap_or("").trim_start();
    let premier = nom.split_whitespace().next().unwrap_or("").to_lowercase();
    if matches!(premier.as_str(), "lis" | "lire" | "ouvre" | "ouvrir" | "utilise" | "utiliser" | "comprends" | "comprendre" | "relever" | "photographier" | "mesurer" | "peser" | "trouver" | "retrouve" | "explique" | "c'est" | "regarde" | "découvre") {
        return None;
    }
    // (08.12, RS-7 : « l'affiche des xeroctions : là où on en est ; ça doit parler du seption : on commence par les bions, ensuite les
    // cubions, les ploxions qu'il reste à faire, les xions, les boxions, le xerboxion ») : six anneaux, du centre (bion) au bord (xerboxion)
    let id = q["id"].as_str().unwrap_or("");
    let a = if id.starts_with("nx-bion") || id.starts_with("bion-") || id.starts_with("merge-") {
        5
    } else if l.starts_with("cubion") || matches!(id, "xi-04" | "xi-06" | "xi-12") {
        4
    } else if id.starts_with("xi-16") || id.contains("boxion") || matches!(id, "nx-px-koinion" | "nx-bouton-cloud-producteurs") {
        1
    } else if l == "xion" || id.starts_with("xi-") || id == "xion-social" {
        2
    } else if t == "nexus" || id.starts_with("ploxion-") || matches!(id, "musique-rust" | "scope-css-ploxions" | "fix-collision-tsoin" | "fix-collision-wire" | "coord-natif-medias") {
        3
    } else if t == "chantier" {
        0
    } else {
        return None;
    };
    Some((ANNEAUX[a], a, GLYPHES_ANNEAUX[a]))
}

/// Les six anneaux, du bord (0) au centre (5) : on lit du centre vers le bord, dans l'ordre du seption.
const ANNEAUX: [&str; 6] = ["xerboxion", "boxion", "xion", "ploxion", "cubion", "bion"];
const GLYPHES_ANNEAUX: [&str; 6] = ["logo", "p3", "k2", "p7", "k4[p3 p3 p3 p3]", "k~3"];
const NA: usize = 6;

/// Un glyphe du trikion en SVG, posé en (x, y), d'une couleur (le codec dessine ; le logo du xeroction : ses quatre bras).
pub(crate) fn glyphe(notation: &str, x: f64, y: f64, t: f64, couleur: &str) -> String {
    if notation == "logo" {
        let k = t / 126.0;
        return format!("<g transform=\"translate({x:.2} {:.2}) scale({k:.4})\" fill=\"{couleur}\"><path d=\"M0 0H16C16 0 21.69 27.73 33.03 39.18C45.71 52 63 60 63 60C63 60 35.25 47.23 20.8 35.51C6.34 23.79 0 0 0 0Z\"/><path d=\"M126 0H110C110 0 104.31 27.73 92.97 39.18C80.29 52 63 60 63 60C63 60 90.75 47.23 105.2 35.51C119.66 23.79 126 0 126 0Z\"/><path d=\"M16 120H0C0 120 6.34 96.21 20.8 84.49C35.25 72.77 63 60 63 60C63 60 45.71 68 33.03 80.82C21.69 92.27 16 120 16 120Z\"/><path d=\"M110 120H126C126 120 119.66 96.21 105.2 84.49C90.75 72.77 63 60 63 60C63 60 80.29 68 92.97 80.82C104.31 92.27 110 120 110 120Z\"/></g>", y + t * 0.02);
    }
    let Ok(s) = glyphes::encode_notation(notation, t) else { return String::new() };
    // le codec rend un <svg> autonome : on le pose en (x, y), toutes ses lignes de la couleur demandée
    let mut s = s.replacen("<svg class=\"glyph-svg\"", &format!("<svg x=\"{x:.2}\" y=\"{y:.2}\""), 1).replace("style=\"max-width:100%;height:auto;display:block\"", "");
    for c in ["#cfe0f5", "#7ee8fa", "#9fe8ff", "#67e8f9", "#22d3ee"] {
        s = s.replace(c, couleur);
    }
    // toute autre couleur de trait : la nôtre
    let mut out = String::new();
    let mut reste = s.as_str();
    while let Some(i) = reste.find("stroke=\"#") {
        out.push_str(&reste[..i]);
        out.push_str(&format!("stroke=\"{couleur}\""));
        let apres = &reste[i + 9..];
        reste = &apres[apres.find('"').map(|j| j + 1).unwrap_or(0)..];
    }
    out.push_str(reste);
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn couper(s: &str, n: usize) -> (String, String) {
    let mots: Vec<&str> = s.split_whitespace().collect();
    let (mut a, mut b) = (String::new(), String::new());
    for m in mots {
        if a.chars().count() + m.chars().count() < n && b.is_empty() {
            if !a.is_empty() { a.push(' '); }
            a.push_str(m);
        } else {
            if !b.is_empty() { b.push(' '); }
            b.push_str(m);
        }
    }
    if b.chars().count() > n {
        b = b.chars().take(n - 1).collect::<String>() + "…";
    }
    (a, b)
}

pub(crate) fn qr_svg(url: &str, x: f64, y: f64, taille: f64) -> String {
    qr_svg_ecc(url, x, y, taille, QrCodeEcc::Medium)
}

/// (08.12) les QR des achats : de longues adresses de boutique dans 12 mm ; une correction basse = moins de modules, des modules plus gros
pub(crate) fn qr_svg_ecc(url: &str, x: f64, y: f64, taille: f64, ecc: QrCodeEcc) -> String {
    let Ok(q) = QrCode::encode_text(url, ecc) else { return String::new() };
    let n = q.size();
    let m = taille / n as f64;
    let mut p = String::new();
    for j in 0..n {
        for i in 0..n {
            if q.get_module(i, j) {
                // un peu plus grand que le module : pas de fente blanche entre deux modules au rendu
                let e = m * 1.06;
                p.push_str(&format!("M{:.3} {:.3}h{e:.3}v{e:.3}h-{e:.3}z", x + i as f64 * m, y + j as f64 * m));
            }
        }
    }
    format!("<path d=\"{p}\" fill=\"#000\" shape-rendering=\"crispEdges\"/>")
}

pub fn quetes(format: &str, vers: Option<&str>, avec_achats: bool) -> i32 {
    let base = conf::url(&conf::lire());
    let base = base.trim_end_matches('/').to_string();
    let att = term::Attente::new("je lis les quêtes du labo…");
    let j: serde_json::Value = ureq::get(&format!("{base}/px/quetes.json")).timeout(std::time::Duration::from_secs(20)).call().ok().and_then(|r| r.into_string().ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    drop(att);
    let Some(liste) = j["quetes"].as_array() else {
        println!("  ✗ {base}/px/quetes.json ne répond pas");
        return 1;
    };
    // les anneaux, puis les familles dans chaque anneau (dans l'ordre où elles arrivent)
    let noms_anneaux = ANNEAUX;
    let glyphes_anneaux = GLYPHES_ANNEAUX;
    let mut anneaux: Vec<Vec<(&'static str, Vec<Carte>)>> = (0..NA).map(|_| vec![]).collect();
    let mut glyphe_de: std::collections::BTreeMap<&'static str, &'static str> = Default::default();
    for q in liste {
        let Some((f, a, g)) = famille(q) else { continue };
        glyphe_de.insert(f, g);
        let c = Carte {
            id: q["id"].as_str().unwrap_or("?").to_string(),
            nom: q["nom"].as_str().or(q["titre"].as_str()).unwrap_or("").to_string(),
            fait: q["statut"].as_str() == Some("fait"),
            en_cours: q["statut"].as_str() == Some("en-cours"),
        };
        match anneaux[a].iter_mut().find(|x| x.0 == f) {
            Some(x) => x.1.push(c),
            None => anneaux[a].push((f, vec![c])),
        }
    }
    let total: usize = anneaux.iter().flatten().map(|x| x.1.len()).sum();
    let faites: usize = anneaux.iter().flatten().flat_map(|x| x.1.iter()).filter(|c| c.fait).count();
    let (pw, ph) = if format == "a1" { (841.0, 594.0) } else { (1189.0, 841.0) };
    let k = pw / 1189.0;   // l'échelle (A1 = A0 réduit)
    // (08.12, RS-7 : « ajoute la partie achat : tout le matériel à acheter pour créer le premier xerboxion, par couche, avec les liens
    // vers les commandes ; on scanne et on note si on a commandé ») : une colonne à droite, les missions gardent le reste
    let col_achats = if avec_achats { 372.0 * k } else { 0.0 };
    // la carte (mm, à l'échelle A0) ; on réduit jusqu'à ce que tout tienne
    // les cartes commencent grandes (2,2 ×) et rapetissent jusqu'à ce que tout tienne : l'affiche se remplit, les QR restent gros
    let mut s = 2.2f64;
    let ecran = 128.0;   // la face du cubion : toujours 128 mm, quelle que soit l'échelle
    let couleurs = ["#e2dcef", "#d0c4e6", "#bba9dc", "#a28ccf", "#8a70bb", "#6f52a3"];
    loop {
        let (cw, ch, gap, entete, pad) = (52.0 * s * k, 18.0 * s * k, 1.6 * k, 7.0 * k, 4.0 * k);
        let marge_page = 14.0 * k;
        let titre_h = 24.0 * k;
        // chaque cadre range ses cartes dans une bande en haut et une en bas, sur toute sa largeur ; le suivant s'emboîte entre les deux
        let mut rects = vec![(0.0f64, 0.0f64, 0.0f64, 0.0f64); NA];
        let mut bandes: Vec<(Vec<usize>, Vec<usize>)> = vec![]; // par cadre : les familles du haut, celles du bas
        let (mut x, mut y, mut w, mut h) = (marge_page, marge_page + titre_h, pw - 2.0 * marge_page - col_achats - if avec_achats { 6.0 * k } else { 0.0 }, ph - 2.0 * marge_page - titre_h);
        let mut ok = true;
        let hauteur = |fams: &[usize], a: usize, w: f64| -> f64 {
            let par_ligne = (((w - 2.0 * pad + gap) / (cw + gap)).floor() as usize).max(1);
            fams.iter().map(|&f| entete + ((anneaux[a][f].1.len() + par_ligne - 1) / par_ligne) as f64 * (ch + gap)).sum()
        };
        for a in 0..NA {
            rects[a] = (x, y, w, h);
            let n = anneaux[a].len();
            // les familles : la moitié des lignes en haut, le reste en bas
            let total = hauteur(&(0..n).collect::<Vec<_>>(), a, w);
            let mut haut = vec![];
            let mut cumul = 0.0;
            for f in 0..n {
                let hf = hauteur(&[f], a, w);
                if cumul + hf / 2.0 <= total / 2.0 || haut.is_empty() { haut.push(f); cumul += hf; }
            }
            let bas: Vec<usize> = (0..n).filter(|f| !haut.contains(f)).collect();
            let (hh, hb) = (if n > 0 { hauteur(&haut, a, w) } else { 0.0 }, hauteur(&bas, a, w));
            let haut_total = entete + hh + pad;
            let bas_total = hb + pad;
            bandes.push((haut, bas));
            if a < NA - 1 {
                x += pad * 1.5; w -= pad * 3.0;
                y += haut_total; h -= haut_total + bas_total;
            } else if h < haut_total + bas_total + ecran + 2.0 * pad {
                ok = false;
            }
            if h <= 0.0 { ok = false; }
        }
        if !ok && s > 0.3 { s -= 0.04; continue; }
        let mut svg = String::new();
        let mut cadres = String::new();
        for a in 0..NA {
            let (x0, y0, w0, h0) = rects[a];
            let interieur_y = if a < NA - 1 { rects[a + 1].1 + rects[a + 1].3 } else { y0 + h0 };
            let par_ligne = (((w0 - 2.0 * pad + gap) / (cw + gap)).floor() as usize).max(1);
            // le cadre, son nom et son glyphe
            cadres.push_str(&format!("<rect x=\"{x0:.2}\" y=\"{y0:.2}\" width=\"{w0:.2}\" height=\"{h0:.2}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\"/>", couleurs[a], 0.8 * k + a as f64 * 0.3));
            let n: usize = anneaux[a].iter().map(|x| x.1.len()).sum();
            cadres.push_str(&glyphe(glyphes_anneaux[a], x0 + w0 - 10.0 * k, y0 + 1.0 * k, 5.5 * k, couleurs[a]));
            cadres.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"{}\" font-weight=\"700\" text-anchor=\"end\">{} · {}</text>", x0 + w0 - 12.0 * k, y0 + 5.5 * k, 5.5 * k, couleurs[a], noms_anneaux[a], n));
            let (haut, bas) = &bandes[a];
            for (bande, depart) in [(haut, y0 + entete), (bas, if a < NA - 1 { interieur_y + pad } else { y0 + h0 - pad - { let b: Vec<usize> = bas.clone(); let par = par_ligne; b.iter().map(|&f| entete + ((anneaux[a][f].1.len() + par - 1) / par) as f64 * (ch + gap)).sum::<f64>() } })] {
                let mut yy = depart;
                for &f in bande.iter() {
                    let (fam, cartes) = &anneaux[a][f];
                    let g = glyphe_de.get(fam).copied().unwrap_or("k~3");
                    svg.push_str(&glyphe(g, x0 + pad, yy + 1.0 * k, 4.4 * k, "#5a3e8c"));
                    svg.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"#5a3e8c\" font-weight=\"600\">{} · {}</text>", x0 + pad + 6.0 * k, yy + 4.8 * k, 4.2 * k, esc(fam), cartes.len()));
                    yy += entete;
                    for (i, c) in cartes.iter().enumerate() {
                        let cx = x0 + pad + (i % par_ligne) as f64 * (cw + gap);
                        let cy = yy + (i / par_ligne) as f64 * (ch + gap);
                        svg.push_str(&carte(c, cx, cy, cw, ch, k, s, &base, g));
                    }
                    yy += ((cartes.len() + par_ligne - 1) / par_ligne) as f64 * (ch + gap);
                }
            }
        }
        // l'écran, au centre du cadre ion
        let (x3, y3, w3, h3) = rects[NA - 1];
        let haut3 = { let (hb, _) = &bandes[NA - 1]; let par = (((w3 - 2.0 * pad + gap) / (cw + gap)).floor() as usize).max(1); entete + hb.iter().map(|&f| entete + ((anneaux[NA - 1][f].1.len() + par - 1) / par) as f64 * (ch + gap)).sum::<f64>() };
        let bas3 = { let (_, bb) = &bandes[NA - 1]; let par = (((w3 - 2.0 * pad + gap) / (cw + gap)).floor() as usize).max(1); bb.iter().map(|&f| entete + ((anneaux[NA - 1][f].1.len() + par - 1) / par) as f64 * (ch + gap)).sum::<f64>() + pad };
        let (ex, ey) = (x3 + (w3 - ecran) / 2.0, y3 + haut3 + ((h3 - haut3 - bas3) - ecran) / 2.0);
        cadres.push_str(&format!("<rect x=\"{ex:.2}\" y=\"{ey:.2}\" width=\"{ecran}\" height=\"{ecran}\" fill=\"#0d0000\" stroke=\"#7a5ca8\" stroke-width=\"1\" stroke-dasharray=\"3 2\"/>"));
        cadres.push_str(&glyphe("logo", ex + ecran / 2.0 - 14.0, ey + 14.0, 28.0, "#ffffff"));
        cadres.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"6\" fill=\"#dad9d7\" text-anchor=\"middle\">la face du cubion</text><text x=\"{:.2}\" y=\"{:.2}\" font-size=\"4\" fill=\"#8c8681\" text-anchor=\"middle\">128 × 128 mm : le % en direct, la mission scannée</text><text x=\"{:.2}\" y=\"{:.2}\" font-size=\"14\" fill=\"#a991d4\" text-anchor=\"middle\">{} / {}</text>", ex + ecran / 2.0, ey + 62.0, ex + ecran / 2.0, ey + 70.0, ex + ecran / 2.0, ey + 95.0, faites, total));
        let titre = format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"#111\" font-weight=\"700\">xerboxion · où en sont les xeroctions</text><text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"#555\">le seption, du centre vers le bord : bion → cubion → ploxion → xion → boxion → xerboxion · un QR par mission · ☑ faite, ◐ en cours · {} missions · les achats à droite · {}</text>",
            14.0 * k, 14.0 * k + 11.0 * k, 11.0 * k, 14.0 * k, 14.0 * k + 18.0 * k, 4.2 * k, total, esc(&base));
        let achats = if avec_achats { colonne_achats(pw - marge_page - col_achats, marge_page + titre_h, col_achats, ph - 2.0 * marge_page - titre_h, k) } else { String::new() };
        let doc = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{pw}mm\" height=\"{ph}mm\" viewBox=\"0 0 {pw} {ph}\" font-family=\"DejaVu Sans, sans-serif\"><rect width=\"100%\" height=\"100%\" fill=\"#fbfaf7\"/>{titre}{cadres}{svg}{achats}</svg>\n");
        let f = vers.map(std::path::PathBuf::from).unwrap_or_else(|| conf::home().join(format!("affiche-missions-{format}.svg")));
        if let Err(e) = std::fs::write(&f, doc) {
            println!("  ✗ {} : {e}", f.display());
            return 1;
        }
        println!("  {} l'affiche {} ({} missions, cartes à {:.0} %{}) : {}", term::vert("✓"), format.to_uppercase(), total, s * 100.0, if ok { String::new() } else { ", ⚠ trop serré".into() }, f.display());
        println!("    {}", term::pale("en PDF : rsvg-convert -f pdf -o affiche.pdf <le svg>"));
        return 0;
    }
}

/// Une carte : le QR (avec sa marge blanche), la case à cocher, le glyphe de sa famille, l'id, le nom (sans emoji).
fn carte(c: &Carte, x: f64, y: f64, cw: f64, ch: f64, k: f64, s: f64, base: &str, g: &str) -> String {
    let mut o = String::new();
    let mq = 2.2 * k;
    let q = ch - 2.0 * mq;
    o.push_str(&format!("<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{cw:.2}\" height=\"{ch:.2}\" fill=\"#fff\" stroke=\"#bbb\" stroke-width=\"0.25\"/>"));
    o.push_str(&qr_svg(&format!("{base}/q/{}", c.id), x + mq, y + mq, q));
    let tx = x + q + 2.0 * mq;
    let fs = 2.3 * s.max(0.6) * k;
    o.push_str(&format!("<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"none\" stroke=\"#111\" stroke-width=\"0.35\"/>", x + cw - 5.5 * k, y + 1.2 * k, 4.0 * k, 4.0 * k));
    if c.en_cours && !c.fait {
        // ◐ en cours : la moitié de la case remplie
        o.push_str(&format!("<path d=\"M{:.2} {:.2}h{:.2}v{:.2}z\" fill=\"#7a5ca8\"/>", x + cw - 5.5 * k, y + 1.2 * k + 4.0 * k, 4.0 * k, -4.0 * k));
    }
    if c.fait {
        o.push_str(&format!("<path d=\"M{:.2} {:.2}l1.4 1.6l2.6 -3.2\" stroke=\"#111\" stroke-width=\"0.5\" fill=\"none\"/>", x + cw - 5.0 * k, y + 3.4 * k));
    }
    o.push_str(&glyphe(g, tx, y + 1.0 * k, 4.0 * k, "#5a3e8c"));
    o.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"#777\">{}</text>", tx + 5.2 * k, y + 4.2 * k, fs * 0.85, esc(&c.id)));
    let nom: String = c.nom.chars().filter(|ch| (*ch as u32) < 0x1F000 && *ch != '\u{FE0F}' && !(0x2600..0x27C0).contains(&(*ch as u32)) || "◇◈✓✗⧉▣◆◎⬡⊕⊟↯≈⌂✎△◌".contains(*ch)).collect();
    // jamais de tiret long « — » ni « – » (la règle) : « : » à la place
    let nom = nom.replace(" — ", " : ").replace(" – ", " : ").replace('—', ":").replace('–', ":");
    let (l1, l2) = couper(nom.trim(), ((cw - q - 4.0 * k) / (fs * 0.55)) as usize);
    o.push_str(&format!("<text x=\"{tx:.2}\" y=\"{:.2}\" font-size=\"{fs:.2}\" fill=\"#111\">{}</text>", y + 9.5 * k, esc(&l1)));
    o.push_str(&format!("<text x=\"{tx:.2}\" y=\"{:.2}\" font-size=\"{fs:.2}\" fill=\"#111\">{}</text>", y + 9.5 * k + fs * 1.2, esc(&l2)));
    o
}

/// Les achats (papier/achats.json, compilé dans xb) : par couche, une ligne par article : le QR vers la page de commande, le nom, la
/// quantité et le prix, la boutique, deux cases (commandé, reçu). Deux colonnes ; une couche coupée reprend son titre en haut de la suivante.
const ACHATS: &str = include_str!("../../../papier/achats.json");

enum Ligne<'a> { Couche(&'a serde_json::Value, f64, bool), Article(&'a serde_json::Value) }

fn chf(v: f64) -> String {
    let r = v.round() as i64;
    let s = r.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { o.push('\u{202F}'); }
        o.push(c);
    }
    o
}

fn colonne_achats(x0: f64, y0: f64, w: f64, h: f64, k: f64) -> String {
    let Ok(d) = serde_json::from_str::<serde_json::Value>(ACHATS) else { return String::new() };
    let Some(couches) = d["couches"].as_array() else { return String::new() };
    let somme = |c: &serde_json::Value| -> f64 { c["articles"].as_array().map(|a| a.iter().map(|x| x["qte"].as_f64().unwrap_or(0.0) * x["prix"].as_f64().unwrap_or(0.0)).sum()).unwrap_or(0.0) };
    let total: f64 = couches.iter().map(somme).sum();
    let n_art: usize = couches.iter().map(|c| c["articles"].as_array().map(|a| a.len()).unwrap_or(0)).sum();
    let mut o = String::new();
    let violet = "#7a5ca8";
    // le cadre et l'en-tête
    o.push_str(&format!("<rect x=\"{x0:.2}\" y=\"{y0:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" fill=\"none\" stroke=\"{violet}\" stroke-width=\"{:.2}\"/>", 1.4 * k));
    let pad = 4.0 * k;
    o.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"{violet}\" font-weight=\"700\">les achats · {} articles · ≈ {} CHF</text>", x0 + pad, y0 + 8.0 * k, 6.2 * k, n_art, chf(total)));
    o.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"#555\">scanner = la page de commande · cocher C quand c'est commandé, R quand c'est reçu · ✓ prix lu sur la page, ◇ estimé · hors port</text>", x0 + pad, y0 + 13.5 * k, 3.0 * k));
    let haut = y0 + 18.0 * k;
    let dispo = y0 + h - pad - haut;
    // les lignes : un titre par couche, puis ses articles
    let mut lignes: Vec<Ligne> = vec![];
    for c in couches {
        lignes.push(Ligne::Couche(c, somme(c), false));
        for a in c["articles"].as_array().into_iter().flatten() { lignes.push(Ligne::Article(a)); }
    }
    let n_couches = couches.len() as f64;
    let n_articles = n_art as f64;
    // la hauteur d'une ligne : la plus grande qui tient en deux colonnes (un titre de couche = 0,8 ligne, une reprise possible)
    let rh = ((2.0 * dispo) / (n_articles + 0.8 * (n_couches + 2.0)) ).min(17.0 * k);
    let th = 0.8 * rh;
    let gap_col = 4.0 * k;
    let cw = (w - 2.0 * pad - gap_col) / 2.0;
    let mut col = 0;
    let mut yy = haut;
    let mut couche_courante: Option<&serde_json::Value> = None;
    for l in lignes.iter() {
        let besoin = match l { Ligne::Couche(..) => th + rh, Ligne::Article(_) => rh };
        if yy + besoin > haut + dispo + 0.01 && col == 0 {
            col = 1;
            yy = haut;
            if let (Ligne::Article(_), Some(c)) = (l, couche_courante) {
                o.push_str(&titre_couche(c, somme(c), true, x0 + pad + cw + gap_col, yy, cw, th, k));
                yy += th;
            }
        }
        let cx = x0 + pad + col as f64 * (cw + gap_col);
        match l {
            Ligne::Couche(c, s, suite) => {
                couche_courante = Some(c);
                o.push_str(&titre_couche(c, *s, *suite, cx, yy, cw, th, k));
                yy += th;
            }
            Ligne::Article(a) => {
                o.push_str(&ligne_achat(a, cx, yy, cw, rh, k));
                yy += rh;
            }
        }
    }
    // le récapitulatif : chaque couche, le total, le port, la case « tout commandé »
    let rx = x0 + pad + cw + gap_col;
    let lh = 6.2 * k;
    let n = couches.len() as f64;
    let bloc = (n + 4.2) * lh + 6.0 * k;
    let ry = (y0 + h - pad - bloc).max(yy + 4.0 * k);
    o.push_str(&format!("<rect x=\"{rx:.2}\" y=\"{ry:.2}\" width=\"{cw:.2}\" height=\"{bloc:.2}\" fill=\"#efeaf7\"/>"));
    o.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"#5a3e8c\" font-weight=\"700\">le premier xerboxion, couche par couche</text>", rx + 3.0 * k, ry + 7.0 * k, 4.2 * k));
    let mut ly = ry + 7.0 * k + lh;
    for c in couches {
        o.push_str(&format!("<text x=\"{:.2}\" y=\"{ly:.2}\" font-size=\"{:.2}\" fill=\"#333\">{}</text><text x=\"{:.2}\" y=\"{ly:.2}\" font-size=\"{:.2}\" fill=\"#333\" text-anchor=\"end\">{} CHF</text>", rx + 5.0 * k, 3.6 * k, esc(c["nom"].as_str().unwrap_or("")), rx + cw - 4.0 * k, 3.6 * k, chf(somme(c))));
        ly += lh;
    }
    let port = 60.0;
    o.push_str(&format!("<text x=\"{:.2}\" y=\"{ly:.2}\" font-size=\"{:.2}\" fill=\"#777\">le port des commandes (estimé)</text><text x=\"{:.2}\" y=\"{ly:.2}\" font-size=\"{:.2}\" fill=\"#777\" text-anchor=\"end\">≈ {} CHF</text>", rx + 5.0 * k, 3.6 * k, rx + cw - 4.0 * k, 3.6 * k, chf(port)));
    ly += lh * 1.1;
    o.push_str(&format!("<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#5a3e8c\" stroke-width=\"0.4\"/>", rx + 5.0 * k, ly - lh * 0.75, rx + cw - 4.0 * k, ly - lh * 0.75));
    o.push_str(&format!("<text x=\"{:.2}\" y=\"{ly:.2}\" font-size=\"{:.2}\" fill=\"#5a3e8c\" font-weight=\"700\">en tout</text><text x=\"{:.2}\" y=\"{ly:.2}\" font-size=\"{:.2}\" fill=\"#5a3e8c\" font-weight=\"700\" text-anchor=\"end\">≈ {} CHF</text>", rx + 5.0 * k, 4.6 * k, rx + cw - 4.0 * k, 4.6 * k, chf(total + port)));
    o
}

fn titre_couche(c: &serde_json::Value, s: f64, suite: bool, x: f64, y: f64, w: f64, th: f64, k: f64) -> String {
    let g = match c["id"].as_str().unwrap_or("") { "cubion" => "k4[p3 p3 p3 p3]", "xion" => "k2", "boxion" => "p3", "xerboxion" => "logo", "xerbot" => "k3", _ => "p7" };
    let fs = (th * 0.42).min(5.0 * k);
    let mut o = format!("<rect x=\"{x:.2}\" y=\"{:.2}\" width=\"{w:.2}\" height=\"{:.2}\" fill=\"#efeaf7\"/>", y + th * 0.12, th * 0.76);
    o.push_str(&glyphe(g, x + 1.2 * k, y + th * 0.2, th * 0.6, "#5a3e8c"));
    o.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{fs:.2}\" fill=\"#5a3e8c\"><tspan font-weight=\"700\">{}{}</tspan><tspan font-size=\"{:.2}\" dx=\"{:.2}\">{}</tspan></text>", x + th * 0.6 + 3.0 * k, y + th * 0.62, esc(c["nom"].as_str().unwrap_or("")), if suite { " (suite)" } else { "" }, fs * 0.6, 2.5 * k, esc(c["dit"].as_str().unwrap_or(""))));
    o.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{fs:.2}\" fill=\"#5a3e8c\" font-weight=\"700\" text-anchor=\"end\">≈ {} CHF</text>", x + w - 1.5 * k, y + th * 0.62, chf(s)));
    o
}

fn ligne_achat(a: &serde_json::Value, x: f64, y: f64, w: f64, rh: f64, k: f64) -> String {
    let mut o = String::new();
    let m = 1.8 * k;   // la zone calme du QR : sans elle, un téléphone lit mal
    let q = rh - 2.0 * m;
    o.push_str(&format!("<rect x=\"{x:.2}\" y=\"{:.2}\" width=\"{w:.2}\" height=\"{:.2}\" fill=\"#fff\" stroke=\"#ccc\" stroke-width=\"0.25\"/>", y + 0.3 * k, rh - 0.6 * k));
    let lien = a["lien"].as_str().unwrap_or("");
    if lien.is_empty() {
        o.push_str(&format!("<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{q:.2}\" height=\"{q:.2}\" fill=\"none\" stroke=\"#bbb\" stroke-width=\"0.3\" stroke-dasharray=\"1 1\"/>", x + m, y + m));
    } else {
        o.push_str(&qr_svg_ecc(lien, x + m, y + m, q, QrCodeEcc::Low));
    }
    let tx = x + q + 2.0 * m + 0.6 * k;
    let cases = 2.0 * (4.0 * k + 4.6 * k);
    let fs = (rh * 0.22).min(3.4 * k);
    let nom = a["nom"].as_str().unwrap_or("");
    let (l1, l2) = couper(nom, ((w - (tx - x) - cases - 2.0 * k) / (fs * 0.56)) as usize);
    o.push_str(&format!("<text x=\"{tx:.2}\" y=\"{:.2}\" font-size=\"{fs:.2}\" fill=\"#111\">{}</text>", y + rh * 0.3, esc(&l1)));
    if !l2.is_empty() {
        o.push_str(&format!("<text x=\"{tx:.2}\" y=\"{:.2}\" font-size=\"{fs:.2}\" fill=\"#111\">{}</text>", y + rh * 0.3 + fs * 1.15, esc(&l2)));
    }
    let qte = a["qte"].as_f64().unwrap_or(0.0);
    let prix = a["prix"].as_f64().unwrap_or(0.0);
    let qs = if qte.fract() == 0.0 { format!("{}", qte as i64) } else { format!("{qte}").replace('.', ",") };
    let ps = if prix.fract() == 0.0 { format!("{}", prix as i64) } else { format!("{prix:.2}").replace('.', ",") };
    let marque = if a["verifie"].as_bool().unwrap_or(false) { "✓" } else { "◇" };
    o.push_str(&format!("<text x=\"{tx:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"#555\">{qs} × {ps} = <tspan font-weight=\"700\" fill=\"#111\">{} CHF</tspan> · {} {marque}</text>", y + rh - 1.8 * k, fs * 0.85, chf(qte * prix), esc(a["boutique"].as_str().unwrap_or(""))));
    // les deux cases : C (commandé), R (reçu)
    for (i, l) in ["C", "R"].iter().enumerate() {
        let bx = x + w - cases + i as f64 * (4.0 * k + 4.6 * k) + 4.6 * k - 1.2 * k;
        let by = y + (rh - 4.0 * k) / 2.0;
        o.push_str(&format!("<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" fill=\"#777\" text-anchor=\"end\">{l}</text><rect x=\"{bx:.2}\" y=\"{by:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"none\" stroke=\"#111\" stroke-width=\"0.35\"/>", bx - 0.8 * k, by + 3.0 * k, 2.6 * k, 4.0 * k, 4.0 * k));
    }
    o
}
