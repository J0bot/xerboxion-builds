//! xerminal en Rust (07.12.2026). RS-7 : « je ne veux pas de JavaScript » ; « faut avoir xb de base dessus » ; « la première chose à
//! faire sera le xerminal ». Le même code partout : la logique des commandes ici (sans interface), l'affichage egui (`ui`), une entrée
//! navigateur (wasm, `start`) ; xb labo l'embarque en natif. Remplace web-xerminal/index.html (le JS écrit à la main).
//!
//! Les commandes (en français, les anglaises restent comme alias) : aide, xb [installer], santé, ls [filtre], ouvrir <id>, chercher <mot>,
//! calc <expr> (ou tapé tel quel), date, écho, historique, effacer, qui, neofetch, uname. Le réseau (santé, ls) : ehttp, le même en
//! natif et dans le navigateur (même origine : le core qui sert la page).

use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ton {
    Normal,
    Pale,
    Accent,
    Erreur,
    Commande,
}

#[derive(Clone, Debug)]
pub struct Ligne {
    pub texte: String,
    pub ton: Ton,
}

/// L'état du xerminal. `base` : l'adresse du core (vide = même origine, dans le navigateur).
pub struct Xerminal {
    pub lignes: Arc<Mutex<Vec<Ligne>>>,
    pub historique: Vec<String>,
    pub entree: String,
    pub base: String,
    pub plateforme: String,
    pub ploxions: Arc<Mutex<Vec<String>>>,
    curseur_hist: usize,
    ctx: Option<egui::Context>,
    /// (07.12) en natif : le vrai xb (son chemin) ; « xb … » le lance vraiment et montre sa sortie, au lieu du texte d'aide du web
    pub xb_natif: Option<std::path::PathBuf>,
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

impl Xerminal {
    pub fn nouveau(base: &str, plateforme: &str) -> Xerminal {
        let x = Xerminal {
            lignes: Arc::new(Mutex::new(vec![])),
            historique: vec![],
            entree: String::new(),
            base: base.trim_end_matches('/').to_string(),
            plateforme: plateforme.to_string(),
            ploxions: Arc::new(Mutex::new(vec![])),
            curseur_hist: 0,
            ctx: None,
            xb_natif: None,
        };
        x.dire(&format!("xerminal {VERSION} (Rust) // le shell du xerboxion · aide · xb · neofetch"), Ton::Accent);
        x
    }

    fn dire(&self, t: &str, ton: Ton) {
        if let Ok(mut l) = self.lignes.lock() {
            l.push(Ligne { texte: t.to_string(), ton });
            let n = l.len();
            if n > 400 {
                l.drain(..n - 400);
            }
        }
        if let Some(c) = &self.ctx {
            c.request_repaint();
        }
    }

    fn get(&self, chemin: &str, rendu: impl FnOnce(Result<String, String>, &Arc<Mutex<Vec<Ligne>>>) + Send + 'static) {
        let lignes = self.lignes.clone();
        let ctx = self.ctx.clone();
        let url = format!("{}{chemin}", self.base);
        ehttp::fetch(ehttp::Request::get(url), move |r| {
            let r = r.and_then(|x| if x.ok { x.text().map(|t| t.to_string()).ok_or_else(|| "réponse vide".into()) } else { Err(format!("HTTP {}", x.status)) });
            rendu(r, &lignes);
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Lance le vrai xb (natif) dans un fil, sa sortie arrive ligne à ligne (sans les couleurs du terminal).
    #[cfg(not(target_arch = "wasm32"))]
    fn xb_vrai(&mut self, args: Vec<String>) {
        let Some(exe) = self.xb_natif.clone() else { return };
        let lignes = self.lignes.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let mut c = std::process::Command::new(exe);
            c.args(&args).env("NO_COLOR", "1").stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).stdin(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW : pas de console qui s'ouvre
            }
            let pousser = move |t: String, ton: Ton| {
                let mut propre = String::new();
                let mut dans = false;
                for ch in t.chars() {
                    if ch == '\u{1b}' { dans = true; continue; }
                    if dans { if ch.is_ascii_alphabetic() { dans = false; } continue; }
                    if ch != '\r' { propre.push(ch); }
                }
                if let Ok(mut l) = lignes.lock() { l.push(Ligne { texte: propre, ton }); }
                if let Some(c) = &ctx { c.request_repaint(); }
            };
            match c.spawn() {
                Ok(mut enfant) => {
                    let err = enfant.stderr.take();
                    let pousser2 = pousser.clone();
                    let fil = std::thread::spawn(move || {
                        if let Some(e) = err { for l in std::io::BufReader::new(e).lines().map_while(Result::ok) { if !l.trim().is_empty() { pousser2(l, Ton::Pale); } } }
                    });
                    if let Some(o) = enfant.stdout.take() {
                        for l in std::io::BufReader::new(o).lines().map_while(Result::ok) { pousser(l, Ton::Normal); }
                    }
                    let _ = fil.join();
                    let code = enfant.wait().map(|s| s.code().unwrap_or(1)).unwrap_or(1);
                    if code != 0 { pousser(format!("(code {code})"), Ton::Erreur); }
                }
                Err(e) => pousser(format!("xb ne se lance pas : {e}"), Ton::Erreur),
            }
        });
    }

