//! Imbrication : des copies de la pièce posées sur la plaque, sans rien ajouter au dessin.
//!
//! Le dessin reste une seule pièce. Chaque copie est une place (déplacement et angle) gardée dans
//! le projet (`Grid::placed`) ; les parcours sont rejoués sur chacune, avec leurs ponts, départs et
//! dégagements. L'onglet « Imbrication » du ruban range les copies au plus serré (calcul en tâche
//! de fond, `makercraft-nest`), en rangées, ou une à une : tourner d'un angle quelconque ou d'un
//! quart de tour, déplacer, retirer. Le dessin est la première copie ; il ne bouge que si le
//! rangement le demande, d'un seul déplacement que Ctrl+Z annule.

use makercraft_assistant_ui::champs::Unite as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use eframe::egui::{self, DragValue, RichText, Ui, Vec2, vec2};
use makercraft_langue::{t, tc, tf, unites};
use makercraft_assistant_parcours::poser_ponts_conseilles;
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_dao::text::Stroke;
use makercraft_geom::Vec2 as P2;
use makercraft_cam::gcode::num;
use makercraft_mkc::{Externe, Grid, Placed, Toolpath};
use makercraft_nest::{MAX_PIECES, Options, Part, Plan, Progress, Turn, in_rows, nest};

use super::externes;
use super::fenetres::Ouverte;
use super::texte::apercu;
use super::toolpaths::{self, Place};
use super::outillage;
use super::{Cnc, Request};
use crate::aide;
use crate::icons::Icon;
use crate::theme::Palette;
use crate::widgets::{self, Kind};

struct Calcul {
    progres: Arc<Progress>,
    debut: Instant,
    tache: JoinHandle<Result<Plan, String>>,
}

/// Pièce, réglages et rangées imposées d'un calcul.
type Demande = (Vec<Part>, Options, Option<u32>);

/// Projet `.mkc` à poser sur la plaque (t401).
pub(super) struct Fichier {
    pub chemin: PathBuf,
    nom: String,
    contour: Vec<P2>,
    pub quantite: u32,
    outil: f64,
    /// Pourquoi il ne peut pas être rangé.
    souci: Option<String>,
}

impl Fichier {
    fn new(chemin: PathBuf, quantite: u32, lus: &mut externes::Fichiers) -> Self {
        let nom = chemin.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (contour, outil, souci) = match lus.lire(&chemin) {
            Ok(s) => {
                let (c, o) = s.encombrement();
                let souci = (c.len() < 3).then(|| t!("aucun parcours sur un contour fermé").to_owned());
                (c, o, souci)
            }
            Err(e) => (Vec::new(), 0.0, Some(e)),
        };
        Self { chemin, nom, contour, quantite, outil, souci }
    }
}

/// Fenêtre « Imbriquer » : combien de pièces, comment les ranger, puis le calcul.
pub(super) struct Imbrication {
    /// Silhouette de la pièce dans le repère du dessin.
    contour: Vec<P2>,
    /// Nombre de pièces sur la plaque, dessin compris.
    pub quantite: u32,
    /// Brut dans le dessin : xmin, ymin, xmax, ymax.
    brut: [f64; 4],
    /// Place demandée par l'outil du contour extérieur.
    outil: f64,
    ecart: f64,
    bord: f64,
    rotations: Turn,
    duree: u32,
    /// Rangées imposées : pièces rangées en cases, sans rotation ni recherche au plus serré.
    pub rangees: Option<u32>,
    /// Pièces d'autres projets, à la place des copies du dessin.
    pub fichiers: Option<Vec<Fichier>>,
    calcul: Option<Calcul>,
    /// Résultat, avec les réglages qui l'ont donné.
    resultat: Option<(Demande, Result<Plan, String>)>,
}

impl Drop for Imbrication {
    fn drop(&mut self) {
        // fenêtre fermée pendant un calcul : la tâche s'arrête d'elle-même
        if let Some(c) = &self.calcul {
            c.progres.stop();
        }
    }
}

impl Imbrication {
    pub(super) fn new(contour: Vec<P2>, brut: [f64; 4], outil: f64, copies: u32) -> Self {
        let ecart = if outil > 0.0 { outil } else { 3.175 };
        Self { contour, quantite: copies.clamp(2, MAX_PIECES), brut, outil, ecart, bord: ecart, rotations: Turn::None, duree: 10, rangees: None, fichiers: None, calcul: None, resultat: None }
    }

    /// Rangement des pièces d'autres projets.
    pub(super) fn de_fichiers(v: Vec<Fichier>, brut: [f64; 4]) -> Self {
        let mut i = Self::new(Vec::new(), brut, 0.0, 2);
        i.fichiers = Some(Vec::new());
        i.ajouter(v);
        i
    }

    fn ajouter(&mut self, v: Vec<Fichier>) {
        let Some(f) = &mut self.fichiers else { return };
        for x in v {
            match f.iter_mut().find(|y| y.chemin == x.chemin) {
                Some(y) => y.quantite += 1,
                None => f.push(x),
            }
        }
        let outil = f.iter().map(|x| x.outil).fold(0.0, f64::max);
        if outil > self.outil + 1e-9 {
            // la plus grosse fraise fixe l'écart
            (self.ecart, self.bord) = (self.ecart.max(outil), self.bord.max(outil));
        }
        self.outil = outil;
    }

