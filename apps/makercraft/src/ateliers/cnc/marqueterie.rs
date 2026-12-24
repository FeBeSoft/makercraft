//! Fenêtre « Incrustation à la fraise droite » (t279) : l'empreinte et la pièce qui s'y loge,
//! avec les mêmes angles arrondis et un jeu réglable.

use eframe::egui::{ComboBox, Ui, Vec2, vec2};
use makercraft_langue::{t, tf, unites};
use makercraft_assistant_parcours::OutilDispo;
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_c2d::Contour;
use makercraft_cam::gcode::num;
use makercraft_cam::ops::{Emboitage, emboiter};
use makercraft_dao::text::Stroke;
use makercraft_geom::{Bounds2, Vec2 as P2};
use makercraft_mkc::{PathKind, Toolpath};

use super::fenetres::Ouverte;
use super::texte::apercu;
use super::{Cnc, Request, Step};
use crate::aide;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Reglages {
    choisi: usize,
    jeu: f64,
    sur_piece: bool,
    traverse: bool,
    profondeur: f64,
    epaule: f64,
}

pub(super) struct Marqueterie {
    r: Reglages,
    motif: Vec<Contour>,
    outils: Vec<OutilDispo>,
    /// Épaisseur du brut, et bord droit libre du dessin.
    epaisseur: f64,
    libre: f64,
    fait: (Reglages, Emboitage),
}

fn tracer(v: &[Contour], d: P2) -> Vec<Stroke> {
    v.iter().map(|c| Stroke { points: c.points.iter().map(|p| *p + d).collect(), closed: true }).collect()
}

impl Marqueterie {
    fn nouvelle(motif: Vec<Contour>, outils: Vec<OutilDispo>, epaisseur: f64, libre: f64) -> Self {
        let r = Reglages { choisi: 0, jeu: 0.1, sur_piece: true, traverse: false, profondeur: (epaisseur / 2.0).clamp(0.5, 3.0), epaule: 0.0 };
        let mut m = Self { r, motif, outils, epaisseur, libre, fait: (r, Emboitage::default()) };
        // la plus grosse fraise qui entre partout, celles de la pièce et de l'atelier d'abord
        let mut ordre: Vec<usize> = (0..m.outils.len()).collect();
        ordre.sort_by(|a, b| {
            let (a, b) = (&m.outils[*a], &m.outils[*b]);
            (!a.retenu, !a.atelier).cmp(&(!b.retenu, !b.atelier)).then(b.outil.diameter.total_cmp(&a.outil.diameter))
        });
        let premier = ordre.first().copied().unwrap_or(0);
        let entre = |m: &Self, i: usize| m.outils.get(i).is_some_and(|o| emboiter(&m.motif, o.outil.diameter / 2.0, 0.1, true, 0.0).perdu.is_empty());
        m.r.choisi = ordre.into_iter().find(|i| entre(&m, *i)).unwrap_or(premier);
        m.refaire();
        m
    }

    fn rayon(&self) -> f64 {
        self.outils.get(self.r.choisi).map_or(0.0, |o| o.outil.diameter / 2.0)
    }

    fn epaule(&self) -> f64 {
        if self.r.traverse { self.r.epaule } else { 0.0 }
    }

    fn refaire(&mut self) {
        self.fait = (self.r, emboiter(&self.motif, self.rayon(), self.r.jeu, self.r.sur_piece, self.epaule()));
    }

    /// Décalage de la pièce, à droite du dessin.
    fn ecart(&self) -> P2 {
        let mut b = Bounds2::default();
        let e = &self.fait.1;
        e.piece.iter().chain(&e.epaulement).flat_map(|c| &c.points).for_each(|p| b.include(*p));
        P2::new(self.libre + 4.0 * self.rayon() + 5.0 - b.min.x, 0.0)
    }

    fn souci(&self) -> Option<String> {
        if self.outils.is_empty() {
            return Some(t!("Il faut une fraise droite dans la banque d'outils").into());
        }
        if self.fait.1.piece.is_empty() {
            return Some(t!("La fraise est trop grosse pour ce motif").into());
        }
        if !self.r.traverse && self.r.profondeur > self.epaisseur {
            return Some(tf!("Le brut ne fait que {} mm d'épaisseur", num(self.epaisseur)));
        }
        if self.r.traverse && !self.fait.1.ajours.is_empty() {
            return Some(t!("Le motif a un îlot, qui tomberait si l'empreinte traverse").into());
        }
        // au-delà, une bande resterait debout entre les deux passages
        if self.epaule() > 1.8 * self.rayon() {
            return Some(tf!("Épaulement de {} mm au plus avec cette fraise", num(1.8 * self.rayon())));
        }
        None
    }

