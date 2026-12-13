//! xb pi carte / xb pi sauver (08.12.2026). RS-7 : « je dois flasher la carte du Pi 4 (le xion-makelab), donc faire une backup, mais à part
//! le Pi Zero 2 W j'ai pas de backup pour ça ; il faut en faire une commande xb ».
//!   xb pi carte D:            quel disque est derrière D: (le nom, la taille, le bus, ses partitions) : vérifier AVANT de flasher
//!   xb pi sauver D: [--vers d]   1. les fichiers visibles copiés (sans droits) ; 2. l'image entière de la carte (toutes les partitions),
//!                             lue octet par octet, avec son empreinte SHA-256 (il faut les droits admin ou root) ; rien n'est écrit sur la carte
//!   xb pi sauver D: --xion xion-2   l'image part, compressée, droit vers un appareil du xion (dans son <xerboxion>/sauvegardes), sans
//!                             copie ici ; par la même clé que xb tmux xion (l'appareil doit avoir xb 2.1.17 ou plus)
//! Refuse un disque qui n'est pas amovible (USB, SD) ou qui dépasse 256 Go : ce n'est pas une carte de Pi.

use crate::{conf, term};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Disque {
    pub numero: String,
    pub nom: String,
    pub taille: u64,
    pub bus: String,
    pub parts: Vec<String>,
    /// \\.\PhysicalDriveN ou /dev/sdX
    pub brut: String,
}

fn lettre(l: &str) -> String {
    l.trim_end_matches(['\\', '/', ':']).to_uppercase()
}

pub fn disque(l: &str) -> Option<Disque> {
    if cfg!(windows) {
        let le = lettre(l);
        let ps = format!(
            "$p = Get-Partition -DriveLetter {le} -ErrorAction Stop; $d = Get-Disk -Number $p.DiskNumber; \
             \"$($d.Number)|$($d.FriendlyName)|$($d.Size)|$($d.BusType)\"; \
             Get-Partition -DiskNumber $d.Number | ForEach-Object {{ \"p|$($_.PartitionNumber)|$($_.DriveLetter)|$($_.Size)|$($_.Type)\" }}"
        );
        let o = Command::new("powershell").args(["-NoProfile", "-Command", &ps]).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        let mut l = t.lines();
        let c: Vec<&str> = l.next()?.split('|').collect();
        if c.len() < 4 {
            return None;
        }
        let parts = l.filter_map(|x| x.strip_prefix("p|")).map(|x| {
            let v: Vec<&str> = x.split('|').collect();
            format!("partition {} {} {:.1} Go {}", v.first().unwrap_or(&""), v.get(1).map(|s| if s.is_empty() { "-".to_string() } else { format!("{s}:") }).unwrap_or_default(), v.get(2).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0) / 1e9, v.get(3).unwrap_or(&""))
        }).collect();
        Some(Disque { numero: c[0].into(), nom: c[1].into(), taille: c[2].parse().unwrap_or(0), bus: c[3].into(), parts, brut: format!(r"\\.\PhysicalDrive{}", c[0]) })
    } else {
        // Linux : un point de montage (/media/…) ou un périphérique (/dev/sdb)
        let dev = if l.starts_with("/dev/") {
            l.to_string()
        } else {
            let o = Command::new("findmnt").args(["-no", "SOURCE", l]).output().ok()?;
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        let o = Command::new("lsblk").args(["-no", "PKNAME", &dev]).output().ok()?;
        let parent = String::from_utf8_lossy(&o.stdout).trim().to_string();
        let disque = if parent.is_empty() { dev.clone() } else { format!("/dev/{parent}") };
        let o = Command::new("lsblk").args(["-bdno", "SIZE,TRAN,MODEL", &disque]).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
        let mut m = t.split_whitespace();
        let taille = m.next()?.parse().unwrap_or(0);
        let bus = m.next().unwrap_or("").to_string();
        let nom = m.collect::<Vec<_>>().join(" ");
        let o = Command::new("lsblk").args(["-lno", "NAME,SIZE,FSTYPE,MOUNTPOINT", &disque]).output().ok()?;
        let parts = String::from_utf8_lossy(&o.stdout).lines().skip(1).map(|x| format!("partition {x}")).collect();
        Some(Disque { numero: disque.clone(), nom, taille, bus, parts, brut: disque })
    }
}

