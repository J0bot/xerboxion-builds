//! LE CADRE EN GLYPHES du mode labo (`xb labo` avec `--glyphes` ou `XB_GLYPHES=1`, 05.12.2026). RS-7 : « le but c'est d'avoir le xer
//! du labo en entier et en natif, parce qu'on peut coder avec mes glyphes » ; « c'est un GUI complet, utilisable avec WASD et les
//! flèches » ; « je veux pouvoir custom le xer au maximum, on va le rice au max ».
//!
//! Le cadre est son dessin xer-2 écrit en notation de glyphes (le crate `glyphes`, son codec porté au bit près) : le texte livré
//! (`glyphes::cadre::XER2`) ou `<home>/etat/xer.glyphes` s'il existe (le rice). Un thread regarde la date du fichier toutes les
//! secondes, sans rien redessiner : quand elle change, le cadre est relu et la fenêtre redessinée (un rice qui ne se lit pas garde le
//! cadre d'avant et le dit dans le journal).
//!
//! Le dessin : le painter d'egui, des traits de 1 point, pâles, jamais remplis, sur le brun de ses dessins (#0d0000). Le contenu du mode
//! labo (coord et ses images, la recherche des ploxions, la fiche et son QR, ⚑ jour N) se pose dans les panneaux du cadre.
//!
//! Un cadre livré à la place du rice (`--cadre telephone-1` ou `XB_CADRE`, 05.12, ses deux téléphones du trikion) : le fichier n'est
//! alors ni lu ni surveillé. Dans un bandeau en rangées, A et D passent d'une touche du lecteur à l'autre, Entrée appuie (le lecteur
//! n'est pas branché sur le ploxion musique : ses commandes ne viennent que du web) ; la touche choisie s'écrit dans son bandeau.
//!
//! Le clavier (aucun raccourci pendant une saisie : `champ_actif`, comme le mode labo) :
//!   W ↑ le bandeau du haut · S ↓ celui du bas · A ← la colonne de gauche · D → celle de droite (la touche vers le centre y revient) ;
//!   Entrée ou espace entre dans le panneau (puis les mêmes touches bougent dedans) et ouvre ; Échap ou Q revient ; / cherche ;
//!   1 à 4 : les koins. W A S D par leur place sur le clavier (un AZERTY a les siens au même endroit), le reste par leur nom.

use std::hash::{Hash, Hasher};

use egui::{Event, Id, Pos2, Shape, Stroke, TextStyle, TextWrapMode, UiBuilder, WidgetText};
use glyphes::cadre::{self as gc, Cadre, Etat, Plan, Zone, R};

use super::*;

/// Le brun très sombre de ses dessins (xer-1 à xer-7 : #0d0000).
pub const BRUN: Color32 = Color32::from_rgb(13, 0, 0);

