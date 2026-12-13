//! xb montage (07.12.2026). RS-7 : « la chaîne, c'est pour m'aider à faire des vidéos : il faut faire le montage des tsoins en vidéo, je
//! dois avoir mon outil de montage ; jamais ArtCraft cette semaine, c'est chill ».
//!
//!   xb montage                          tes clips récents (pourriture-4, Vidéos, Téléchargements, Bureau), numérotés
//!   xb montage faire 1 3 4 [options]    les coller dans cet ordre (des numéros de la liste, ou des fichiers)
//!       --format youtube | short        1920 × 1080 (défaut) ou 1080 × 1920 (Shorts, Reels)
//!       --son <fichier>                 la musique du montage (coupée à la longueur de la vidéo, fondu à la fin) ; sinon le son des clips
//!       --vers <fichier.mp4>            sinon <xerboxion>/montages/<date>.mp4
//!
//! Tout passe par ffmpeg (pourriture-4 s'en sert déjà) : chaque clip est mis à la taille (sans déformer, des bandes noires si besoin),
//! à 30 images par seconde, puis collé au suivant. H.264 et AAC : ce que YouTube et Instagram prennent tels quels.

use crate::{conf, term};
use std::path::{Path, PathBuf};
use std::process::Command;

const EXT: [&str; 6] = ["mp4", "mov", "mkv", "webm", "m4v", "avi"];

fn ffmpeg() -> Option<PathBuf> {
    let nom = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    // celui de pourriture-4 ou de xb d'abord, puis le PATH
    let ici = [conf::home().join("opt").join("ffmpeg").join(nom), conf::home().join("bin").join(nom)];
    if let Some(f) = ici.into_iter().find(|f| f.is_file()) {
        return Some(f);
    }
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(nom)).find(|f| f.is_file()))
}

fn dossiers() -> Vec<PathBuf> {
    let h = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    vec![conf::home().join("pourriture-4").join("fichiers"), conf::home().join("tsoins"), h.join("Videos"), h.join("Vidéos"), h.join("Videos").join("Captures"), h.join("Downloads"), h.join("Téléchargements"), h.join("Desktop")]
}

/// Les clips vidéo des dossiers habituels, du plus récent au plus ancien.
pub fn clips() -> Vec<(PathBuf, std::time::SystemTime, u64)> {
    let mut v = vec![];
    fn parcourir(d: &Path, prof: u32, v: &mut Vec<(PathBuf, std::time::SystemTime, u64)>) {
        let Ok(l) = std::fs::read_dir(d) else { return };
        for e in l.flatten() {
            let p = e.path();
            if p.is_dir() {
                if prof < 2 { parcourir(&p, prof + 1, v); }
            } else if p.extension().map(|x| EXT.contains(&x.to_string_lossy().to_lowercase().as_str())).unwrap_or(false) {
                if let Ok(m) = e.metadata() {
                    v.push((p, m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len()));
                }
            }
        }
    }
    for d in dossiers() {
        parcourir(&d, 0, &mut v);
    }
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.dedup_by(|a, b| a.0 == b.0);
    v
}

pub fn liste() -> i32 {
    let c = clips();
    if c.is_empty() {
        println!("  ◌ aucun clip dans {}", dossiers().iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", "));
        return 0;
    }
    let maintenant = std::time::SystemTime::now();
    for (i, (p, t, o)) in c.iter().take(40).enumerate() {
        let age = maintenant.duration_since(*t).map(|d| d.as_secs()).unwrap_or(0);
        let quand = if age < 3600 { format!("il y a {} min", age / 60) } else if age < 86400 { format!("il y a {} h", age / 3600) } else { format!("il y a {} j", age / 86400) };
        println!("  {:>3}  {:<44} {}", i + 1, p.file_name().unwrap_or_default().to_string_lossy(), term::pale(&format!("{} · {:.1} Mo", quand, *o as f64 / 1048576.0)));
    }
    println!("  {}", term::pale("xb montage faire 1 2 3 [--son musique.mp3] [--format short] : les coller dans cet ordre"));
    println!("  {}", term::pale("xb montage tout --son <le dossier de ta playlist> [--depuis 30] : l'ultra tsoin, tous les clips sur la playlist"));
    if ffmpeg().is_none() {
        println!("  {}", term::pale(if cfg!(windows) { "◌ ffmpeg manque : winget install Gyan.FFmpeg" } else { "◌ ffmpeg manque : sudo apt install ffmpeg" }));
    }
    0
}

