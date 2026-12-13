//! ▣ xb vm (12.12.2026). RS-7 : « xb vm, ça nous l'ouvre sur QEMU » ; « un boot live sur l'OS xerboxion qui va checker sur l'ordi s'il y a
//! un dossier xerboxion et l'utiliser ». L'OS du xerboxion (réécrit en entier, sans noyau Linux : le xerminal, xb, la machine à tsoins et le
//! tsoin engine à la base) démarre dans QEMU, sous Windows et sous Linux, sans rien installer dedans (live).
//!   xb vm [image]              ouvre l'image (.iso, .img) ; sans image : <xerboxion>/os/ (la plus récente)
//!     --memoire 2G --cpus 2    la taille de la VM (sobre par défaut)
//!     --dossier <d>            le dossier xerboxion à donner à l'OS (par défaut, le tien), en lecture seule
//!     --sans-dossier           rien de l'ordinateur
//!     --uefi                   démarrer en UEFI (le micrologiciel OVMF de QEMU)
//!     --tcg                    sans accélération (WHPX sous Windows, KVM sous Linux, HVF sous macOS sinon)
//!     --serie                  la sortie série dans ce terminal (sinon dans <xerboxion>/etat/vm-serie.log)
//!     --montrer                montrer la commande QEMU sans la lancer
//!     --sans-ecran             sans fenêtre (les essais, un coureur de la forge) : le moniteur de QEMU sur <xerboxion>/etat/vm-moniteur
//!   xb vm installer            installer QEMU (winget sous Windows ; la commande à taper sous Linux)
//!
//! L'OS reçoit ses réglages par fw_cfg (le canal de QEMU vers l'invité, sans réseau) : opt/xerboxion/machine (le nom de l'ordinateur),
//! opt/xerboxion/dossier (ce que le disque FAT contient). Le dossier passe en disque FAT virtuel (vvfat), toujours en lecture seule : l'OS
//! ne peut rien abîmer chez toi. Au-delà de 400 Mo (les vidéos), rien ne passe encore (jamais etat/ seul : il contient les jetons) ; « la
//! vue » (une copie figée et choisie du dossier) viendra avec l'OS (docs/OS-XERBOXION-DANS-UNE-VM.md).
//! Chaque lancement est un tsoin : <xerboxion>/tsoins/vm-<machine>.jsonl (l'instant, l'image, son empreinte, l'accélération).
use crate::{conf, term};
use std::path::{Path, PathBuf};
use std::process::Command;

const LIMITE_VVFAT: u64 = 400 * 1024 * 1024;

fn machine() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty()).unwrap_or_else(|| "machine".into())
}

/// QEMU : XB_QEMU, le PATH, puis l'endroit où l'installeur Windows le pose
fn qemu() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("XB_QEMU") { let p = PathBuf::from(p); if p.exists() { return Some(p); } }
    let nom = if cfg!(windows) { "qemu-system-x86_64.exe" } else { "qemu-system-x86_64" };
    if let Some(chemins) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&chemins) { let p = d.join(nom); if p.is_file() { return Some(p); } }
    }
    let connus: &[&str] = if cfg!(windows) { &[r"C:\Program Files\qemu\qemu-system-x86_64.exe", r"C:\Program Files (x86)\qemu\qemu-system-x86_64.exe"] }
        else { &["/usr/bin/qemu-system-x86_64", "/usr/local/bin/qemu-system-x86_64", "/opt/homebrew/bin/qemu-system-x86_64"] };
    connus.iter().map(PathBuf::from).find(|p| p.is_file())
}

/// le micrologiciel UEFI livré avec QEMU (ou OVMF sous Linux)
fn ovmf(q: &Path) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = vec![];
    if let Some(d) = q.parent() { c.push(d.join("share").join("edk2-x86_64-code.fd")); if let Some(dd) = d.parent() { c.push(dd.join("share").join("qemu").join("edk2-x86_64-code.fd")); } }
    for s in ["/usr/share/qemu/edk2-x86_64-code.fd", "/usr/share/OVMF/OVMF_CODE.fd", "/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/edk2/x64/OVMF_CODE.fd", "/usr/share/edk2-ovmf/x64/OVMF_CODE.fd"] { c.push(PathBuf::from(s)); }
    c.into_iter().find(|p| p.is_file())
}

