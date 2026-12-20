//! Fenêtres des étapes Outils et Parcours (crate `makercraft-assistant-parcours`, fenêtre
//! standard des assistants), et annulation des changements de parcours.

use eframe::egui;
use makercraft_assistant_parcours::{Bibliotheque, ChoixMachine, Confirmation, Contexte, Copies, LigneOrdre, MachineDispo, Ordre, Parcours};
use makercraft_assistant_ui::{Assistant, Fenetre, Issue, Style};
use makercraft_mkc::{Grid, PathKind, PathTool, Project, ReliefKind, Toolpath};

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
    Imbrication(Box<Imbrication>),
}

/// Ce que l'annulation remet en place à l'étape Parcours.
#[derive(Debug, Clone, PartialEq)]
struct Etat {
    toolpaths: Vec<Toolpath>,
    tools: Vec<PathTool>,
    grid: Grid,
}

impl Etat {
    fn de(p: &Project) -> Self {
        Self { toolpaths: p.toolpaths.clone(), tools: p.tools.clone(), grid: p.grid.clone() }
    }

    fn rendre(self, p: &mut Project) {
        (p.toolpaths, p.tools, p.grid) = (self.toolpaths, self.tools, self.grid);
    }
}

/// Annulation et rétablissement des changements de parcours.
#[derive(Default)]
pub(super) struct Historique {
    avant: Vec<(String, Etat)>,
    apres: Vec<(String, Etat)>,
    dernier: Option<std::time::Instant>,
}

/// Changements gardés.
const MAX: usize = 100;

impl Historique {
    /// Retient l'état d'avant un changement. `suivi` : un glissement de souris ou une saisie
    /// continue ne compte que pour un changement.
    fn retenir(&mut self, quoi: &str, p: &Project, suivi: bool) {
        let maintenant = std::time::Instant::now();
        let continu = suivi && self.avant.last().is_some_and(|(q, _)| q == quoi) && self.dernier.is_some_and(|t| maintenant.duration_since(t).as_millis() < 800);
        self.dernier = Some(maintenant);
        if continu {
            return;
        }
        self.avant.push((quoi.to_owned(), Etat::de(p)));
        if self.avant.len() > MAX {
            self.avant.remove(0);
        }
        self.apres.clear();
    }

    pub(super) fn peut(&self) -> (bool, bool) {
        (!self.avant.is_empty(), !self.apres.is_empty())
    }
}

impl Cnc {
    /// À appeler juste avant de changer les parcours, les outils retenus ou les copies.
    pub(super) fn retenir(&mut self, quoi: &str) {
        self.historique.retenir(quoi, &self.project, false);
    }

    pub(super) fn retenir_suivi(&mut self, quoi: &str) {
        self.historique.retenir(quoi, &self.project, true);
    }

    /// Annule ou rétablit le dernier changement de parcours.
    pub(super) fn revenir(&mut self, annuler: bool, req: &mut Vec<Request>) {
        let h = &mut self.historique;
        let (de, vers) = if annuler { (&mut h.avant, &mut h.apres) } else { (&mut h.apres, &mut h.avant) };
        let verbe = if annuler { "annuler" } else { "rétablir" };
        let Some((quoi, etat)) = de.pop() else {
            req.push(Request::Status(format!("Rien à {verbe} dans les parcours")));
            return;
        };
        vers.push((quoi.clone(), Etat::de(&self.project)));
        h.dernier = None;
        etat.rendre(&mut self.project);
        self.selected_path = self.selected_path.filter(|i| *i < self.project.toolpaths.len());
        req.push(Request::Status(format!("{} : {quoi}", if annuler { "Annulé" } else { "Rétabli" })));
    }

    fn contexte(&mut self) -> Contexte {
        let project = self.project.clone();
        let eleve = self.eleve;
        let outils = self.tooldb().and_then(|db| outillage::liste(db, &project, eleve)).unwrap_or_default();
        Contexte { epaisseur: project.stock.size[2], matiere: project.stock.material.clone(), calques: outillage::calques(&self.sketch), outils, eleve, degagement: project.clearance(), aide: Some(aide::url("cnc.parcours")) }
    }