/// Les arguments de ffmpeg pour coller des clips (testés sans ffmpeg). Le son : la musique (--son) ; sinon celui des clips s'ils en ont
/// TOUS ; sinon un silence (une piste vide, coupée à la longueur de la vidéo).
pub fn arguments(entrees: &[PathBuf], son: Option<&Path>, short: bool, avec_son_des_clips: &[bool], vers: &Path) -> Vec<String> {
    let (w, h) = if short { (1080, 1920) } else { (1920, 1080) };
    let n = entrees.len();
    let son_des_clips = son.is_none() && avec_son_des_clips.len() == n && avec_son_des_clips.iter().all(|x| *x);
    let mut a: Vec<String> = vec!["-y".into(), "-hide_banner".into()];
    for e in entrees {
        a.push("-i".into());
        a.push(e.display().to_string());
    }
    match son {
        Some(s) => { a.push("-i".into()); a.push(s.display().to_string()); }
        None if !son_des_clips => { for x in ["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"] { a.push(x.into()); } }
        None => {}
    }
    let mut f = String::new();
    for i in 0..n {
        // la taille sans déformer, des bandes noires si le format diffère ; 30 images par seconde ; le même format de pixels
        f.push_str(&format!("[{i}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30,format=yuv420p[v{i}];"));
        if son_des_clips {
            f.push_str(&format!("[{i}:a]aresample=48000,aformat=channel_layouts=stereo[a{i}];"));
        }
    }
    if son_des_clips {
        for i in 0..n {
            f.push_str(&format!("[v{i}][a{i}]"));
        }
        f.push_str(&format!("concat=n={n}:v=1:a=1[v][a]"));
    } else {
        for i in 0..n {
            f.push_str(&format!("[v{i}]"));
        }
        // la musique (un fondu de 2 s au début) ou le silence ; -shortest les coupe à la longueur de la vidéo
        f.push_str(&format!("concat=n={n}:v=1:a=0[v];[{n}:a]{}[a]", if son.is_some() { "afade=t=in:d=2" } else { "anull" }));
    }
    a.push("-filter_complex".into());
    a.push(f);
    for m in ["-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-shortest"] {
        a.push(m.into());
    }
    a.push(vers.display().to_string());
    a
}

fn a_du_son(ff: &Path, f: &Path) -> bool {
    // ffmpeg -i <f> écrit ses flux sur stderr : « Audio: » s'il y a du son
    Command::new(ff).arg("-hide_banner").arg("-i").arg(f).output().map(|o| String::from_utf8_lossy(&o.stderr).contains("Audio:")).unwrap_or(false)
}