/// l'image : celle donnée, sinon la plus récente de <xerboxion>/os/
fn image(donnee: Option<&String>) -> Result<PathBuf, String> {
    if let Some(i) = donnee { let p = PathBuf::from(i); return if p.is_file() { Ok(p) } else { Err(format!("pas d'image ici : {i}")) }; }
    let d = conf::home().join("os");
    let mut l: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&d).into_iter().flatten().flatten()
        .map(|e| e.path()).filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("iso" | "img" | "raw" | "qcow2")))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).collect();
    l.sort();
    l.pop().map(|x| x.1).ok_or_else(|| format!("l'OS réécrit n'a pas encore d'image : pose-la dans {} ou donne-la (xb vm <fichier.iso|.img>)", d.display()))
}

/// la taille d'un dossier, en s'arrêtant dès qu'on dépasse la limite
fn taille_jusqua(d: &Path, limite: u64) -> u64 {
    let mut total = 0u64;
    let mut pile = vec![d.to_path_buf()];
    while let Some(x) = pile.pop() {
        for e in std::fs::read_dir(&x).into_iter().flatten().flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() { continue; }
            if t.is_dir() { pile.push(e.path()); } else if let Ok(m) = e.metadata() { total += m.len(); if total > limite { return total; } }
        }
    }
    total
}

fn empreinte(p: &Path) -> String {
    use sha2::Digest;
    let Ok(mut f) = std::fs::File::open(p) else { return String::new() };
    let mut h = sha2::Sha256::new();
    if std::io::copy(&mut f, &mut h).is_err() { return String::new(); }
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// pour fw_cfg et vvfat, une virgule se double
fn qemu_echappe(s: &str) -> String { s.replace(',', ",,") }

fn accelerations(tcg: bool) -> (Vec<String>, &'static str) {
    if tcg { return (vec!["-accel".into(), "tcg".into()], "tcg"); }
    if cfg!(windows) {
        // WHPX (la plateforme d'hyperviseur de Windows) ; si elle n'est pas activée, QEMU passe au suivant
        (vec!["-accel".into(), "whpx,kernel-irqchip=off".into(), "-accel".into(), "tcg".into()], "whpx")
    } else if cfg!(target_os = "macos") {
        (vec!["-accel".into(), "hvf".into(), "-accel".into(), "tcg".into()], "hvf")
    } else if std::fs::OpenOptions::new().read(true).write(true).open("/dev/kvm").is_ok() {
        (vec!["-accel".into(), "kvm".into(), "-cpu".into(), "host".into()], "kvm")
    } else {
        (vec!["-accel".into(), "tcg".into()], "tcg")
    }
}

fn installer() -> i32 {
    if let Some(q) = qemu() { println!("  {} QEMU est déjà là : {}", term::vert("✓"), q.display()); return 0; }
    if cfg!(windows) {
        println!("  ◌ j'installe QEMU par winget (l'installeur officiel de Windows)…");
        let ok = Command::new("winget").args(["install", "--id", "SoftwareFreedomConservancy.QEMU", "-e", "--accept-source-agreements", "--accept-package-agreements"]).status().map(|s| s.success()).unwrap_or(false);
        if !ok { println!("  {} winget n'a pas réussi : https://qemu.weilnetz.de/w64/ (l'installeur), puis xb vm", term::jaune("◇")); return 1; }
        println!("  {} QEMU installé. Pour la vitesse : active « Plateforme d'hyperviseur Windows » (Fonctionnalités de Windows), puis redémarre une fois", term::vert("✓"));
        0
    } else {
        println!("  {} une commande, une fois (elle demande ton mot de passe) :", term::pale("◇"));
        println!("    Debian, Ubuntu : sudo apt install qemu-system-x86 ovmf");
        println!("    Arch           : sudo pacman -S qemu-desktop edk2-ovmf");
        println!("    Fedora         : sudo dnf install qemu-system-x86 edk2-ovmf");
        println!("    {}", term::pale("et pour la vitesse : ton compte dans le groupe kvm (sudo usermod -aG kvm $USER, puis reconnecte-toi)"));
        0
    }
}

fn tsoin(img: &Path, accel: &str, dossier: &str) {
    let d = conf::home().join("tsoins");
    let _ = std::fs::create_dir_all(&d);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|x| x.as_millis() as u64).unwrap_or(0);
    let j = serde_json::json!({ "t": t, "quoi": "vm", "image": img.file_name().and_then(|n| n.to_str()).unwrap_or(""), "empreinte": empreinte(img), "accel": accel, "dossier": dossier });
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join(format!("vm-{}.jsonl", machine()))) { let _ = writeln!(f, "{j}"); }
}