    fn demande(&self) -> (Vec<Part>, Options) {
        let parts = match &self.fichiers {
            Some(f) => f.iter().map(|x| Part { outline: x.contour.clone(), quantity: x.quantite }).collect(),
            None => vec![Part { outline: self.contour.clone(), quantity: self.quantite }],
        };
        let b = self.brut;
        let o = Options { sheet: [b[2] - b[0], b[3] - b[1]], gap: self.ecart, margin: self.bord, turn: self.rotations, time: Duration::from_secs(u64::from(self.duree)) };
        (parts, o)
    }

    pub(super) fn lancer(&mut self) {
        let (parts, o) = self.demande();
        if let Some(n) = self.rangees {
            // rangement direct, sans tâche de fond
            let r = in_rows(&parts, &o, n);
            self.resultat = Some(((parts, o, Some(n)), r));
            return;
        }
        let progres = Arc::new(Progress::default());
        let (p, v) = (progres.clone(), parts.clone());
        self.resultat = Some(((parts, o, None), Err(String::new())));
        self.calcul = Some(Calcul { progres, debut: Instant::now(), tache: std::thread::spawn(move || nest(&v, &o, &p)) });
    }

    /// Relève un calcul fini ; un plantage du moteur devient un message.
    pub(super) fn relever(&mut self) {
        if self.calcul.as_ref().is_none_or(|c| !c.tache.is_finished()) {
            return;
        }
        let Some(c) = self.calcul.take() else { return };
        let r = c.tache.join().unwrap_or_else(|_| Err(t!("le moteur d'imbrication s'est arrêté sur une erreur interne").to_owned()));
        if let Some(v) = &mut self.resultat {
            v.1 = r;
        }
    }

    pub(super) fn en_calcul(&self) -> bool {
        self.calcul.is_some()
    }

    /// Rangement qui vaut pour les réglages affichés.
    fn plan(&self) -> Option<&Result<Plan, String>> {
        if self.calcul.is_some() {
            return None;
        }
        let (parts, o) = self.demande();
        // la durée du calcul ne change pas la validité d'un rangement
        self.resultat.as_ref().filter(|((p, q, n), _)| *p == parts && Options { time: o.time, ..*q } == o && *n == self.rangees).map(|r| &r.1)
    }

    /// Place de chaque pièce rangée, dans le repère du dessin.
    fn places(&self, plan: &Plan) -> Vec<Place> {
        let coin = P2::new(self.brut[0], self.brut[1]);
        plan.placements.iter().map(|p| Place { shift: p.shift + coin, angle: p.angle }).collect()
    }

    fn traces(&self, plan: Option<&Plan>) -> Vec<Stroke> {
        let ferme = |points| Stroke { points, closed: true };
        match plan {
            Some(p) => {
                let contour = |k: usize| self.fichiers.as_ref().map_or(&self.contour[..], |f| f.get(k).map_or(&[][..], |x| &x.contour));
                self.places(p).iter().zip(&p.placements).map(|(q, l)| ferme(contour(l.part).iter().map(|v| q.apply(*v)).collect())).collect()
            }
            None if self.fichiers.is_some() => Vec::new(),
            None => vec![ferme(self.contour.clone())],
        }
    }
}

