//! xb usb : la clé USB, le premier bion personnel (07.12.2026). RS-7 : « dès qu'un ordi a xb, dès que je mets ma clé USB, ça ouvre mon xer ;
//! et si je planifie un truc sur la clé, quand je la pose sur le prochain ordi, les commandes xb que j'ai mises se lancent là ; pour mon
//! Raspberry Pi sans écran : je prépare un script.xb sur la clé, je la branche, ça tourne, et je lis le résultat sur la clé ».
//!
//!   xb usb                            les clés xerboxion branchées (un dossier « xerboxion » à leur racine) : leur santé (place,
//!                                     un test d'écriture et de relecture), si leur xb est à jour, et ce qui a changé dessus
//!                                     depuis la dernière synchro (ajouté, modifié, supprimé : ses changements à lui, à la main)
//!   xb usb repliquer [--cle E:]      la réplication de ton xerboxion avec la clé, dans les deux sens, par fusion (aussi à chaque
//!                                     branchement, avec xb usb veille)
//!   xb usb maj [--cle E:]             met la clé à jour : xb pour toutes les machines, et note l'état de chaque fichier (la synchro)
//!   xb usb planifier "<commande xb>" [--cle E:] [--pour MACHINE]
//!                                     ajoute la commande au script de la clé (a-faire/<instant>.xb) et LE SIGNE avec ta clé GPG
//!   xb usb veille                     surveille les clés : à l'arrivée d'une clé, ouvre le xer (s'il y a un écran) et lance ses scripts
//!   xb usb veille --installer         la même chose au démarrage de la session (Windows : le dossier Démarrage ; Linux : systemd --user)
//!
//! LE GARDE-FOU : une clé qui lance des commandes seule, c'est aussi la porte d'une attaque. Un script ne tourne que s'il est signé par la
//! clé GPG posée sur CETTE machine (xb xion cle) ; sinon il est ignoré, et la raison est écrite sur la clé. Seules des commandes xb tournent
//! (jamais un shell) ; chaque script tourne une fois par machine ; le résultat est écrit sur la clé : resultats/<machine>/<script>.txt.

use crate::{conf, term};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn machine() -> String {
    std::env::var("COMPUTERNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string())).unwrap_or_else(|| "machine".into())
}

/// Les clés xerboxion montées : celles qui ont un dossier « xerboxion » à leur racine.
pub fn cles() -> Vec<PathBuf> {
    let mut v = vec![];
    if cfg!(windows) {
        for l in b'D'..=b'Z' {
            let r = PathBuf::from(format!("{}:\\", l as char));
            if r.join("xerboxion").is_dir() {
                v.push(r);
            }
        }
    } else {
        let user = std::env::var("USER").unwrap_or_default();
        let mut bases = vec![PathBuf::from("/media").join(&user), PathBuf::from("/run/media").join(&user), PathBuf::from("/media"), PathBuf::from("/mnt")];
        if cfg!(target_os = "macos") {
            bases = vec![PathBuf::from("/Volumes")];
        }
        for b in bases {
            for e in std::fs::read_dir(&b).into_iter().flatten().flatten() {
                let r = e.path();
                if r.join("xerboxion").is_dir() && !v.contains(&r) {
                    v.push(r);
                }
            }
        }
    }
    v
}

fn une_cle(cle: Option<String>) -> Option<PathBuf> {
    if let Some(c) = cle {
        let p = PathBuf::from(if cfg!(windows) && c.len() == 2 && c.ends_with(':') { format!("{c}\\") } else { c });
        return Some(p);
    }
    let v = cles();
    (v.len() == 1).then(|| v[0].clone())
}

/// La place sur le volume : (total, libre) en octets.
fn place(p: &Path) -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(d: *const u16, libre: *mut u64, total: *mut u64, totallibre: *mut u64) -> i32;
        }
        let w: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let (mut l, mut t, mut tl) = (0u64, 0u64, 0u64);
        let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut l, &mut t, &mut tl) };
        (ok != 0).then_some((t, l))
    }
    #[cfg(not(windows))]
    {
        let o = Command::new("df").args(["-k", "-P"]).arg(p).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        let l: Vec<&str> = t.lines().nth(1)?.split_whitespace().collect();
        Some((l.get(1)?.parse::<u64>().ok()? * 1024, l.get(3)?.parse::<u64>().ok()? * 1024))
    }
}

