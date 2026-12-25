//! Fenêtres des étapes Outils et Parcours (crate `makercraft-assistant-parcours`, fenêtre
//! standard des assistants), et annulation des changements de parcours.

use makercraft_langue::{t, tf};
use makercraft_geom::Vec2 as P2;
use eframe::egui;
use makercraft_assistant_parcours::{Bibliotheque, ChoixMachine, Confirmation, Contexte, Copies, LigneOrdre, MachineDispo, Ordre, Parcours};
use makercraft_assistant_ui::{Assistant, Fenetre, Issue, Style};
use makercraft_mkc::{Grid, PathKind, PathTool, Project, ReliefKind, Toolpath};

use super::bridage::{AjoutBride, reprendre_table};
use super::ecriture::Ecriture;
use super::imbrication::Imbrication;
use super::texte::{Boite, Texte};
use super::{Cnc, Request, Step, gamme, outillage, toolpaths};
use crate::aide;
use crate::theme::Palette;

/// Fenêtre ouverte.
pub(super) enum Ouverte {
    Parcours(Box<Parcours>),
    Bibliotheque(Box<Bibliotheque>),
    Ordre(Vec<usize>, Box<Ordre>),
    Copies(Box<Copies>),
    /// Parcours à supprimer.
    Supprimer(usize, Box<Confirmation>),
    Machine(Box<ChoixMachine>),
    Texte(Box<Texte>),
    Boite(Box<Boite>),
    Touche(Box<super::gadgets::Touche>),
    Incrustation(Box<super::gadgets::Incrustation>),
    Marqueterie(Box<super::marqueterie::Marqueterie>),
    Usinages(Box<super::piece2d::Usinages>),
    Forme(Box<super::forme::OutilForme>),
    Relief(Box<super::relief3d::Relief>),
    Imbrication(Box<Imbrication>),
    Ecriture(Box<Ecriture>),
    Bride(Box<AjoutBride>),
    Cote(Box<super::cote::Cote>),
    Importer(Box<super::importer::Importer>),
    Exporter(Box<super::importer::Exporter>),
    ProjetModele(Box<super::modeles::ProjetModele>),
    ModeleParcours(Box<super::modeles::ListeModeles>),
}

/// Ce que l'annulation remet en place à l'étape Parcours.
#[derive(Debug, Clone, PartialEq)]
struct Etat {
    toolpaths: Vec<Toolpath>,
    tools: Vec<PathTool>,
    grid: Grid,
    relief: Option<makercraft_mkc::Carte>,
    /// Déplacement total du dessin par l'imbrication et le recentrage, et son coin à ce moment.
    decale: [f64; 2],
    coin: Option<P2>,
}

impl Etat {
    fn de(p: &Project, decale: [f64; 2], coin: Option<P2>) -> Self {
        Self { decale, coin, toolpaths: p.toolpaths.clone(), tools: p.tools.clone(), grid: p.grid.clone(), relief: p.relief.clone() }
    }

    fn rendre(self, p: &mut Project) {
        (p.toolpaths, p.tools, p.grid, p.relief) = (self.toolpaths, self.tools, self.grid, self.relief);
    }
}

/// Annulation et rétablissement des changements de parcours.
#[derive(Default)]
pub(super) struct Historique {
    avant: Vec<(String, Etat)>,
    apres: Vec<(String, Etat)>,
    dernier: Option<std::time::Instant>,
    /// Déplacement total du dessin depuis l'ouverture (imbrication, recentrage).
    pub(super) decale: [f64; 2],
}

/// Changements gardés.
const MAX: usize = 100;

impl Historique {
    /// Retient l'état d'avant un changement. `suivi` : un glissement de souris ou une saisie
    /// continue ne compte que pour un changement.
    fn retenir(&mut self, quoi: &str, p: &Project, coin: Option<P2>, suivi: bool) {
        let maintenant = std::time::Instant::now();
        let continu = suivi
            && self.avant.last().is_some_and(|(q, _)| q == quoi)
            && self.dernier.is_some_and(|t| maintenant.duration_since(t).as_millis() < 800);
        self.dernier = Some(maintenant);
        if continu {
            return;
        }
        self.avant.push((quoi.to_owned(), Etat::de(p, self.decale, coin)));
        if self.avant.len() > MAX {
            self.avant.remove(0);
        }
        self.apres.clear();
    }

