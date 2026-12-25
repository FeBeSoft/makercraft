//! Étape du type de parcours (t417) : une vignette par type, comme pour le perçage. Le gris est
//! la matière, l'orange ce qui est usiné, le bleu l'outil.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use makercraft_assistant_ui::dessins::Etat;
use makercraft_assistant_ui::{Style, champs};
use makercraft_langue::t;
use makercraft_mkc::PathKind;

use super::Parcours;

/// Types proposés : le perçage, le surfaçage et le relief ont leur propre entrée.
const TYPES: [PathKind; 8] = [
    PathKind::ContourExterieur,
    PathKind::ContourInterieur,
    PathKind::SurLeTrait,
    PathKind::Poche,
    PathKind::Gravure,
    PathKind::GravureV,
    PathKind::Chanfrein,
    PathKind::Texture,
];

/// Profondeur d'un parcours neuf dans une plaque de `epaisseur` mm.
pub fn profondeur_usuelle(kind: PathKind, epaisseur: f64) -> f64 {
    match kind {
        PathKind::Gravure | PathKind::Surfacage => 0.5,
        PathKind::Poche => 2.0,
        // un tracé ouvert est suivi à cette profondeur : jamais à travers une plaque mince
        PathKind::GravureV => (epaisseur / 3.0).clamp(0.2, 3.0),
        PathKind::Chanfrein => 1.5,
        PathKind::Texture => 1.0,
        PathKind::Relief3d => epaisseur / 3.0,
        _ => epaisseur,
    }
}

fn detail(k: PathKind) -> &'static str {
    match k {
        PathKind::ContourExterieur => t!("découper la pièce"),
        PathKind::ContourInterieur => t!("découper un trou"),
        PathKind::SurLeTrait => t!("fraise centrée"),
        PathKind::Poche => t!("vider l'intérieur"),
        PathKind::Gravure => t!("trait fin"),
        PathKind::GravureV => t!("largeur variable"),
        PathKind::Chanfrein => t!("casser l'arête"),
        _ => t!("coups de gouge"),
    }
}

fn explication(k: PathKind) -> &'static str {
    match k {
        PathKind::ContourExterieur => t!("La fraise passe autour du tracé : la pièce garde ses cotes. Des ponts la retiennent jusqu'à la fin."),
        PathKind::ContourInterieur => t!("La fraise passe à l'intérieur du tracé : l'ouverture a les cotes du dessin."),
        PathKind::SurLeTrait => t!("Le centre de la fraise suit le tracé, ouvert ou fermé : la saignée fait la largeur de la fraise."),
        PathKind::Poche => t!("Tout l'intérieur du tracé est vidé, à une profondeur constante."),
        PathKind::Gravure => t!("La pointe suit le tracé, à faible profondeur : textes, repères, dessins au trait."),
        PathKind::GravureV => t!("Une fraise en V descend plus ou moins selon la largeur de la forme : les lettres gardent leurs angles vifs."),
        PathKind::Chanfrein => t!("Une fraise en V abat l'arête du contour, à la largeur demandée."),
        _ => t!("Des coups alignés, plus ou moins longs, donnent un fond travaillé à la main."),
    }
}

/// Carte cliquable : un dessin, un titre et une ligne de détail. `large` : largeur (pixels).
pub(super) fn carte(ui: &mut Ui, st: &Style, titre: &str, detail: &str, choisi: bool, large: f32, dessin: impl FnOnce(&Painter, Rect, Etat)) -> egui::Response {
    let cote = (large - 56.0).clamp(84.0, 116.0);
    let (r, resp) = ui.allocate_exact_size(vec2(large, cote + 48.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, choisi, titre));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let etat = Etat::de(&resp, true);
    let place = r;
    let r = etat.place(r);
    let p = ui.painter();
    let fond = if choisi { st.accent_doux } else if etat != Etat::Normal { st.survol } else { st.carte };
    p.rect_filled(r, CornerRadius::same(10), fond);
    p.rect_stroke(r, CornerRadius::same(10), Stroke::new(if choisi { 1.6 } else { 1.0 }, if choisi { st.accent } else { st.filet }), StrokeKind::Inside);
    if resp.has_focus() {
        p.rect_stroke(place, CornerRadius::same(10), Stroke::new(1.5, st.texte), StrokeKind::Outside);
    }
    dessin(p, Rect::from_min_size(pos2(r.center().x - cote / 2.0, r.top() + 4.0), vec2(cote, cote)), etat);
    let gras = FontId::new(13.5, FontFamily::Name("bold".into()));
    p.text(pos2(r.center().x, r.bottom() - 34.0), Align2::CENTER_CENTER, titre, gras, if choisi { st.accent } else { st.texte });
    p.text(pos2(r.center().x, r.bottom() - 16.0), Align2::CENTER_CENTER, detail, FontId::new(12.0, FontFamily::Proportional), st.faible);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Rangées de trois cartes sur toute la largeur ; `une` dessine la carte de rang donné et dit si
/// elle est cliquée.
pub(super) fn rangees(ui: &mut Ui, n: usize, mut une: impl FnMut(&mut Ui, usize, f32) -> bool) -> Option<usize> {
    const ECART: f32 = 8.0;
    let large = ((ui.available_width() - 2.0 * ECART) / 3.0).floor().clamp(120.0, 190.0);
    let mut pris = None;
    for debut in (0..n).step_by(3) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = ECART;
            for i in debut..n.min(debut + 3) {
                if une(ui, i, large) {
                    pris = Some(i);
                }
            }
        });
    }
    pris
}