/// Un test d'écriture et de relecture (8 Mo) : (Mo/s écrits, Mo/s lus, relu identique).
fn test_ecriture(cle: &Path) -> Option<(f64, f64, bool)> {
    use std::io::{Read, Write};
    let f = cle.join("xerboxion").join(".sante.tmp");
    let data: Vec<u8> = (0..8 * 1024 * 1024u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let t = std::time::Instant::now();
    {
        let mut h = std::fs::File::create(&f).ok()?;
        h.write_all(&data).ok()?;
        h.sync_all().ok()?;
    }
    let w = 8.0 / t.elapsed().as_secs_f64();
    let t = std::time::Instant::now();
    let mut lu = vec![];
    std::fs::File::open(&f).ok()?.read_to_end(&mut lu).ok()?;
    let r = 8.0 / t.elapsed().as_secs_f64();
    let _ = std::fs::remove_file(&f);
    Some((w, r, lu == data))
}

fn sha(p: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    Some(format!("{:x}", Sha256::digest(std::fs::read(p).ok()?)))
}

/// Tous les fichiers de <clé>/xerboxion (chemin relatif → (taille, mtime)), sans les dossiers techniques.
fn fichiers(base: &Path) -> std::collections::BTreeMap<String, (u64, u64)> {
    let mut m = std::collections::BTreeMap::new();
    fn aller(d: &Path, base: &Path, m: &mut std::collections::BTreeMap<String, (u64, u64)>, prof: u32) {
        if prof > 12 { return; }
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            let rel = p.strip_prefix(base).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            if rel.starts_with(".manifeste") || rel.starts_with(".sante") { continue; }
            if p.is_dir() { aller(&p, base, m, prof + 1); continue; }
            if let Ok(md) = e.metadata() {
                let mt = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
                m.insert(rel, (md.len(), mt));
            }
        }
    }
    aller(base, base, &mut m, 0);
    m
}

/// Ce qui a changé sur la clé depuis la dernière synchro : (ajoutés, modifiés, supprimés). La taille et la date d'abord ; l'empreinte
/// seulement quand elles diffèrent (un fichier touché mais identique n'est pas un changement).
fn changements(base: &Path) -> Option<(Vec<String>, Vec<String>, Vec<String>)> {
    let man: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(base.join(".manifeste.json")).ok()?).ok()?;
    let avant = man["fichiers"].as_object()?;
    let ici = fichiers(base);
    let (mut a, mut m, mut s) = (vec![], vec![], vec![]);
    for (k, (t, mt)) in &ici {
        match avant.get(k) {
            None => a.push(k.clone()),
            Some(v) => {
                if v["t"].as_u64() != Some(*t) || v["mt"].as_u64() != Some(*mt) {
                    if v["sha"].as_str().map(String::from) != sha(&base.join(k)) {
                        m.push(k.clone());
                    }
                }
            }
        }
    }
    for k in avant.keys() {
        if !ici.contains_key(k) { s.push(k.clone()); }
    }
    Some((a, m, s))
}

fn noter(base: &Path) {
    let mut o = serde_json::Map::new();
    for (k, (t, mt)) in fichiers(base) {
        o.insert(k.clone(), serde_json::json!({"t": t, "mt": mt, "sha": sha(&base.join(&k))}));
    }
    let j = serde_json::json!({"synchro": conf::maintenant(), "machine": machine(), "fichiers": o});
    let _ = std::fs::write(base.join(".manifeste.json"), serde_json::to_string_pretty(&j).unwrap_or_default());
}

fn go(o: u64) -> String {
    format!("{:.1} Go", o as f64 / 1e9)
}