    pub(super) fn peut(&self) -> (bool, bool) {
        (!self.avant.is_empty(), !self.apres.is_empty())
    }
}

fn fichier_profils() -> std::path::PathBuf {
    crate::prefs::Prefs::dir().join("profils-percage.json")
}

fn profils() -> Vec<makercraft_assistant_parcours::ProfilPercage> {
    std::fs::read_to_string(fichier_profils()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn ecrire_profils(v: &[makercraft_assistant_parcours::ProfilPercage]) -> Result<(), String> {
    std::fs::create_dir_all(crate::prefs::Prefs::dir()).map_err(|e| e.to_string())?;
    let t = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    std::fs::write(fichier_profils(), t).map_err(|e| e.to_string())
}

impl Cnc {
    /// À appeler juste avant de changer les parcours, les outils retenus ou les copies.
    pub(super) fn retenir(&mut self, quoi: &str) {
        let coin = self.coin_dessin();
        self.historique.retenir(quoi, &self.project, coin, false);
    }

    pub(super) fn retenir_suivi(&mut self, quoi: &str) {
        let coin = self.coin_dessin();
        self.historique.retenir(quoi, &self.project, coin, true);
    }

    /// Annule ou rétablit le dernier changement de parcours.
    pub(super) fn revenir(&mut self, annuler: bool, req: &mut Vec<Request>) {
        let coin = self.coin_dessin();
        let h = &mut self.historique;
        let (de, vers) = if annuler { (&mut h.avant, &mut h.apres) } else { (&mut h.apres, &mut h.avant) };
        let verbe = if annuler { "annuler" } else { t!("rétablir") };
        let Some((quoi, etat)) = de.pop() else {
            req.push(Request::Status(tf!("Rien à {verbe} dans les parcours")));
            return;
        };
        vers.push((quoi.clone(), Etat::de(&self.project, h.decale, coin)));
        h.dernier = None;
        // le dessin déplacé avec les copies revient avec elles, sauf s'il est déjà revenu
        let t = P2::new(etat.decale[0] - h.decale[0], etat.decale[1] - h.decale[1]);
        h.decale = etat.decale;
        let deja = matches!((coin, etat.coin), (Some(a), Some(b)) if (a - b).length() < 1e-6);
        if t.length() > 1e-9 && !deja {
            self.bouger_dessin(t, req);
        }
        etat.rendre(&mut self.project);
        self.selected_path = self.selected_path.filter(|i| *i < self.project.toolpaths.len());
        req.push(Request::Status(format!("{} : {quoi}", if annuler { t!("Annulé") } else { t!("Rétabli") })));
    }

    pub(super) fn contexte(&mut self) -> Contexte {
        let project = self.project.clone();
        let eleve = self.eleve;
        let mut calques = outillage::calques(&self.sketch);
        super::panels::ranger(&mut calques, |c| &c.nom, &project.order);
        let outils = self.tooldb().and_then(|db| outillage::liste(db, &project, eleve)).unwrap_or_default();
        Contexte {
            epaisseur: project.stock.size[2],
            matiere: project.stock.material.clone(),
            calques,
            outils,
            eleve,
            degagement: project.clearance(),
            profils: profils(),
            aide: Some(aide::url("cnc.parcours")),
        }
    }

    pub(super) fn ouvrir(&mut self, o: Ouverte, id: &str) {
        self.fenetre = Some((o, Fenetre::new(id)));
    }

    /// Assistant de création, au clic sur un type de parcours.
    pub(super) fn creer_parcours(&mut self, kind: PathKind) {
        let tp = self.modele_parcours(kind);
        let ctx = self.contexte();
        self.step = Step::Parcours;
        self.ouvrir(Ouverte::Parcours(Box::new(Parcours::nouveau(tp, ctx))), "cnc-parcours");
    }

    /// Détourage en un clic (t281) : contour extérieur à travers tout le brut, ponts conseillés et
    /// passe de finition à la cote ; l'assistant s'ouvre réglé, il ne reste qu'à valider.
    pub(super) fn creer_detourage(&mut self) {
        let mut tp = self.modele_parcours(PathKind::ContourExterieur);
        let n = self.project.toolpaths.iter().filter(|t| t.name.starts_with(t!("Détourage"))).count() + 1;
        tp.name = tf!("Détourage {n}");
        tp.depth = self.project.stock.size[2];
        tp.finish.roughing = true;
        tp.finish.side_stock = 0.2;
        tp.finish.side = true;
        let ctx = self.contexte();
        self.step = Step::Parcours;
        self.ouvrir(Ouverte::Parcours(Box::new(Parcours::detourage(tp, ctx))), "cnc-parcours");
    }

    pub(super) fn regler_parcours(&mut self, i: usize) {
        let Some(tp) = self.project.toolpaths.get(i).cloned() else { return };
        self.selected_path = Some(i);
        let ctx = self.contexte();
        // trou fraisé fait par deux outils : la fraisure et le perçage se règlent ensemble
        let a = match self.parcours_lie(i) {
            Some(j) if tp.kind == PathKind::Percage => {
                let conique = |t: &Toolpath| matches!(t.tool.kind.as_str(), "vbit" | "engraver");
                let autre = self.project.toolpaths[j].clone();
                let (perce, i_perce, cone, i_cone) = if conique(&tp) && !conique(&autre) { (autre, j, tp, i) } else { (tp, i, autre, j) };
                Parcours::reglages(perce, i_perce, ctx).avec_fraisure(i_cone, cone)
            }
            _ => Parcours::reglages(tp, i, ctx),
        };
        self.ouvrir(Ouverte::Parcours(Box::new(a)), "cnc-reglages");
    }

    /// Parcours lié à celui de rang `i` (l'autre moitié d'un trou fraisé à deux outils).
    /// Projets d'avant le lien : la fraisure se reconnaît à son nom, « <perçage> - fraisure ».
    fn parcours_lie(&self, i: usize) -> Option<usize> {
        let v = &self.project.toolpaths;
        let tp = v.get(i)?;
        let autre = |j: &usize, t: &Toolpath| *j != i && t.kind == PathKind::Percage;
        if let Some(n) = tp.link {
            return v.iter().enumerate().find(|(j, t)| autre(j, t) && t.link == Some(n)).map(|(j, _)| j);
        }
        let paire = |a: &Toolpath, b: &Toolpath| a.link.is_none() && b.link.is_none() && a.name.trim() == format!("{} - fraisure", b.name.trim());
        v.iter().enumerate().find(|(j, t)| autre(j, t) && (paire(t, tp) || paire(tp, t))).map(|(j, _)| j)
    }

    /// Perçage validé : le parcours, et sa fraisure liée quand elle se fait avec un second outil
    /// (ajoutée, remplacée ou retirée selon le type de trou choisi).
    fn poser_percage(&mut self, a: Parcours, req: &mut Vec<Request>) {
        if let Some(v) = a.profils_a_ecrire()
            && let Err(e) = ecrire_profils(&v)
        {
            req.push(Request::Status(tf!("Profils de perçage non enregistrés : {e}")));
        }
        let (avant, apres) = a.complements();
        let fraisure = a.fraisure();
        let rang_cone = a.rang_fraisure().filter(|j| *j < self.project.toolpaths.len());
        let mut tp = a.percage_final();
        let lien = tp
            .link
            .or_else(|| rang_cone.and_then(|j| self.project.toolpaths[j].link))
            .unwrap_or_else(|| self.project.toolpaths.iter().filter_map(|t| t.link).max().map_or(1, |n| n + 1));
        tp.link = fraisure.is_some().then_some(lien);
        match (fraisure, rang_cone) {
            (Some(mut f), Some(j)) => {
                f.link = Some(lien);
                self.poser_parcours(tp, a.rang, req);
                self.retenir_outil(&f.tool);
                self.project.toolpaths[j] = f;
            }
            (Some(mut f), None) => {
                f.link = Some(lien);
                self.poser_parcours(tp, a.rang, req);
                self.poser_fraisure(f, req);
            }
            (None, Some(j)) => {
                self.poser_parcours(tp, a.rang, req);
                let nom = self.project.toolpaths[j].name.clone();
                self.project.toolpaths.remove(j);
                self.selected_path = self.selected_path.map(|i| if j < i { i - 1 } else { i });
                req.push(Request::Status(tf!("Plus de fraisure à part : « {nom} » retiré")));
            }
            (None, None) => self.poser_parcours(tp, a.rang, req),
        }
        self.poser_complements(avant, apres, req);
    }

    /// Pointage et étages juste avant le perçage choisi, ébavurage juste après.
    fn poser_complements(&mut self, avant: Vec<Toolpath>, apres: Vec<Toolpath>, req: &mut Vec<Request>) {
        let Some(mut i) = self.selected_path.filter(|i| *i < self.project.toolpaths.len()) else { return };
        let noms: Vec<String> = avant.iter().chain(&apres).map(|t| format!("« {} »", t.name)).collect();
        if noms.is_empty() {
            return;
        }
        for t in apres.into_iter().rev() {
            self.retenir_outil(&t.tool);
            self.project.toolpaths.insert(i + 1, t);
        }
        for t in avant {
            self.retenir_outil(&t.tool);
            self.project.toolpaths.insert(i, t);
            i += 1;
        }
        self.selected_path = Some(i);
        req.push(Request::Status(tf!("Perçage ajouté, avec {}", noms.join(", "))));
    }

    pub(super) fn demander_suppression(&mut self, i: usize) {
        let Some(t) = self.project.toolpaths.get(i) else { return };
        let c = Confirmation::new(
            t!("Supprimer un parcours"),
            &tf!("Supprimer « {} » ?", t.name),
            t!("Le dessin n'est pas touché. Annuler (Ctrl+Z) à l'étape Parcours le fait revenir."),
            t!("Supprimer"),
        );
        self.ouvrir(Ouverte::Supprimer(i, Box::new(c)), "cnc-supprimer");
    }

    pub(super) fn ouvrir_bibliotheque(&mut self) {
        let ctx = self.contexte();
        self.step = Step::Outils;
        self.ouvrir(Ouverte::Bibliotheque(Box::new(Bibliotheque::new(ctx))), "cnc-bibliotheque");
    }

    /// Texte à usiner ; un tracé sélectionné lui sert de ligne.
    pub(super) fn ouvrir_texte(&mut self) {
        self.step = Step::Dessin;
        let s = self.stock_rect();
        let centre = makercraft_geom::Vec2::new((s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0);
        let trace = match self.sketch.session.selection().as_slice() {
            [h] => self.sketch.path_of(*h, 0.02).map(|p| (p.points, p.closed)),
            _ => None,
        };
        // un texte par copie sélectionné se rouvre avec sa liste
        let calque = self.sketch.session.selection().first().and_then(|h| self.sketch.layer_of(*h));
        let serie = self.project.grid.series.iter().find(|s| Some(&s.layer) == calque.as_ref());
        let usines = self.project.toolpaths.iter().flat_map(|p| p.layers.iter().map(|l| (l.clone(), p.name.clone()))).collect();
        if let Some((s, mut spec)) = serie.and_then(|s| Some((s, super::serie::reglages(s)?))) {
            // le texte a pu être déplacé dans le dessin
            spec.center = spec.center + super::serie::ecart(s, &self.sketch);
            let trace = match &spec.support {
                makercraft_dao::text::Support::Path { points, closed, .. } => Some((points.clone(), *closed)),
                _ => None,
            };
            let mut t = Texte::new(Some(spec), centre, trace).rouvrir(s);
            t.usines = usines;
            self.ouvrir(Ouverte::Texte(Box::new(t)), "cnc-texte");
            return;
        }
        let mut t = Texte::new(self.dernier_texte.clone(), centre, trace);
        t.usines = usines;
        // le contour de l'objet sélectionné, sinon le contour courant ; jamais un contour de repère
        t.contours = self.sketch.layers().into_iter().filter(|l| !l.locked && !matches!(l.name.as_str(), "Construction" | "Cotes")).map(|l| l.name).collect();
        let voulu = calque.unwrap_or_else(|| self.sketch.current_layer());
        t.contour = t.contours.iter().find(|c| **c == voulu).cloned();
        self.ouvrir(Ouverte::Texte(Box::new(t)), "cnc-texte");
    }

    /// Pose le texte sur le contour choisi, ou sur un nouveau contour à son nom.
    pub(super) fn poser_texte(&mut self, t: Texte, req: &mut Vec<Request>) {
        self.dernier_texte = Some(t.spec.clone());
        let (champs, lignes) = t.table();
        let (n, par_copie, debut) = (lignes.len(), t.par_copie, t.debut.saturating_sub(1) as usize);
        let modele = if par_copie { champs.first().cloned().unwrap_or_default() } else { t.spec.text.clone() };
        // un texte par copie garde un contour à lui : il y est remplacé en entier
        let calque = match t.remplace.as_ref().or(t.contour.as_ref().filter(|_| !par_copie)) {
            Some(c) => c.clone(),
            None => self.sketch.free_layer_name(&tf!("Texte {modele}")),
        };
        if t.remplace.is_some() {
            let avant = self.sketch.objects_on(&calque);
            if let Err(e) = self.sketch.retirer(t!("Texte"), &avant) {
                req.push(Request::Status(e));
                return;
            }
        }
        let spec = t.spec.clone();
        let usinage = t.usinage();
        match self.sketch.add_strokes(t!("Texte"), &calque, &t.traces()) {
            Ok(h) => {
                self.sketch.session.set_selection(h);
                if par_copie || self.project.grid.series.iter().any(|s| s.layer == calque) {
                    self.retenir(t!("texte par copie"));
                    self.project.grid.series.retain(|s| s.layer != calque);
                }
                if let Some(kind) = usinage {
                    self.usiner_texte(kind, &calque);
                }
                if !par_copie {
                    req.push(Request::Status(tf!("Texte posé sur le contour « {calque} »")));
                    return;
                }
                self.project.grid.series.push(super::serie::garder(&spec, &calque, champs, lignes, debut));
                let copies = self.project.grid.count() as usize;
                let suite = if copies < n - debut { t!(". Ajoutez les copies à l'étape Imbrication") } else { "" };
                req.push(Request::Status(tf!("Texte par copie posé sur le contour « {calque} » : {} ligne(s){suite}", n - debut)));
            }
            Err(e) => req.push(Request::Status(e)),
        }
    }

    /// Ouvre le parcours choisi avec le texte, son contour déjà coché (t359).
    fn usiner_texte(&mut self, kind: PathKind, calque: &str) {
        let mut tp = self.modele_parcours(kind);
        tp.layers = vec![calque.to_owned()];
        tp.name = format!("{} - {calque}", kind.label());
        let ctx = self.contexte();
        self.step = Step::Parcours;
        self.ouvrir(Ouverte::Parcours(Box::new(Parcours::nouveau(tp, ctx))), "cnc-parcours");
    }

    pub(super) fn ouvrir_boite(&mut self) {
        self.step = Step::Dessin;
        let fraise = self.project.toolpaths.iter().find(|t| t.kind == PathKind::ContourExterieur).map_or(3.175, |t| t.tool.diameter);
        let b = Boite::new(self.derniere_boite, self.project.stock.size, fraise);
        self.ouvrir(Ouverte::Boite(Box::new(b)), "cnc-boite");
    }

    /// Pose les panneaux, met l'épaisseur mesurée au brut et propose la découpe.
    pub(super) fn poser_boite(&mut self, b: Boite, req: &mut Vec<Request>) {
        self.derniere_boite = Some(b.spec);
        let s = self.stock_rect();
        let mut v = b.panneaux().0;
        for p in v.iter_mut().flat_map(|t| &mut t.points) {
            *p = *p + makercraft_geom::Vec2::new(s[0], s[1]);
        }
        let calque = self.sketch.free_layer_name(t!("Boîte"));
        match self.sketch.add_strokes(t!("Boîte à tenons"), &calque, &v) {
            Ok(h) => {
                self.sketch.session.set_selection(h);
                self.project.stock.size[2] = b.spec.thickness;
                req.push(Request::Status(tf!("{} panneaux posés sur le contour « {calque} »", v.len())));
                if b.decouper {
                    let mut tp = self.modele_parcours(PathKind::ContourExterieur);
                    tp.name = tf!("Découpe {calque}");
                    tp.relief.kind = ReliefKind::Diagonal;
                    let ctx = self.contexte();
                    self.step = Step::Parcours;
                    self.ouvrir(Ouverte::Parcours(Box::new(Parcours::nouveau(tp, ctx))), "cnc-parcours");
                }
            }
            Err(e) => req.push(Request::Status(e)),
        }
    }

    /// Choix de la machine : celles de l'atelier, puis les modèles de la banque.
    pub(super) fn ouvrir_machines(&mut self, req: &mut Vec<Request>) {
        let lues = self.tooldb().and_then(|db| Ok((db.profiles().map_err(|e| e.to_string())?, db.machines().map_err(|e| e.to_string())?)));
        let (profils, modeles) = match lues {
            Ok(v) => v,
            Err(e) => {
                req.push(Request::Status(tf!("Banque de machines illisible : {e}")));
                return;
            }
        };
        let num = makercraft_cam::gcode::num;
        let mut v: Vec<MachineDispo> = profils
            .iter()
            .map(|p| {
                let t = p.travel_mm;
                MachineDispo {
                    id: p.id.clone(),
                    nom: makercraft_langue::banque(&p.name).to_owned(),
                    detail: tf!(
                        "Courses {} x {} x {} mm, broche jusqu'à {:.0} tr/min, {}",
                        num(t[0]),
                        num(t[1]),
                        num(t[2]),
                        p.spindle_rpm_max,
                        p.controller
                    ),
                    atelier: true,
                }
            })
            .collect();
        v.extend(modeles.iter().map(|m| MachineDispo {
            id: m.id.clone(),
            nom: makercraft_langue::banque(&m.name).to_owned(),
            detail: tf!("Broche de {:.0} à {:.0} tr/min, outils jusqu'à {} mm", m.rpm_min, m.rpm_max, num(m.max_diameter_mm)),
            atelier: false,
        }));
        self.step = Step::Machine;
        let c = ChoixMachine::new(v, &self.project.machine.tooldb_id, Some(aide::url("cnc")));
        self.ouvrir(Ouverte::Machine(Box::new(c)), "cnc-machines");
    }

    /// Prend une machine de l'atelier (avec ses courses) ou un modèle de la banque.
    pub(super) fn prendre_machine(&mut self, id: &str, req: &mut Vec<Request>) {
        let trouve = self.tooldb().map(|db| (db.profile(id).ok(), db.machine(id).ok()));
        let m = &mut self.project.machine;
        match trouve {
            Ok((Some(p), _)) => {
                (m.tooldb_id, m.name, m.travel) = (p.id, p.name, p.travel_mm);
                m.controller = p.controller;
            }
            Ok((None, Some(x))) => (m.tooldb_id, m.name) = (x.id, x.name),
            Ok((None, None)) => return,
            Err(e) => {
                req.push(Request::Status(tf!("Banque de machines illisible : {e}")));
                return;
            }
        }
        reprendre_table(&mut self.project);
        req.push(Request::Status(tf!("Machine du projet : {}", makercraft_langue::banque(&self.project.machine.name))));
    }

    pub(super) fn ouvrir_copies(&mut self) {
        let l = toolpaths::layout(&self.project, &self.sketch);
        let mut p = self.project.clone();
        p.grid.gap = None;
        let l2 = toolpaths::layout(&p, &self.sketch);
        let piece = [l.piece[2] - l.piece[0], l.piece[3] - l.piece[1]];
        let c = Copies::new(Grid { placed: Vec::new(), ..self.project.grid.clone() }, piece, (l2.gap, l2.margin), Some(aide::url("cnc.parcours")));
        self.ouvrir(Ouverte::Copies(Box::new(c)), "cnc-copies");
    }

    pub(super) fn ouvrir_ordre(&mut self) {
        let c = gamme::conseiller(&self.project);
        let v = &self.project.toolpaths;
        let lignes = c
            .ordre
            .iter()
            .filter_map(|(i, raison)| {
                let t = v.get(*i)?;
                Some(LigneOrdre {
                    nom: t.name.clone(),
                    outil: tf!(
                        "{}Ø {} mm",
                        t.tool.number.map_or_else(String::new, |n| format!("T{n} ")),
                        makercraft_cam::gcode::num(t.tool.diameter)
                    ),
                    avant: i + 1,
                    raison: raison.clone(),
                })
            })
            .collect();
        let ordre = c.ordre.iter().map(|(i, _)| *i).collect();
        self.ouvrir(Ouverte::Ordre(ordre, Box::new(Ordre::new(lignes, c.changements, Some(aide::url("cnc.parcours"))))), "cnc-ordre");
    }

    /// Ajoute l'outil d'un parcours aux outils retenus.
    pub(super) fn retenir_outil(&mut self, t: &PathTool) {
        if !self.project.tools.iter().any(|o| o.same(t)) {
            self.project.tools.push(t.clone());
        }
    }

    /// Enregistre un parcours créé ou réglé.
    pub(super) fn poser_parcours(&mut self, tp: Toolpath, rang: Option<usize>, req: &mut Vec<Request>) {
        self.retenir(&match rang {
            Some(_) => tf!("réglages de « {} »", tp.name),
            None => tf!("ajout de « {} »", tp.name),
        });
        self.retenir_outil(&tp.tool);
        let nom = tp.name.clone();
        match rang.filter(|i| *i < self.project.toolpaths.len()) {
            Some(i) => {
                self.project.toolpaths[i] = tp;
                self.selected_path = Some(i);
                req.push(Request::Status(tf!("Parcours « {nom} » enregistré")));
            }
            None => {
                let i = gamme::place(&self.project, &tp);
                let suivant = self.project.toolpaths.get(i).map(|t| t.name.clone());
                self.project.toolpaths.insert(i, tp);
                self.selected_path = Some(i);
                req.push(Request::Status(match suivant {
                    Some(s) => tf!("Parcours « {nom} » ajouté avant « {s} », qui doit passer après lui"),
                    None => tf!("Parcours « {nom} » ajouté"),
                }));
            }
        }
    }

    /// Ajoute la fraisure juste avant le perçage qui vient d'être créé ; les deux s'annulent
    /// ensemble.
    pub(super) fn poser_fraisure(&mut self, f: Toolpath, req: &mut Vec<Request>) {
        let Some(i) = self.selected_path.filter(|i| *i < self.project.toolpaths.len()) else { return };
        self.retenir_outil(&f.tool);
        req.push(Request::Status(tf!("Trou fraisé : « {} » et « {} » ajoutés", f.name, self.project.toolpaths[i].name)));
        self.project.toolpaths.insert(i, f);
        self.selected_path = Some(i + 1);
    }

    pub(super) fn supprimer_parcours(&mut self, i: usize, req: &mut Vec<Request>) {
        let Some(nom) = self.project.toolpaths.get(i).map(|t| t.name.clone()) else { return };
        self.retenir(&tf!("suppression de « {nom} »"));
        self.project.toolpaths.remove(i);
        self.selected_path = None;
        req.push(Request::Status(tf!("Parcours « {nom} » supprimé (Ctrl+Z pour annuler)")));
    }

    /// Affiche la fenêtre ouverte et applique son résultat.
    pub(super) fn fenetre_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>) {
        let Some((mut o, mut f)) = self.fenetre.take() else { return };
        let st = if pal.dark { Style::SOMBRE } else { Style::CLAIR };
        let a: &mut dyn Assistant = match &mut o {
            Ouverte::Parcours(a) => a.as_mut(),
            Ouverte::Bibliotheque(a) => a.as_mut(),
            Ouverte::Ordre(_, a) => a.as_mut(),
            Ouverte::Copies(a) => a.as_mut(),
            Ouverte::Supprimer(_, a) => a.as_mut(),
            Ouverte::Machine(a) => a.as_mut(),
            Ouverte::Texte(a) => a.as_mut(),
            Ouverte::Boite(a) => a.as_mut(),
            Ouverte::Touche(a) => a.as_mut(),
            Ouverte::Marqueterie(a) => a.as_mut(),
            Ouverte::Usinages(a) => a.as_mut(),
            Ouverte::Forme(a) => a.as_mut(),
            Ouverte::Relief(a) => a.as_mut(),
            Ouverte::Incrustation(a) => a.as_mut(),
            Ouverte::Imbrication(a) => a.as_mut(),
            Ouverte::Ecriture(a) => a.as_mut(),
            Ouverte::Bride(a) => a.as_mut(),
            Ouverte::Cote(a) => a.as_mut(),
            Ouverte::Importer(a) => a.as_mut(),
            Ouverte::Exporter(a) => a.as_mut(),
            Ouverte::ProjetModele(a) => a.as_mut(),
            Ouverte::ModeleParcours(a) => a.as_mut(),
        };
        let issue = f.show(ctx, a, &st, &self.assistants);
        match issue {
            Issue::EnCours => {
                if let Ouverte::Copies(c) = &mut o
                    && std::mem::take(&mut c.remplir)
                {
                    let mut p = self.project.clone();
                    p.grid = c.grille.clone();
                    (c.grille.columns, c.grille.rows) = toolpaths::layout(&p, &self.sketch).fill(&p);
                }
                self.fenetre = Some((o, f));
            }
            Issue::Annule => self.suite_fenetre(false, req),
            Issue::Termine => {
                match o {
                Ouverte::Parcours(a) if a.tp.kind == PathKind::Percage => self.poser_percage(*a, req),
                Ouverte::Parcours(a) => self.poser_parcours(a.tp, a.rang, req),
                Ouverte::Supprimer(i, _) => self.supprimer_parcours(i, req),
                Ouverte::Machine(a) => {
                    if let Some(id) = a.choisie {
                        self.prendre_machine(&id, req);
                    }
                }
                Ouverte::Texte(a) => self.poser_texte(*a, req),
                Ouverte::Boite(a) => self.poser_boite(*a, req),
                Ouverte::Touche(a) => self.poser_touche(&a, req),
                Ouverte::Marqueterie(a) => self.poser_marqueterie(&a, req),
                Ouverte::Usinages(a) => self.poser_usinages(&a, req),
                Ouverte::Forme(a) => self.poser_forme(&a, req),
                Ouverte::Relief(a) => self.poser_relief(&a, req),
                Ouverte::Incrustation(a) => self.poser_incrustation(&a, req),
                Ouverte::Imbrication(a) if a.fichiers.is_some() => self.poser_fichiers(&a, req),
                Ouverte::Imbrication(a) => self.poser_imbrication(&a, req),
                Ouverte::Ecriture(a) => self.ecrire(&a, req),
                Ouverte::Bride(a) => self.poser_brides(&a, req),
                Ouverte::Cote(a) => self.poser_cote(&a, req),
                Ouverte::ProjetModele(a) => self.poser_projet_modele(&a, req),
                Ouverte::ModeleParcours(a) => {
                    if let Some(p) = a.fichier() {
                        self.charger_modele(p, req);
                    }
                }
                Ouverte::Importer(a) => self.poser_import(*a, req),
                Ouverte::Exporter(a) => self.ecrire_export(&a, req),
                Ouverte::Copies(c) => {
                    self.retenir(t!("copies sur la plaque"));
                    self.project.grid = Grid { placed: Vec::new(), ..c.grille };
                    self.copie = None;
                    req.push(Request::Status(tf!("{} pièce(s) sur la plaque", self.project.grid.count())));
                }
                Ouverte::Ordre(ordre, _) => {
                    self.retenir(t!("ordre des parcours"));
                    self.project.toolpaths = ordre.iter().filter_map(|i| self.project.toolpaths.get(*i).cloned()).collect();
                    self.selected_path = None;
                    req.push(Request::Status(t!("Ordre conseillé appliqué (Ctrl+Z pour annuler)").into()));
                }
                Ouverte::Bibliotheque(b) => {
                    self.retenir(t!("outils retenus"));
                    self.project.tools = b.choisis();
                    // un outil utilisé par un parcours reste dans la liste
                    self.project.tools = outillage::de_la_piece(&self.project);
                    req.push(Request::Status(tf!("{} outil(s) retenu(s) pour la pièce", self.project.tools.len())));
                }
                }
                self.suite_fenetre(true, req);
            }
        }
    }
}