    pub(super) fn ouvrir(&mut self, o: Ouverte, id: &str) {
        self.fenetre = Some((o, Fenetre::new(id)));
    }

    /// Modèles de parcours (t276) : le parcours choisi, sans ses contours, dans un fichier
    /// `.parcours.json` (dossier `modeles-parcours` des préférences par défaut).
    pub(super) fn enregistrer_modele(&mut self, req: &mut Vec<Request>) {
        let Some(tp) = self.selected_path.and_then(|i| self.project.toolpaths.get(i)).cloned() else { return };
        let dir = crate::prefs::Prefs::dir().join("modeles-parcours");
        let _ = std::fs::create_dir_all(&dir);
        let Some(p) = rfd::FileDialog::new().set_title("Enregistrer comme modèle de parcours").set_directory(&dir).set_file_name(format!("{}.parcours.json", tp.name)).add_filter("Modèle de parcours", &["json"]).save_file() else { return };
        let msg = match modele_texte(&tp).and_then(|t| std::fs::write(&p, t).map_err(|e| e.to_string())) {
            Ok(()) => format!("Modèle « {} » enregistré, sans ses contours", tp.name),
            Err(e) => format!("Modèle non enregistré : {e}"),
        };
        req.push(Request::Status(msg));
    }

    /// Recharge un modèle : l'assistant de parcours s'ouvre avec ses réglages, il reste à choisir les contours.
    pub(super) fn ouvrir_modele(&mut self, req: &mut Vec<Request>) {
        let dir = crate::prefs::Prefs::dir().join("modeles-parcours");
        let Some(p) = rfd::FileDialog::new().set_title("Parcours depuis un modèle").set_directory(&dir).add_filter("Modèle de parcours", &["json"]).pick_file() else { return };
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| modele_lire(&t)) {
            Ok(mut tp) => {
                let n = self.project.toolpaths.iter().filter(|t| t.name.starts_with(&tp.name)).count();
                if n > 0 {
                    tp.name = format!("{} {}", tp.name, n + 1);
                }
                let ctx = self.contexte();
                self.step = Step::Parcours;
                self.ouvrir(Ouverte::Parcours(Box::new(Parcours::nouveau(tp, ctx))), "cnc-parcours");
                req.push(Request::Status("Modèle chargé : choisissez les contours dans l'assistant".to_owned()));
            }
            Err(e) => req.push(Request::Status(format!("Modèle illisible : {e}"))),
        }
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
        let n = self.project.toolpaths.iter().filter(|t| t.name.starts_with("Détourage")).count() + 1;
        tp.name = format!("Détourage {n}");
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
        let fraisure = a.fraisure();
        let rang_cone = a.rang_fraisure().filter(|j| *j < self.project.toolpaths.len());
        let mut tp = a.tp;
        let lien = tp.link.or_else(|| rang_cone.and_then(|j| self.project.toolpaths[j].link)).unwrap_or_else(|| self.project.toolpaths.iter().filter_map(|t| t.link).max().map_or(1, |n| n + 1));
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
                req.push(Request::Status(format!("Plus de fraisure à part : « {nom} » retiré")));
            }
            (None, None) => self.poser_parcours(tp, a.rang, req),
        }
    }

    pub(super) fn demander_suppression(&mut self, i: usize) {
        let Some(t) = self.project.toolpaths.get(i) else { return };
        let c = Confirmation::new("Supprimer un parcours", &format!("Supprimer « {} » ?", t.name), "Le dessin n'est pas touché. Annuler (Ctrl+Z) à l'étape Parcours le fait revenir.", "Supprimer");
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
        let t = Texte::new(self.dernier_texte.clone(), centre, trace);
        self.ouvrir(Ouverte::Texte(Box::new(t)), "cnc-texte");
    }

    /// Pose le texte sur un contour à son nom.
    pub(super) fn poser_texte(&mut self, t: Texte, req: &mut Vec<Request>) {
        self.dernier_texte = Some(t.spec.clone());
        let calque = self.sketch.free_layer_name(&format!("Texte {}", t.spec.text));
        match self.sketch.add_strokes("Texte", &calque, &t.traces()) {
            Ok(h) => {
                self.sketch.session.set_selection(h);
                req.push(Request::Status(format!("Texte posé sur le contour « {calque} »")));
            }
            Err(e) => req.push(Request::Status(e)),
        }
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
        let calque = self.sketch.free_layer_name("Boîte");
        match self.sketch.add_strokes("Boîte à tenons", &calque, &v) {
            Ok(h) => {
                self.sketch.session.set_selection(h);
                self.project.stock.size[2] = b.spec.thickness;
                req.push(Request::Status(format!("{} panneaux posés sur le contour « {calque} »", v.len())));
                if b.decouper {
                    let mut tp = self.modele_parcours(PathKind::ContourExterieur);
                    tp.name = format!("Découpe {calque}");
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
                req.push(Request::Status(format!("Banque de machines illisible : {e}")));
                return;
            }
        };
        let num = makercraft_cam::gcode::num;
        let mut v: Vec<MachineDispo> = profils
            .iter()
            .map(|p| {
                let t = p.travel_mm;
                MachineDispo { id: p.id.clone(), nom: p.name.clone(), detail: format!("Courses {} x {} x {} mm, broche jusqu'à {:.0} tr/min, {}", num(t[0]), num(t[1]), num(t[2]), p.spindle_rpm_max, p.controller), atelier: true }
            })
            .collect();
        v.extend(modeles.iter().map(|m| MachineDispo { id: m.id.clone(), nom: m.name.clone(), detail: format!("Broche de {:.0} à {:.0} tr/min, outils jusqu'à {} mm", m.rpm_min, m.rpm_max, num(m.max_diameter_mm)), atelier: false }));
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
                req.push(Request::Status(format!("Banque de machines illisible : {e}")));
                return;
            }
        }
        req.push(Request::Status(format!("Machine du projet : {}", self.project.machine.name)));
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
                Some(LigneOrdre { nom: t.name.clone(), outil: format!("{}Ø {} mm", t.tool.number.map_or_else(String::new, |n| format!("T{n} ")), makercraft_cam::gcode::num(t.tool.diameter)), avant: i + 1, raison: raison.clone() })
            })
            .collect();
        let ordre = c.ordre.iter().map(|(i, _)| *i).collect();
        self.ouvrir(Ouverte::Ordre(ordre, Box::new(Ordre::new(lignes, c.changements, Some(aide::url("cnc.parcours"))))), "cnc-ordre");
    }

    /// Ajoute l'outil d'un parcours aux outils retenus.
    fn retenir_outil(&mut self, t: &PathTool) {
        if !self.project.tools.iter().any(|o| o.same(t)) {
            self.project.tools.push(t.clone());
        }
    }

    /// Enregistre un parcours créé ou réglé.
    pub(super) fn poser_parcours(&mut self, tp: Toolpath, rang: Option<usize>, req: &mut Vec<Request>) {
        self.retenir(&match rang {
            Some(_) => format!("réglages de « {} »", tp.name),
            None => format!("ajout de « {} »", tp.name),
        });
        self.retenir_outil(&tp.tool);
        let nom = tp.name.clone();
        match rang.filter(|i| *i < self.project.toolpaths.len()) {
            Some(i) => {
                self.project.toolpaths[i] = tp;
                self.selected_path = Some(i);
                req.push(Request::Status(format!("Parcours « {nom} » enregistré")));
            }
            None => {
                let i = gamme::place(&self.project, &tp);
                let suivant = self.project.toolpaths.get(i).map(|t| t.name.clone());
                self.project.toolpaths.insert(i, tp);
                self.selected_path = Some(i);
                req.push(Request::Status(match suivant {
                    Some(s) => format!("Parcours « {nom} » ajouté avant « {s} », qui doit passer après lui"),
                    None => format!("Parcours « {nom} » ajouté"),
                }));
            }
        }
    }

    /// Ajoute la fraisure juste avant le perçage qui vient d'être créé ; les deux s'annulent
    /// ensemble.
    pub(super) fn poser_fraisure(&mut self, f: Toolpath, req: &mut Vec<Request>) {
        let Some(i) = self.selected_path.filter(|i| *i < self.project.toolpaths.len()) else { return };
        self.retenir_outil(&f.tool);
        req.push(Request::Status(format!("Trou fraisé : « {} » et « {} » ajoutés", f.name, self.project.toolpaths[i].name)));
        self.project.toolpaths.insert(i, f);
        self.selected_path = Some(i + 1);
    }

    pub(super) fn supprimer_parcours(&mut self, i: usize, req: &mut Vec<Request>) {
        let Some(nom) = self.project.toolpaths.get(i).map(|t| t.name.clone()) else { return };
        self.retenir(&format!("suppression de « {nom} »"));
        self.project.toolpaths.remove(i);
        self.selected_path = None;
        req.push(Request::Status(format!("Parcours « {nom} » supprimé (Ctrl+Z pour annuler)")));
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
            Ouverte::Imbrication(a) => a.as_mut(),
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
            Issue::Annule => {}
            Issue::Termine => match o {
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
                Ouverte::Imbrication(a) => self.poser_imbrication(&a, req),
                Ouverte::Copies(c) => {
                    self.retenir("copies sur la plaque");
                    self.project.grid = Grid { placed: Vec::new(), ..c.grille };
                    self.copie = None;
                    req.push(Request::Status(format!("{} pièce(s) sur la plaque", self.project.grid.count())));
                }
                Ouverte::Ordre(ordre, _) => {
                    self.retenir("ordre des parcours");
                    self.project.toolpaths = ordre.iter().filter_map(|i| self.project.toolpaths.get(*i).cloned()).collect();
                    self.selected_path = None;
                    req.push(Request::Status("Ordre conseillé appliqué (Ctrl+Z pour annuler)".into()));
                }
                Ouverte::Bibliotheque(b) => {
                    self.retenir("outils retenus");
                    self.project.tools = b.choisis();
                    // un outil utilisé par un parcours reste dans la liste
                    self.project.tools = outillage::de_la_piece(&self.project);
                    req.push(Request::Status(format!("{} outil(s) retenu(s) pour la pièce", self.project.tools.len())));
                }
            },
        }
    }
}