impl Assistant for Imbrication {
    fn titre(&self) -> String {
        if self.fichiers.is_some() { t!("Imbriquer des fichiers .mkc") } else { t!("Imbriquer les copies") }.to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("imbrication", t!("Copies"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        if self.fichiers.is_some() {
            t!("Range sur cette plaque des pièces dessinées dans d'autres projets. Rien n'est recopié : chaque fichier est relu, une modification s'y retrouve ici.").to_owned()
        } else {
            t!("Range des copies de la pièce sur la plaque. Le dessin n'est pas recopié : les parcours sont rejoués sur chaque copie.").to_owned()
        }
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        self.relever();
        let actif = !self.en_calcul();
        ui.add_enabled_ui(actif, |ui| {
            if self.fichiers.is_some() {
                self.liste_fichiers(ui, st);
            } else {
                champs::ligne(ui, st, t!("Pièces sur la plaque"), |ui| champs::entier(ui, &mut self.quantite, 2, MAX_PIECES, t!("dessin compris")));
            }
            champs::ligne(ui, st, t!("Rangement"), |ui| {
                let mut rangs = self.rangees.is_some();
                ui.selectable_value(&mut rangs, false, t!("au plus serré"));
                ui.selectable_value(&mut rangs, true, t!("en rangées imposées"));
                if rangs != self.rangees.is_some() {
                    self.rangees = rangs.then_some(2);
                }
                if let Some(n) = &mut self.rangees {
                    champs::entier(ui, n, 1, MAX_PIECES, t!("rangée(s)"));
                }
            });
            if self.rangees.is_none() {
                champs::ligne(ui, st, t!("Rotations"), |ui| {
                    for (t, n) in [(Turn::None, t!("aucune")), (Turn::Half, t!("demi-tour")), (Turn::Quarter, t!("quarts de tour")), (Turn::Free, t!("libres"))] {
                        ui.selectable_value(&mut self.rotations, t, n);
                    }
                });
            }
            champs::ligne(ui, st, t!("Écart entre pièces"), |ui| champs::nombre(ui, &mut self.ecart, 0.0, 200.0, "mm"));
            champs::ligne(ui, st, t!("Marge au bord"), |ui| champs::nombre(ui, &mut self.bord, 0.0, 200.0, "mm"));
            if self.rangees.is_none() {
                champs::ligne(ui, st, t!("Durée du calcul"), |ui| champs::entier(ui, &mut self.duree, 2, 600, "s"));
            } else {
                champs::note(ui, st, t!("Pièces gardées dans leur sens, une par case, de gauche à droite puis vers le fond."));
            }
        });
        if self.ecart < self.outil - 1e-6 || self.bord < self.outil - 1e-6 {
            champs::alerte(ui, st, &tf!("La fraise du contour extérieur demande {:.2} mm : en dessous, elle entame la pièce voisine ou sort de la plaque.", self.outil));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if let Some(c) = &self.calcul {
                if champs::bouton(ui, st, t!("Arrêter"), false, true).clicked() {
                    c.progres.stop();
                }
                ui.spinner();
                ui.label(format!("{} s", c.debut.elapsed().as_secs()));
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            } else if champs::bouton(ui, st, t!("Calculer"), true, self.souci().is_none()).clicked() {
                self.lancer();
            }
        });
        let en_cours = self.calcul.as_ref().and_then(|c| c.progres.best());
        let fini = self.plan().cloned();
        let plan = en_cours.as_ref().or(match &fini {
            Some(Ok(p)) => Some(p),
            _ => None,
        });
        match (&fini, plan) {
            (Some(Err(e)), _) => champs::alerte(ui, st, &tf!("Pas de rangement : {e}")),
            (_, Some(p)) if p.fits => champs::note(ui, st, &tf!("{} pièce(s) sur {:.0} mm de plaque, {:.0} % de cette longueur occupés.", p.placements.len(), p.length, p.density * 100.0)),
            (_, Some(p)) => champs::alerte(ui, st, &tf!("Ne tient pas : il faudrait {:.0} mm de longueur, la plaque en fait {}.", p.length, unites::pres(self.brut[2] - self.brut[0], 0))),
            _ => {}
        }
        let [x0, y0, x1, y1] = self.brut;
        let plaque = Stroke { points: vec![P2::new(x0, y0), P2::new(x1, y0), P2::new(x1, y1), P2::new(x0, y1)], closed: true };
        apercu(ui, st, 230.0, &self.traces(plan), Some(&plaque));
        if self.fichiers.is_some() {
            champs::note(ui, st, t!("Les parcours, les ponts et les profondeurs viennent de chaque fichier ; la machine, le brut et les brides sont ceux de cette plaque."));
            return;
        }
        champs::note(ui, st, t!("Ensuite, dans l'onglet Imbrication, une copie se choisit d'un clic sur sa poignée : la tourner, la déplacer ou la retirer."));
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        if self.en_calcul() {
            return Some(t!("Calcul en cours").to_owned());
        }
        if let Some(s) = self.souci() {
            return Some(s);
        }
        match self.plan() {
            None => Some(t!("Lancer le calcul").to_owned()),
            Some(Err(e)) => Some(e.clone()),
            Some(Ok(p)) if !p.fits => Some(t!("Les pièces ne tiennent pas sur la plaque").to_owned()),
            Some(Ok(_)) => None,
        }
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: t!("« Aucune » rotation garde le sens des gravures et du fil du bois. Un calcul plus long range souvent mieux.").to_owned(), page: Some(aide::url("cnc.imbrication")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Placer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.relever();
        self.bloque("").map_or(Ok(()), Err)
    }

    fn taille(&self) -> Vec2 {
        vec2(720.0, 720.0)
    }
}

impl Imbrication {
    /// Ce qui empêche de lancer le rangement des fichiers.
    fn souci(&self) -> Option<String> {
        let f = self.fichiers.as_ref()?;
        if f.is_empty() {
            return Some(t!("Ajouter au moins un fichier").to_owned());
        }
        if f.iter().map(|x| x.quantite).sum::<u32>() > MAX_PIECES {
            return Some(tf!("Pas plus de {MAX_PIECES} pièces sur une plaque"));
        }
        f.iter().find_map(|x| x.souci.as_ref().map(|s| format!("{} : {s}", x.nom)))
    }

    /// Liste des projets : nom, nombre d'exemplaires, retrait.
    fn liste_fichiers(&mut self, ui: &mut Ui, st: &Style) {
        let mut retirer = None;
        for (i, x) in self.fichiers.iter_mut().flatten().enumerate() {
            champs::ligne(ui, st, &x.nom, |ui| {
                champs::entier(ui, &mut x.quantite, 1, MAX_PIECES, t!("exemplaire(s)"));
                if champs::bouton(ui, st, t!("Retirer"), false, true).clicked() {
                    retirer = Some(i);
                }
            });
            if let Some(s) = &x.souci {
                champs::alerte(ui, st, s);
            }
        }
        if let (Some(i), Some(f)) = (retirer, &mut self.fichiers) {
            f.remove(i);
        }
        if champs::bouton(ui, st, t!("Ajouter des fichiers..."), false, true).clicked()
            && let Some(v) = rfd::FileDialog::new().set_title(t!("Projets à poser sur la plaque")).add_filter(t!("Projet MakerCraft"), &["mkc"]).pick_files()
        {
            let mut lus = externes::Fichiers::default();
            self.ajouter(v.into_iter().map(|p| Fichier::new(p, 1, &mut lus)).collect());
        }
        ui.add_space(4.0);
    }
}

impl Cnc {
    /// Fenêtre des pièces d'autres projets, avec celles déjà posées.
    pub(super) fn ouvrir_fichiers(&mut self, req: &mut Vec<Request>) {
        if self.project.toolpaths.iter().any(|t| t.enabled) {
            req.push(Request::Status(t!("Cette plaque a ses propres parcours : ouvrir un nouveau projet pour y ranger des fichiers .mkc").into()));
            return;
        }
        let deja = self.project.grid.externes.clone();
        let v = deja.iter().map(|e| Fichier::new(externes::chemin(e, self.path.as_deref()), u32::try_from(e.places.len()).unwrap_or(1).max(1), &mut self.fichiers)).collect();
        let i = Imbrication::de_fichiers(v, self.stock_rect());
        self.ouvrir(Ouverte::Imbrication(Box::new(i)), "cnc-imbrication");
    }

    /// Pose les pièces rangées : le projet garde le chemin des fichiers et la place de chaque pièce.
    pub(super) fn poser_fichiers(&mut self, i: &Imbrication, req: &mut Vec<Request>) {
        let (Some(Ok(plan)), Some(f)) = (i.plan(), &i.fichiers) else { return };
        if !plan.fits || plan.placements.is_empty() {
            return;
        }
        self.retenir("imbrication");
        let mut externes: Vec<Externe> = f.iter().map(|x| Externe { fichier: x.chemin.to_string_lossy().into_owned(), places: Vec::new() }).collect();
        for (q, l) in i.places(plan).iter().zip(&plan.placements) {
            if let Some(e) = externes.get_mut(l.part) {
                e.places.push(Placed { x: q.shift.x, y: q.shift.y, angle: normal(q.angle) });
            }
        }
        externes.retain(|e| !e.places.is_empty());
        let msg = tf!("{} pièce(s) de {} fichier(s) posées sur la plaque", plan.placements.len(), externes.len());
        self.project.grid = Grid { externes, ..Grid::default() };
        self.copie = None;
        req.push(Request::Status(msg));
    }

    /// Carte des pièces d'autres projets : place, angle, retrait.
    fn carte_fichiers(&mut self, ui: &mut Ui, pal: &Palette) {
        if self.project.grid.externes.is_empty() {
            return;
        }
        let mut lus = std::mem::take(&mut self.fichiers);
        let mut grille = self.project.grid.clone();
        let mut retirer = None;
        super::onglets::carte(ui, pal, t!("Fichiers"), t!("Pièces d'autres fichiers"), |ui| {
            let mut n = 0;
            for (i, e) in grille.externes.iter_mut().enumerate() {
                let chemin = externes::chemin(e, self.path.as_deref());
                let centre = match lus.lire(&chemin) {
                    Ok(s) => {
                        let c = s.encombrement().0;
                        let (mut a, mut b) = (P2::new(f64::MAX, f64::MAX), P2::new(f64::MIN, f64::MIN));
                        for p in &c {
                            (a, b) = (P2::new(a.x.min(p.x), a.y.min(p.y)), P2::new(b.x.max(p.x), b.y.max(p.y)));
                        }
                        if c.is_empty() { P2::ZERO } else { P2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0) }
                    }
                    Err(s) => {
                        widgets::status_line(ui, pal, Icon::Warn, pal.bad, &tf!("{} : {s}", externes::nom(e)));
                        P2::ZERO
                    }
                };
                ui.label(RichText::new(externes::nom(e)).strong()).on_hover_text(chemin.display().to_string());
                for (k, q) in e.places.iter_mut().enumerate() {
                    n += 1;
                    let couleur = crate::theme::couleur_copie(n, pal.dark);
                    // la colonne est étroite : X et Y, puis l'angle dessous
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.spacing_mut().button_padding.x = 6.0;
                        ui.label(RichText::new(format!("{n}")).strong().color(couleur));
                        let [mut x, mut y] = q.apply([centre.x, centre.y]);
                        let mut a = q.angle;
                        let champ = |ui: &mut Ui, v: &mut f64, unite: &str| ui.add(DragValue::new(v).custom_parser(champs::lire_nombre).speed(0.5).max_decimals(2).unite(unite)).changed();
                        ui.label("X");
                        let mut bouge = champ(ui, &mut x, " mm");
                        ui.label("Y");
                        bouge |= champ(ui, &mut y, " mm");
                        ui.end_row();
                        ui.label(t!("Angle"));
                        if champ(ui, &mut a, "°") {
                            *q = q.turned(a - q.angle, [x, y]);
                        } else if bouge {
                            let c = q.apply([centre.x, centre.y]);
                            q.x += x - c[0];
                            q.y += y - c[1];
                        }
                        if widgets::corbeille(ui, pal, t!("Retirer cette pièce")).clicked() {
                            retirer = Some((i, k));
                        }
                    });
                }
            }
            ui.label(RichText::new(t!("Le centre de chaque pièce et son angle. Un fichier modifié ailleurs est relu tout seul.")).size(12.0).color(pal.weak));
        });
        self.fichiers = lus;
        if let Some((i, k)) = retirer {
            if let Some(e) = grille.externes.get_mut(i) {
                e.places.remove(k);
            }
            grille.externes.retain(|e| !e.places.is_empty());
        }
        if grille != self.project.grid {
            if retirer.is_some() {
                self.retenir(t!("pièce retirée"));
            } else {
                self.retenir_suivi(t!("déplacement d'une pièce"));
            }
            self.project.grid = grille;
        }
    }
}