pub fn lister(cle: Option<String>) -> i32 {
    let v = match cle { Some(c) => vec![PathBuf::from(c)], None => cles() };
    if v.is_empty() {
        println!("  ◌ aucune clé xerboxion branchée (une clé avec un dossier « xerboxion » à sa racine ; xb usb maj --cle E: en fait une)");
    }
    for c in &v {
        let base = c.join("xerboxion");
        println!("\n  {} {}", term::vert("⊟"), c.display());
        // la santé
        if let Some((t, l)) = place(c) {
            let pc = if t > 0 { 100.0 * (t - l) as f64 / t as f64 } else { 0.0 };
            println!("    place        {} libres sur {} ({pc:.0} % pris){}", go(l), go(t), if l < 500_000_000 { term::jaune("  ◇ presque pleine") } else { String::new() });
        }
        let att = term::Attente::new("je teste la clé : 8 Mo écrits puis relus…");
        let t = test_ecriture(c);
        drop(att);
        match t {
            Some((w, r, ok)) => println!("    santé        {}  écriture {w:.0} Mo/s · lecture {r:.0} Mo/s", if ok { term::vert("✓ relue identique") } else { term::rouge("✗ ce qui est relu n'est pas ce qui est écrit : la clé s'abîme, copie ce qu'elle a") }),
            None => println!("    santé        {}", term::rouge("✗ impossible d'écrire dessus (protégée ? pleine ? abîmée ?)")),
        }
        // à jour : son xb contre celui du catalogue
        let p = crate::maj::plateforme_xb();
        let sur_cle = base.join("bin").join(&p);
        let attendu = crate::maj::sha_publie(&p);
        let etat = match (sur_cle.is_file(), attendu) {
            (false, _) => term::pale("pas de xb dessus (xb usb maj)"),
            (true, Some(a)) if sha(&sur_cle).as_deref() == Some(a.as_str()) => term::vert("✓ à jour"),
            (true, Some(_)) => term::jaune("◇ plus ancien que le catalogue (xb usb maj)"),
            (true, None) => term::pale("présent (catalogue injoignable : pas comparé)"),
        };
        println!("    xb           {etat}");
        // ses changements depuis la dernière synchro
        match changements(&base) {
            None => println!("    changements  {}", term::pale("pas encore de synchro (xb usb maj note l'état de chaque fichier)")),
            Some((a, m, s)) if a.is_empty() && m.is_empty() && s.is_empty() => {
                let quand = std::fs::read_to_string(base.join(".manifeste.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|j| j["synchro"].as_str().map(String::from)).unwrap_or_default();
                println!("    changements  {} aucun depuis la synchro du {quand}", term::vert("✓"));
            }
            Some((a, m, s)) => {
                println!("    changements  {} ajouté(s), {} modifié(s), {} supprimé(s) depuis la dernière synchro", a.len(), m.len(), s.len());
                for (g, l) in [("+", &a), ("~", &m), ("-", &s)] {
                    for f in l.iter().take(12) {
                        println!("      {g} {f}");
                    }
                    if l.len() > 12 { println!("      {g} … et {} autres", l.len() - 12); }
                }
            }
        }
        let n = std::fs::read_dir(base.join("a-faire")).map(|r| r.flatten().filter(|e| e.path().extension().map(|x| x == "xb").unwrap_or(false)).count()).unwrap_or(0);
        println!("    scripts      {n} à lancer");
    }
    println!();
    0
}

/// xb usb maj : xb pour toutes les machines sur la clé, puis l'état de chaque fichier (la synchro).
pub fn maj(cle: Option<String>) -> i32 {
    let Some(c) = une_cle(cle) else {
        println!("  ✗ pas de clé (ou plusieurs) : --cle E: (Windows) ou --cle /media/…");
        return 1;
    };
    let base = c.join("xerboxion");
    let _ = std::fs::create_dir_all(base.join("bin"));
    let mut n = 0;
    for p in ["xb-windows-x86_64.exe", "xb-linux-x86_64", "xb-linux-aarch64"] {
        let cible = base.join("bin").join(p);
        match crate::maj::telecharger_verifie(p) {
            Some(b) => {
                if sha(&cible).as_deref() != Some(&format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(&b))) && std::fs::write(&cible, &b).is_ok() {
                    n += 1;
                }
            }
            None => println!("  {} {p} : pas téléchargé (hors ligne ?)", term::jaune("◇")),
        }
    }
    // (07.12, RS-7 sur l'ordi du baby-foot, sans Internet : « le binaire de ma clé ne se lance pas, même avec chmod et sudo ») : une clé
    // FAT/exFAT est montée sans le droit d'exécuter (noexec) ; un script lu par sh passe toujours : il copie le bon binaire là où xb vit
    for p in ["xb-windows-x86_64.exe", "xb-linux-x86_64", "xb-linux-aarch64"] {
        if let Some(h) = sha(&base.join("bin").join(p)) {
            let _ = std::fs::write(base.join("bin").join(format!("{p}.sha256")), format!("{h}\n"));
        }
    }
    let _ = std::fs::write(base.join("installer.sh"), INSTALLER_SH);
    let _ = std::fs::write(base.join("installer.cmd"), INSTALLER_CMD);
    noter(&base);
    println!("  {} la clé est à jour ({n} binaire(s) remplacé(s)) ; l'état de chaque fichier est noté : xb usb montrera tes changements", term::vert("✓"));
    println!("    {}", term::pale("sans Internet, sur une autre machine : sh <clé>/xerboxion/installer.sh (Linux, le Pi) · <clé>\\xerboxion\\installer.cmd (Windows) · ou xb usb installer"));
    0
}

const INSTALLER_SH: &str = r#"#!/bin/sh
# xb depuis la clé USB, sans Internet (07.12.2026) : sh /media/<toi>/<clé>/xerboxion/installer.sh
# la clé est souvent montée sans le droit d'exécuter : on copie le binaire là où xb vit, puis on le lance de là
set -e
ICI="$(cd "$(dirname "$0")" && pwd)"
case "$(uname -m)" in
  x86_64|amd64) B=xb-linux-x86_64 ;;
  aarch64|arm64) B=xb-linux-aarch64 ;;
  *) echo "✗ $(uname -m) : pas de binaire xb pour cette machine sur la clé"; exit 1 ;;
