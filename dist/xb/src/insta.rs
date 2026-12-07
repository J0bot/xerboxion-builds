//! xb insta sons (07.12.2026). RS-7 : « sur Instagram, jamais de description : juste du son. La playlist xerboxion, calée entre chaque post :
//! je ne peux mettre que 90 secondes du son, donc le prochain post prend les 90 secondes à partir de là où le premier s'est arrêté ; toute la
//! playlist passe dans tous les posts. Donne-moi les timestamps pour chaque post. » Le compte, c'est lui qui le tient (pas de bot).
//!
//!   xb insta sons <playlist> [--duree 90] [--depuis N]
//! La playlist : un .m3u (les durées des #EXTINF) ou un texte, un son par ligne : « Artiste - Titre | 3:42 » (ou « … 3:42 » en fin de ligne).
//! Un post = un seul son (Instagram n'en met qu'un) : il prend les 90 s suivantes du son en cours ; s'il reste moins de 90 s, le post prend
//! la fin du son (s'il reste moins de 15 s, on passe au son suivant).

use crate::term;

fn duree(s: &str) -> Option<u32> {
    let p: Vec<&str> = s.trim().split(':').collect();
    let n: Vec<u32> = p.iter().filter_map(|x| x.trim().parse().ok()).collect();
    if n.len() != p.len() || n.is_empty() {
        return None;
    }
    Some(n.iter().fold(0, |a, x| a * 60 + x))
}

fn mmss(s: u32) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn lire(texte: &str) -> Vec<(String, u32)> {
    let mut v = vec![];
    let mut extinf: Option<(String, u32)> = None;
    for l in texte.lines() {
        let l = l.trim();
        if l.is_empty() {
            continue;
        }
        if let Some(r) = l.strip_prefix("#EXTINF:") {
            if let Some((d, t)) = r.split_once(',') {
                if let Ok(d) = d.trim().parse::<f64>() {
                    extinf = Some((t.trim().to_string(), d.round() as u32));
                }
            }
            continue;
        }
        if l.starts_with('#') {
            continue;
        }
        if let Some(e) = extinf.take() {
            v.push(e);
            continue;
        }
        let (titre, d) = match l.rsplit_once('|') {
            Some((t, d)) => (t.trim().to_string(), duree(d)),
            None => match l.rsplit_once(char::is_whitespace) {
                Some((t, d)) => (t.trim().to_string(), duree(d)),
                None => (l.to_string(), None),
            },
        };
        if let Some(d) = d {
            v.push((titre, d));
        }
    }
    v
}

/// Les posts : (n° du post, n° du son, titre, début, fin).
pub fn decouper(sons: &[(String, u32)], par_post: u32) -> Vec<(usize, usize, String, u32, u32)> {
    let mut posts = vec![];
    for (i, (t, d)) in sons.iter().enumerate() {
        let mut debut = 0;
        while debut < *d {
            let reste = d - debut;
            if reste < 15 && debut > 0 {
                break;
            }
            let fin = debut + reste.min(par_post);
            posts.push((posts.len() + 1, i + 1, t.clone(), debut, fin));
            debut = fin;
        }
    }
    posts
}

pub fn lancer(chemin: Option<&str>, par_post: u32, depuis: usize) -> i32 {
    let Some(c) = chemin else {
        println!("  ✗ xb insta sons <playlist.m3u | playlist.txt> [--duree 90] [--depuis N]");
        println!("    {}", term::pale("un texte : un son par ligne, « Artiste - Titre | 3:42 »"));
        return 1;
    };
    let Ok(t) = std::fs::read_to_string(c) else {
        println!("  ✗ {c} ne se lit pas");
        return 1;
    };
    let sons = lire(&t);
    if sons.is_empty() {
        println!("  ✗ aucun son avec sa durée dans {c}");
        return 1;
    }
    let posts = decouper(&sons, par_post);
    let total: u32 = sons.iter().map(|s| s.1).sum();
    println!("\n  la playlist : {} sons, {} ; {} posts de {par_post} s au plus\n", sons.len(), mmss(total), posts.len());
    for (n, i, titre, d, f) in posts.iter().filter(|p| p.0 >= depuis) {
        println!("  post {:>3}  {} {:<40} {} → {}", n, term::pale(&format!("son {i:>2}")), titre.chars().take(40).collect::<String>(), mmss(*d), mmss(*f));
    }
    println!();
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn la_suite() {
        let s = lire("A - Un | 3:00\nB - Deux 1:40\n#EXTM3U\n#EXTINF:100,C - Trois\nc.mp3");
        assert_eq!(s, vec![("A - Un".into(), 180), ("B - Deux".into(), 100), ("C - Trois".into(), 100)]);
        let p = decouper(&s, 90);
        // A : 0-90, 90-180 ; B : 0-90 (le reste, 10 s, est sauté) ; C : 0-90, puis 10 s sautées
        assert_eq!(p.iter().map(|x| (x.1, x.3, x.4)).collect::<Vec<_>>(), vec![(1, 0, 90), (1, 90, 180), (2, 0, 90), (3, 0, 90)]);
    }
}
