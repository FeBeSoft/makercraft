//! Fenêtre « Imbrication (en test) » : pièces reconnues dans le dessin, quantités, rotations et
//! écart, puis calcul en tâche de fond (`makercraft-nest`) et pose dans le dessin.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use eframe::egui::{self, Ui, Vec2, vec2};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_dao::pieces::{Move, Piece};
use makercraft_dao::text::Stroke;
use makercraft_geom::Vec2 as P2;
use makercraft_mkc::Grid;
use makercraft_nest::{MAX_PIECES, Options, Part, Plan, Progress, Turn, in_rows, nest};

use super::fenetres::Ouverte;
use super::texte::apercu;
use super::{Cnc, Request, Step, toolpaths};
use crate::aide;

struct Calcul {
    progres: Arc<Progress>,
    debut: Instant,
    tache: JoinHandle<Result<Plan, String>>,
}

/// Pièces, réglages et rangées imposées d'un calcul.
type Demande = (Vec<Part>, Options, Option<u32>);

pub(super) struct Imbrication {
    pieces: Vec<Piece>,
    pub quantites: Vec<u32>,
    /// Objets du dessin hors de toute pièce : ils ne bougent pas.
    hors: usize,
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
    pub(super) fn new(pieces: Vec<Piece>, hors: usize, brut: [f64; 4], outil: f64, copies: u32) -> Self {
        let ecart = if outil > 0.0 { outil } else { 3.175 };
        Self { quantites: vec![copies.clamp(1, MAX_PIECES); pieces.len()], pieces, hors, brut, outil, ecart, bord: ecart, rotations: Turn::Quarter, duree: 10, rangees: None, calcul: None, resultat: None }
    }