/// Format d'un modèle de parcours : version et réglages, sans contours ni lien.
#[derive(serde::Serialize, serde::Deserialize)]
struct ModeleParcours {
    modele_parcours: u32,
    parcours: Toolpath,
}

fn modele_texte(tp: &Toolpath) -> Result<String, String> {
    let parcours = Toolpath { layers: Vec::new(), link: None, ..tp.clone() };
    serde_json::to_string_pretty(&ModeleParcours { modele_parcours: 1, parcours }).map_err(|e| e.to_string())
}

fn modele_lire(texte: &str) -> Result<Toolpath, String> {
    let m: ModeleParcours = serde_json::from_str(texte).map_err(|e| e.to_string())?;
    Ok(Toolpath { layers: Vec::new(), link: None, ..m.parcours })
}

#[cfg(test)]
mod tests_modeles {
    use super::*;

    #[test]
    fn modele_sans_contours_aller_retour() {
        let tp = Toolpath { name: "Poche 6 mm".into(), layers: vec!["Calque 1".into()], depth: 4.5, stepdown: 1.5, link: Some(3), ..Toolpath::default() };
        let t = modele_texte(&tp).unwrap_or_default();
        assert!(!t.contains("Calque 1"));
        let Ok(back) = modele_lire(&t) else { panic!("modèle illisible") };
        assert_eq!(back.name, "Poche 6 mm");
        assert!(back.layers.is_empty());
        assert_eq!(back.link, None);
        assert!((back.depth - 4.5).abs() < 1e-9);
        assert!(modele_lire("{}").is_err());
    }
}