    /// Parcours de l'empreinte puis de la pièce, sur les calques donnés dans l'ordre : empreinte,
    /// pièce, ajours, épaulement.
    fn parcours(&self, poche: &Toolpath, contour: &Toolpath, calques: [&str; 4]) -> Vec<Toolpath> {
        let Some(o) = self.outils.get(self.r.choisi) else { return Vec::new() };
        let regler = |modele: &Toolpath, nom: &str, kind: PathKind, calque: &str, depuis: f64, fond: f64, ponts: bool| {
            let mut tp = Toolpath {
                name: nom.into(),
                kind,
                layers: vec![calque.to_owned()],
                start_depth: depuis,
                depth: fond,
                tool: o.outil.clone(),
                ..modele.clone()
            };
            if let Some(c) = &o.coupe {
                (tp.stepdown, tp.feed, tp.plunge, tp.rpm) = (c.stepdown, c.feed, c.plunge, c.rpm);
                tp.stepover = c.stepover.unwrap_or(tp.stepover);
            }
            tp.stepover = tp.stepover.min(o.outil.diameter * 0.5);
            tp.tabs.enabled = ponts;
            tp
        };
        let (e, h) = (&self.fait.1, self.epaisseur);
        let mut v = Vec::new();
        if self.r.traverse {
            v.push(regler(contour, t!("Empreinte"), PathKind::ContourInterieur, calques[0], 0.0, h, true));
        } else {
            v.push(regler(poche, t!("Empreinte"), PathKind::Poche, calques[0], 0.0, self.r.profondeur, false));
        }
        if !e.ajours.is_empty() {
            v.push(regler(contour, t!("Pièce, ajours"), PathKind::ContourInterieur, calques[2], 0.0, h, false));
        }
        if e.epaulement.is_empty() {
            v.push(regler(contour, t!("Pièce, tour"), PathKind::ContourExterieur, calques[1], 0.0, h, true));
        } else {
            // le haut entre dans la plaque ; le pied garde un tiers de l'épaisseur, 1 mm au moins
            let haut = h - (h / 3.0).max(1.0);
            v.push(regler(contour, t!("Pièce, tour"), PathKind::ContourExterieur, calques[1], 0.0, haut, false));
            v.push(regler(contour, t!("Pièce, épaulement"), PathKind::ContourExterieur, calques[3], haut, h, true));
        }
        v
    }
}

impl Assistant for Marqueterie {
    fn titre(&self) -> String {
        t!("Incrustation à la fraise droite").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("marqueterie", t!("Réglages"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Une empreinte et la pièce qui s'y loge, faites avec la même fraise.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        champs::ligne(ui, st, t!("Fraise"), |ui| {
            let nom = |o: &OutilDispo| format!("{} (Ø {})", makercraft_langue::banque(&o.outil.name), unites::nombre(o.outil.diameter));
            let montre = self.outils.get(self.r.choisi).map(nom).unwrap_or_default();
            ComboBox::from_id_salt("marqueterie-outil").width(300.0).selected_text(montre).show_ui(ui, |ui| {
                for (i, o) in self.outils.iter().enumerate() {
                    ui.selectable_value(&mut self.r.choisi, i, nom(o));
                }
            });
        });
        champs::ligne(ui, st, t!("Jeu entre les bords"), |ui| champs::nombre(ui, &mut self.r.jeu, 0.0, 2.0, "mm"));
        champs::ligne(ui, st, t!("Ce jeu"), |ui| champs::coche(ui, st, &mut self.r.sur_piece, t!("Se retire de la pièce"), t!("Agrandit l'empreinte")));
        champs::ligne(ui, st, t!("Empreinte"), |ui| champs::coche(ui, st, &mut self.r.traverse, t!("Traverse la plaque"), t!("En poche")));
        if self.r.traverse {
            champs::ligne(ui, st, t!("Épaulement au pied"), |ui| champs::nombre(ui, &mut self.r.epaule, 0.0, 20.0, t!("mm, 0 : aucun")));
        } else {
            champs::ligne(ui, st, t!("Profondeur"), |ui| champs::nombre(ui, &mut self.r.profondeur, 0.2, 100.0, "mm"));
        }
        if self.fait.0 != self.r {
            self.refaire();
        }
        if self.epaule() > 0.0 {
            let haut = self.epaisseur - (self.epaisseur / 3.0).max(1.0);
            let note = tf!("La pièce entre par-dessous sur {} mm : la plaque qui reçoit doit avoir cette épaisseur.", num(haut));
            champs::note(ui, st, &note);
        }
        if !self.fait.1.perdu.is_empty() {
            champs::alerte(ui, st, &tf!("{} endroit(s) du motif plus étroits que la fraise seront perdus.", self.fait.1.perdu.len()));
        }
        if let Some(e) = self.souci() {
            champs::alerte(ui, st, &e);
        }
        let (e, d) = (&self.fait.1, self.ecart());
        let mut v = tracer(&e.empreinte, P2::ZERO);
        [&e.piece, &e.ajours, &e.epaulement].iter().for_each(|c| v.extend(tracer(c, d)));
        apercu(ui, st, 230.0, &v, None);
        champs::note(ui, st, t!("À gauche l'empreinte, à droite la pièce. Dans un autre bois, n'activez que les parcours de l'une à la fois."));
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.souci()
    }