fn dessiner(p: &Painter, z: Rect, k: PathKind, matiere: Color32, usine: Color32, outil: Color32, trait_: Color32) {
    let a = |x: f32, y: f32| pos2(z.left() + x * z.width(), z.top() + y * z.height());
    let bloc = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(a(x0, y0), a(x1, y1));
    let plein = |r: Rect, c: Color32| {
        p.rect_filled(r, CornerRadius::same(3), c);
    };
    let saignee = z.width() * 0.09;
    let fraise = |c: Pos2| {
        p.circle(c, saignee * 0.62, Style::alpha(outil, 0.45), Stroke::new(1.6, outil));
    };
    let ligne = |v: Vec<Pos2>, l: f32, c: Color32| {
        p.add(Shape::line(v, Stroke::new(l, c)));
    };
    let anneau = |r: Rect| {
        p.rect_stroke(r, CornerRadius::same(5), Stroke::new(saignee, usine), StrokeKind::Middle);
    };
    // une vague, pour ce qui suit un trait
    let vague = |y: f32, h: f32| (0..=24).map(|i| i as f32 / 24.0).map(|t| a(0.2 + 0.6 * t, y - h * (t * std::f32::consts::TAU).sin())).collect::<Vec<_>>();
    match k {
        PathKind::ContourExterieur => {
            plein(bloc(0.28, 0.28, 0.72, 0.72), matiere);
            anneau(bloc(0.235, 0.235, 0.765, 0.765));
            fraise(a(0.765, 0.5));
        }
        PathKind::ContourInterieur => {
            plein(bloc(0.1, 0.1, 0.9, 0.9), matiere);
            anneau(bloc(0.325, 0.325, 0.675, 0.675));
            fraise(a(0.675, 0.5));
        }
        PathKind::SurLeTrait => {
            plein(bloc(0.1, 0.1, 0.9, 0.9), matiere);
            ligne(vague(0.5, 0.2), saignee, usine);
            ligne(vague(0.5, 0.2), 1.2, trait_);
            fraise(a(0.5, 0.5));
        }
        PathKind::Poche => {
            plein(bloc(0.1, 0.1, 0.9, 0.9), matiere);
            plein(bloc(0.25, 0.25, 0.75, 0.75), usine);
            fraise(a(0.33, 0.33));
        }
        PathKind::Gravure => {
            plein(bloc(0.1, 0.1, 0.9, 0.9), matiere);
            ligne(vague(0.38, 0.14), 2.6, usine);
            ligne(vague(0.66, 0.1), 2.6, usine);
            p.circle_filled(a(0.8, 0.38), 3.6, outil);
        }
        PathKind::GravureV => {
            plein(bloc(0.08, 0.42, 0.92, 0.88), matiere);
            p.add(Shape::convex_polygon(vec![a(0.3, 0.42), a(0.7, 0.42), a(0.5, 0.72)], usine, Stroke::NONE));
            p.add(Shape::closed_line(vec![a(0.36, 0.08), a(0.64, 0.08), a(0.64, 0.51), a(0.5, 0.72), a(0.36, 0.51)], Stroke::new(1.8, outil)));
        }
        PathKind::Chanfrein => {
            p.add(Shape::convex_polygon(vec![a(0.08, 0.42), a(0.46, 0.42), a(0.64, 0.6), a(0.64, 0.88), a(0.08, 0.88)], matiere, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![a(0.46, 0.42), a(0.64, 0.42), a(0.64, 0.6)], usine, Stroke::NONE));
            p.add(Shape::closed_line(vec![a(0.44, 0.08), a(0.98, 0.08), a(0.98, 0.4), a(0.71, 0.67), a(0.44, 0.4)], Stroke::new(1.8, outil)));
        }
        _ => {
            plein(bloc(0.1, 0.1, 0.9, 0.9), matiere);
            for (x, y, l) in [(0.18, 0.24, 0.24), (0.52, 0.24, 0.3), (0.26, 0.4, 0.34), (0.68, 0.4, 0.14), (0.18, 0.56, 0.18), (0.44, 0.56, 0.36), (0.24, 0.72, 0.28), (0.6, 0.72, 0.2)] {
                ligne(vec![a(x, y), a(x + l, y)], 4.0, usine);
            }
            p.circle_filled(a(0.8, 0.56), 4.4, outil);
        }
    }
}