/// Angles proposés d'un clic pour une copie.
pub(super) const ANGLES: [f64; 4] = [0.0, 90.0, 180.0, 270.0];

/// Angle ramené entre 0 et 360°.
fn normal(a: f64) -> f64 {
    let a = a.rem_euclid(360.0);
    if a > 360.0 - 1e-9 { 0.0 } else { a }
}

impl Cnc {
    /// Pièces proposées : celles de la plaque, ou une par ligne d'un texte par copie.
    fn pieces_voulues(&self) -> u32 {
        let noms = self.project.grid.series.iter().map(|s| s.rows.len().saturating_sub(s.first)).max().unwrap_or(0);
        self.project.grid.count().max(u32::try_from(noms).unwrap_or(0))
    }

    pub(super) fn ouvrir_imbrication(&mut self, req: &mut Vec<Request>) {
        let contour = toolpaths::silhouette(&self.project, &self.sketch);
        if contour.len() < 3 {
            req.push(Request::Status(t!("Imbrication : il faut d'abord un parcours sur un contour fermé").into()));
            return;
        }
        let outil = toolpaths::layout(&self.project, &self.sketch).margin;
        let i = Imbrication::new(contour, self.stock_rect(), outil, self.pieces_voulues());
        self.ouvrir(Ouverte::Imbrication(Box::new(i)), "cnc-imbrication");
    }