    #[cfg(target_arch = "wasm32")]
    fn xb_vrai(&mut self, _args: Vec<String>) {}

    pub fn executer(&mut self, ligne: &str) {
        let ligne = ligne.trim();
        self.dire(&format!("visiteur@xerboxion:/xer$ {ligne}"), Ton::Commande);
        if ligne.is_empty() {
            return;
        }
        self.historique.push(ligne.to_string());
        self.curseur_hist = self.historique.len();
        let mut mots = ligne.split_whitespace();
        let cmd = mots.next().unwrap_or("").to_lowercase();
        let args: Vec<String> = mots.map(|s| s.to_string()).collect();
        match cmd.as_str() {
            "aide" | "help" | "?" => self.aide(),
            "xb" if self.xb_natif.is_some() && !args.is_empty() => self.xb_vrai(args),
            "xb" => self.xb(args.first().map(|s| s.as_str()).unwrap_or("")),
            "santé" | "sante" | "health" => self.get("/healthz", |r, l| {
                let t = match r {
                    Ok(t) => {
                        let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
                        Ligne { texte: format!("● {} · {} ploxions · nœud {} · en marche depuis {} h", v["status"].as_str().unwrap_or("?"), v["ploxions"], v["node_id"].as_str().unwrap_or("?"), v["uptime"].as_u64().unwrap_or(0) / 3600), ton: Ton::Accent }
                    }
                    Err(e) => Ligne { texte: format!("santé : {e}"), ton: Ton::Erreur },
                };
                if let Ok(mut l) = l.lock() {
                    l.push(t);
                }
            }),
            "ls" | "px" | "chercher" | "grep" => {
                let filtre = args.join(" ").to_lowercase();
                let px = self.ploxions.clone();
                self.get("/px", move |r, l| {
                    let mut sortie = vec![];
                    match r {
                        Ok(t) => {
                            let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
                            let mut ids: Vec<String> = v["ploxions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                            ids.sort();
                            if let Ok(mut p) = px.lock() {
                                *p = ids.clone();
                            }
                            let choisis: Vec<&String> = ids.iter().filter(|i| filtre.is_empty() || i.contains(&filtre)).collect();
                            sortie.push(Ligne { texte: format!("ploxions ({}{}) :", choisis.len(), if filtre.is_empty() { String::new() } else { format!(" sur {}", ids.len()) }), ton: Ton::Pale });
                            for bloc in choisis.chunks(5) {
                                sortie.push(Ligne { texte: bloc.iter().map(|s| format!("{s:<18}")).collect::<String>(), ton: Ton::Normal });
                            }
                        }
                        Err(e) => sortie.push(Ligne { texte: format!("ls : {e}"), ton: Ton::Erreur }),
                    }
                    if let Ok(mut l) = l.lock() {
                        l.extend(sortie);
                    }
                })
            }
            "ouvrir" | "open" | "cd" => match args.first() {
                Some(id) => {
                    let url = format!("{}/px/{id}/index.html", self.base);
                    self.dire(&format!("⊞ ouverture : {id}"), Ton::Pale);
                    ouvrir(&url);
                }
                None => self.dire("ouvrir : ex. ouvrir fractales", Ton::Pale),
            },
            "calc" => self.calc(&args.join(" ")),
            "date" => self.dire(&maintenant(), Ton::Normal),
            "écho" | "echo" => self.dire(&args.join(" "), Ton::Normal),
            "historique" | "history" => {
                let h: Vec<String> = self.historique.iter().rev().take(30).rev().enumerate().map(|(i, c)| format!("{:>3}  {c}", i + 1)).collect();
                for l in h {
                    self.dire(&l, Ton::Pale);
                }
            }
            "effacer" | "clear" => {
                if let Ok(mut l) = self.lignes.lock() {
                    l.clear();
                }
            }
            "qui" | "whoami" => self.dire("visiteur (la connexion viendra avec le core)", Ton::Normal),
            "uname" => self.dire(&format!("XERB0XI0N xerminal {VERSION} (Rust, {})", self.plateforme), Ton::Normal),
            "neofetch" => {
                for l in [
                    "      ◣⎯⎯⎯◢        visiteur@xerboxion".to_string(),
                    "    ◢◤ xer ◥◣      ─────────────".to_string(),
                    format!("   ▕  ▣  ▏      os : XERB0XI0N · xerminal {VERSION} (Rust)"),
                    format!("    ◥◣⎯⎯◢◤      plateforme : {}", self.plateforme),
                    "      ◥⎯⎯⎯◤        style : chill-tekk".to_string(),
                ] {
                    self.dire(&l, Ton::Accent);
                }
            }
            _ => {
                let premier = cmd.chars().next().unwrap_or(' ');
                if premier.is_ascii_digit() || premier == '(' || premier == '-' {
                    self.calc(ligne);
                } else {
                    self.dire(&format!("{cmd} : commande inconnue (aide · xb)"), Ton::Erreur);
                }
            }
        }
    }

    fn aide(&self) {
        for (c, d) in [
            ("aide", "cette liste"),
            ("xb [installer]", "l'outil du xerboxion : l'installer ici, et ce qu'il fait"),
            ("santé", "l'état du core (le xion)"),
            ("ls [filtre] · chercher <mot>", "les ploxions du core"),
            ("ouvrir <id>", "ouvrir un ploxion"),
            ("calc <expr>", "une calculatrice sûre (ou tape 2+3*4 directement)"),
            ("date · écho · qui · uname · neofetch", ""),
            ("historique · effacer", "↑↓ remonte l'historique · Tab complète"),
        ] {
            self.dire(&format!("  {c:<36}{d}"), Ton::Normal);
        }
    }

    fn xb(&self, sous: &str) {
        let cmd = match self.plateforme.as_str() {
            "windows" => "iwr https://labo.j0bot.ch/downloads/xb-rust/xb-windows-x86_64.exe -OutFile xb.exe; .\\xb.exe installer",
            "pi" => "curl -fsSLo xb https://labo.j0bot.ch/downloads/xb-rust/xb-linux-aarch64 && chmod +x xb && ./xb installer",
            "mac" => "(le xb Rust pour macOS arrive par les builds publics : github.com/J0bot/xerboxion-builds)",
            "mobile" => "(sur téléphone : ploxi0n ; xb vit sur un ordinateur ou un Raspberry Pi)",
            _ => "curl -fsSLo xb https://labo.j0bot.ch/downloads/xb-rust/xb-linux-x86_64 && chmod +x xb && ./xb installer",
        };
        if sous == "installer" || sous == "install" {
            self.dire(&format!("⇩ installer xb ({})", self.plateforme), Ton::Accent);
            self.dire(cmd, Ton::Normal);
            return;
        }
        self.dire(&format!("xb : l'outil du xerboxion, un seul binaire en Rust. Ici ({}) :", self.plateforme), Ton::Accent);
        self.dire(&format!("  {cmd}"), Ton::Normal);
        for (c, d) in [
            ("xb maj", "il se met à jour lui-même (empreinte vérifiée)"),
            ("xb devenir boxion", "la réplication complète de ton compte, toutes les 30 min"),
            ("xb devenir coureur", "la moitié de ta machine pour les builds du nexus"),
            ("xb installer liste", "les pièces : labo (xb labo), core (xion), jeu"),
            ("xb repliquer · bench · audit · cartes · xer", ""),
        ] {
            self.dire(&format!("  {c:<44}{d}"), Ton::Pale);
        }
    }

    fn calc(&self, e: &str) {
        match calculer(e) {
            Ok(v) if v.is_finite() => self.dire(&format!("= {}", (v * 1e10).round() / 1e10), Ton::Accent),
            Ok(_) => self.dire("calc : ∞ (une division par zéro ?)", Ton::Erreur),
            Err(m) => self.dire(&format!("calc : {m}"), Ton::Erreur),
        }
    }

    /// Tab : compléter la commande ou l'id de ploxion.
    fn completer(&mut self) {
        let ploxions = self.ploxions.lock().map(|p| p.clone()).unwrap_or_default();
        let (tete, frag) = match self.entree.rsplit_once(' ') {
            Some((t, f)) => (format!("{t} "), f.to_string()),
            None => (String::new(), self.entree.clone()),
        };
        let cmds = ["aide", "xb", "santé", "ls", "chercher", "ouvrir", "calc", "date", "écho", "historique", "effacer", "qui", "uname", "neofetch"];
        let pool: Vec<String> = if tete.is_empty() { cmds.iter().map(|s| s.to_string()).collect() } else { ploxions };
        let hits: Vec<&String> = pool.iter().filter(|c| c.starts_with(&frag)).collect();
        if hits.len() == 1 {
            self.entree = format!("{tete}{} ", hits[0]);
        } else if hits.len() > 1 {
            self.dire(&hits.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("   "), Ton::Pale);
        }
    }

    /// L'affichage egui : le même dans le navigateur et dans xb labo.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if self.ctx.is_none() {
            self.ctx = Some(ui.ctx().clone());
        }
        let vert = egui::Color32::from_rgb(0, 230, 150);
        let couleur = |t: Ton| match t {
            Ton::Normal => egui::Color32::from_rgb(200, 240, 225),
            Ton::Pale => egui::Color32::from_rgb(140, 175, 165),
            Ton::Accent => vert,
            Ton::Erreur => egui::Color32::from_rgb(255, 120, 120),
            Ton::Commande => egui::Color32::from_rgb(0, 200, 130),
        };
        let hauteur = ui.available_height() - 34.0;
        egui::ScrollArea::vertical().max_height(hauteur.max(80.0)).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            if let Ok(l) = self.lignes.lock() {
                for x in l.iter() {
                    ui.label(egui::RichText::new(&x.texte).monospace().color(couleur(x.ton)));
                }
            }
        });
        ui.separator();
        let mut envoyer = false;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("visiteur@xerboxion:/xer$").monospace().color(vert));
            let r = ui.add(egui::TextEdit::singleline(&mut self.entree).font(egui::TextStyle::Monospace).frame(false).desired_width(f32::INFINITY).lock_focus(true));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                envoyer = true;
            }
            if r.has_focus() {
                if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) && self.curseur_hist > 0 {
                    self.curseur_hist -= 1;
                    self.entree = self.historique.get(self.curseur_hist).cloned().unwrap_or_default();
                }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    self.curseur_hist = (self.curseur_hist + 1).min(self.historique.len());
                    self.entree = self.historique.get(self.curseur_hist).cloned().unwrap_or_default();
                }
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                    self.completer();
                }
            }
            r.request_focus();
        });
        if envoyer {
            let l = std::mem::take(&mut self.entree);
            self.executer(&l);
        }
    }
}