    fn demande(&self) -> (Vec<Part>, Options) {
        let parts = self.pieces.iter().zip(&self.quantites).map(|(p, q)| Part { outline: p.outline.clone(), quantity: *q }).collect();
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
        let r = c.tache.join().unwrap_or_else(|_| Err("le moteur d'imbrication s'est arrêté sur une erreur interne".to_owned()));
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

    /// Déplacements de chaque pièce, dans le repère du dessin.
    fn deplacements(&self, plan: &Plan) -> Vec<Vec<Move>> {
        let coin = P2::new(self.brut[0], self.brut[1]);
        (0..self.pieces.len()).map(|i| plan.placements.iter().filter(|p| p.part == i).map(|p| (p.angle, p.shift + coin)).collect()).collect()
    }

    fn traces(&self, plan: Option<&Plan>) -> Vec<Stroke> {
        let coin = P2::new(self.brut[0], self.brut[1]);
        let ferme = |points| Stroke { points, closed: true };
        match plan {
            Some(p) => p.placements.iter().filter_map(|q| Some(ferme(self.pieces.get(q.part)?.outline.iter().map(|v| q.apply(*v) + coin).collect()))).collect(),
            None => self.pieces.iter().map(|p| ferme(p.outline.clone())).collect(),
        }
    }

    fn liste(&mut self, ui: &mut Ui, st: &Style) {
        egui::ScrollArea::vertical().max_height(118.0).auto_shrink([false, true]).show(ui, |ui| {
            for (i, (p, q)) in self.pieces.iter().zip(&mut self.quantites).enumerate() {
                let [w, h] = p.size();
                champs::ligne(ui, st, &format!("Pièce {}", i + 1), |ui| {
                    champs::entier(ui, q, 1, MAX_PIECES, "");
                    ui.add(egui::Label::new(egui::RichText::new(format!("{w:.1} x {h:.1} mm, contour « {} »", p.layer)).size(12.5).color(st.faible)).truncate());
                });
            }
        });
    }
}

impl Assistant for Imbrication {
    fn titre(&self) -> String {
        "Imbrication (en test)".to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("imbrication", "Pièces", true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        "Range les pièces du dessin sur la plaque, avec leurs trous et leurs gravures.".to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        self.relever();
        champs::alerte(ui, st, "Fonction en test, jamais essayée sur une vraie machine : contrôlez le rangement et la simulation avant d'usiner.");
        ui.add_space(4.0);
        let actif = !self.en_calcul();
        ui.add_enabled_ui(actif, |ui| {
            self.liste(ui, st);
            champs::ligne(ui, st, "Rangement", |ui| {
                let mut rangs = self.rangees.is_some();
                ui.selectable_value(&mut rangs, false, "au plus serré");
                ui.selectable_value(&mut rangs, true, "en rangées imposées");
                if rangs != self.rangees.is_some() {
                    self.rangees = rangs.then_some(2);
                }
                if let Some(n) = &mut self.rangees {
                    champs::entier(ui, n, 1, MAX_PIECES, "rangée(s)");
                }
            });
            if self.rangees.is_none() {
                champs::ligne(ui, st, "Rotations", |ui| {
                    for (t, n) in [(Turn::None, "aucune"), (Turn::Half, "demi-tour"), (Turn::Quarter, "quarts de tour"), (Turn::Free, "libres")] {
                        ui.selectable_value(&mut self.rotations, t, n);
                    }
                });
            }
            champs::ligne(ui, st, "Écart entre pièces", |ui| champs::nombre(ui, &mut self.ecart, 0.0, 200.0, "mm"));
            champs::ligne(ui, st, "Marge au bord", |ui| champs::nombre(ui, &mut self.bord, 0.0, 200.0, "mm"));
            if self.rangees.is_none() {
                champs::ligne(ui, st, "Durée du calcul", |ui| champs::entier(ui, &mut self.duree, 2, 600, "s"));
            } else {
                champs::note(ui, st, "Pièces gardées dans leur sens, une par case, de gauche à droite puis vers le fond.");
            }
        });
        if self.ecart < self.outil - 1e-6 || self.bord < self.outil - 1e-6 {
            champs::alerte(ui, st, &format!("La fraise du contour extérieur demande {:.2} mm : en dessous, elle entame la pièce voisine ou sort de la plaque.", self.outil));
        }
        if self.hors > 0 {
            champs::alerte(ui, st, &format!("{} objet(s) hors de toute pièce (tracés ouverts, texte isolé) resteront en place, peut-être sur une pièce rangée.", self.hors));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if let Some(c) = &self.calcul {
                if champs::bouton(ui, st, "Arrêter", false, true).clicked() {
                    c.progres.stop();
                }
                ui.spinner();
                ui.label(format!("{} s", c.debut.elapsed().as_secs()));
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            } else if champs::bouton(ui, st, "Calculer", true, true).clicked() {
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
            (Some(Err(e)), _) => champs::alerte(ui, st, &format!("Pas de rangement : {e}")),
            (_, Some(p)) if p.fits => champs::note(ui, st, &format!("{} pièce(s) sur {:.0} mm de plaque, {:.0} % de cette longueur occupés.", p.placements.len(), p.length, p.density * 100.0)),
            (_, Some(p)) => champs::alerte(ui, st, &format!("Ne tient pas : il faudrait {:.0} mm de longueur, la plaque en fait {:.0}.", p.length, self.brut[2] - self.brut[0])),
            _ => {}
        }
        let [x0, y0, x1, y1] = self.brut;
        let plaque = Stroke { points: vec![P2::new(x0, y0), P2::new(x1, y0), P2::new(x1, y1), P2::new(x0, y1)], closed: true };
        apercu(ui, st, 190.0, &self.traces(plan), Some(&plaque));
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        if self.en_calcul() {
            return Some("Calcul en cours".to_owned());
        }
        match self.plan() {
            None => Some("Lancer le calcul".to_owned()),
            Some(Err(e)) => Some(e.clone()),
            Some(Ok(p)) if !p.fits => Some("Les pièces ne tiennent pas sur la plaque".to_owned()),
            Some(Ok(_)) => None,
        }
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: "« Demi-tour » garde le fil du bois dans le même sens. Un calcul plus long range souvent mieux.".to_owned(), page: Some(aide::url("cnc.imbrication")) }
    }

    fn libelle_fin(&self) -> String {
        "Placer".to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.relever();
        self.bloque("").map_or(Ok(()), Err)
    }

    fn taille(&self) -> Vec2 {
        vec2(720.0, 780.0)
    }
}

impl Cnc {
    pub(super) fn ouvrir_imbrication(&mut self, req: &mut Vec<Request>) {
        let (pieces, hors) = match self.sketch.pieces() {
            Ok(v) => v,
            Err(e) => {
                req.push(Request::Status(e));
                return;
            }
        };
        if pieces.is_empty() {
            req.push(Request::Status("Imbrication : aucun contour fermé dans le dessin".into()));
            return;
        }
        let outil = toolpaths::layout(&self.project, &self.sketch).margin;
        // la grille de copies sera retirée : ses exemplaires deviennent la quantité proposée
        let i = Imbrication::new(pieces, hors, self.stock_rect(), outil, self.project.grid.count());
        self.ouvrir(Ouverte::Imbrication(Box::new(i)), "cnc-imbrication");
    }

    /// Déplace et copie les pièces. La grille de copies et les points posés à la main (ponts,
    /// départs, coins) ne correspondent plus au dessin : ils reviennent à l'automatique.
    pub(super) fn poser_imbrication(&mut self, i: &Imbrication, req: &mut Vec<Request>) {
        let Some(Ok(plan)) = i.plan() else { return };
        if !plan.fits {
            return;
        }
        let groupes: Vec<_> = i.pieces.iter().map(|p| p.handles.clone()).zip(i.deplacements(plan)).collect();
        if let Err(e) = self.sketch.place("Imbrication", &groupes) {
            req.push(Request::Status(e));
            return;
        }
        let mut msg = format!("{} pièce(s) rangées (imbrication en test : contrôler la simulation)", plan.placements.len());
        let manuel = |t: &makercraft_mkc::Toolpath| t.tabs.points.is_some() || !t.lead.starts.is_empty() || !t.relief.corners.is_empty();
        let points = self.project.toolpaths.iter().any(manuel);
        if points || self.project.grid.count() > 1 {
            self.retenir("imbrication");
            if self.project.grid.count() > 1 {
                self.project.grid = Grid { columns: 1, rows: 1, removed: Vec::new(), ..self.project.grid.clone() };
                msg.push_str(" ; copies en grille retirées");
            }
            for t in &mut self.project.toolpaths {
                t.tabs.points = None;
                t.lead.starts.clear();
                t.relief.corners.clear();
            }
            if points {
                msg.push_str(" ; ponts, départs et coins posés à la main remis en automatique");
            }
        }
        self.step = Step::Dessin;
        req.push(Request::Status(msg));
    }
}