esac
[ -f "$ICI/bin/$B" ] || { echo "✗ $ICI/bin/$B manque : xb usb maj sur une machine connectée"; exit 1; }
if [ -f "$ICI/bin/$B.sha256" ] && command -v sha256sum >/dev/null; then
  [ "$(sha256sum "$ICI/bin/$B" | cut -d' ' -f1)" = "$(cut -c1-64 "$ICI/bin/$B.sha256")" ] || { echo "✗ l'empreinte de $B ne correspond pas : la clé est abîmée ?"; exit 1; }
fi
D="${XERBOXION_HOME:-$HOME/xerboxion}/bin"
mkdir -p "$D"
cp "$ICI/bin/$B" "$D/xb.neuf" && chmod +x "$D/xb.neuf" && mv -f "$D/xb.neuf" "$D/xb"
echo "✓ xb installé depuis la clé : $D/xb ($("$D/xb" --version 2>/dev/null | grep -m1 -o 'xb [0-9.]*' || echo '?'))"
case ":$PATH:" in *":$D:"*) ;; *) echo "  ajoute-le au PATH : echo 'export PATH="$D:\$PATH"' >> ~/.bashrc" ;; esac
"#;

const INSTALLER_CMD: &str = "@echo off\r\nrem xb depuis la cle USB, sans Internet (07.12.2026)\r\nset D=%USERPROFILE%\\xerboxion\\bin\r\nif not exist \"%D%\" mkdir \"%D%\"\r\ncopy /Y \"%~dp0bin\\xb-windows-x86_64.exe\" \"%D%\\xb.exe\" >nul && echo ok : xb installe depuis la cle dans %D%\r\n";

