//! Calcul des parcours dans un fil séparé : la fenêtre continue de répondre et garde l'affichage
//! d'avant pendant ce temps. Ce qui part vers la machine ou dans le projet attend toujours le
//! calcul à jour.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use makercraft_langue::{t, tf};
use makercraft_cam::job::Job;
use makercraft_mkc::Project;

use super::toolpaths::{self, Avancement, Built, Drawing};
use super::{Cnc, doc_key, empty_built, externes, outillage};
use crate::theme::Palette;

/// Ce dont dépend un calcul : le projet, le dessin, la banque d'outils.
pub(super) type Cle = (Project, usize, usize);

/// Temps laissé à un calcul rapide avant de rendre la main à la fenêtre.
const ATTENTE: Duration = if cfg!(test) { Duration::from_secs(60) } else { Duration::from_millis(40) };

/// Un calcul plus court que cela ne s'annonce pas.
const DISCRET: Duration = Duration::from_millis(250);

struct EnCours {
    cle: Cle,
    recu: Receiver<Option<Built>>,
    avancement: Arc<Avancement>,
    depuis: Instant,
}

/// Dernier résultat et calcul en cours.
#[derive(Default)]
pub(super) struct Calcul {
    fait: Option<(Cle, Built)>,
    en_cours: Option<EnCours>,
    /// Calcul arrêté à la demande : il ne repart pas tout seul.
    arrete: Option<Cle>,
    /// Augmente quand la banque d'outils a pu changer.
    outils: usize,
}

impl Calcul {
    fn a_jour(&self, cle: &Cle) -> bool {
        self.fait.as_ref().is_some_and(|(k, _)| k == cle)
    }

    /// Range le résultat s'il arrive avant `attente`. Vrai si le fil a fini.
    fn relever(&mut self, attente: Duration) -> bool {
        let Some(c) = &self.en_cours else { return true };
        let recu = match c.recu.recv_timeout(attente) {
            Ok(b) => b,
            Err(RecvTimeoutError::Timeout) => return false,
            Err(RecvTimeoutError::Disconnected) => {
                let mut b = empty_built().clone();
                b.job.warnings.push(t!("Le calcul des parcours s'est interrompu").to_owned());
                Some(b)
            }
        };
        if let (Some(c), Some(b)) = (self.en_cours.take(), recu) {
            self.fait = Some((c.cle, b));
        }
        true
    }
}

impl Cnc {
    pub(super) fn cle(&self) -> Cle {
        (self.project.clone(), doc_key(&self.sketch), self.calcul.outils)
    }