/// Vignettes de types de parcours, pour une fenêtre qui en propose un ensuite (t359). La dernière,
/// `None`, s'en tient au dessin. Renvoie le nouveau choix.
pub fn cartes_types(ui: &mut Ui, st: &Style, types: &[PathKind], choisi: Option<PathKind>) -> Option<Option<PathKind>> {
    let pris = rangees(ui, types.len() + 1, |ui, i, large| {
        let k = types.get(i).copied();
        let encres = [Style::melange(st.carte, st.texte, 0.24), st.accent, st.bleu, st.texte];
        let (titre, note) = k.map_or((t!("Seulement le dessin"), t!("aucun parcours")), |k| (k.label(), detail(k)));
        carte(ui, st, titre, note, k == choisi, large, |p, z, etat| {
            let [m, u, o, t] = encres.map(|c| etat.teinte(c, st.faible));
            match k {
                Some(k) => dessiner(p, z, k, m, u, o, t),
                None => {
                    p.rect_filled(z.shrink(z.width() * 0.16), CornerRadius::same(3), m);
                    let a = |x: f32, y: f32| pos2(z.left() + x * z.width(), z.top() + y * z.height());
                    for v in [vec![a(0.36, 0.68), a(0.5, 0.32), a(0.64, 0.68)], vec![a(0.41, 0.56), a(0.59, 0.56)]] {
                        p.add(Shape::line(v, Stroke::new(1.8, t)));
                    }
                }
            }
        })
        .clicked()
    });
    ui.add_space(6.0);
    let choix = pris.map(|i| types.get(i).copied());
    if let Some(k) = choix.unwrap_or(choisi) {
        champs::note(ui, st, explication(k));
    }
    choix
}

impl Parcours {
    pub(super) fn a_types(&self) -> bool {
        TYPES.contains(&self.tp.kind)
    }

    /// Change le type du parcours. À la création, la profondeur, les ponts et l'outil proposé
    /// suivent ; en réglages, ce qui a été choisi reste.
    pub(super) fn choisir_genre(&mut self, k: PathKind) {
        if k == self.tp.kind {
            return;
        }
        let avant = self.tp.kind;
        self.tp.kind = k;
        if self.rang.is_some() {
            return;
        }
        // « Poche 1 » suit le type ; un nom choisi reste
        if let Some(suite) = self.tp.name.strip_prefix(avant.label()) {
            self.tp.name = format!("{}{suite}", k.label());
        }
        self.tp.depth = profondeur_usuelle(k, self.ctx.epaisseur);
        self.tp.tabs.enabled = k == PathKind::ContourExterieur;
        self.ponts_suivis = self.tp.tabs.enabled && self.tp.tabs.points.is_none();
        self.outil_choisi = false;
        self.proposer_outil();
    }

    pub(super) fn page_type(&mut self, ui: &mut Ui, st: &Style) {
        let actuel = self.tp.kind;
        let pris = rangees(ui, TYPES.len(), |ui, i, large| {
            let k = TYPES[i];
            let encres = [Style::melange(st.carte, st.texte, 0.24), st.accent, st.bleu, st.texte];
            carte(ui, st, k.label(), detail(k), k == actuel, large, |p, z, etat| {
                let [m, u, o, t] = encres.map(|c| etat.teinte(c, st.faible));
                dessiner(p, z, k, m, u, o, t);
            })
            .clicked()
        });
        if let Some(i) = pris {
            self.choisir_genre(TYPES[i]);
        }
        ui.add_space(6.0);
        champs::note(ui, st, explication(self.tp.kind));
        if self.rang.is_some() {
            champs::note(ui, st, t!("Un autre type garde l'outil et la profondeur déjà réglés : à revoir aux étapes suivantes."));
        }
    }
}