/// xb usb installer (07.12) : le binaire de la clé (le plus récent) remplace celui de cette machine, sans Internet.
pub fn installer(cle: Option<String>) -> i32 {
    let Some(c) = une_cle(cle) else {
        println!("  ✗ pas de clé (ou plusieurs) : --cle E: (Windows) ou --cle /media/…");
        return 1;
    };
    let nom = if cfg!(windows) { "xb-windows-x86_64.exe" } else if cfg!(target_arch = "aarch64") { "xb-linux-aarch64" } else { "xb-linux-x86_64" };
    let src = c.join("xerboxion").join("bin").join(nom);
    let Ok(b) = std::fs::read(&src) else {
        println!("  ✗ {} manque : xb usb maj sur une machine connectée", src.display());
        return 1;
    };
    if let Ok(attendu) = std::fs::read_to_string(src.with_file_name(format!("{nom}.sha256"))) {
        let h = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(&b));
        if attendu.trim() != h {
            println!("  ✗ l'empreinte de {nom} ne correspond pas : la clé est abîmée ?");
            return 1;
        }
    }
    let d = conf::home().join("bin");
    let _ = std::fs::create_dir_all(&d);
    let cible = d.join(if cfg!(windows) { "xb.exe" } else { "xb" });
    let neuf = d.join(if cfg!(windows) { "xb.neuf.exe" } else { "xb.neuf" });
    if std::fs::write(&neuf, &b).is_err() {
        println!("  ✗ {} ne s'écrit pas", neuf.display());
        return 1;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&neuf, std::fs::Permissions::from_mode(0o755));
    }
    // Windows : l'exe en cours ne se remplace pas, il se renomme d'abord
    if cfg!(windows) && cible.is_file() {
        let _ = std::fs::rename(&cible, d.join("xb.ancien.exe"));
    }
    match std::fs::rename(&neuf, &cible) {
        Ok(()) => {
            println!("  {} xb installé depuis la clé : {}", term::vert("✓"), cible.display());
            0
        }
        Err(e) => {
            println!("  ✗ {} : {e}", cible.display());
            1
        }
    }
}

pub fn planifier(commande: &str, cle: Option<String>, pour: Option<String>) -> i32 {
    let Some(c) = une_cle(cle) else {
        println!("  ✗ pas de clé (ou plusieurs) : --cle E: (Windows) ou --cle /media/…");
        return 1;
    };
    let Some(fpr) = conf::chaine(&conf::lire(), "xion_gpg").map(String::from) else {
        println!("  ✗ pas de clé GPG posée ici : xb xion cle <ta-clé-publique.asc> (le script doit être signé)");
        return 1;
    };
    let d = c.join("xerboxion").join("a-faire");
    if std::fs::create_dir_all(&d).is_err() {
        println!("  ✗ {} ne s'écrit pas", d.display());
        return 1;
    }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|x| x.as_secs()).unwrap_or(0);
    let f = d.join(format!("{t}.xb"));
    let mut texte = format!("# xb usb, planifié le {} sur {}\n", conf::maintenant(), machine());
    if let Some(p) = &pour {
        texte.push_str(&format!("# pour: {p}\n"));
    }
    texte.push_str(commande.trim());
    texte.push('\n');
    if std::fs::write(&f, &texte).is_err() {
        println!("  ✗ {} ne s'écrit pas", f.display());
        return 1;
    }
    // la signature détachée (la clé privée : celle de ta clé USB, par gpg-agent)
    // le trousseau : celui de la clé USB s'il y en a un (<clé>/gnupg : le bion GPG), sinon celui de la machine
    let mut g = crate::gpg::cmd();
    if c.join("gnupg").is_dir() {
        g.arg("--homedir").arg(c.join("gnupg"));
    }
    let ok = g.args(["--yes", "--local-user", &fpr, "--detach-sign", "--output"]).arg(f.with_extension("xb.sig")).arg(&f).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_file(&f);
        println!("  ✗ la signature a échoué (ta clé privée est-elle accessible ? gpg-agent, ta clé USB branchée)");
        return 1;
    }
    println!("  {} planifié et signé : {}{}", term::vert("✓"), f.display(), pour.map(|p| format!(" (pour {p})")).unwrap_or_default());
    println!("    {}", term::pale("branche la clé sur une machine qui a xb usb veille et ta clé publique : ça tourne, le résultat revient sur la clé"));
    0
}

/// La signature d'un script : faite par la clé posée ici ?
fn signe_par_moi(script: &Path) -> Result<(), String> {
    let fpr = conf::chaine(&conf::lire(), "xion_gpg").map(String::from).ok_or("pas de clé GPG posée sur cette machine (xb xion cle)")?;
    let sig = script.with_extension("xb.sig");
    if !sig.is_file() {
        return Err("pas de signature".into());
    }
    let (_, o) = crate::gpg::sortie(&["--batch".as_ref(), "--status-fd".as_ref(), "1".as_ref(), "--verify".as_ref(), sig.as_os_str(), script.as_os_str()]).ok_or("gpg n'est pas là")?;
    let t = String::from_utf8_lossy(&o).to_string();
    // VALIDSIG <empreinte de la sous-clé> … <empreinte de la clé primaire>
    let bon = t.lines().any(|l| l.starts_with("[GNUPG:] VALIDSIG") && l.split_whitespace().any(|x| x.eq_ignore_ascii_case(&fpr)));
    if bon { Ok(()) } else { Err("signature absente, fausse, ou d'une autre clé".into()) }
}