pub fn lancer(args: &[String], json_out: bool) -> i32 {
    if args.first().map(|s| s == "installer" || s == "install").unwrap_or(false) { return installer(); }
    let mut pos: Vec<&String> = vec![];
    let (mut memoire, mut cpus, mut dossier, mut sans_dossier, mut uefi, mut tcg, mut serie, mut montrer, mut sans_ecran) = ("2G".to_string(), "2".to_string(), None::<PathBuf>, false, false, false, false, false, false);
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--memoire" | "--mémoire" | "-m" => { memoire = v.unwrap_or(memoire); i += 1; }
            "--cpus" => { cpus = v.unwrap_or(cpus); i += 1; }
            "--dossier" => { dossier = v.map(PathBuf::from); i += 1; }
            "--sans-dossier" => sans_dossier = true,
            "--uefi" => uefi = true,
            "--tcg" => tcg = true,
            "--serie" | "--série" => serie = true,
            "--montrer" => montrer = true,
            "--sans-ecran" | "--sans-écran" => sans_ecran = true,
            "--max" => { memoire = "8G".into(); cpus = std::thread::available_parallelism().map(|n| n.get().to_string()).unwrap_or("4".into()); }
            _ => pos.push(&args[i]),
        }
        i += 1;
    }
    let Some(q) = qemu() else {
        println!("  {} QEMU n'est pas installé ici : xb vm installer", term::jaune("◇"));
        return 1;
    };
    let img = match image(pos.first().copied()) { Ok(p) => p, Err(e) => { println!("  {} {e}", term::jaune("◇")); return 1; } };
    let (accel, accel_nom) = accelerations(tcg);
    let mut c: Vec<String> = vec!["-name".into(), "xerboxion".into(), "-m".into(), memoire.clone(), "-smp".into(), cpus.clone()];
    c.extend(accel);
    if uefi {
        match ovmf(&q) {
            Some(f) => { c.push("-drive".into()); c.push(format!("if=pflash,format=raw,readonly=on,file={}", qemu_echappe(&f.to_string_lossy()))); }
            None => println!("  {} pas de micrologiciel UEFI trouvé (OVMF) : je démarre en BIOS", term::jaune("◇")),
        }
    }
    let chemin = qemu_echappe(&img.to_string_lossy());
    match img.extension().and_then(|e| e.to_str()) {
        Some("iso") => { c.push("-cdrom".into()); c.push(img.to_string_lossy().into_owned()); c.push("-boot".into()); c.push("d".into()); }
        Some("qcow2") => { c.push("-drive".into()); c.push(format!("file={chemin},format=qcow2,if=virtio,snapshot=on")); }
        // live : snapshot=on, rien de ce que l'OS écrit sur son image ne reste
        _ => { c.push("-drive".into()); c.push(format!("file={chemin},format=raw,if=virtio,snapshot=on")); }
    }
    // le dossier xerboxion de l'ordinateur, en lecture seule
    let mut decrit = "rien".to_string();
    if !sans_dossier {
        let d = dossier.unwrap_or_else(conf::home);
        if d.is_dir() {
            let t = taille_jusqua(&d, LIMITE_VVFAT);
            // (12.12, le plan de l'OS) : jamais etat/ seul (il contient les jetons) ; au-delà de 400 Mo, rien, en attendant « la vue »
            // (une copie figée et choisie : les tsoins récents, les ploxions ; vvfat ne supporte ni les écritures de l'hôte ni les gros dossiers)
            let (part, quoi) = (d.clone(), "tout");
            if t <= LIMITE_VVFAT && part.is_dir() {
                c.push("-drive".into()); c.push(format!("file=fat:{},format=raw,if=virtio,media=disk,readonly=on", qemu_echappe(&part.to_string_lossy())));
                decrit = quoi.to_string();
            } else if t > LIMITE_VVFAT {
                println!("  {} ton dossier xerboxion dépasse {} Mo : il ne passe pas encore (la « vue », une copie choisie, arrive avec l'OS)", term::pale("◇"), LIMITE_VVFAT / 1024 / 1024);
            }
        } else {
            println!("  {} pas de dossier xerboxion ici ({}) : l'OS démarre seul", term::pale("◇"), d.display());
        }
    }
    c.push("-fw_cfg".into()); c.push(format!("name=opt/xerboxion/machine,string={}", qemu_echappe(&machine())));
    c.push("-fw_cfg".into()); c.push(format!("name=opt/xerboxion/dossier,string={decrit}"));
    // l'affichage le plus simple pour un noyau neuf (le framebuffer VBE de bochs), le réseau de QEMU (l'hôte à 10.0.2.2), sans son
    c.extend(["-vga", "std", "-netdev", "user,id=n0", "-device", "virtio-net-pci,netdev=n0"].map(String::from));
    if sans_ecran && !cfg!(windows) {
        let e = conf::home().join("etat"); let _ = std::fs::create_dir_all(&e);
        c.extend(["-display".to_string(), "none".to_string(), "-monitor".to_string(), format!("unix:{},server,nowait", e.join("vm-moniteur").to_string_lossy())]);
    } else if sans_ecran { c.extend(["-display", "none"].map(String::from)); }
    if serie { c.extend(["-serial", "mon:stdio"].map(String::from)); }
    else {
        let e = conf::home().join("etat"); let _ = std::fs::create_dir_all(&e);
        c.push("-serial".into()); c.push(format!("file:{}", e.join("vm-serie.log").to_string_lossy()));
    }
    if json_out || montrer {
        if json_out { println!("{}", serde_json::json!({ "qemu": q, "args": c, "image": img, "accel": accel_nom, "dossier": decrit })); }
        else { println!("  {} {}", q.display(), c.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect::<Vec<_>>().join(" ")); }
        return 0;
    }
    println!("  {} l'OS du xerboxion : {} ({}, {} de mémoire, {} cœurs, le dossier : {decrit})", term::vert("▣"), img.file_name().and_then(|n| n.to_str()).unwrap_or(""), accel_nom, memoire, cpus);
    if !serie { println!("    {}", term::pale("la sortie série : etat/vm-serie.log ; xb vm --serie pour la voir ici")); }
    tsoin(&img, accel_nom, &decrit);
    match Command::new(&q).args(&c).status() {
        Ok(s) if s.success() => 0,
        Ok(s) => {
            if accel_nom == "whpx" { println!("  {} QEMU s'est arrêté ({s}) ; si c'est l'accélération : xb vm --tcg, ou active « Plateforme d'hyperviseur Windows »", term::jaune("◇")); }
            s.code().unwrap_or(1)
        }
        Err(e) => { println!("  {} QEMU ne s'est pas lancé : {e}", term::rouge("✗")); 1 }
    }
}