    fn aide(&self, _etape: &str) -> Aide {
        let texte = t!("Les angles sont arrondis au rayon de la fraise sur les deux pièces, pour qu'elles s'emboîtent sans retouche.").to_owned();
        Aide { texte, page: Some(aide::url("cnc.marqueterie")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Créer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.refaire();
        self.souci().map_or(Ok(()), Err)
    }

    fn taille(&self) -> Vec2 {
        vec2(700.0, 660.0)
    }
}

impl Cnc {
    pub(super) fn ouvrir_marqueterie(&mut self, req: &mut Vec<Request>) {
        let motif: Vec<Contour> = self.motif().1.into_iter().map(|s| Contour { points: s.points, closed: true }).collect();
        if motif.is_empty() {
            req.push(Request::Status(t!("Incrustation : sélectionnez d'abord le motif, en formes fermées").into()));
            return;
        }
        let mut b = Bounds2::default();
        self.sketch.all_contours(0.05).iter().flat_map(|p| &p.points).for_each(|p| b.include(*p));
        let mut outils = self.contexte().outils;
        outils.retain(|o| o.outil.kind == "flat" && o.souci.is_none());
        let m = Marqueterie::nouvelle(motif, outils, self.project.stock.size[2], b.max.x);
        self.ouvrir(Ouverte::Marqueterie(Box::new(m)), "cnc-marqueterie");
    }

    pub(super) fn poser_marqueterie(&mut self, m: &Marqueterie, req: &mut Vec<Request>) {
        let (e, d) = (&m.fait.1, m.ecart());
        let mut noms: [String; 4] = Default::default();
        let mut dehors = false;
        let r = self.stock_rect();
        let poses =
            [(t!("Empreinte"), &e.empreinte, P2::ZERO), (t!("Pièce"), &e.piece, d), (t!("Pièce ajours"), &e.ajours, d), (t!("Pièce épaulement"), &e.epaulement, d)];
        for (nom, (base, v, d)) in noms.iter_mut().zip(poses) {
            if v.is_empty() {
                continue;
            }
            *nom = self.sketch.free_layer_name(base);
            let v = tracer(v, d);
            dehors |= v.iter().flat_map(|s| &s.points).any(|p| p.x < r[0] || p.y < r[1] || p.x > r[2] || p.y > r[3]);
            if let Err(e) = self.sketch.add_strokes(t!("Incrustation droite"), nom, &v) {
                req.push(Request::Status(e));
                return;
            }
        }
        let (poche, contour) = (self.modele_parcours(PathKind::Poche), self.modele_parcours(PathKind::ContourExterieur));
        self.retenir("incrustation");
        for mut tp in m.parcours(&poche, &contour, [&noms[0], &noms[1], &noms[2], &noms[3]]) {
            self.conseiller_ponts(&mut tp);
            self.retenir_outil(&tp.tool);
            self.project.toolpaths.push(tp);
        }
        self.selected_path = Some(self.project.toolpaths.len() - 1);
        self.step = Step::Parcours;
        let suite = if dehors { t!(". La pièce sort du brut : déplacez-la ou agrandissez la plaque") } else { "" };
        req.push(Request::Status(tf!("Incrustation droite : parcours de l'empreinte et de la pièce ajoutés{suite}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_socket_and_its_part_are_ready_to_cut() {
        let mut c = Cnc::default();
        c.project.stock.size = [200.0, 100.0, 9.0];
        let r = c.stock_rect();
        let l = [(20.0, 20.0), (60.0, 20.0), (60.0, 40.0), (40.0, 40.0), (40.0, 60.0), (20.0, 60.0)];
        let motif = Stroke { points: l.iter().map(|p| P2::new(r[0] + p.0, r[1] + p.1)).collect(), closed: true };
        let h = c.sketch.add_strokes("essai", "Motif", &[motif]).unwrap_or_else(|e| panic!("{e}"));
        let mut req = Vec::new();
        for (traverse, noms) in [(false, vec!["Empreinte", "Pièce, tour"]), (true, vec!["Empreinte", "Pièce, tour", "Pièce, épaulement"])] {
            c.project.toolpaths.clear();
            c.sketch.session.set_selection(h.clone());
            c.command("cnc.marqueterie", &mut req);
            let Some((Ouverte::Marqueterie(mut m), _)) = c.fenetre.take() else { panic!("fenêtre") };
            (m.r.traverse, m.r.epaule) = (traverse, 1.0);
            assert_eq!(m.terminer(), Ok(()));
            c.poser_marqueterie(&m, &mut req);
            assert_eq!(c.project.toolpaths.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), noms);
            let b = c.built();
            assert!(b.paths.iter().all(|p| p.warnings.is_empty()), "{:?}", b.paths);
            assert_eq!(b.job.groups.iter().map(|g| g.ops.len()).sum::<usize>(), noms.len());
        }
    }
}