fn sur(d: &Disque) -> Result<(), String> {
    let b = d.bus.to_lowercase();
    if !(b.contains("usb") || b.contains("sd") || b.contains("mmc")) {
        return Err(format!("le disque {} est sur le bus « {} » : ce n'est pas une carte amovible", d.numero, d.bus));
    }
    if d.taille > 256_000_000_000 {
        return Err(format!("le disque {} fait {:.0} Go : trop grand pour une carte de Pi", d.numero, d.taille as f64 / 1e9));
    }
    Ok(())
}

pub fn carte(l: Option<&str>) -> i32 {
    let Some(l) = l else {
        println!("  ✗ xb pi carte D:   (ou /media/… sous Linux)");
        return 1;
    };
    let Some(d) = disque(l) else {
        println!("  ✗ rien derrière {l} (la carte est-elle branchée ?)");
        return 1;
    };
    println!();
    println!("  {} {l} = le disque {} · {} · {:.1} Go · bus {}", term::cyan("▣"), d.numero, d.nom, d.taille as f64 / 1e9, d.bus);
    for p in &d.parts {
        println!("    ▸ {p}");
    }
    match sur(&d) {
        Ok(()) => println!("  {} une carte amovible : xb pi sauver {l}, puis le flash", term::vert("✓")),
        Err(e) => println!("  ✗ {e} : ne flashe pas ce disque"),
    }
    println!();
    0
}

fn copier(de: &Path, vers: &Path, n: &mut u64) {
    for e in std::fs::read_dir(de).into_iter().flatten().flatten() {
        let p = e.path();
        let nom = e.file_name();
        if nom == "System Volume Information" || nom == "$RECYCLE.BIN" {
            continue;
        }
        let q = vers.join(&nom);
        if p.is_dir() {
            let _ = std::fs::create_dir_all(&q);
            copier(&p, &q, n);
        } else if std::fs::copy(&p, &q).is_ok() {
            *n += 1;
        }
    }
}

/// Le chemin SSH d'un appareil du xion (son nom au nexus) qui répond.
fn chemin_xion(nom: &str) -> Option<String> {
    let a = crate::presence::appareils().into_iter().find(|a| a["nom"].as_str().map(|n| n.eq_ignore_ascii_case(nom)).unwrap_or(false))?;
    let h = a["infos"]["ssh"].as_str()?.to_string();
    crate::tmux::chemins_de(&h).into_iter().next()
}