/// Lance les scripts d'une clé (une fois par machine) ; rend le nombre lancé.
pub fn lancer_scripts(cle: &Path) -> usize {
    let m = machine();
    let base = cle.join("xerboxion");
    let fait = base.join("fait").join(&m);
    let res = base.join("resultats").join(&m);
    let _ = std::fs::create_dir_all(&fait);
    let _ = std::fs::create_dir_all(&res);
    let mut scripts: Vec<PathBuf> = std::fs::read_dir(base.join("a-faire")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "xb").unwrap_or(false)).collect();
    scripts.sort();
    let xb = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("xb"));
    let mut n = 0;
    for s in scripts {
        let nom = s.file_name().unwrap().to_string_lossy().to_string();
        if fait.join(&nom).exists() {
            continue;
        }
        let texte = std::fs::read_to_string(&s).unwrap_or_default();
        if let Some(p) = texte.lines().find_map(|l| l.strip_prefix("# pour:")) {
            if !p.trim().eq_ignore_ascii_case(&m) {
                continue;
            }
        }
        let mut sortie = format!("{nom} sur {m}, {}\n", conf::maintenant());
        match signe_par_moi(&s) {
            Err(e) => {
                sortie.push_str(&format!("✗ pas lancé : {e}\n"));
            }
            Ok(()) => {
                for l in texte.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
                    let l = l.strip_prefix("xb ").unwrap_or(l);
                    let args: Vec<&str> = l.split_whitespace().collect();
                    sortie.push_str(&format!("\n$ xb {l}\n"));
                    match Command::new(&xb).args(&args).env("NO_COLOR", "1").output() {
                        Ok(o) => {
                            sortie.push_str(&String::from_utf8_lossy(&o.stdout));
                            sortie.push_str(&String::from_utf8_lossy(&o.stderr));
                            sortie.push_str(&format!("(code {})\n", o.status.code().unwrap_or(-1)));
                        }
                        Err(e) => sortie.push_str(&format!("✗ {e}\n")),
                    }
                }
                n += 1;
                crate::historique::ajouter("usb script", &format!("{nom} depuis la clé"));
            }
        }
        let _ = std::fs::write(res.join(format!("{nom}.txt")), &sortie);
        let _ = std::fs::write(fait.join(&nom), "");
    }
    n
}

fn ecran() -> bool {
    cfg!(windows) || cfg!(target_os = "macos") || std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
}

pub fn veille(installer: bool) -> i32 {
    if installer {
        return installer_veille();
    }
    println!("  ◌ xb usb veille : j'attends ta clé (Ctrl+C pour arrêter)");
    let mut vues: Vec<PathBuf> = cles();
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let maintenant = cles();
        for c in maintenant.iter().filter(|c| !vues.contains(c)) {
            println!("  {} clé : {}", term::vert("⊟"), c.display());
            if ecran() {
                let _ = crate::xer::lancer(false, None, None, None);
            }
            let _ = repliquer(Some(c.display().to_string()));
            let n = lancer_scripts(c);
            if n > 0 {
                println!("    {n} script(s) lancé(s) ; le résultat est sur la clé (xerboxion/resultats/{})", machine());
            }
        }
        vues = maintenant;
    }
}