    /// Pose les copies rangées. Le dessin devient la pièce sans rotation la plus proche de lui :
    /// il est déplacé jusque-là (avec les points posés à la main), et les autres copies sont
    /// comptées depuis lui. Sans pièce droite dans le rangement, le dessin reste où il est.
    pub(super) fn poser_imbrication(&mut self, i: &Imbrication, req: &mut Vec<Request>) {
        let Some(Ok(plan)) = i.plan() else { return };
        if !plan.fits || plan.placements.is_empty() {
            return;
        }
        let places = i.places(plan);
        let droit = |p: &&Place| normal(p.angle) < 1e-6;
        let reference = places.iter().filter(droit).min_by(|a, b| a.shift.length().total_cmp(&b.shift.length())).copied();
        self.retenir("imbrication");
        let mut msg = tf!("{} pièce(s) rangées : le dessin n'est pas recopié, les parcours sont rejoués sur chaque copie", places.len());
        let placed: Vec<Placed> = match reference {
            Some(r) => {
                let t = r.shift;
                if t.length() > 1e-6 {
                    self.deplacer_dessin(t, req);
                    msg.push_str(&tf!(" ; dessin déplacé de {:.1} ; {:.1} mm", t.x, t.y));
                }
                let mut first = true;
                places
                    .iter()
                    .filter(|p| {
                        // la référence devient le dessin lui-même
                        let moi = first && normal(p.angle) < 1e-6 && (p.shift - t).length() < 1e-9;
                        first &= !moi;
                        !moi
                    })
                    .map(|p| {
                        let s = p.shift - p.turn(t);
                        Placed { x: s.x, y: s.y, angle: normal(p.angle) }
                    })
                    .collect()
            }
            None => {
                // toutes tournées : la première devient le dessin, les autres sont comptées depuis elle
                let r = places[0];
                let inverse = Place { angle: -r.angle, ..Place::default() };
                msg.push_str(t!(" ; aucune pièce droite : le dessin garde sa place, vérifier le brut"));
                places[1..]
                    .iter()
                    .map(|p| {
                        let s = inverse.turn(p.shift - r.shift);
                        Placed { x: s.x, y: s.y, angle: normal(p.angle - r.angle) }
                    })
                    .collect()
            }
        };
        self.project.grid = Grid { columns: 1, rows: 1, removed: Vec::new(), placed, ..self.project.grid.clone() };
        self.copie = None;
        req.push(Request::Status(msg));
    }

    /// Déplace tout le dessin, et avec lui les points posés à la main des parcours.
    fn deplacer_dessin(&mut self, t: P2, req: &mut Vec<Request>) {
        if !self.bouger_dessin(t, req) {
            return;
        }
        let k = &mut self.historique.decale;
        *k = [k[0] + t.x, k[1] + t.y];
        let d = |p: &mut [f64; 2]| {
            p[0] += t.x;
            p[1] += t.y;
        };
        for tp in &mut self.project.toolpaths {
            tp.tabs.points.iter_mut().flatten().for_each(d);
            tp.lead.starts.iter_mut().for_each(d);
            tp.relief.corners.iter_mut().for_each(|c| d(&mut c.0));
        }
    }

    /// Coin avant gauche du dessin, hors calques de repère.
    pub(super) fn coin_dessin(&self) -> Option<P2> {
        let v = self.sketch.all_contours(0.5);
        let pts = v.iter().filter(|c| !makercraft_dao::sketch::is_reference_layer(&c.layer)).flat_map(|c| &c.points);
        pts.copied().reduce(|a, b| P2::new(a.x.min(b.x), a.y.min(b.y)))
    }

    /// Déplace les objets du dessin, sans toucher aux parcours.
    pub(super) fn bouger_dessin(&mut self, t: P2, req: &mut Vec<Request>) -> bool {
        let handles: Vec<_> = self.sketch.layers().iter().filter(|l| !makercraft_dao::sketch::is_reference_layer(&l.name)).flat_map(|l| self.sketch.objects_on(&l.name)).collect();
        if let Err(e) = self.sketch.place(t!("Imbrication"), &[(handles, vec![(0.0, t)])]) {
            req.push(Request::Status(e));
            return false;
        }
        true
    }