pub fn sauver_vers(l: Option<&str>, vers: Option<&str>, xion: Option<&str>) -> i32 {
    let Some(l) = l else {
        println!("  ✗ xb pi sauver D: [--vers <dossier>]");
        return 1;
    };
    let Some(d) = disque(l) else {
        println!("  ✗ rien derrière {l}");
        return 1;
    };
    if let Err(e) = sur(&d) {
        println!("  ✗ {e}");
        return 1;
    }
    let jour = conf::maintenant().chars().take(10).collect::<String>();
    let dossier = vers.map(PathBuf::from).unwrap_or_else(|| conf::home().join("sauvegardes").join(format!("carte-{}-{jour}", lettre(l).to_lowercase())));
    let _ = std::fs::create_dir_all(dossier.join("fichiers"));
    // 1. les fichiers visibles
    let racine = if cfg!(windows) { PathBuf::from(format!("{}:\\", lettre(l))) } else { PathBuf::from(l) };
    let mut n = 0;
    if racine.is_dir() {
        copier(&racine, &dossier.join("fichiers"), &mut n);
    }
    println!("  {} {n} fichiers visibles copiés → {}", term::vert("✓"), dossier.join("fichiers").display());
    // 2. l'image entière
    let img = dossier.join(format!("carte-{jour}.img"));
    // vers un appareil du xion : l'image compressée (gzip) part dans un SSH, rien d'autre n'est écrit ici
    let mut distant: Option<(std::process::Child, String)> = None;
    if let Some(x) = xion {
        let Some(h) = chemin_xion(x) else {
            println!("  ✗ « {x} » : pas d'appareil de ce nom au nexus, ou sans adresse SSH (xb xion liens)");
            return 1;
        };
        let nom = format!("carte-{}-{jour}.img.gz", lettre(l).to_lowercase());
        let mut c = crate::tmux::ssh_base(&h, true);
        c.arg(&h).args(["xion", "recevoir", &nom]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
        match c.spawn() {
            Ok(f) => distant = Some((f, format!("{x}:{nom}"))),
            Err(e) => {
                println!("  ✗ ssh ne se lance pas : {e}");
                return 1;
            }
        }
        println!("  ◓ l'image part vers {x} ({h}), compressée");
    }
    let mut src = match std::fs::File::open(&d.brut) {
        Ok(f) => f,
        Err(e) => {
            println!("  {} l'image entière ({}) demande les droits : {}", term::jaune("◇"), d.brut, e);
            println!("    {}", term::pale(if cfg!(windows) { "relance PowerShell en administrateur, puis la même commande" } else { "sudo xb pi sauver …" }));
            return 0;
        }
    };
    let mut out: Box<dyn Write> = match distant.as_mut() {
        Some((f, _)) => Box::new(flate2::write::GzEncoder::new(f.stdin.take().unwrap(), flate2::Compression::fast())),
        None => match std::fs::File::create(&img) {
            Ok(f) => Box::new(f),
            Err(_) => {
                println!("  ✗ {} ne s'écrit pas", img.display());
                return 1;
            }
        },
    };
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 4 << 20];
    let mut lu: u64 = 0;
    let t0 = std::time::Instant::now();
    loop {
        // un disque brut se lit par blocs alignés ; la fin du disque rend 0 ou une erreur
        let k = match src.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(k) => k,
        };
        if out.write_all(&buf[..k]).is_err() {
            println!("  ✗ l'écriture de l'image a échoué (le disque d'ici est-il plein ?)");
            return 1;
        }
        h.update(&buf[..k]);
        lu += k as u64;
        if lu % (256 << 20) < k as u64 {
            print!("\r    ◓ {:.1} / {:.1} Go", lu as f64 / 1e9, d.taille as f64 / 1e9);
            let _ = std::io::stdout().flush();
        }
    }
    println!();
    let _ = out.flush();
    drop(out);
    let e: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if let Some((f, ou)) = distant {
        let o = f.wait_with_output();
        let rep = o.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        if rep.starts_with("ok") {
            println!("  {} l'image ({:.1} Go lus, compressée) est sur {ou} · sha256 de l'image brute {}", term::vert("✓"), lu as f64 / 1e9, &e[..16]);
            let _ = std::fs::write(dossier.join("image-envoyee.txt"), format!("{ou}\nsha256 {e}\n"));
            return 0;
        }
        println!("  ✗ {ou} n'a pas reçu l'image ({rep}) : xb maj là-bas (xb 2.1.17), ou la clé de cette machine n'y est pas encore");
        return 1;
    }
    let _ = std::fs::write(img.with_extension("img.sha256"), format!("{e}  {}\n", img.file_name().unwrap().to_string_lossy()));
    println!("  {} l'image entière : {} ({:.1} Go en {} s) · sha256 {}", term::vert("✓"), img.display(), lu as f64 / 1e9, t0.elapsed().as_secs(), &e[..16]);
    if lu + (1 << 20) < d.taille {
        println!("  {} lu {:.1} Go sur {:.1} : l'image est peut-être incomplète", term::jaune("◇"), lu as f64 / 1e9, d.taille as f64 / 1e9);
    }
    println!("    {}", term::pale("la remettre plus tard sur une carte : Raspberry Pi Imager › Use custom › ce .img"));
    0
}