/// Le trait pâle (#fbf1f6, docs/glyphes) à l'opacité `a`.
fn pale(a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(251, 241, 246, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Ce que montre le centre (la fiche, quand elle est ouverte, passe devant).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ouvert {
    /// Le X du xer.
    Rien,
    Coord,
    Rice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geste {
    Haut,
    Bas,
    Gauche,
    Droite,
    Ouvre,
    Revient,
    Cherche,
    Koin(usize),
}

/// Les koins de la colonne de gauche : (glyphe, nom).
/// (11.12, RS-7 « ajoute des ploxions ici ») : après les 4 premiers, des ploxions natifs (ouverts dans la fenêtre du xerboxion)
// (11.12, RS-7 « tout mettre sur un seul xer » : la machine à tsoins, le cœur) : ⧗ la machine à tsoins, 10e koin
const KOINS: [(&str, &str); 10] = [("✉", "coord"), ("◇", "ploxions"), ("⚑", "jour"), ("◬", "rice"), ("⟰", "arbre"), ("⬡", "cubion"), ("✋", "mains"), ("◉", "voix"), ("⬡", "xerbots"), ("⧗", "machine-a-tsoins")];
/// Les touches du bandeau du bas : (touche, ce qu'elle fait).
const TOUCHES: [(&str, &str); 8] =
    [("W", "▲"), ("A", "◀"), ("S", "▼"), ("D", "▶"), ("↵", "ouvre"), ("esc", "revient"), ("/", "cherche"), ("1-4", "koins")];

pub struct Xer2 {
    pub cadre: Cadre,
    /// `<home>/etat/xer.glyphes`.
    chemin: Option<PathBuf>,
    /// Le cadre vient du fichier (sinon : xer-2 livré).
    du_fichier: bool,
    /// Le rice ne se lit pas (le cadre d'avant reste).
    erreur: Option<String>,
    rx: Option<Receiver<Option<String>>>,
    generation: u64,
    pub focus: Zone,
    pub dedans: bool,
    pub ouvert: Ouvert,
    pub koin: usize,
    haut_sel: usize,
    bas_sel: usize,
    plx: usize,
    plx_montrer: bool,
    defile: f32,
    curseur: Option<f32>,
    cache: Option<(u64, Plan)>,
    /// Le cadre livré choisi (`XB_CADRE`), à la place du rice.
    livre: Option<String>,
    /// Ce que la dernière touche du lecteur a fait : (le nom du lecteur, le texte).
    lecteur: Option<(String, String)>,
}

/// Les touches du lecteur (une planche du trikion) : leur glyphe et leur nom.
fn touche_dite(t: &str) -> &'static str {
    match t.rsplit('.').next().unwrap_or("") {
        "precedent" => "◁ précédent",
        "recule" => "◁◁ recule",
        "pause" => "‖ pause",
        "avance" => "▷▷ avance",
        "suivant" => "▷ suivant",
        _ => "",
    }
}

impl Xer2 {
    pub fn new(home: Option<PathBuf>, ctx: &egui::Context) -> Xer2 {
        let chemin = home.map(|h| h.join("etat").join("xer.glyphes"));
        let mut x = Xer2 {
            cadre: Cadre::defaut(),
            chemin: chemin.clone(),
            du_fichier: false,
            erreur: None,
            rx: None,
            generation: 0,
            focus: Zone::Centre,
            dedans: false,
            ouvert: Ouvert::Rien,
            koin: 0,
            haut_sel: 0,
            bas_sel: 0,
            plx: 0,
            plx_montrer: false,
            defile: 0.0,
            curseur: None,
            cache: None,
            livre: None,
            lecteur: None,
        };
        let livre = std::env::var("XB_CADRE").ok().map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        if let Some(t) = livre.as_deref().and_then(gc::livre) {
            if let Ok(c) = Cadre::lire(t) {
                x.cadre = c;
                x.livre = livre;
                return x;
            }
        }
        if let Some(c) = &chemin {
            x.relire(std::fs::read_to_string(c).ok());
            x.rx = Some(surveiller(c.clone(), ctx.clone()));
        }
        x
    }

    /// Le texte du rice (ou son absence) : le cadre change, ou l'erreur est notée et le cadre d'avant reste.
    fn relire(&mut self, texte: Option<String>) {
        match texte {
            None => {
                self.cadre = Cadre::defaut();
                self.du_fichier = false;
                self.erreur = None;
            }
            Some(t) => match Cadre::lire(&t) {
                Ok(c) => {
                    self.cadre = c;
                    self.du_fichier = true;
                    self.erreur = None;
                }
                Err(e) => self.erreur = Some(e),
            },
        }
        self.generation += 1;
        self.cache = None;
    }

    fn recevoir(&mut self) {
        let mut dernier = None;
        if let Some(rx) = &self.rx {
            while let Ok(t) = rx.try_recv() {
                dernier = Some(t);
            }
        }
        if let Some(t) = dernier {
            self.relire(t);
        }
    }

    /// La touche choisie d'un bandeau en rangées (le lecteur), s'il en a.
    fn touche(&self, z: Zone) -> Option<String> {
        let t = self.cadre.touches(z);
        let i = if z == Zone::Haut { self.haut_sel } else { self.bas_sel };
        t.get(i.min(t.len().saturating_sub(1))).cloned()
    }

    /// Le nom du panneau où l'on est entré.
    fn actif(&self) -> Option<String> {
        if !self.dedans {
            return None;
        }
        if let Some(t) = matches!(self.focus, Zone::Haut | Zone::Bas).then(|| self.touche(self.focus)).flatten() {
            return Some(t);
        }
        Some(
            match self.focus {
                Zone::Gauche => "koins",
                Zone::Droite => "ploxions",
                Zone::Haut => "haut",
                Zone::Bas => "bas",
                _ => "centre",
            }
            .to_string(),
        )
    }

    fn plan(&mut self, w: f32, h: f32, centre_ouvert: bool) -> &Plan {
        let etat = Etat {
            focus: Some(self.focus),
            actif: self.actif(),
            curseur: self.curseur.map(|c| c as f64),
            centre_ouvert,
            bonus: None,
        };
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        (w.to_bits(), h.to_bits(), self.generation, format!("{etat:?}")).hash(&mut hs);
        let cle = hs.finish();
        if self.cache.as_ref().map(|(k, _)| *k) != Some(cle) {
            self.cache = Some((cle, gc::disposer(&self.cadre, w as f64, h as f64, &etat)));
        }
        &self.cache.as_ref().unwrap().1
    }

    /// Une case de la navigation : bouge dans le cadre (de panneau en panneau).
    fn aller(&mut self, g: Geste) {
        self.focus = match (g, self.focus) {
            (Geste::Haut, Zone::Bas) | (Geste::Bas, Zone::Haut) | (Geste::Gauche, Zone::Droite) | (Geste::Droite, Zone::Gauche) => Zone::Centre,
            (Geste::Haut, _) => Zone::Haut,
            (Geste::Bas, _) => Zone::Bas,
            (Geste::Gauche, _) => Zone::Gauche,
            (Geste::Droite, _) => Zone::Droite,
            (_, z) => z,
        };
        self.dedans = false;
    }
}

/// Le fichier du rice, surveillé par sa date (une lecture par seconde, aucun dessin) : son texte quand il change, `None` s'il disparaît.
fn surveiller(chemin: PathBuf, ctx: egui::Context) -> Receiver<Option<String>> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("rice".into())
        .spawn(move || {
            let date = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
            let mut vu = date(&chemin);
            loop {
                thread::sleep(Duration::from_secs(1));
                let d = date(&chemin);
                if d != vu {
                    vu = d;
                    // un éditeur écrit parfois en deux temps : un instant pour que le fichier soit entier
                    thread::sleep(Duration::from_millis(120));
                    if tx.send(std::fs::read_to_string(&chemin).ok()).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        })
        .ok();
    rx
}

/// Les touches du cadre, retirées des événements de cette image (aucun widget ne les voit). Appelée seulement hors saisie.
fn lire_gestes(ctx: &egui::Context) -> Vec<Geste> {
    ctx.input_mut(|i| {
        let mut g = Vec::new();
        i.events.retain(|e| {
            let Event::Key { key, physical_key, pressed: true, modifiers, .. } = e else { return true };
            if modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd {
                return true;
            }
            let place = |k: &Key| matches!(k, Key::W | Key::A | Key::S | Key::D | Key::Q | Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4);
            // les lettres et les chiffres par leur place sur le clavier ; le reste (flèches, Entrée, Échap, /) par leur nom
            let k = match physical_key {
                Some(p) if place(p) => *p,
                Some(_) if place(key) => return true,
                _ => *key,
            };
            let geste = match k {
                Key::W | Key::ArrowUp => Geste::Haut,
                Key::S | Key::ArrowDown => Geste::Bas,
                Key::A | Key::ArrowLeft => Geste::Gauche,
                Key::D | Key::ArrowRight => Geste::Droite,
                Key::Enter | Key::Space => Geste::Ouvre,
                Key::Escape | Key::Q => Geste::Revient,
                Key::Slash => Geste::Cherche,
                Key::Num1 => Geste::Koin(0),
                Key::Num2 => Geste::Koin(1),
                Key::Num3 => Geste::Koin(2),
                Key::Num4 => Geste::Koin(3),
                _ => return true,
            };
            g.push(geste);
            false
        });
        if !g.is_empty() {
            // le texte de ces touches (« w », « / », « » ) n'ira dans aucun champ : il n'y en a pas qui écoute (hors saisie)
            i.events.retain(|e| !matches!(e, Event::Text(_)));
        }
        g
    })
}

fn rect(r: &R) -> Rect {
    Rect::from_min_max(pos2(r.x0 as f32, r.y0 as f32), pos2(r.x1 as f32, r.y1 as f32))
}

/// Les lignes du cadre, au pixel près (un trait d'un pixel posé au milieu d'un pixel reste net).
fn tracer(p: &egui::Painter, lignes: &[gc::Ligne], ppp: f32, plus: f32) {
    let net = |v: f64| ((v as f32 * ppp).floor() + 0.5) / ppp;
    for l in lignes {
        let pts: Vec<Pos2> = l.pts.iter().map(|q| pos2(net(q[0]), net(q[1]))).collect();
        let s = Stroke::new(1.0 / ppp.max(1.0) * ppp.min(2.0), pale(l.eclat as f32 * plus));
        p.add(if l.ferme { Shape::closed_line(pts, s) } else { Shape::line(pts, s) });
    }
}

/// Un texte posé (sans widget), tronqué à `max` points de large.
fn galet(ui: &egui::Ui, t: impl Into<WidgetText>, max: f32, style: TextStyle) -> Arc<egui::Galley> {
    t.into().into_galley(ui, Some(TextWrapMode::Truncate), max, style)
}

/// Le contour d'une sélection : un rectangle au trait, jamais rempli, et un petit koin dans son coin.
fn marque(p: &egui::Painter, r: Rect, fort: bool) {
    let s = Stroke::new(1.0_f32, pale(if fort { 0.95 } else { 0.5 }));
    p.rect_stroke(r, 0.0, s);
    let k = 5.0;
    p.add(Shape::closed_line(vec![r.left_top(), r.left_top() + vec2(k, 0.0), r.left_top() + vec2(0.0, k)], s));
}

/// Le style du cadre : rien d'arrondi, rien de rempli, le texte pâle.
pub fn style(ctx: &egui::Context) {
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = BRUN;
        v.window_fill = BRUN;
        v.extreme_bg_color = BRUN;
        v.faint_bg_color = BRUN;
        v.window_rounding = egui::Rounding::ZERO;
        v.menu_rounding = egui::Rounding::ZERO;
        v.window_stroke = Stroke::new(1.0_f32, pale(0.5));
        v.override_text_color = Some(pale(0.86));
        v.selection.bg_fill = pale(0.16);
        v.selection.stroke = Stroke::new(1.0_f32, pale(0.95));
        for (w, a) in [
            (&mut v.widgets.noninteractive, 0.28),
            (&mut v.widgets.inactive, 0.4),
            (&mut v.widgets.hovered, 0.8),
            (&mut v.widgets.active, 1.0),
            (&mut v.widgets.open, 0.8),
        ] {
            w.rounding = egui::Rounding::ZERO;
            w.bg_fill = Color32::TRANSPARENT;
            w.weak_bg_fill = Color32::TRANSPARENT;
            w.bg_stroke = Stroke::new(1.0_f32, pale(a));
            w.fg_stroke = Stroke::new(1.0_f32, pale(0.86_f32.max(a)));
            w.expansion = 0.0;
        }
    });
}

impl AppLabo {
    /// Un koin de la colonne de gauche (1 coord, 2 ploxions, 3 jour, 4 rice).
    fn koin_ouvrir(&mut self, ctx: &egui::Context, x: &mut Xer2, k: usize) {
        x.koin = k.min(KOINS.len() - 1);
        match x.koin {
            0 => {
                self.fiche = None;
                x.ouvert = Ouvert::Coord;
                x.focus = Zone::Centre;
                x.dedans = true;
            }
            1 => {
                x.focus = Zone::Droite;
                x.dedans = true;
            }
            2 => {
                let n = jour_speedrun(maintenant()).max(0);
                let base = self.labo.base().to_string();
                self.ouvrir_fiche(ctx, format!("{base}/px/xerboxion"), Some(format!("⚑ jour {n} · le speedrun du premier xerboxion")));
                x.focus = Zone::Centre;
                x.dedans = true;
            }
            k if k >= 4 => { super::ouvrir_natif(ctx, KOINS[k].1); }
            _ => {
                self.fiche = None;
                x.ouvert = Ouvert::Rice;
                x.focus = Zone::Centre;
                x.dedans = true;
            }
        }
    }

    /// Écrit le rice par défaut dans `<home>/etat/xer.glyphes` (s'il n'existe pas) : c'est ce fichier qu'on change.
    fn poser_rice(&mut self, x: &mut Xer2) {
        let Some(c) = x.chemin.clone() else { return };
        if c.exists() {
            self.info = Some((format!("◬ {} existe déjà", c.display()), Instant::now()));
            return;
        }
        let r = c.parent().map(std::fs::create_dir_all).unwrap_or(Ok(())).and_then(|_| std::fs::write(&c, gc::XER2));
        match r {
            Ok(()) => self.info = Some((format!("◬ {}", c.display()), Instant::now())),
            Err(e) => self.erreur = Some(format!("◬ {} : {e}", c.display())),
        }
    }

    fn geste(&mut self, ctx: &egui::Context, x: &mut Xer2, g: Geste) {
        x.lecteur = None;
        // revenir : l'image en grand, puis la fiche, puis sortir du panneau, puis fermer le centre
        if g == Geste::Revient {
            if self.grand.is_some() {
                self.grand = None;
            } else if self.fiche.is_some() {
                self.fiche = None;
            } else if x.dedans {
                x.dedans = false;
            } else if x.ouvert != Ouvert::Rien {
                x.ouvert = Ouvert::Rien;
            } else {
                // (07.12) plus rien à fermer : le menu (pause, plein écran, changer de xer, les sessions)
                crate::ecran::ouvrir_menu();
            }
            return;
        }
        if self.grand.is_some() {
            return;
        }
        match g {
            Geste::Koin(k) => return self.koin_ouvrir(ctx, x, k),
            Geste::Cherche => {
                x.focus = Zone::Droite;
                x.dedans = true;
                ctx.memory_mut(|m| m.request_focus(Id::new(CHAMP_RECHERCHE)));
                return;
            }
            _ => {}
        }
        if !x.dedans {
            if g == Geste::Ouvre {
                if x.focus == Zone::Centre && self.fiche.is_none() && x.ouvert == Ouvert::Rien {
                    let k = x.koin;
                    self.koin_ouvrir(ctx, x, k);
                } else {
                    x.dedans = true;
                }
            } else {
                x.aller(g);
            }
            return;
        }
        let n_plx = self.trouves.len();
        match (x.focus, g) {
            (Zone::Gauche, Geste::Haut) => x.koin = x.koin.saturating_sub(1),
            (Zone::Gauche, Geste::Bas) => x.koin = (x.koin + 1).min(KOINS.len() - 1),
            (Zone::Gauche, Geste::Ouvre) => {
                let k = x.koin;
                self.koin_ouvrir(ctx, x, k);
            }
            (Zone::Droite, Geste::Haut) => {
                x.plx = x.plx.saturating_sub(1);
                x.plx_montrer = true;
            }
            (Zone::Droite, Geste::Bas) => {
                x.plx = (x.plx + 1).min(n_plx.saturating_sub(1));
                x.plx_montrer = true;
            }
            (Zone::Droite, Geste::Ouvre) => {
                if let Some(p) = self.trouves.get(x.plx).and_then(|i| self.ploxions.get(*i)) {
                    let a = format!("{}/px/{}", self.labo.base(), p.id);
                    self.ouvrir_fiche(ctx, a, None);
                    x.focus = Zone::Centre;
                    x.dedans = true;
                }
            }
            (Zone::Haut | Zone::Bas, Geste::Gauche | Geste::Droite | Geste::Ouvre) if !x.cadre.touches(x.focus).is_empty() => {
                let n = x.cadre.touches(x.focus).len();
                let sel = if x.focus == Zone::Haut { &mut x.haut_sel } else { &mut x.bas_sel };
                match g {
                    Geste::Gauche => *sel = (*sel).min(n - 1).saturating_sub(1),
                    Geste::Droite => *sel = (*sel + 1).min(n - 1),
                    _ => {
                        if let Some(t) = x.touche(x.focus) {
                            let nom = t.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_default();
                            x.lecteur = Some((nom, format!("{} · pas branché", touche_dite(&t))));
                        }
                    }
                }
            }
            (Zone::Haut, Geste::Gauche) => x.haut_sel = x.haut_sel.saturating_sub(1),
            (Zone::Haut, Geste::Droite) => x.haut_sel = (x.haut_sel + 1).min(1),
            (Zone::Haut, Geste::Ouvre) => {
                if x.haut_sel == 0 {
                    self.koin_ouvrir(ctx, x, 2);
                } else {
                    self.relire();
                }
            }
            (Zone::Bas, Geste::Gauche) => x.bas_sel = x.bas_sel.saturating_sub(1),
            (Zone::Bas, Geste::Droite) => x.bas_sel = (x.bas_sel + 1).min(TOUCHES.len() - 1),
            (Zone::Bas, Geste::Ouvre) => {
                let g = [Geste::Haut, Geste::Gauche, Geste::Bas, Geste::Droite, Geste::Ouvre, Geste::Revient, Geste::Cherche, Geste::Koin(0)][x.bas_sel];
                x.dedans = false;
                match g {
                    Geste::Haut | Geste::Bas | Geste::Gauche | Geste::Droite => {
                        x.focus = Zone::Centre;
                        x.aller(g);
                    }
                    Geste::Ouvre => {
                        x.focus = Zone::Centre;
                        self.geste(ctx, x, Geste::Ouvre);
                    }
                    g => self.geste(ctx, x, g),
                }
            }
            (Zone::Centre, Geste::Haut | Geste::Bas) if self.fiche.is_none() && x.ouvert == Ouvert::Coord => {
                x.defile += if g == Geste::Bas { 140.0 } else { -140.0 };
            }
            (Zone::Centre, Geste::Ouvre) => {
                if let Some(f) = &self.fiche {
                    let a = f.adresse.clone();
                    ctx.copy_text(a.clone());
                    self.info = Some((format!("copié · {}", lien_court(&a)), Instant::now()));
                } else {
                    match x.ouvert {
                        Ouvert::Coord => ctx.memory_mut(|m| m.request_focus(Id::new(CHAMP_COORD))),
                        Ouvert::Rice => self.poser_rice(x),
                        Ouvert::Rien => {
                            let k = x.koin;
                            self.koin_ouvrir(ctx, x, k);
                        }
                    }
                }
            }
            // dans un panneau, une touche qui ne bouge rien dedans en sort vers le panneau voisin
            (_, Geste::Haut | Geste::Bas | Geste::Gauche | Geste::Droite) => x.aller(g),
            _ => {}
        }
    }

    /// Le mode labo dans le cadre en glyphes (une image).
    pub(super) fn update_cadre(&mut self, ctx: &egui::Context, mut x: Xer2) -> Xer2 {
        self.trame += 1;
        // XB_KOIN=1..4 : ouvrir ce koin au démarrage (le débogage d'un onglet, sous Xvfb)
        if self.trame == 3 {
            if let Some(k) = std::env::var("XB_KOIN").ok().and_then(|v| v.parse::<usize>().ok()) {
                self.koin_ouvrir(ctx, &mut x, k.saturating_sub(1));
            }
        }
        x.recevoir();
        let gestes = if champ_actif(ctx) || self.saisie_avant { Vec::new() } else { lire_gestes(ctx) };
        self.recevoir(ctx);
        let avant = self.pieces.len();
        self.deposer_si_lache(ctx);
        self.capturer(ctx);
        if self.pieces.len() > avant {
            x.ouvert = Ouvert::Coord;
        }
        if self.trouves_pour.as_deref() != Some(self.recherche.as_str()) {
            self.trouves = chercher(&self.ploxions, &self.recherche);
            self.trouves_pour = Some(self.recherche.clone());
            x.plx = x.plx.min(self.trouves.len().saturating_sub(1));
        }
        for g in gestes {
            self.geste(ctx, &mut x, g);
        }
        // un clic dans un panneau y met le focus
        if let Some(p) = ctx.input(|i| if i.pointer.primary_pressed() { i.pointer.interact_pos() } else { None }) {
            if let Some((_, plan)) = &x.cache {
                if let Some(q) = plan.panneaux.iter().find(|q| rect(&q.rect).contains(p)) {
                    if !matches!(q.zone, Zone::Coin(_)) && q.zone != x.focus {
                        x.focus = q.zone;
                        x.dedans = matches!(q.nom.as_str(), "koins" | "ploxions" | "centre");
                    }
                }
            }
        }

        let ecran = ctx.screen_rect();
        let ppp = ctx.pixels_per_point();
        let centre_ouvert = self.fiche.is_some() || x.ouvert != Ouvert::Rien;
        let plan = x.plan(ecran.width(), ecran.height(), centre_ouvert).clone();
        let mut actions: Vec<Action> = Vec::new();
        let mut issue = FicheIssue::default();
        let mut envoyer = false;
        let mut koin_clic: Option<usize> = None;
        let mut plx_clic: Option<usize> = None;
        let mut haut_clic: Option<usize> = None;
        let mut fermer_erreur = false;
        let mut curseur = None;
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BRUN)).show(ctx, |ui| {
            let p = ui.painter().clone();
            tracer(&p, &plan.lignes, ppp, 1.0);
            let pan = |nom: &str| plan.panneau(nom).map(|q| rect(&q.dedans));
            let n = jour_speedrun(maintenant()).max(0);

            // ── le bandeau du haut : xb, le mode (le X du xer), l'hôte, ⚑ jour N, coord, ⟳
            if let Some(r) = pan("haut") {
                let sel = |k: usize| x.focus == Zone::Haut && x.dedans && x.haut_sel == k;
                let (etat, couleur) = self.etat_coord();
                let morceaux: Vec<(WidgetText, Option<usize>)> = vec![
                    (RichText::new("xb").strong().size(17.0).into(), None),
                    (RichText::new("xeroction").color(pale(0.7)).into(), None),
                    (RichText::new(format!("  {}", hote(self.labo.base()))).color(pale(0.45)).small().into(), None),
                    (RichText::new(format!("   ⚑ jour {n}")).color(OR).into(), Some(0)),
                    (RichText::new(format!("   ● {etat}")).color(couleur).small().into(), None),
                    (RichText::new("   ⟳").into(), Some(1)),
                ];
                let gs: Vec<_> = morceaux.into_iter().map(|(t, k)| (galet(ui, t, r.width(), TextStyle::Body), k)).collect();
                // la place du glyphe du mode, entre « xb » et « xeroction »
                let place_x = 26.0;
                let total: f32 = gs.iter().map(|(g, _)| g.size().x).sum::<f32>() + place_x;
                let mut xx = r.center().x - total.min(r.width()) / 2.0;
                for (i, (g, k)) in gs.into_iter().enumerate() {
                    if i == 1 {
                        // le glyphe du mode xeroction : le X du xer, dessiné
                        let (lx, ly) = ((xx + place_x / 2.0) as f64, r.center().y as f64);
                        let mut lignes = gc::x_seul(lx, ly, 7.0, 2, 0.95);
                        // (05.12) RS-7 : « le logo de xeroction est à 90° de rotation d'être juste » : ce glyphe-là tourne d'un quart de
                        // tour ; le X du centre reste comme dans son dessin xer-2
                        for l in &mut lignes {
                            for p in &mut l.pts {
                                let (dx, dy) = (p[0] - lx, p[1] - ly);
                                *p = [lx - dy, ly + dx];
                            }
                        }
                        tracer(&p, &lignes, ppp, 1.0);
                        xx += place_x;
                    }
                    let pos = pos2(xx, r.center().y - g.size().y / 2.0);
                    let rr = Rect::from_min_size(pos, g.size());
                    p.galley(pos, g.clone(), pale(0.86));
                    if let Some(k) = k {
                        let hit = ui.interact(rr, Id::new(("cadre-haut", k)), Sense::click());
                        if hit.clicked() {
                            haut_clic = Some(k);
                        }
                        if sel(k) || hit.hovered() {
                            marque(&p, rr.expand(3.0), sel(k));
                        }
                    }
                    xx += g.size().x;
                }
            }

            // ── le bandeau du bas : les touches, en glyphes
            if let Some(r) = pan("bas") {
                let gs: Vec<_> = TOUCHES
                    .iter()
                    .map(|(t, s)| (galet(ui, RichText::new(*t).monospace().strong(), 60.0, TextStyle::Monospace), galet(ui, RichText::new(*s).small().color(pale(0.55)), 80.0, TextStyle::Small)))
                    .collect();
                let pas = 14.0;
                let total: f32 = gs.iter().map(|(a, b)| a.size().x + 10.0 + 4.0 + b.size().x + pas).sum::<f32>() - pas;
                let mut xx = r.center().x - total.min(r.width()) / 2.0;
                let cy = r.center().y;
                for (k, (a, b)) in gs.into_iter().enumerate() {
                    let boite = Rect::from_min_size(pos2(xx, cy - a.size().y / 2.0 - 3.0), vec2(a.size().x + 10.0, a.size().y + 6.0));
                    p.rect_stroke(boite, 0.0, Stroke::new(1.0_f32, pale(0.55)));
                    p.galley(pos2(xx + 5.0, cy - a.size().y / 2.0), a, pale(0.9));
                    let bx = boite.max.x + 4.0;
                    p.galley(pos2(bx, cy - b.size().y / 2.0), b.clone(), pale(0.6));
                    if x.focus == Zone::Bas && x.dedans && x.bas_sel == k {
                        marque(&p, Rect::from_min_max(boite.min, pos2(bx + b.size().x, boite.max.y)).expand(3.0), true);
                    }
                    xx = bx + b.size().x + pas;
                }
            }

            // ── les koins (la colonne de gauche)
            if let Some(r) = pan("koins") {
                let h = 26.0_f32.min(r.height() / KOINS.len() as f32);
                for (k, (g, nom)) in KOINS.iter().enumerate() {
                    let rr = Rect::from_min_size(pos2(r.min.x, r.min.y + h * k as f32), vec2(r.width(), h));
                    if rr.max.y > r.max.y + 1.0 {
                        break;
                    }
                    let nom = if *nom == "jour" { format!("jour {n}") } else if *nom == "machine-a-tsoins" { "machine à tsoins".to_string() } else { nom.to_string() };
                    let ouvert = match k {
                        0 => self.fiche.is_none() && x.ouvert == Ouvert::Coord,
                        2 => self.fiche.as_ref().is_some_and(|f| f.note.is_some()),
                        3 => self.fiche.is_none() && x.ouvert == Ouvert::Rice,
                        _ => false,
                    };
                    let t = galet(ui, RichText::new(format!("{}  {g}  {nom}", k + 1)).color(pale(if ouvert { 1.0 } else { 0.72 })), r.width() - 8.0, TextStyle::Body);
                    p.galley(pos2(rr.min.x + 4.0, rr.center().y - t.size().y / 2.0), t, pale(0.8));
                    let hit = ui.interact(rr, Id::new(("cadre-koin", k)), Sense::click());
                    if hit.clicked() {
                        koin_clic = Some(k);
                    }
                    let sel = x.focus == Zone::Gauche && x.koin == k;
                    if sel || hit.hovered() || ouvert {
                        marque(&p, rr.shrink2(vec2(0.0, 1.0)), sel && x.dedans);
                    }
                }
            }

            // ── le wormion : là où l'on est
            if let Some(r) = pan("wormion") {
                let g = if let Some(f) = &self.fiche {
                    if f.note.is_some() { "⚑" } else { "◇" }
                } else {
                    match x.ouvert {
                        Ouvert::Coord => "✉",
                        Ouvert::Rice => "◬",
                        Ouvert::Rien => "",
                    }
                };
                if !g.is_empty() {
                    p.text(r.center(), Align2::CENTER_CENTER, g, egui::FontId::proportional((r.height() * 0.55).clamp(12.0, 30.0)), pale(0.95));
                }
            }

            // ── le journal : coord, les erreurs, le rice
            if let Some(r) = pan("journal") {
                let mut c = ui.new_child(UiBuilder::new().max_rect(r).id_salt("cadre-journal").layout(Layout::top_down(Align::Min)));
                c.set_clip_rect(r);
                c.spacing_mut().item_spacing.y = 3.0;
                let (etat, couleur) = self.etat_coord();
                c.horizontal(|ui| {
                    pastille(ui, couleur);
                    ui.label(RichText::new(etat).small());
                });
                if let Some(e) = &self.erreur {
                    c.horizontal_wrapped(|ui| {
                        if ui.small_button("×").clicked() {
                            fermer_erreur = true;
                        }
                        ui.label(RichText::new(e).small().color(ORANGE));
                    });
                }
                if let Some((t, _)) = &self.info {
                    c.label(RichText::new(t).small().color(VERT));
                }
                if let Some(e) = &x.erreur {
                    c.label(RichText::new(format!("◬ {e}")).small().color(ORANGE));
                }
                if let Some(e) = &self.ploxions_erreur {
                    c.label(RichText::new(format!("◇ {e}")).small().color(ORANGE));
                }
                c.label(RichText::new(format!("natif {VERSION}")).small().color(pale(0.35)));
                // (11.12, RS-7 « ici le changelog, avec les dernières nouvelles commandes ; on scroll et on clique pour la lancer ; selon
                // la commande, ça ouvre son ploxion ») : le catalogue du labo (/px/commandes-xb.json), les plus récentes d'abord
                c.add_space(4.0);
                c.label(RichText::new("⌥ les dernières commandes").small().color(pale(0.7)));
                let cmds = commandes_xb(self.labo.base());
                egui::ScrollArea::vertical().id_salt("cadre-commandes").auto_shrink([false, false]).show(&mut c, |ui| {
                    for (cmd, desc) in cmds.iter().rev() {
                        let r = ui.add(egui::Label::new(RichText::new(cmd).monospace().small().color(OR)).sense(Sense::click())).on_hover_text(desc);
                        if r.clicked() { lancer_commande(ui.ctx(), cmd); }
                        ui.label(RichText::new(desc).small().color(pale(0.45)));
                    }
                });
            }

            // ── les ploxions (en haut à droite) : la recherche et la liste
            if let Some(r) = pan("ploxions") {
                let mut c = ui.new_child(UiBuilder::new().max_rect(r).id_salt("cadre-ploxions").layout(Layout::top_down(Align::Min)));
                c.set_clip_rect(r.expand(2.0));
                c.add(egui::TextEdit::singleline(&mut self.recherche).id(Id::new(CHAMP_RECHERCHE)).hint_text("/ chercher").desired_width(f32::INFINITY));
                let etat = match (&self.ploxions_erreur, self.ploxions.is_empty()) {
                    (Some(_), _) => "◇ …".to_string(),
                    (None, true) => "◇ …".to_string(),
                    _ => format!("{} / {}", self.trouves.len(), self.ploxions.len()),
                };
                c.label(RichText::new(etat).small().color(pale(0.45)));
                let h = 22.0;
                let mut sa = egui::ScrollArea::vertical().auto_shrink(false).id_salt("cadre-plx");
                if std::mem::take(&mut x.plx_montrer) {
                    let vue = c.available_height();
                    // la ligne choisie au milieu, le défilement en lignes entières (aucune ligne coupée en haut)
                    let avant = (vue / h / 2.0).floor();
                    sa = sa.vertical_scroll_offset(((x.plx as f32 - avant).max(0.0) * h).floor());
                }
                let (ploxions, trouves, glyphes) = (&self.ploxions, &self.trouves, &mut self.glyphes);
                let sortie = sa.show_rows(&mut c, h, trouves.len(), |ui, rangees| {
                    for i in rangees {
                        let Some(pl) = trouves.get(i).and_then(|j| ploxions.get(*j)) else { continue };
                        let (rr, hit) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                        let t = match glyphe_de(glyphes, ui.ctx(), pl) {
                            Some(g) => format!("{g}  {}", pl.nom),
                            None => format!("◇  {}", pl.nom),
                        };
                        let gal = galet(ui, t, rr.width() - 8.0, TextStyle::Body);
                        ui.painter().galley(pos2(rr.min.x + 4.0, rr.center().y - gal.size().y / 2.0), gal, pale(0.8));
                        let sel = i == x.plx;
                        if (sel && x.focus == Zone::Droite) || hit.hovered() {
                            marque(ui.painter(), rr.shrink(1.0), sel && x.dedans);
                        }
                        if hit.clicked() {
                            plx_clic = Some(i);
                        }
                    }
                });
                if !trouves.is_empty() && x.focus == Zone::Droite {
                    let reste = sortie.content_size.y - sortie.inner_rect.height();
                    curseur = Some(if reste > 1.0 { (sortie.state.offset.y / reste).clamp(0.0, 1.0) } else { 0.0 });
                }
            }

            let choisi = self.trouves.get(x.plx).and_then(|i| self.ploxions.get(*i)).cloned();
            // ── le sablier : le temps de coord (son dernier numéro)
            if let Some(q) = plan.panneau("sablier") {
                let r = rect(&q.rect);
                if self.coord_max > 0 {
                    p.text(pos2(r.center().x, r.max.y + 1.0), Align2::CENTER_TOP, format!("#{}", self.coord_max), egui::FontId::monospace(10.0), pale(0.5));
                }
            }
            // ── le ploxion : le choix en cours, son glyphe au milieu des losanges
            if let (Some(r), Some(pl)) = (pan("ploxion"), &choisi) {
                let g = glyphe_de(&mut self.glyphes, ctx, pl).unwrap_or_else(|| "◇".to_string());
                p.text(r.center(), Align2::CENTER_CENTER, g, egui::FontId::proportional((r.height() * 0.7).clamp(11.0, 22.0)), pale(0.95));
            }
            // ── la fiche du choix (en bas à droite) : son nom, son id, sa description ; un clic l'ouvre au centre
            // (11.12, RS-7 « faut l'intégrer dans le xer ») : les caméras de xb mains vivent dans ce panneau ; un choix y garde le haut
            let mut fiche_r = pan("fiche");
            if let Some(r) = fiche_r {
                let bas = if choisi.is_some() { Rect::from_min_max(pos2(r.min.x, r.min.y + r.height() * 0.42), r.max) } else { r };
                if ploxions_natifs::mains::cameras_dans(ui, bas) && choisi.is_some() { fiche_r = Some(Rect::from_min_max(r.min, pos2(r.max.x, bas.min.y - 4.0))); }
            }
            // (11.12, RS-7 « le ploxion musique est cool, mais quand ça tourne je veux pouvoir voir ici, avec des animations ») : sans
            // caméras, le son en cours vit dans la fiche : le lapin de Douady qui respire au son, le titre, le temps ; un clic : pause
            if let (Some(r), Some((titre, pos, duree, pause))) = (fiche_r, crate::medias::en_cours()) {
                if !ploxions_natifs::mains::dans_le_cadre() {
                    let bas = if choisi.is_some() { Rect::from_min_max(pos2(r.min.x, r.min.y + r.height() * 0.42), r.max) } else { r };
                    let e = if pause { 0.0 } else { ploxions_natifs::fractale::energie() };
                    let t = ui.input(|i| i.time) as f32;
                    let img = Rect::from_min_max(bas.min, pos2(bas.max.x, bas.max.y - 30.0));
                    let vue = ploxions_natifs::fractale::lapin_anime(t, e);
                    ploxions_natifs::fractale::dessiner(ui, img, "cadre", &vue, 0.75, false);
                    p.text(pos2(bas.center().x, bas.max.y - 22.0), Align2::CENTER_CENTER, format!("{}{}", if pause { "▮▮ " } else { "♫ " }, titre.chars().take(38).collect::<String>()), egui::FontId::proportional(11.0), pale(0.85));
                    let (y, x0, x1) = (bas.max.y - 8.0, bas.min.x + 10.0, bas.max.x - 10.0);
                    p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.0, pale(0.25)));
                    if duree > 0.0 { p.line_segment([pos2(x0, y), pos2(x0 + (x1 - x0) * (pos / duree).clamp(0.0, 1.0), y)], Stroke::new(1.5, pale(0.8))); }
                    if ui.interact(bas, Id::new("cadre-fiche-son"), Sense::click()).clicked() { crate::medias::pause_play(); }
                    if !pause { ui.ctx().request_repaint_after(std::time::Duration::from_millis(50)); }
                    if choisi.is_some() { fiche_r = Some(Rect::from_min_max(r.min, pos2(r.max.x, bas.min.y - 4.0))); } else { fiche_r = None; }
                }
            }
            if let (Some(r), Some(pl)) = (fiche_r, &choisi) {
                let mut c = ui.new_child(UiBuilder::new().max_rect(r).id_salt("cadre-fiche").layout(Layout::top_down(Align::Min)));
                c.set_clip_rect(r);
                c.add(egui::Label::new(RichText::new(&pl.nom).strong()).truncate());
                c.label(RichText::new(&pl.id).monospace().small().color(pale(0.45)));
                if !pl.desc.is_empty() {
                    c.add(egui::Label::new(RichText::new(&pl.desc).small().color(pale(0.7))).wrap());
                }
                if ui.interact(r, Id::new("cadre-fiche-clic"), Sense::click()).clicked() {
                    plx_clic = Some(x.plx);
                }
            }

            // ── le lecteur (une planche du trikion) : la touche choisie, ce qu'elle a fait, dans son bandeau en trapèze
            let mut vus: Vec<&str> = Vec::new();
            for q in &plan.panneaux {
                let Some((nom, _)) = q.nom.rsplit_once('.') else { continue };
                if touche_dite(&q.nom).is_empty() || vus.contains(&nom) {
                    continue;
                }
                vus.push(nom);
                let Some(l) = plan.panneau(nom) else { continue };
                let sel = if x.dedans && x.focus == l.zone { x.touche(x.focus).filter(|t| t.starts_with(&format!("{nom}."))) } else { None };
                let t = match (&x.lecteur, sel) {
                    (Some((n, t)), _) if n == nom => t.clone(),
                    (_, Some(s)) => touche_dite(&s).to_string(),
                    _ => continue,
                };
                let r = rect(&l.rect);
                let haut = Rect::from_min_max(pos2(r.min.x + r.width() * 0.14, r.min.y), pos2(r.max.x - r.width() * 0.14, r.min.y + r.height() * 0.46));
                p.text(haut.center(), Align2::CENTER_CENTER, t, egui::FontId::proportional((haut.height() * 0.42).clamp(10.0, 18.0)), pale(0.95));
            }

            // ── le centre : la fiche, coord, le rice ; rien : le X (dessiné par le cadre)
            if let Some(r) = pan("centre") {
                if let Some(f) = self.fiche.as_mut() {
                    // (07.12, RS-7 : « ça prend pas toute la place de la frame ») : un ploxion natif prend tout le centre, sans QR
                    let natif = super::ploxion_natif(f.id.as_deref());
                    let largeur = if natif { (r.width() - 24.0).max(200.0) } else { r.width().min(440.0) };
                    let rr = Rect::from_center_size(r.center(), vec2(largeur, r.height())).shrink2(vec2(0.0, 8.0));
                    let qr = if natif { None } else { fiche_qr(ctx, f, rr.height() - 230.0, largeur) };
                    let mut c = ui.new_child(UiBuilder::new().max_rect(rr).id_salt("cadre-centre-fiche").layout(Layout::top_down(Align::Min)));
                    c.set_clip_rect(r);
                    c.set_width(largeur);
                    issue = fiche_corps(&mut c, f, qr);
                } else if x.ouvert == Ouvert::Coord {
                    let h_ecrire = if !self.labo.jetons.peut_ecrire() { 24.0 } else if self.pieces.is_empty() { 52.0 } else { 84.0 };
                    let haut = Rect::from_min_max(r.min, pos2(r.max.x, r.max.y - h_ecrire - 6.0));
                    let bas = Rect::from_min_max(pos2(r.min.x, r.max.y - h_ecrire), r.max);
                    p.line_segment([pos2(r.min.x, bas.min.y - 3.5), pos2(r.max.x, bas.min.y - 3.5)], Stroke::new(1.0_f32, pale(0.25)));
                    let mut c = ui.new_child(UiBuilder::new().max_rect(haut).id_salt("cadre-coord").layout(Layout::top_down(Align::Min)));
                    c.set_clip_rect(haut);
                    let d = std::mem::take(&mut x.defile);
                    if let Some(f) = self.coord_dans(&mut c, &mut actions, d) {
                        curseur = Some(f);
                    }
                    let mut e = ui.new_child(UiBuilder::new().max_rect(bas).id_salt("cadre-ecrire").layout(Layout::top_down(Align::Min)));
                    e.set_clip_rect(bas);
                    envoyer = self.ecrire_dans(&mut e);
                } else if x.ouvert == Ouvert::Rice {
                    let mut c = ui.new_child(UiBuilder::new().max_rect(r).id_salt("cadre-rice").layout(Layout::top_down(Align::Min)));
                    c.set_clip_rect(r);
                    if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.rice_dans(&mut c, &mut x))) {
                        let m = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                        c.label(RichText::new(format!("✗ le rice a planté : {m} (journal/xer-natif.log)")).color(ORANGE));
                    }
                } else {
                    // (07.12, RS-7 : « le vrai logo xeroction au milieu de l'écran ») : il recouvre le X du dessin du cadre
                    let cote = (r.width().min(r.height()) * 0.36).clamp(80.0, 420.0);
                    let zone = Rect::from_center_size(r.center(), vec2(cote * 1.12, cote * 1.12));
                    p.rect_filled(zone, 0.0, BRUN);
                    // (12.12, le portail) : le X vit sur son propre calque, « loin derrière » l'écran (crate::portail le décale selon la tête)
                    let profond = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, Id::new(crate::portail::CALQUE_PROFOND))).with_clip_rect(r);
                    crate::logo::dessiner(&profond, Rect::from_center_size(r.center(), vec2(cote * 1.05, cote)), Color32::from_rgb(122, 92, 168));
                }
            }
        });
        if fermer_erreur {
            self.erreur = None;
        }
        self.faire(ctx, actions);
        self.fiche_suite(ctx, issue);
        if envoyer {
            self.envoyer();
        }
        if let Some(k) = koin_clic {
            x.focus = Zone::Gauche;
            self.koin_ouvrir(ctx, &mut x, k);
        }
        if let Some(i) = plx_clic {
            x.plx = i;
            x.focus = Zone::Droite;
            x.dedans = true;
            self.geste(ctx, &mut x, Geste::Ouvre);
        }
        if let Some(k) = haut_clic {
            x.focus = Zone::Haut;
            x.dedans = true;
            x.haut_sel = k;
            self.geste(ctx, &mut x, Geste::Ouvre);
        }
        if curseur != x.curseur {
            x.curseur = curseur;
            ctx.request_repaint();
        }
        self.grand_ui(ctx);
        // le focus d'egui ne reste que dans les deux champs (un bouton cliqué ne garde pas le clavier : WASD reste au cadre)
        // (07.12) tout champ de texte garde le clavier (pourriture-4, le cube, le xerminal, les fournisseurs…) ; un bouton, non.
        // Le test du champ se fait HORS de memory_mut : il relit l'état d'egui, et le relire dans le verrou fige la fenêtre.
        if let Some(f) = ctx.memory(|m| m.focused()) {
            if f != Id::new(CHAMP_COORD) && f != Id::new(CHAMP_RECHERCHE) && !super::est_un_champ(ctx, f) {
                ctx.memory_mut(|m| m.surrender_focus(f));
            }
        }
        self.saisie_avant = champ_actif(ctx);
        if let Some((_, q)) = &self.info {
            if q.elapsed() > INFO_DUREE {
                self.info = None;
            } else {
                ctx.request_repaint_after(INFO_DUREE.saturating_sub(q.elapsed()) + Duration::from_millis(50));
            }
        }
        ctx.request_repaint_after(Duration::from_secs(secondes_avant_minuit(maintenant()) + 1));
        x
    }

    /// L'état de coord en quelques mots et sa couleur (le bandeau du haut et le journal).
    fn etat_coord(&self) -> (String, Color32) {
        if self.labo.jetons.lire.is_none() {
            ("coord : xb coord jeton".to_string(), GRIS)
        } else if let Some(e) = &self.coord_erreur {
            ("coord".to_string(), if e.code == 429 || e.code == 0 { ORANGE } else { ROUGE })
        } else if self.coord_lu {
            (format!("coord #{}", self.coord_max), VERT)
        } else {
            ("coord …".to_string(), GRIS)
        }
    }

    /// ◬ le rice, au centre : d'où vient le cadre, sa notation, ce qui ne se lit pas, et de quoi poser le fichier.
    fn rice_dans(&mut self, ui: &mut egui::Ui, x: &mut Xer2) {
        ui.label(RichText::new("◬ rice").heading());
        let ou = x.chemin.as_ref().map(|c| c.display().to_string()).unwrap_or_else(|| "(pas de dossier xerboxion)".into());
        let d = match (&x.livre, x.du_fichier) {
            (Some(n), _) => format!("{n} (livré) · {ou} n'est pas lu"),
            (None, true) => ou.clone(),
            (None, false) => format!("xer-2 · {ou} n'existe pas"),
        };
        ui.label(RichText::new(d).monospace().small().color(pale(0.55)));
        if let Some(e) = &x.erreur {
            ui.label(RichText::new(e).color(ORANGE));
        }
        for n in &x.cadre.notes {
            ui.label(RichText::new(format!("· {n}")).small().color(ORANGE));
        }
        ui.add_space(6.0);
        let mut poser = false;
        ui.horizontal(|ui| {
            if !x.du_fichier && x.chemin.is_some() && ui.button("▣ poser xer.glyphes").on_hover_text("écrit xer-2 dans ce fichier : c'est lui qu'on change · Entrée").clicked() {
                poser = true;
            }
            if bouton_copier(ui, "copier").clicked() {
                ui.ctx().copy_text(x.cadre.notation.clone());
            }
        });
        ui.add_space(6.0);
        // (07.12, RS-7 : « il faut juste avoir là le rice ») : le rice s'écrit ici même, avec la palette de tes glyphes ; ✓ poser
        // l'enregistre et le cadre se relit tout seul
        match ploxions_natifs::trouver("rice") {
            Some(p) => {
                // pas encore de xer.glyphes : l'éditeur part du xer qu'on voit (sa notation), pas d'une page vide
                if !x.du_fichier {
                    let (kt, kl) = (egui::Id::new(("ploxion", "rice", "texte")), egui::Id::new(("ploxion", "rice", "lu")));
                    if !ui.data_mut(|d| d.get_temp::<bool>(kl).unwrap_or(false)) {
                        let n = x.cadre.notation.clone();
                        ui.data_mut(|d| {
                            d.insert_temp(kt, n);
                            d.insert_temp(kl, true);
                        });
                    }
                }
                (p.ui)(ui)
            }
            None => {
                egui::ScrollArea::vertical().auto_shrink(false).id_salt("cadre-rice-texte").show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&x.cadre.notation).monospace().color(pale(0.9))).wrap());
                });
            }
        }
        if poser {
            self.poser_rice(x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touche(k: Key, physique: Option<Key>) -> Event {
        Event::Key { key: k, physical_key: physique, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    fn gestes(evs: Vec<Event>) -> (Vec<Geste>, usize) {
        let ctx = egui::Context::default();
        let mut g = Vec::new();
        let mut reste = 0;
        let _ = ctx.run(egui::RawInput { events: evs, ..Default::default() }, |ctx| {
            g = lire_gestes(ctx);
            reste = ctx.input(|i| i.events.len());
        });
        (g, reste)
    }

    #[test]
    fn wasd_et_les_fleches() {
        let (g, reste) = gestes(vec![
            touche(Key::W, Some(Key::W)),
            Event::Text("w".into()),
            touche(Key::ArrowDown, None),
            touche(Key::Enter, None),
            touche(Key::Escape, None),
            touche(Key::Slash, None),
            touche(Key::Num2, Some(Key::Num2)),
        ]);
        assert_eq!(g, [Geste::Haut, Geste::Bas, Geste::Ouvre, Geste::Revient, Geste::Cherche, Geste::Koin(1)]);
        assert_eq!(reste, 0, "les touches et leur texte sont pris par le cadre");
    }

    #[test]
    fn azerty_wasd_par_la_place() {
        // AZERTY : la touche Z est à la place du W ; la touche A est à la place du Q
        let (g, _) = gestes(vec![touche(Key::Z, Some(Key::W)), touche(Key::A, Some(Key::Q)), touche(Key::Q, Some(Key::A))]);
        assert_eq!(g, [Geste::Haut, Geste::Revient, Geste::Gauche]);
    }

    #[test]
    fn une_autre_touche_reste_aux_widgets() {
        let (g, reste) = gestes(vec![touche(Key::X, Some(Key::X)), Event::Text("x".into())]);
        assert!(g.is_empty());
        assert_eq!(reste, 2);
    }

    #[test]
    fn de_panneau_en_panneau() {
        let ctx = egui::Context::default();
        let mut x = Xer2::new(None, &ctx);
        assert_eq!(x.focus, Zone::Centre);
        x.aller(Geste::Gauche);
        assert_eq!(x.focus, Zone::Gauche);
        x.aller(Geste::Droite);
        assert_eq!(x.focus, Zone::Centre, "la touche vers le centre y revient");
        x.aller(Geste::Droite);
        x.aller(Geste::Haut);
        assert_eq!(x.focus, Zone::Haut);
        x.aller(Geste::Bas);
        assert_eq!(x.focus, Zone::Centre);
        x.aller(Geste::Bas);
        assert_eq!(x.focus, Zone::Bas);
    }

    #[test]
    fn le_rice_se_relit_et_une_erreur_garde_le_cadre() {
        let ctx = egui::Context::default();
        let mut x = Xer2::new(None, &ctx);
        let avant = x.cadre.clone();
        x.relire(Some("X[p3:haut o3 o3 o3 o3 x~5:centre]".into()));
        assert!(x.du_fichier && x.erreur.is_none());
        assert_ne!(x.cadre, avant);
        let c = x.cadre.clone();
        x.relire(Some("X[k8:haut".into()));
        assert!(x.erreur.is_some());
        assert_eq!(x.cadre, c, "un rice qui ne se lit pas garde le cadre d'avant");
        x.relire(None);
        assert_eq!(x.cadre, avant);
    }
}


/// (11.12) le catalogue des commandes de xb (le labo : /px/commandes-xb.json), lu une fois en fond : (commande, ce qu'elle fait)
fn commandes_xb(base: &str) -> Vec<(String, String)> {
    static C: std::sync::OnceLock<std::sync::Mutex<Option<Vec<(String, String)>>>> = std::sync::OnceLock::new();
    let m = C.get_or_init(|| {
        let url = format!("{}/px/commandes-xb.json", base.trim_end_matches('/'));
        std::thread::spawn(move || {
            let v: Vec<(String, String)> = ureq::get(&url).timeout(std::time::Duration::from_secs(10)).call().ok().and_then(|r| r.into_string().ok())
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .map(|j| j["commandes"].as_array().cloned().unwrap_or_default().iter().map(|c| (c["cmd"].as_str().unwrap_or("").to_string(), c["desc"].as_str().unwrap_or("").to_string())).collect())
                .unwrap_or_default();
            if let Some(m) = C.get() { if let Ok(mut g) = m.lock() { *g = Some(v); } }
        });
        std::sync::Mutex::new(None)
    });
    m.lock().ok().and_then(|g| g.clone()).unwrap_or_default()
}

/// une commande cliquée : son ploxion s'il en a un (voix, mains, cube, rosa, xerbot…), sinon elle part dans une console ; avec des
/// <à remplir>, elle est copiée pour être complétée
fn lancer_commande(ctx: &egui::Context, cmd: &str) {
    let mots: Vec<&str> = cmd.split_whitespace().collect();
    let ploxion = match mots.get(1).copied().unwrap_or("") { "voix" => Some("voix"), "mains" => Some("mains"), "cube" => Some("cubion"), "rosa" | "xerbot" => Some("xerbots"), "arbre" => Some("arbre"), _ => None };
    if let Some(p) = ploxion { super::ouvrir_natif(ctx, p); return; }
    if cmd.contains('<') || cmd.contains('|') || cmd.contains('[') { ctx.copy_text(cmd.to_string()); return; }
    let args: Vec<&str> = mots.iter().skip(1).copied().collect();
    crate::medias::console(&args);
}