    /// Met l'ensemble des pièces au milieu du brut, sans changer leur disposition.
    pub(super) fn recentrer_pieces(&mut self, req: &mut Vec<Request>) {
        let piece = toolpaths::silhouette(&self.project, &self.sketch);
        let places = toolpaths::layout(&self.project, &self.sketch).offsets;
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in places.iter().flat_map(|o| piece.iter().map(|p| o.apply(*p))) {
            b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
        }
        if b[0] > b[2] {
            req.push(Request::Status(t!("Aucune pièce à recentrer : ajouter un parcours").into()));
            return;
        }
        let s = self.stock_rect();
        let t = P2::new((s[0] + s[2] - b[0] - b[2]) / 2.0, (s[1] + s[3] - b[1] - b[3]) / 2.0);
        if t.length() < 1e-6 {
            req.push(Request::Status(t!("Les pièces sont déjà au milieu du brut").into()));
            return;
        }
        self.retenir(t!("recentrage des pièces"));
        self.deplacer_dessin(t, req);
        // une copie tournée suit le dessin : son écart se corrige pour qu'elle se déplace pareil
        for c in &mut self.project.grid.placed {
            let r = Placed { x: 0.0, y: 0.0, angle: c.angle }.apply([t.x, t.y]);
            c.x += t.x - r[0];
            c.y += t.y - r[1];
        }
        let deborde = if b[2] - b[0] > s[2] - s[0] + 1e-6 || b[3] - b[1] > s[3] - s[1] + 1e-6 { t!(" ; l'ensemble est plus grand que le brut") } else { "" };
        req.push(Request::Status(tf!("{} pièce(s) recentrée(s), décalage {:.2} ; {:.2} mm{deborde}", places.len(), t.x, t.y)));
    }

    /// Copies de la grille changées en copies posées, pour en tourner ou en déplacer une.
    fn figer(&mut self) {
        if !self.project.grid.placed.is_empty() || self.project.grid.count() < 2 {
            return;
        }
        let l = toolpaths::layout(&self.project, &self.sketch);
        let placed = l.offsets.iter().skip(1).map(|o| Placed { x: o.shift.x, y: o.shift.y, angle: o.angle }).collect();
        self.project.grid = Grid { columns: 1, rows: 1, removed: Vec::new(), placed, ..self.project.grid.clone() };
    }

    /// Centre de la pièce dans le dessin.
    fn centre_piece(&self) -> P2 {
        let p = toolpaths::layout(&self.project, &self.sketch).piece;
        P2::new((p[0] + p[2]) / 2.0, (p[1] + p[3]) / 2.0)
    }

    /// Centre de chaque copie sur la plaque (sans le dessin), d'après le dernier calcul.
    pub(super) fn poignees(&mut self) -> Vec<P2> {
        let l = &self.apercu().layout;
        let c = P2::new((l.piece[0] + l.piece[2]) / 2.0, (l.piece[1] + l.piece[3]) / 2.0);
        l.offsets.iter().skip(1).map(|o| o.apply(c)).collect()
    }

    fn place_de(&self, k: usize) -> Option<Place> {
        self.project.grid.placed.get(k).map(|q| Place { shift: P2::new(q.x, q.y), angle: q.angle })
    }

    /// Tourne la copie `k` de `delta` degrés autour de son centre.
    pub(super) fn tourner_copie(&mut self, k: usize, delta: f64) {
        self.figer();
        let c = self.centre_piece();
        let Some(p) = self.place_de(k) else { return };
        let centre = p.apply(c);
        self.retenir_suivi(t!("rotation d'une copie"));
        if let Some(q) = self.project.grid.placed.get_mut(k) {
            *q = q.turned(delta, [centre.x, centre.y]);
        }
    }

    /// Donne à la copie `k` l'angle `angle`, autour de son centre.
    pub(super) fn angle_copie(&mut self, k: usize, angle: f64) {
        self.figer();
        let Some(p) = self.place_de(k) else { return };
        let delta = normal(angle) - p.angle;
        if delta.abs() > 1e-9 {
            self.tourner_copie(k, delta);
        }
    }

    /// Amène le centre de la copie `k` en `centre`.
    pub(super) fn deplacer_copie(&mut self, k: usize, centre: P2) {
        self.figer();
        let c = self.centre_piece();
        let Some(p) = self.place_de(k) else { return };
        let d = centre - p.apply(c);
        self.retenir_suivi(t!("déplacement d'une copie"));
        if let Some(q) = self.project.grid.placed.get_mut(k) {
            q.x += d.x;
            q.y += d.y;
        }
    }

    pub(super) fn retirer_copie(&mut self, k: usize, req: &mut Vec<Request>) {
        self.figer();
        if k >= self.project.grid.placed.len() {
            return;
        }
        self.retenir(t!("copie retirée"));
        self.project.grid.placed.remove(k);
        self.copie = None;
        req.push(Request::Status(tf!("Copie retirée : {} pièce(s) sur la plaque (Ctrl+Z pour la remettre)", self.project.grid.count())));
    }