pub fn faire(choix: &[String], son: Option<&str>, format: Option<&str>, vers: Option<&str>) -> i32 {
    if choix.is_empty() {
        println!("  ✗ xb montage faire 1 2 3 : les numéros de xb montage, ou des fichiers");
        return 1;
    }
    let Some(ff) = ffmpeg() else {
        println!("  ✗ ffmpeg manque : {}", if cfg!(windows) { "winget install Gyan.FFmpeg" } else { "sudo apt install ffmpeg" });
        return 1;
    };
    let liste = clips();
    let mut entrees = vec![];
    for c in choix {
        let p = match c.parse::<usize>() {
            Ok(n) if n >= 1 && n <= liste.len() => liste[n - 1].0.clone(),
            _ => PathBuf::from(c),
        };
        if !p.is_file() {
            println!("  ✗ {c} : ni un numéro de la liste, ni un fichier");
            return 1;
        }
        entrees.push(p);
    }
    let son = son.map(PathBuf::from);
    if let Some(s) = &son {
        if !s.is_file() {
            println!("  ✗ --son {} : introuvable", s.display());
            return 1;
        }
    }
    let short = matches!(format, Some("short") | Some("shorts") | Some("reel") | Some("vertical"));
    let dossier = conf::home().join("montages");
    let _ = std::fs::create_dir_all(&dossier);
    let quand = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let sortie = vers.map(PathBuf::from).unwrap_or_else(|| dossier.join(format!("montage-{quand}{}.mp4", if short { "-short" } else { "" })));
    let sons: Vec<bool> = if son.is_some() { vec![] } else { entrees.iter().map(|e| a_du_son(&ff, e)).collect() };
    let args = arguments(&entrees, son.as_deref(), short, &sons, &sortie);
    let att = term::Attente::new(&format!("le montage de {} clip(s) en {}…", entrees.len(), if short { "1080 × 1920" } else { "1920 × 1080" }));
    let o = Command::new(&ff).args(&args).output();
    drop(att);
    match o {
        Ok(o) if o.status.success() => {
            println!("  {} {}", term::vert("✓"), sortie.display());
            println!("    {}", term::pale("prêt pour YouTube (H.264, AAC) ; un tsoin de plus dans ta chaîne"));
            0
        }
        Ok(o) => {
            let e = String::from_utf8_lossy(&o.stderr);
            println!("  ✗ ffmpeg a refusé : {}", e.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("?"));
            1
        }
        Err(e) => {
            println!("  ✗ ffmpeg : {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    #[test]
    fn deux_clips_avec_musique() {
        let a = super::arguments(&[PathBuf::from("a.mp4"), PathBuf::from("b.mov")], Some(std::path::Path::new("m.mp3")), false, &[], &PathBuf::from("o.mp4"));
        let f = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(f.contains("[0:v]scale=1920:1080"));
        assert!(f.contains("[v0][v1]concat=n=2:v=1:a=0[v]"));
        assert!(f.contains("[2:a]afade"));
        assert_eq!(a.last().unwrap(), "o.mp4");
    }

    #[test]
    fn short_sans_musique_un_clip_muet() {
        let a = super::arguments(&[PathBuf::from("a.mp4"), PathBuf::from("b.mp4")], None, true, &[true, false], &PathBuf::from("o.mp4"));
        let f = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(f.contains("scale=1080:1920"));
        assert!(a.iter().any(|x| x.starts_with("anullsrc")));
        assert!(f.contains("[v0][v1]concat=n=2:v=1:a=0[v];[2:a]anull[a]"));
    }

    #[test]
    fn tous_avec_son() {
        let a = super::arguments(&[PathBuf::from("a.mp4"), PathBuf::from("b.mp4")], None, false, &[true, true], &PathBuf::from("o.mp4"));
        let f = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(f.contains("[v0][a0][v1][a1]concat=n=2:v=1:a=1[v][a]"));
    }
}

/// La durée d'un média en secondes (lue dans « Duration: hh:mm:ss.cc » de ffmpeg -i).
fn duree(ff: &Path, f: &Path) -> Option<f64> {
    let o = Command::new(ff).arg("-hide_banner").arg("-i").arg(f).output().ok()?;
    let t = String::from_utf8_lossy(&o.stderr).to_string();
    let d = t.split("Duration: ").nth(1)?.split(',').next()?.trim().to_string();
    let p: Vec<f64> = d.split(':').filter_map(|x| x.parse().ok()).collect();
    (p.len() == 3).then(|| p[0] * 3600.0 + p[1] * 60.0 + p[2])
}

/// Les arguments de l'ultra tsoin : les clips coupés (chacun sa part), la playlist enchaînée en bande son.
pub fn arguments_tout(clips: &[(PathBuf, f64, f64)], sons: &[PathBuf], short: bool, vers: &Path) -> Vec<String> {
    let (w, h) = if short { (1080, 1920) } else { (1920, 1080) };
    let mut a: Vec<String> = vec!["-y".into(), "-hide_banner".into()];
    for (c, debut, d) in clips {
        // -ss avant -i : le saut est rapide ; -t : la part du clip
        for x in ["-ss".to_string(), format!("{debut:.2}"), "-t".into(), format!("{d:.2}"), "-i".into(), c.display().to_string()] {
            a.push(x);
        }
    }
    for s in sons {
        a.push("-i".into());
        a.push(s.display().to_string());
    }
    let n = clips.len();
    let mut f = String::new();
    for i in 0..n {
        f.push_str(&format!("[{i}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30,format=yuv420p[v{i}];"));
    }
    for i in 0..n {
        f.push_str(&format!("[v{i}]"));
    }
    f.push_str(&format!("concat=n={n}:v=1:a=0[v];"));
    for j in 0..sons.len() {
        f.push_str(&format!("[{}:a]", n + j));
    }
    f.push_str(&format!("concat=n={}:v=0:a=1,afade=t=in:d=2[a]", sons.len().max(1)));
    a.push("-filter_complex".into());
    a.push(f);
    for m in ["-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-preset", "veryfast", "-crf", "21", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-shortest"] {
        a.push(m.into());
    }
    a.push(vers.display().to_string());
    a
}

/// xb montage tout --son <dossier|fichier> : l'ultra tsoin (07.12, RS-7 : « des tonnes de vidéos sur le xerboxion, ça va être une purge de
/// tout monter ; c'est un nouveau docking mechanism, un ultra tsoin ; check la playlist »). Tous les clips, du plus ancien au plus récent
/// (l'histoire dans l'ordre), chacun coupé à sa part de la playlist (sa durée / le nombre de clips), pris au milieu du clip ; la
/// playlist enchaînée en bande son. --depuis N : seulement les N derniers jours.
pub fn tout(son: Option<&str>, format: Option<&str>, vers: Option<&str>, depuis_jours: Option<u64>) -> i32 {
    let Some(ff) = ffmpeg() else {
        println!("  ✗ ffmpeg manque : {}", if cfg!(windows) { "winget install Gyan.FFmpeg" } else { "sudo apt install ffmpeg" });
        return 1;
    };
    let Some(son) = son.map(PathBuf::from) else {
        println!("  ✗ xb montage tout --son <le dossier de ta playlist, ou un fichier> : la bande son fixe la durée");
        return 1;
    };
    let mut sons: Vec<PathBuf> = if son.is_dir() {
        std::fs::read_dir(&son).map(|l| l.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| ["mp3", "m4a", "flac", "wav", "ogg", "opus", "aac"].contains(&x.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)).collect()).unwrap_or_default()
    } else {
        vec![son.clone()]
    };
    sons.sort();
    if sons.is_empty() || !sons[0].is_file() {
        println!("  ✗ {} : pas de son dedans", son.display());
        return 1;
    }
    let att = term::Attente::new("je mesure la playlist et les clips…");
    let total: f64 = sons.iter().filter_map(|s| duree(&ff, s)).sum();
    let limite = depuis_jours.map(|j| std::time::SystemTime::now() - std::time::Duration::from_secs(j * 86400));
    let mut c: Vec<(PathBuf, std::time::SystemTime)> = clips().into_iter().filter(|(_, t, _)| limite.map(|l| *t >= l).unwrap_or(true)).map(|(p, t, _)| (p, t)).collect();
    c.sort_by(|a, b| a.1.cmp(&b.1));
    let avec_duree: Vec<(PathBuf, f64)> = c.into_iter().filter_map(|(p, _)| duree(&ff, &p).filter(|d| *d >= 1.0).map(|d| (p, d))).collect();
    drop(att);
    if avec_duree.is_empty() || total < 1.0 {
        println!("  ✗ rien à monter ({} clips lisibles, playlist de {:.0} s)", avec_duree.len(), total);
        return 1;
    }
    let part = (total / avec_duree.len() as f64).max(1.5);
    // chaque clip : sa part, prise au milieu (le début d'une capture, c'est souvent la mise en place)
    let coupes: Vec<(PathBuf, f64, f64)> = avec_duree.iter().map(|(p, d)| { let t = part.min(*d); (p.clone(), ((d - t) / 2.0).max(0.0), t) }).collect();
    let short = matches!(format, Some("short") | Some("shorts") | Some("reel") | Some("vertical"));
    let dossier = conf::home().join("montages");
    let _ = std::fs::create_dir_all(&dossier);
    let quand = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let sortie = vers.map(PathBuf::from).unwrap_or_else(|| dossier.join(format!("ultra-tsoin-{quand}.mp4")));
    println!("  ◇ {} clips, {:.1} s chacun, sur {} morceau(x) ({:.0} min {:.0} s)", coupes.len(), part, sons.len(), (total / 60.0).floor(), total % 60.0);
    let args = arguments_tout(&coupes, &sons, short, &sortie);
    let att = term::Attente::new("l'ultra tsoin se monte (ça peut prendre du temps)…");
    let o = Command::new(&ff).args(&args).output();
    drop(att);
    match o {
        Ok(o) if o.status.success() => {
            println!("  {} {}", term::vert("✓"), sortie.display());
            0
        }
        Ok(o) => {
            println!("  ✗ ffmpeg a refusé : {}", String::from_utf8_lossy(&o.stderr).lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("?"));
            1
        }
        Err(e) => {
            println!("  ✗ ffmpeg : {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests_tout {
    use std::path::PathBuf;
    #[test]
    fn trois_clips_deux_morceaux() {
        let a = super::arguments_tout(&[(PathBuf::from("a.mp4"), 1.0, 5.0), (PathBuf::from("b.mp4"), 0.0, 5.0), (PathBuf::from("c.mp4"), 2.5, 5.0)], &[PathBuf::from("1.mp3"), PathBuf::from("2.mp3")], false, &PathBuf::from("o.mp4"));
        let f = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(f.contains("[v0][v1][v2]concat=n=3:v=1:a=0[v];[3:a][4:a]concat=n=2:v=0:a=1"));
        assert!(a.windows(2).any(|w| w[0] == "-ss" && w[1] == "2.50"));
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// xb montage amarrer (07.12, RS-7 : « il faut amarrer les moments où j'écoutais du son avec le son dans les vidéos, c'était ça le but »).
// Pour chaque vidéo : l'heure où elle a été filmée → le morceau qui jouait à ce moment (l'historique d'écoute) → le même instant dans
// le morceau, propre, posé sous la vidéo.

/// Une écoute : sa fin (secondes depuis 1970, UTC), sa durée jouée (s), le titre, l'artiste.
#[derive(Clone, Debug)]
pub struct Ecoute {
    pub fin: f64,
    pub duree: f64,
    pub titre: String,
    pub artiste: String,
}

/// « 2026-11-20T13:41:05Z », « 2026-11-20 13:41 », « 2026-11-20 13:41:05 » (UTC) → secondes depuis 1970.
pub fn epoch(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches('Z');
    let (d, h) = s.split_once(['T', ' '])?;
    let dp: Vec<i64> = d.split('-').filter_map(|x| x.parse().ok()).collect();
    if dp.len() != 3 { return None; }
    let h = h.split(['+', '.']).next().unwrap_or(h);
    let hp: Vec<f64> = h.split(':').filter_map(|x| x.parse().ok()).collect();
    if hp.len() < 2 { return None; }
    // les jours depuis 1970 (l'algorithme « days from civil »)
    let (y, m, j) = (dp[0] - if dp[1] <= 2 { 1 } else { 0 }, dp[1], dp[2]);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + j - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let jours = era * 146097 + doe - 719468;
    Some(jours as f64 * 86400.0 + hp[0] * 3600.0 + hp[1] * 60.0 + hp.get(2).copied().unwrap_or(0.0))
}

/// L'historique : un fichier ou un dossier de .json (l'export Spotify « étendu » ou « compte », ou l'historique du labo).
pub fn historique(chemin: &Path) -> Vec<Ecoute> {
    let fichiers: Vec<PathBuf> = if chemin.is_dir() {
        std::fs::read_dir(chemin).map(|l| l.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "json").unwrap_or(false)).collect()).unwrap_or_default()
    } else {
        vec![chemin.to_path_buf()]
    };
    let mut v = vec![];
    for f in fichiers {
        let Ok(t) = std::fs::read_to_string(&f) else { continue };
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&t) else { continue };
        let items = j.as_array().cloned().or_else(|| j["items"].as_array().cloned()).or_else(|| j["ecoutes"].as_array().cloned()).unwrap_or_default();
        for it in items {
            let s = |ks: &[&str]| ks.iter().find_map(|k| it[*k].as_str().map(String::from)).unwrap_or_default();
            let n = |ks: &[&str]| ks.iter().find_map(|k| it[*k].as_f64()).unwrap_or(0.0);
            let Some(fin) = epoch(&s(&["ts", "endTime", "joue_le", "played_at"])) else { continue };
            let titre = s(&["master_metadata_track_name", "trackName", "titre", "name"]);
            if titre.is_empty() { continue; }
            v.push(Ecoute { fin, duree: n(&["ms_played", "msPlayed", "ms"]) / 1000.0, titre, artiste: s(&["master_metadata_album_artist_name", "artistName", "artistes"]) });
        }
    }
    v.sort_by(|a, b| a.fin.partial_cmp(&b.fin).unwrap_or(std::cmp::Ordering::Equal));
    v
}

/// Le morceau qui jouait à l'instant t, et où on en était dedans (s).
pub fn a_l_instant(h: &[Ecoute], t: f64) -> Option<(&Ecoute, f64)> {
    h.iter().find(|e| e.duree > 0.0 && t >= e.fin - e.duree && t < e.fin).map(|e| (e, t - (e.fin - e.duree)))
}

fn simple(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Le fichier local d'un morceau (son titre dans le nom du fichier), dans un dossier de musique.
fn fichier_du_morceau(dossier: &Path, titre: &str) -> Option<PathBuf> {
    let t = simple(titre);
    if t.len() < 3 { return None; }
    let mut pile = vec![dossier.to_path_buf()];
    while let Some(d) = pile.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() { pile.push(p); continue; }
            if p.extension().map(|x| ["mp3", "m4a", "flac", "wav", "ogg", "opus", "aac", "webm"].contains(&x.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
                && simple(&p.file_stem().unwrap_or_default().to_string_lossy()).contains(&t) {
                return Some(p);
            }
        }
    }
    None
}

/// L'heure où une vidéo a commencé : « creation_time » de ses métadonnées (le téléphone, OBS), sinon sa date de fichier moins sa durée.
fn debut_video(ff: &Path, f: &Path, duree: f64) -> Option<f64> {
    let o = Command::new(ff).arg("-hide_banner").arg("-i").arg(f).output().ok()?;
    let t = String::from_utf8_lossy(&o.stderr).to_string();
    if let Some(c) = t.lines().find(|l| l.trim_start().starts_with("creation_time")).and_then(|l| l.split_once(':').map(|x| x.1.trim().to_string())) {
        if let Some(e) = epoch(&c) { return Some(e); }
    }
    let m = std::fs::metadata(f).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64();
    Some(m - duree)
}

/// Les arguments : chaque clip avec SON son (le morceau à l'instant, ou le son du clip, ou un silence).
/// son = Some((fichier, décalage)) pour un clip amarré, None sinon ; propre = le clip a du son à lui.
pub fn arguments_amarrer(clips: &[(PathBuf, f64, Option<(PathBuf, f64)>, bool)], short: bool, vers: &Path) -> Vec<String> {
    let (w, h) = if short { (1080, 1920) } else { (1920, 1080) };
    let mut a: Vec<String> = vec!["-y".into(), "-hide_banner".into()];
    let mut idx = 0usize;
    let mut f = String::new();
    let mut paires = String::new();
    for (i, (c, d, son, propre)) in clips.iter().enumerate() {
        for x in ["-t".to_string(), format!("{d:.2}"), "-i".into(), c.display().to_string()] { a.push(x); }
        let iv = idx;
        idx += 1;
        f.push_str(&format!("[{iv}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30,format=yuv420p[v{i}];"));
        let ia = match son {
            Some((m, off)) => {
                for x in ["-ss".to_string(), format!("{off:.2}"), "-t".into(), format!("{d:.2}"), "-i".into(), m.display().to_string()] { a.push(x); }
                idx += 1;
                format!("{}:a", idx - 1)
            }
            None if *propre => format!("{iv}:a"),
            None => {
                for x in ["-f".to_string(), "lavfi".into(), "-t".into(), format!("{d:.2}"), "-i".into(), "anullsrc=r=48000:cl=stereo".into()] { a.push(x); }
                idx += 1;
                format!("{}:a", idx - 1)
            }
        };
        // chaque son coupé à la longueur de son clip, au même format
        f.push_str(&format!("[{ia}]atrim=0:{d:.2},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,apad=whole_dur={d:.2}[a{i}];"));
        paires.push_str(&format!("[v{i}][a{i}]"));
    }
    f.push_str(&format!("{paires}concat=n={}:v=1:a=1[v][a]", clips.len()));
    a.push("-filter_complex".into());
    a.push(f);
    for m in ["-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-preset", "veryfast", "-crf", "21", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"] {
        a.push(m.into());
    }
    a.push(vers.display().to_string());
    a
}

/// xb montage amarrer --historique <export.json|dossier> --sons <dossier de musique> [--depuis N] [--format short] [--vers f.mp4]
pub fn amarrer(hist: Option<&str>, sons: Option<&str>, format: Option<&str>, vers: Option<&str>, depuis_jours: Option<u64>) -> i32 {
    let Some(ff) = ffmpeg() else {
        println!("  ✗ ffmpeg manque : {}", if cfg!(windows) { "winget install Gyan.FFmpeg" } else { "sudo apt install ffmpeg" });
        return 1;
    };
    let (Some(hist), Some(sons)) = (hist.map(PathBuf::from), sons.map(PathBuf::from)) else {
        println!("  ✗ xb montage amarrer --historique <ton export Spotify (.json, ou son dossier)> --sons <le dossier de tes morceaux>");
        println!("    {}", term::pale("l'export : spotify.com › Compte › Confidentialité › « historique de streaming étendu » (quelques jours)"));
        return 1;
    };
    let h = historique(&hist);
    if h.is_empty() {
        println!("  ✗ {} : aucune écoute lisible", hist.display());
        return 1;
    }
    let att = term::Attente::new("je cherche ce que tu écoutais pendant chaque vidéo…");
    let limite = depuis_jours.map(|j| std::time::SystemTime::now() - std::time::Duration::from_secs(j * 86400));
    let mut c: Vec<(PathBuf, std::time::SystemTime)> = clips().into_iter().filter(|(_, t, _)| limite.map(|l| *t >= l).unwrap_or(true)).map(|(p, t, _)| (p, t)).collect();
    c.sort_by(|a, b| a.1.cmp(&b.1));
    let mut plan = vec![];
    let mut lignes = vec![];
    for (p, _) in c {
        let Some(d) = duree(&ff, &p).filter(|d| *d >= 0.5) else { continue };
        let debut = debut_video(&ff, &p, d);
        let morceau = debut.and_then(|t| a_l_instant(&h, t));
        let son = morceau.and_then(|(e, off)| fichier_du_morceau(&sons, &e.titre).map(|f| (f, off)));
        let nom = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        lignes.push(match (&morceau, &son) {
            (Some((e, off)), Some(_)) => format!("  ♫ {nom:<36} {} à {}:{:02}", e.titre, (*off as u64) / 60, (*off as u64) % 60),
            (Some((e, _)), None) => format!("  ◐ {nom:<36} {} · {} (le fichier n'est pas dans {})", e.titre, e.artiste, sons.display()),
            _ => format!("  ◌ {nom:<36} rien n'était écouté (son du clip gardé)"),
        });
        plan.push((p.clone(), d, son, a_du_son(&ff, &p)));
    }
    drop(att);
    for l in &lignes { println!("{l}"); }
    let amarres = plan.iter().filter(|x| x.2.is_some()).count();
    if plan.is_empty() {
        println!("  ✗ aucun clip");
        return 1;
    }
    println!("  ◇ {amarres} vidéo(s) amarrée(s) à leur son sur {}", plan.len());
    let short = matches!(format, Some("short") | Some("shorts") | Some("reel") | Some("vertical"));
    let dossier = conf::home().join("montages");
    let _ = std::fs::create_dir_all(&dossier);
    let quand = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let sortie = vers.map(PathBuf::from).unwrap_or_else(|| dossier.join(format!("amarrage-{quand}.mp4")));
    let args = arguments_amarrer(&plan, short, &sortie);
    let att = term::Attente::new("l'amarrage se monte…");
    let o = Command::new(&ff).args(&args).output();
    drop(att);
    match o {
        Ok(o) if o.status.success() => { println!("  {} {}", term::vert("✓"), sortie.display()); 0 }
        Ok(o) => { println!("  ✗ ffmpeg a refusé : {}", String::from_utf8_lossy(&o.stderr).lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("?")); 1 }
        Err(e) => { println!("  ✗ ffmpeg : {e}"); 1 }
    }
}

#[cfg(test)]
mod tests_amarrer {
    use std::path::PathBuf;
    #[test]
    fn epoch_et_instant() {
        assert_eq!(super::epoch("1970-01-02T00:00:00Z"), Some(86400.0));
        assert_eq!(super::epoch("2026-12-07 13:41"), super::epoch("2026-12-07T13:41:00Z"));
        let h = vec![super::Ecoute { fin: 1000.0, duree: 240.0, titre: "No Time for Caution".into(), artiste: "Hans Zimmer".into() }];
        let (e, off) = super::a_l_instant(&h, 832.0).unwrap();
        assert_eq!(e.titre, "No Time for Caution");
        assert_eq!(off, 72.0);   // 1:12 dans le morceau
        assert!(super::a_l_instant(&h, 1001.0).is_none());
    }
    #[test]
    fn historique_spotify_etendu() {
        let d = std::env::temp_dir().join("xb-hist-test.json");
        std::fs::write(&d, r#"[{"ts":"2026-12-07T13:45:00Z","ms_played":240000,"master_metadata_track_name":"Time","master_metadata_album_artist_name":"Hans Zimmer"}]"#).unwrap();
        let h = super::historique(&d);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].duree, 240.0);
        let _ = std::fs::remove_file(d);
    }
    #[test]
    fn arguments() {
        let a = super::arguments_amarrer(&[(PathBuf::from("v1.mp4"), 4.0, Some((PathBuf::from("t.mp3"), 72.0)), false), (PathBuf::from("v2.mp4"), 3.0, None, false)], false, &PathBuf::from("o.mp4"));
        assert!(a.windows(2).any(|w| w[0] == "-ss" && w[1] == "72.00"));
        let f = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(f.contains("[v0][a0][v1][a1]concat=n=2:v=1:a=1[v][a]"));
        assert!(a.iter().any(|x| x == "anullsrc=r=48000:cl=stereo"));
    }
}