    /// Tout ce qu'il faut au calcul, lu ici : le dessin et la banque restent dans ce fil.
    fn lancer(&mut self, cle: Cle) {
        let title = self.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| t!("Sans titre").to_owned(), |s| s.to_string_lossy().into_owned());
        let mut project = cle.0.clone();
        let mut drawing = Drawing::read(&self.sketch);
        let externe = !project.grid.externes.is_empty();
        let deplie = if externe {
            let sources: Vec<_> = project.grid.externes.iter().map(|e| self.fichiers.lire(&externes::chemin(e, self.path.as_deref()))).collect();
            externes::deplier(&mut project, &mut drawing, &sources)
        } else {
            externes::Deplie::default()
        };
        let mut reserved = Vec::new();
        if let Ok(db) = self.tooldb() {
            outillage::completer(&mut project, db);
            reserved = db.stock_items().unwrap_or_default().iter().map(|i| i.number).collect();
        }
        let avancement = Arc::new(Avancement::default());
        let (tx, recu) = channel();
        let suivi = avancement.clone();
        let travail = move || {
            let mut b = toolpaths::build_from(&project, &drawing, &title, &reserved, &suivi);
            if let Some(b) = b.as_mut().filter(|_| externe) {
                let debut = b.layout.offsets.len();
                for (k, x) in deplie.exemplaires.into_iter().enumerate() {
                    b.rangs.extend(std::iter::repeat_n(debut + k, x.contours.len()));
                    b.copies.extend(x.contours);
                }
                b.job.warnings.extend(deplie.alertes);
                b.projet = Some(Box::new(project));
                b.calques = drawing.calques().to_vec();
            }
            let _ = tx.send(b);
        };
        // sans fil disponible, l'émetteur disparaît : le calcul est signalé interrompu
        let _ = std::thread::Builder::new().name("parcours".into()).spawn(travail);
        self.calcul.en_cours = Some(EnCours { cle, recu, avancement, depuis: Instant::now() });
    }

    /// Fait avancer le calcul ; `attente` : temps qu'on peut lui laisser.
    fn avancer(&mut self, cle: &Cle, attente: Duration) {
        if self.calcul.a_jour(cle) {
            return;
        }
        if let Some(c) = &self.calcul.en_cours {
            let bon = c.cle == *cle;
            if !bon {
                c.avancement.arreter();
            }
            // un seul fil à la fois : le précédent s'arrête avant que le suivant parte
            let fini = self.calcul.relever(if bon && attente > ATTENTE { attente } else { Duration::ZERO });
            if !fini || self.calcul.a_jour(cle) {
                return;
            }
        }
        if self.calcul.arrete.as_ref().is_some_and(|k| k == cle) {
            return;
        }
        self.calcul.arrete = None;
        self.lancer(cle.clone());
        self.calcul.relever(attente);
    }

    /// Travail, ponts et copies pour l'affichage : ceux d'avant tant que le calcul n'est pas fini.
    pub(crate) fn apercu(&mut self) -> &Built {
        let cle = self.cle();
        self.avancer(&cle, ATTENTE);
        self.calcul.fait.as_ref().map_or_else(|| empty_built(), |(_, b)| b)
    }

    /// Travail, ponts et copies à jour : attend la fin du calcul.
    pub(crate) fn built(&mut self) -> &Built {
        const LONG: Duration = Duration::from_secs(5);
        self.suivre_fichiers(true);
        let cle = self.cle();
        self.calcul.arrete = None;
        while !self.calcul.a_jour(&cle) {
            self.avancer(&cle, LONG);
            if self.calcul.en_cours.as_ref().is_some_and(|c| c.cle != cle) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.calcul.fait.as_ref().map_or_else(|| empty_built(), |(_, b)| b)
    }

    /// Recalcule si le fichier d'une pièce externe a changé (t401).
    pub(super) fn suivre_fichiers(&mut self, maintenant: bool) {
        if self.fichiers.change(maintenant) {
            self.calcul.outils += 1;
        }
    }

    /// Projet et calques désignés par les parcours du dernier calcul : ceux du projet, plus les
    /// pièces des autres fichiers.
    pub(super) fn projet_deplie(&mut self) -> (Project, Vec<(String, Vec<makercraft_c2d::Contour>)>) {
        if !self.project.grid.externes.is_empty() {
            let b = self.apercu();
            if let Some(p) = &b.projet {
                return ((**p).clone(), b.calques.clone());
            }
        }
        (self.project.clone(), Drawing::read(&self.sketch).calques().to_vec())
    }

    /// Travail d'usinage à jour (voir [`Cnc::built`]).
    pub(crate) fn job(&mut self) -> &Job {
        &self.built().job
    }

    /// L'affichage correspond-il au projet ?
    pub(crate) fn parcours_a_jour(&self) -> bool {
        self.calcul.a_jour(&self.cle())
    }

    /// La banque ou le magasin a pu changer dans l'atelier Outils : tout est relu.
    pub fn refresh_tools(&mut self) {
        self.fiches = None;
        self.table = None;
        self.calcul.outils += 1;
    }

    /// Bandeau en haut de la vue 2D pendant un calcul long, ou après son arrêt.
    pub(super) fn bandeau_calcul(&mut self, ctx: &egui::Context, vue: egui::Rect, pal: &Palette) {
        let cle = self.cle();
        let arrete = self.calcul.arrete.as_ref() == Some(&cle) && !self.calcul.a_jour(&cle);
        if self.calcul.en_cours.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let etat = self.calcul.en_cours.as_ref().filter(|c| c.depuis.elapsed() > DISCRET).map(|c| c.avancement.etat());
        if etat.is_none() && !arrete {
            return;
        }
        egui::Area::new(egui::Id::unique("cnc-calcul"))
            .fixed_pos(vue.center_top() + egui::vec2(0.0, 10.0))
            .pivot(egui::Align2::CENTER_TOP)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some((fait, total)) = etat {
                            ui.spinner();
                            ui.label(RichText::new(tf!("Calcul des parcours : {fait} sur {total}")).size(13.0));
                            if ui.button(t!("Arrêter")).clicked()
                                && let Some(c) = &self.calcul.en_cours
                            {
                                c.avancement.arreter();
                                self.calcul.arrete = Some(cle.clone());
                            }
                        } else {
                            ui.label(RichText::new(t!("Calcul arrêté : les trajets affichés ne sont pas à jour")).size(13.0).color(pal.warn));
                            if ui.button(t!("Calculer")).clicked() {
                                self.calcul.arrete = None;
                            }
                        }
                    });
                });
            });
    }
}