fn installer_veille() -> i32 {
    let xb = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "xb".into());
    if cfg!(windows) {
        let Some(app) = std::env::var_os("APPDATA").map(PathBuf::from) else { return 1 };
        let f = app.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup").join("xb-usb-veille.vbs");
        let vbs = format!("CreateObject(\"WScript.Shell\").Run \"\"\"{xb}\"\" usb veille\", 0, False\r\n");
        if std::fs::write(&f, vbs).is_err() {
            println!("  ✗ {} ne s'écrit pas", f.display());
            return 1;
        }
        let _ = Command::new("wscript").arg(&f).spawn();
        println!("  {} xb usb veille démarre avec ta session (sans fenêtre) : {}", term::vert("✓"), f.display());
        0
    } else {
        let Some(h) = std::env::var_os("HOME").map(PathBuf::from) else { return 1 };
        let d = h.join(".config").join("systemd").join("user");
        let _ = std::fs::create_dir_all(&d);
        let u = format!("[Unit]\nDescription=xb usb veille (la clé xerboxion)\n\n[Service]\nExecStart={xb} usb veille\nRestart=always\nRestartSec=5\n\n[Install]\nWantedBy=default.target\n");
        if std::fs::write(d.join("xb-usb-veille.service"), u).is_err() {
            return 1;
        }
        let ok = Command::new("systemctl").args(["--user", "enable", "--now", "xb-usb-veille.service"]).status().map(|s| s.success()).unwrap_or(false);
        println!("  {} xb usb veille {} (systemd --user)", if ok { term::vert("✓") } else { term::jaune("◇") }, if ok { "tourne et démarre avec la session" } else { "posé ; à lancer : systemctl --user enable --now xb-usb-veille" });
        println!("    {}", term::pale("sans écran (un Pi) : pour qu'il tourne sans session ouverte, loginctl enable-linger $USER ; la clé doit être montée seule (udisks2 ou usbmount)"));
        0
    }
}