    /// Copie dont l'encombrement contient le point `p` (clic dans la vue).
    pub(super) fn copie_sous(&mut self, p: P2) -> Option<usize> {
        let l = self.apercu().layout.clone();
        let [x0, y0, x1, y1] = l.piece;
        l.offsets.iter().skip(1).position(|o| {
            // le point ramené dans le dessin
            let q = Place { angle: -o.angle, ..Place::default() }.turn(p - o.shift);
            q.x >= x0 && q.x <= x1 && q.y >= y0 && q.y <= y1
        })
    }
}

impl Cnc {
    /// Panneau de gauche de l'étape Imbrication : les copies, et la copie choisie.
    pub(super) fn panneau_imbrication(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        self.carte_fichiers(ui, pal);
        let n = self.project.grid.count() as usize;
        if self.copie.is_some_and(|k| k + 1 >= n) {
            self.copie = None;
        }
        let poignees = self.poignees();
        let grille = self.project.grid.placed.is_empty() && n > 1;
        super::onglets::carte(ui, pal, t!("Copies"), t!("Copies sur la plaque"), |ui| {
            if n < 2 && !self.project.grid.externes.is_empty() {
                ui.label(RichText::new(t!("La plaque porte des pièces d'autres fichiers ; elle n'a pas de copies du dessin.")).size(12.5).color(pal.weak));
                return;
            }
            if n < 2 {
                ui.label(RichText::new(t!("Une seule pièce : le dessin. « Imbriquer », « Grille » ou « Remplir la plaque » ajoutent des copies.")).size(12.5).color(pal.weak));
                return;
            }
            ui.label(RichText::new(tf!("{n} pièces : le dessin et {} copie(s). Le dessin n'est pas recopié, les parcours sont rejoués sur chaque copie.", n - 1)).size(12.5).color(pal.weak));
            if grille {
                ui.label(RichText::new(tf!("Copies en grille, {} x {}. Tourner ou déplacer une copie les rend libres.", self.project.grid.columns.max(1), self.project.grid.rows.max(1))).size(12.5).color(pal.weak));
            }
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("cnc-copies-liste").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.label(RichText::new(t!("Dessin : copie 1, fixe ici (le déplacer à l'étape Dessin)")).size(12.5).color(pal.dim));
                let series = self.project.grid.series.clone();
                for (k, c) in poignees.iter().enumerate() {
                    let angle = self.project.grid.placed.get(k).map_or(0.0, |q| q.angle);
                    let nom: Vec<String> = series.iter().filter_map(|s| s.rows.get(s.first + k + 1)).map(|l| l.join(" ")).collect();
                    let nom = if nom.is_empty() { String::new() } else { format!(" - {}", nom.join(", ")) };
                    let texte = tf!("Copie {} : {} ; {}, {:.0}°{nom}", k + 2, unites::pres(c.x, 1), unites::pres(c.y, 1), angle);
                    if ui.selectable_label(self.copie == Some(k), texte).clicked() {
                        self.copie = if self.copie == Some(k) { None } else { Some(k) };
                    }
                }
            });
        });
        if let Some(k) = self.copie
            && let Some(c) = poignees.get(k).copied()
        {
            let angle = self.project.grid.placed.get(k).map_or(0.0, |q| q.angle);
            super::onglets::carte(ui, pal, t!("Copie"), &tf!("Copie {}", k + 2), |ui| {
                let (mut x, mut y, mut a) = (c.x, c.y, angle);
                let ligne = |ui: &mut Ui, libelle: &str, v: &mut f64, suffixe: &str| {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(110.0, 20.0), egui::Label::new(RichText::new(libelle).size(13.0).color(pal.weak)));
                        ui.add(DragValue::new(v).custom_parser(makercraft_assistant_ui::champs::lire_nombre).speed(0.5).max_decimals(3).unite(suffixe)).changed()
                    })
                    .inner
                };
                if ligne(ui, t!("Centre X"), &mut x, " mm") | ligne(ui, t!("Centre Y"), &mut y, " mm") {
                    self.deplacer_copie(k, P2::new(x, y));
                }
                if ligne(ui, t!("Angle"), &mut a, "°") {
                    self.angle_copie(k, a);
                }
                ui.label(RichText::new(t!("Positions")).size(13.0).color(pal.weak));
                ui.horizontal_wrapped(|ui| {
                    for v in ANGLES {
                        if ui.selectable_label((normal(angle) - v).abs() < 1e-6, format!("{v:.0}°")).clicked() {
                            self.angle_copie(k, v);
                        }
                    }
                });
                ui.add_space(4.0);
                if widgets::button(ui, pal, Some(Icon::Trash), t!("Retirer cette copie"), Kind::Plain, true).clicked() {
                    self.retirer_copie(k, req);
                }
            });
        }
        self.carte_ponts(ui, pal, req);
        widgets::card(ui, pal, None, |ui| {
            ui.label(RichText::new(t!("Dans la vue : clic sur le point d'une copie pour la choisir, glisser ce point pour la déplacer, Suppr pour la retirer. Les angles se comptent dans le sens trigonométrique, autour du centre de la copie.")).size(12.0).color(pal.weak));
        });
        let alertes = self.apercu().job.warnings.clone();
        // le mot qui repère, dans la langue choisie, les alertes parlant des copies
        let mot = tc!("mot repris dans les alertes", "copies");
        for w in alertes.iter().filter(|w| w.to_lowercase().contains(mot)) {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, w);
        }
    }

    /// Donne aux ponts d'un parcours la taille conseillée pour la plaque, l'outil et la pièce.
    pub(super) fn conseiller_ponts(&self, tp: &mut Toolpath) {
        let piece = outillage::calques(&self.sketch).iter().filter(|c| tp.layers.contains(&c.nom)).filter_map(|c| c.longueur_max).max_by(f64::total_cmp);
        poser_ponts_conseilles(tp, &self.project.stock.material, self.project.stock.size[2], piece);
    }

    /// Ponts de toutes les découpes actives, sur le dessin et sur chaque copie.
    pub(super) fn ponts_partout(&mut self) -> Vec<P2> {
        let a = self.apercu();
        let dessin: Vec<P2> = a.paths.iter().flat_map(|p| p.tabs.iter().copied()).collect();
        let copies = a.layout.on_copies(&dessin);
        dessin.into_iter().chain(copies).collect()
    }

    /// Ponts des découpes, réglés pour toutes les pièces à la fois (t337).
    fn carte_ponts(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let decoupes: Vec<usize> = (0..self.project.toolpaths.len()).filter(|i| self.project.toolpaths[*i].enabled && self.project.toolpaths[*i].kind.is_cutout()).collect();
        if decoupes.is_empty() {
            return;
        }
        let pieces = self.project.grid.count();
        let titre = if pieces > 1 { tf!("Ponts d'attache, sur les {pieces} pièces") } else { t!("Ponts d'attache").to_owned() };
        super::onglets::carte(ui, pal, t!("Ponts"), &titre, |ui| {
            for i in decoupes {
                let avant = self.project.toolpaths[i].clone();
                let mut tp = avant.clone();
                let poses = self.apercu().paths.iter().find(|p| p.index == i).map_or(0, |p| p.tabs.len());
                ui.push_id(("ponts", i), |ui| {
                    ui.checkbox(&mut tp.tabs.enabled, RichText::new(&avant.name).size(13.0));
                    if !tp.tabs.enabled {
                        return;
                    }
                    let manuels = tp.tabs.points.is_some();
                    let ligne = |ui: &mut Ui, libelle: &str, champ: DragValue| {
                        ui.horizontal(|ui| {
                            ui.add_sized(vec2(110.0, 20.0), egui::Label::new(RichText::new(libelle).size(13.0).color(pal.weak)));
                            ui.add(champ).changed()
                        })
                        .inner
                    };
                    if manuels {
                        ui.label(RichText::new(tf!("{poses} pont(s) par pièce, placés à la main")).size(12.5).color(pal.weak));
                    } else {
                        let mut n = tp.tabs.count.unwrap_or(u32::try_from(poses).unwrap_or(4).max(1));
                        if ligne(ui, t!("Par contour"), DragValue::new(&mut n).range(1..=50).speed(0.1)) {
                            tp.tabs.count = Some(n);
                        }
                    }
                    let mm = |v, max| DragValue::new(v).custom_parser(champs::lire_nombre).range(0.1..=max).speed(0.05).max_decimals(2).unite(" mm");
                    ligne(ui, t!("Largeur"), mm(&mut tp.tabs.width, 50.0));
                    ligne(ui, t!("Hauteur"), mm(&mut tp.tabs.height, 50.0));
                    ui.horizontal(|ui| {
                        if widgets::button(ui, pal, None, t!("Taille conseillée"), Kind::Plain, true).clicked() {
                            // des ponts placés à la main gardent leur place
                            self.conseiller_ponts(&mut tp);
                            req.push(Request::Status(tf!("Ponts conseillés : {} mm de large, {} mm de haut", num(tp.tabs.width), num(tp.tabs.height))));
                        }
                        if manuels && widgets::button(ui, pal, None, t!("Replacer tout seuls"), Kind::Plain, true).clicked() {
                            tp.tabs.points = None;
                        }
                    });
                });
                if tp != avant {
                    self.retenir_suivi("ponts");
                    self.project.toolpaths[i] = tp;
                }
            }
            ui.label(RichText::new(t!("Les points orange de la vue sont les ponts. Pour en déplacer un, choisissez son parcours à l'étape Parcours : toutes les pièces suivent.")).size(12.0).color(pal.weak));
        });
    }

    /// Geste sur la poignée d'une copie, dans la vue.
    pub(super) fn geste_copie(&mut self, e: super::sketch_view::MarkEdit, req: &mut Vec<Request>) {
        use super::sketch_view::MarkEdit;
        match e {
            MarkEdit::Move(k, p) => {
                self.copie = Some(k);
                self.deplacer_copie(k, P2::new(p.x, p.y));
            }
            MarkEdit::Remove(k) => self.retirer_copie(k, req),
            MarkEdit::Click(k) => self.copie = Some(k),
            MarkEdit::Add(p, _) => self.copie = self.copie_sous(P2::new(p.x, p.y)),
        }
    }

    /// Encombrement de la copie choisie, pour la montrer dans la vue.
    pub(super) fn cadre_copie(&mut self) -> Option<Vec<P2>> {
        let k = self.copie?;
        let l = &self.apercu().layout;
        let o = l.offsets.get(k + 1)?;
        let [x0, y0, x1, y1] = l.piece;
        Some([P2::new(x0, y0), P2::new(x1, y0), P2::new(x1, y1), P2::new(x0, y1)].iter().map(|c| o.apply(*c)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_stay_between_0_and_360() {
        assert_eq!((normal(-90.0), normal(360.0), normal(450.0)), (270.0, 0.0, 90.0));
    }
}