/// Une calculatrice sûre (shunting-yard) : + - * / % ^, parenthèses, sqrt sin cos tan ln log abs, pi e tau.
pub fn calculer(expr: &str) -> Result<f64, String> {
    #[derive(Debug, Clone)]
    enum J {
        N(f64),
        Op(char),
        F(String),
        Ouvre,
        Ferme,
    }
    let s: String = expr.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let mut jetons = vec![];
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_ascii_digit() || c == '.' {
            let d = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
                i += 1;
            }
            jetons.push(J::N(cs[d..i].iter().collect::<String>().parse().map_err(|_| "nombre invalide")?));
            continue;
        }
        if c.is_ascii_alphabetic() {
            let d = i;
            while i < cs.len() && cs[i].is_ascii_alphabetic() {
                i += 1;
            }
            let m: String = cs[d..i].iter().collect();
            match m.as_str() {
                "pi" => jetons.push(J::N(std::f64::consts::PI)),
                "e" => jetons.push(J::N(std::f64::consts::E)),
                "tau" => jetons.push(J::N(std::f64::consts::TAU)),
                "sqrt" | "sin" | "cos" | "tan" | "ln" | "log" | "abs" => jetons.push(J::F(m)),
                _ => return Err(format!("inconnu : {m}")),
            }
            continue;
        }
        match c {
            '(' => jetons.push(J::Ouvre),
            ')' => jetons.push(J::Ferme),
            '+' | '-' | '*' | '/' | '%' | '^' => {
                // un - en tête ou après ( ou un opérateur : un moins unaire (0 - x)
                if c == '-' && matches!(jetons.last(), None | Some(J::Op(_)) | Some(J::Ouvre)) {
                    jetons.push(J::N(0.0));
                }
                jetons.push(J::Op(c))
            }
            _ => return Err(format!("caractère inattendu : {c}")),
        }
        i += 1;
    }
    let prec = |o: char| match o {
        '+' | '-' => 1,
        '*' | '/' | '%' => 2,
        _ => 3,
    };
    let (mut sortie, mut pile): (Vec<J>, Vec<J>) = (vec![], vec![]);
    for j in jetons {
        match j {
            J::N(_) => sortie.push(j),
            J::F(_) | J::Ouvre => pile.push(j),
            J::Op(o) => {
                while let Some(J::Op(h)) = pile.last() {
                    let h = *h;
                    if prec(h) > prec(o) || (prec(h) == prec(o) && o != '^') {
                        sortie.push(pile.pop().unwrap());
                    } else {
                        break;
                    }
                }
                pile.push(J::Op(o));
            }
            J::Ferme => {
                loop {
                    match pile.pop() {
                        Some(J::Ouvre) => break,
                        Some(x) => sortie.push(x),
                        None => return Err("parenthèses".into()),
                    }
                }
                if let Some(J::F(_)) = pile.last() {
                    sortie.push(pile.pop().unwrap());
                }
            }
        }
    }
    while let Some(x) = pile.pop() {
        if matches!(x, J::Ouvre) {
            return Err("parenthèses".into());
        }
        sortie.push(x);
    }
    let mut v: Vec<f64> = vec![];
    for j in sortie {
        match j {
            J::N(n) => v.push(n),
            J::F(f) => {
                let a = v.pop().ok_or("argument manquant")?;
                v.push(match f.as_str() {
                    "sqrt" => a.sqrt(),
                    "sin" => a.sin(),
                    "cos" => a.cos(),
                    "tan" => a.tan(),
                    "ln" => a.ln(),
                    "log" => a.log10(),
                    _ => a.abs(),
                });
            }
            J::Op(o) => {
                let b = v.pop().ok_or("expression invalide")?;
                let a = v.pop().ok_or("expression invalide")?;
                v.push(match o {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    '%' => a % b,
                    _ => a.powf(b),
                });
            }
            _ => return Err("expression invalide".into()),
        }
    }
    if v.len() == 1 { Ok(v[0]) } else { Err("expression invalide".into()) }
}