/// xb usb repliquer [--cle E:] : la réplication de ton xerboxion (<xerboxion>/boxions) avec la clé (<clé>/xerboxion/boxions), dans les
/// DEUX sens, par fusion (jamais « le plus récent gagne ») : ce qui manque d'un côté est copié ; ce qui n'a changé que d'un côté depuis
/// la dernière fois passe de l'autre ; ce qui a changé des deux côtés est gardé deux fois (<fichier>.de-<machine> / .de-cle) ; rien
/// n'est jamais effacé. L'état de la dernière fois : <xerboxion>/etat/usb-repli.json (l'empreinte de chaque fichier).
pub fn repliquer(cle: Option<String>) -> i32 {
    let Some(c) = une_cle(cle) else {
        println!("  ✗ pas de clé (ou plusieurs) : --cle E:");
        return 1;
    };
    let ici = conf::home().join("boxions");
    let la = c.join("xerboxion").join("boxions");
    let _ = std::fs::create_dir_all(&ici);
    let _ = std::fs::create_dir_all(&la);
    let etat_f = conf::home().join("etat").join("usb-repli.json");
    let avant: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(&etat_f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let (fi, fl) = (fichiers(&ici), fichiers(&la));
    // la place : ce qu'il faudrait copier vers la clé
    let a_copier: u64 = fi.iter().filter(|(k, (t, _))| fl.get(*k).map(|(t2, _)| t2 != t).unwrap_or(true)).map(|(_, (t, _))| *t).sum();
    if let Some((_, libre)) = place(&c) {
        if a_copier > libre.saturating_sub(200_000_000) {
            println!("  ✗ la clé n'a pas la place : {} à copier, {} libres (rien n'est copié)", go(a_copier), go(libre));
            return 1;
        }
    }
    let m = machine();
    let mut cles: Vec<&String> = fi.keys().chain(fl.keys()).collect();
    cles.sort();
    cles.dedup();
    // 1. décider (sans rien copier) : chaque fichier → rien, vers la clé, vers ici, ou les deux (gardés deux fois)
    #[derive(PartialEq)]
    enum Sens { Rien, VersCle, VersIci, Deux }
    let att = term::Attente::new("je compare ta machine et la clé…");
    let mut plan: Vec<(String, Sens, u64, Option<String>)> = vec![];
    for k in cles {
        let (pi, pl) = (ici.join(k), la.join(k));
        let (hi, hl) = (if fi.contains_key(k) { sha(&pi) } else { None }, if fl.contains_key(k) { sha(&pl) } else { None });
        let ancien = avant.get(k).and_then(|v| v.as_str()).map(String::from);
        let taille = fi.get(k).or_else(|| fl.get(k)).map(|x| x.0).unwrap_or(0);
        let (sens, h) = match (&hi, &hl) {
            (Some(a), None) => (Sens::VersCle, Some(a.clone())),
            (None, Some(b)) => (Sens::VersIci, Some(b.clone())),
            (Some(a), Some(b)) if a == b => (Sens::Rien, Some(a.clone())),
            (Some(a), Some(b)) if ancien.as_deref() == Some(b.as_str()) => (Sens::VersCle, Some(a.clone())),
            (Some(a), Some(b)) if ancien.as_deref() == Some(a.as_str()) => (Sens::VersIci, Some(b.clone())),
            (Some(a), Some(_)) => (Sens::Deux, Some(a.clone())),
            (None, None) => (Sens::Rien, None),
        };
        plan.push((k.clone(), sens, taille, h));
    }
    drop(att);
    let a_faire: Vec<&(String, Sens, u64, Option<String>)> = plan.iter().filter(|p| p.1 != Sens::Rien).collect();
    let total: u64 = a_faire.iter().map(|p| p.2).sum::<u64>().max(1);
    let n_total = a_faire.len();
    // 2. copier, avec la barre : l'ordi ▸▸▸ la clé (ou l'inverse), le pourcentage, les fichiers et les octets
    let (mut vers_cle, mut vers_ici, mut doubles) = (0, 0, 0);
    let mut fait: u64 = 0;
    let copier = |de: &Path, vers: &Path| -> bool {
        if let Some(d) = vers.parent() { let _ = std::fs::create_dir_all(d); }
        let part = vers.with_extension("part-xb");
        std::fs::copy(de, &part).is_ok() && std::fs::rename(&part, vers).is_ok()
    };
    let barre = |i: usize, fait: u64, sens: &str| {
        use std::io::Write;
        let pc = (fait as f64 * 100.0 / total as f64).min(100.0);
        let plein = (pc / 5.0) as usize;
        let fleche = ["▸  ", " ▸ ", "  ▸"][i % 3];
        let (g, d) = if sens == "cle" { ("⌂ ordi", "⊟ clé") } else { ("⊟ clé", "⌂ ordi") };
        let mut e = std::io::stderr();
        let _ = write!(e, "\r  {g} {} {d}  [{}{}] {pc:>3.0} %  {}/{} · {}\x1b[K", term::cyan(fleche), "█".repeat(plein), "░".repeat(20 - plein), i, n_total, go(fait));
        let _ = e.flush();
    };
    for (i, (k, sens, taille, _)) in a_faire.iter().enumerate() {
        let (pi, pl) = (ici.join(k), la.join(k));
        match sens {
            Sens::VersCle => { barre(i + 1, fait, "cle"); if copier(&pi, &pl) { vers_cle += 1; } }
            Sens::VersIci => { barre(i + 1, fait, "ici"); if copier(&pl, &pi) { vers_ici += 1; } }
            Sens::Deux => {
                barre(i + 1, fait, "cle");
                let _ = copier(&pl, &PathBuf::from(format!("{}.de-cle", pi.display())));
                let _ = copier(&pi, &PathBuf::from(format!("{}.de-{m}", pl.display())));
                doubles += 1;
            }
            Sens::Rien => {}
        }
        fait += taille;
    }
    if n_total > 0 {
        barre(n_total, total, "cle");
        eprintln!();
    }
    let mut nouvel_etat = serde_json::Map::new();
    for (k, _, _, h) in &plan {
        if let Some(h) = h { nouvel_etat.insert(k.clone(), serde_json::Value::String(h.clone())); }
    }
    let _ = std::fs::create_dir_all(etat_f.parent().unwrap());
    let _ = std::fs::write(&etat_f, serde_json::to_string(&nouvel_etat).unwrap_or_default());
    noter(&c.join("xerboxion"));
    println!("  {} réplication avec la clé : {vers_cle} vers la clé, {vers_ici} vers cette machine{}", term::vert("✓"), if doubles > 0 { format!(", {doubles} changé(s) des deux côtés (gardés deux fois : .de-cle / .de-{m})") } else { String::new() });
    crate::historique::ajouter("usb repliquer", &format!("{vers_cle} vers la clé, {vers_ici} vers {m}, {doubles} doubles"));
    0
}