fn maintenant() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        String::from(js_sys::Date::new_0().to_locale_string("fr-CH", &wasm_bindgen::JsValue::UNDEFINED))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        format!("{s} s depuis 1970 (UTC)")
    }
}

fn ouvrir(url: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(w) = web_sys::window() {
            let _ = w.open_with_url_and_target(url, "_blank");
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = url;
    }
}

/* ── l'entrée navigateur : le core sert /px/xerminal-rs/index.html (un canvas + le chargeur généré par wasm-bindgen) ── */

#[cfg(target_arch = "wasm32")]
struct AppWeb(Xerminal);

#[cfg(target_arch = "wasm32")]
impl eframe::App for AppWeb {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        let mut v = egui::Visuals::dark();
        v.panel_fill = egui::Color32::from_rgb(6, 9, 8);
        ctx.set_visuals(v);
        egui::CentralPanel::default().show(ctx, |ui| self.0.ui(ui));
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    let ua = web_sys::window().and_then(|w| w.navigator().user_agent().ok()).unwrap_or_default();
    let plateforme = if ua.contains("Windows") {
        "windows"
    } else if ua.contains("iPhone") || ua.contains("iPad") || ua.contains("Android") {
        "mobile"
    } else if ua.contains("Mac OS X") {
        "mac"
    } else if ua.contains("aarch64") || ua.contains("arm64") {
        "pi"
    } else {
        "linux"
    };
    let xerminal = Xerminal::nouveau("", plateforme);
    wasm_bindgen_futures::spawn_local(async move {
        let doc = web_sys::window().and_then(|w| w.document()).expect("document");
        let canvas = doc.get_element_by_id("xerminal").and_then(|e| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlCanvasElement>(e).ok()).expect("canvas #xerminal");
        let _ = eframe::WebRunner::new().start(canvas, eframe::WebOptions::default(), Box::new(|_cc| Ok(Box::new(AppWeb(xerminal))))).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calcule() {
        assert_eq!(calculer("2+3*4").unwrap(), 14.0);
        assert_eq!(calculer("(2+3)*4").unwrap(), 20.0);
        assert_eq!(calculer("2^3^2").unwrap(), 512.0);
        assert_eq!(calculer("-3+5").unwrap(), 2.0);
        assert_eq!(calculer("sqrt(9)+1").unwrap(), 4.0);
        assert!(calculer("2+").is_err());
        assert!(calculer("rm -rf").is_err());
    }

    #[test]
    fn commandes() {
        let mut x = Xerminal::nouveau("http://127.0.0.1:1", "linux");
        x.executer("aide");
        x.executer("xb installer");
        x.executer("calc 6*7");
        x.executer("inexistante");
        let l = x.lignes.lock().unwrap();
        assert!(l.iter().any(|y| y.texte.contains("xb-linux-x86_64")));
        assert!(l.iter().any(|y| y.texte == "= 42"));
        assert!(l.iter().any(|y| y.texte.contains("commande inconnue") && y.ton == Ton::Erreur));
    }
}
