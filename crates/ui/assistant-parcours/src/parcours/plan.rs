//! Aperçu du dessin à l'étape du contour (t416) : les contours choisis ressortent, un clic sur
//! un tracé choisit son contour.

use eframe::egui::{Align2,  CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Response, RichText, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use makercraft_assistant_ui::{Style, champs};
use makercraft_langue::{t, tf};
use makercraft_mkc::{PathKind, Toolpath};

use super::Parcours;
use crate::coupe::apercu;
use crate::outils::{Calque, Trace, cote};

/// Un tracé est pris jusqu'à cette distance de la souris (pixels).
const PRISE: f32 = 9.0;

/// Passage du dessin (mm, Y vers le haut) à l'écran.
struct Cadre {
    k: f32,
    centre: (f64, f64),
    milieu: Pos2,
}

impl Cadre {
    fn nouveau(calques: &[Calque], r: Rect) -> Option<Self> {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in calques.iter().flat_map(|c| &c.traces).flat_map(|t| &t.points) {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
        if b[0] > b[2] {
            return None;
        }
        let (l, h) = ((b[2] - b[0]).max(1.0) as f32, (b[3] - b[1]).max(1.0) as f32);
        Some(Self { k: (r.width() / l).min(r.height() / h), centre: ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0), milieu: r.center() })
    }

    fn ecran(&self, p: [f64; 2]) -> Pos2 {
        self.milieu + vec2((p[0] - self.centre.0) as f32 * self.k, (self.centre.1 - p[1]) as f32 * self.k)
    }

    fn ligne(&self, t: &Trace) -> Vec<Pos2> {
        t.points.iter().map(|p| self.ecran(*p)).collect()
    }
}

/// Distance d'un point à une ligne brisée.
fn distance(p: Pos2, v: &[Pos2], ferme: bool) -> f32 {
    let bout = |a: Pos2, b: Pos2| {
        let (d, q) = (b - a, p - a);
        let u = if d.length_sq() > 1e-6 { (q.dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
        (q - d * u).length()
    };
    let retour = v.last().zip(v.first()).filter(|_| ferme).map(|(a, b)| bout(*a, *b));
    v.windows(2).map(|w| bout(w[0], w[1])).chain(retour).fold(f32::MAX, f32::min)
}

/// Dessin entier dans `h` pixels de haut ; `pris` dit quels tracés seront usinés. Renvoie le
/// calque cliqué.
fn plan(ui: &mut Ui, st: &Style, calques: &[Calque], h: f32, pris: impl Fn(&Calque, &Trace) -> bool) -> (Response, Option<usize>) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, CornerRadius::same(8), st.fond);
    p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, st.filet), StrokeKind::Inside);
    let Some(cadre) = Cadre::nouveau(calques, r.shrink(18.0)) else { return (resp, None) };
    let vise = resp.hover_pos().and_then(|s| {
        calques
            .iter()
            .enumerate()
            .flat_map(|(i, c)| c.traces.iter().map(move |t| (i, t)))
            .map(|(i, t)| (i, distance(s, &cadre.ligne(t), t.ferme)))
            .filter(|(_, d)| *d < PRISE)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    });
    // les tracés choisis en dernier, par-dessus les autres
    for dessus in [false, true] {
        for (i, c) in calques.iter().enumerate() {
            for t in c.traces.iter().filter(|t| pris(c, t) == dessus) {
                let v = cadre.ligne(t);
                if dessus && t.cercle.is_some() {
                    p.add(Shape::convex_polygon(v.clone(), Style::alpha(st.accent, 0.25), Stroke::NONE));
                }
                let couleur = if dessus { st.accent } else if vise == Some(i) { st.texte } else { st.discret };
                let trait_ = Stroke::new(if dessus || vise == Some(i) { 2.2 } else { 1.0 }, couleur);
                p.add(if t.ferme { Shape::closed_line(v, trait_) } else { Shape::line(v, trait_) });
            }
        }
    }
    let clic = vise.filter(|_| resp.clicked());
    let resp = match vise {
        Some(i) => resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&calques[i].nom),
        None => resp,
    };
    (resp, clic)
}

impl Parcours {
    /// Le tracé `t` du calque `c` est-il usiné par ce parcours ?
    fn usine(&self, c: &Calque, t: &Trace) -> bool {
        self.tp.layers.contains(&c.nom)
            && match (self.tp.kind, t.cercle) {
                (PathKind::Percage, None) => false,
                (PathKind::Percage, Some(d)) => self.tp.drill.only.is_none_or(|o| (o - d).abs() < 0.03),
                _ => true,
            }
    }

    /// Choisit ou retire le calque `i`. Un perçage n'en prend qu'un.
    pub(super) fn basculer_calque(&mut self, i: usize) {
        let Some(nom) = self.ctx.calques.get(i).map(|c| c.nom.clone()) else { return };
        if self.tp.kind == PathKind::Percage {
            if self.tp.layers == [nom.clone()] {
                return;
            }
            self.tp.layers = vec![nom];
            self.tp.drill.only = None;
        } else if self.tp.layers.contains(&nom) {
            self.tp.layers.retain(|l| *l != nom);
        } else {
            self.tp.layers.push(nom);
        }
        self.contour_change();
    }

    /// Autre contour ou autres cercles : diamètre du dessin, et outil proposé à la création.
    pub(super) fn contour_change(&mut self) {
        if self.tp.kind == PathKind::Percage && self.diametre_libre() {
            self.tp.drill.diameter = None;
        }
        if self.rang.is_none() {
            self.proposer_outil();
        }
    }

    /// Illustration de l'étape du contour : le dessin, et ce qui sera usiné.
    pub(super) fn apercu_contour(&mut self, ui: &mut Ui, st: &Style) {
        ui.label(RichText::new(t!("Aperçu du dessin")).font(FontId::new(14.0, FontFamily::Name("bold".into()))).color(st.texte));
        ui.add_space(4.0);
        let h = (ui.available_height() - 74.0).max(160.0);
        let (_, clic) = plan(ui, st, &self.ctx.calques, h, |c, t| self.usine(c, t));
        ui.add_space(6.0);
        let n = self.ctx.calques.iter().flat_map(|c| c.traces.iter().map(move |t| (c, t))).filter(|(c, t)| self.usine(c, t)).count();
        let dit = if self.tp.kind == PathKind::Percage { tf!("{n} trou(s) à percer, en orange.") } else { tf!("{n} tracé(s) à usiner, en orange.") };
        ui.label(RichText::new(dit).size(12.5).color(if n > 0 { st.accent } else { st.faible }));
        champs::note(ui, st, t!("Un clic sur un tracé choisit son contour."));
        if let Some(i) = clic {
            self.basculer_calque(i);
        }
    }

    /// Illustration des autres étapes : la vue en coupe ou le dessin, un clic passe de l'une à
    /// l'autre. L'étape des ponts montre la coupe et la vue de dessus ensemble.
    pub(super) fn apercu_parcours(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let gras = FontId::new(14.0, FontFamily::Name("bold".into()));
        let titre = |ui: &mut Ui, t: &str| ui.label(RichText::new(t).font(gras.clone()).color(st.texte));
        if etape == "ponts" {
            let h = ((ui.available_height() - 70.0) / 2.0).max(150.0);
            titre(ui, t!("Vue en coupe"));
            apercu(ui, st, &self.tp, self.ctx.epaisseur, None, h.min(260.0));
            ui.add_space(8.0);
            titre(ui, t!("Vue de dessus"));
            ponts_de_dessus(ui, st, &self.tp, h);
            return;
        }
        let dessin = self.tp.kind != PathKind::Surfacage && self.ctx.calques.iter().any(|c| !c.traces.is_empty());
        ui.horizontal(|ui| {
            titre(ui, t!("Aperçu"));
            if dessin {
                ui.selectable_value(&mut self.relief, false, t!("Vue en coupe"));
                ui.selectable_value(&mut self.relief, true, t!("Dessin"));
            }
        });
        ui.add_space(4.0);
        let h = (ui.available_height() - 60.0).max(160.0);
        if dessin && self.relief {
            let (resp, _) = plan(ui, st, &self.ctx.calques, h, |c, t| self.usine(c, t));
            if resp.clicked() {
                self.relief = false;
            }
        } else {
            let cadre = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), h.min(420.0)));
            apercu(ui, st, &self.tp, self.ctx.epaisseur, None, h.min(420.0));
            if dessin {
                let clic = ui.interact(cadre, ui.scope_id().with("parcours-vue"), Sense::click());
                if clic.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(t!("Un clic : le dessin")).clicked() {
                    self.relief = true;
                }
            }
        }
        ui.add_space(6.0);
        let (n, d) = (super::passes(&self.tp), super::ebauche(&self.tp));
        champs::note(ui, st, &tf!("{n} passe(s), {} mm de profondeur.", cote(d)));
    }
}

/// Place de `n` ponts autour d'un rectangle : le milieu de chaque côté, puis les grands côtés.
/// Chaque pont est dit par son côté (haut, bas, gauche, droite) et sa place le long de lui.
fn places(n: usize) -> Vec<(usize, f32)> {
    let mut par_cote = [0_usize; 4];
    for i in 0..n {
        // au-delà de quatre, deux de plus par grand côté avant de garnir les petits
        let cote = if i < 4 { i } else if (i - 4) % 6 < 4 { (i - 4) % 2 } else { 2 + (i - 4) % 2 };
        par_cote[cote] += 1;
    }
    par_cote.iter().enumerate().flat_map(|(c, k)| (0..*k).map(move |i| (c, (i as f32 + 0.5) / *k as f32))).collect()
}

/// Schéma vu de dessus (t387) : la pièce, la saignée de la fraise autour, et les ponts qui la
/// retiennent. La pièce est un rectangle d'exemple ; saignée et ponts sont à la même échelle.
fn ponts_de_dessus(ui: &mut Ui, st: &Style, tp: &Toolpath, h: f32) {
    const VUS: usize = 12;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let n = if tp.tabs.enabled { tp.tabs.count.map_or(4, |n| n as usize) } else { 0 };
    let resume = if n > 0 { tf!("Vue de dessus : {n} ponts de {} mm de large", cote(tp.tabs.width)) } else { t!("Vue de dessus : aucun pont").to_owned() };
    resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, &resume));
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let matiere = Style::melange(st.carte, st.texte, 0.22);
    p.rect_filled(r, CornerRadius::same(6), matiere);
    let interieur = tp.kind == PathKind::ContourInterieur;
    let piece = Rect::from_center_size(r.center() + vec2(0.0, 4.0), vec2(r.width() * 0.62, r.height() * 0.46));
    let mm = (26.0 / tp.tool.diameter.max(0.1)).min(60.0 / tp.tabs.width.max(0.1)) as f32;
    let (saignee, large) = (tp.tool.diameter as f32 * mm, tp.tabs.width as f32 * mm);
    let bord = piece.expand(saignee / 2.0);
    p.rect_stroke(bord, CornerRadius::same(2), Stroke::new(saignee, st.carte), StrokeKind::Middle);
    p.rect_stroke(piece, CornerRadius::ZERO, Stroke::new(1.4, st.accent), StrokeKind::Middle);
    p.rect_stroke(piece.expand(saignee), CornerRadius::same(4), Stroke::new(1.4, st.accent), StrokeKind::Middle);
    let petit = FontId::new(12.0, FontFamily::Proportional);
    for (c, t) in places(n.min(VUS)) {
        let (centre, taille) = match c {
            0 => (pos2(piece.left() + piece.width() * t, bord.top()), vec2(large, saignee)),
            1 => (pos2(piece.left() + piece.width() * t, bord.bottom()), vec2(large, saignee)),
            2 => (pos2(bord.left(), piece.top() + piece.height() * t), vec2(saignee, large)),
            _ => (pos2(bord.right(), piece.top() + piece.height() * t), vec2(saignee, large)),
        };
        p.rect_filled(Rect::from_center_size(centre, taille + vec2(2.0, 2.0)), CornerRadius::ZERO, st.accent);
    }
    // la fraise, dans un coin de la saignée
    p.circle(bord.right_top(), saignee / 2.0, Style::alpha(st.bleu, 0.35), Stroke::new(1.4, st.bleu));
    let (dedans, dehors) = if interieur { (t!("chute"), t!("pièce")) } else { (t!("pièce"), t!("chute")) };
    p.text(piece.center(), Align2::CENTER_CENTER, dedans, petit.clone(), st.texte);
    p.text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, dehors, petit.clone(), st.texte);
    p.text(r.right_top() + vec2(-8.0, 6.0), Align2::RIGHT_TOP, tf!("fraise Ø {} mm", cote(tp.tool.diameter)), petit.clone(), st.bleu);
    if n > 0 {
        let texte = if tp.tabs.points.is_some() {
            tf!("ponts de {} mm, placés à la main", cote(tp.tabs.width))
        } else if tp.tabs.count.is_some() {
            tf!("{n} ponts de {} mm", cote(tp.tabs.width))
        } else {
            tf!("ponts de {} mm, tous les {} mm", cote(tp.tabs.width), cote(tp.tabs.spacing))
        };
        p.text(pos2(r.center().x, r.bottom() - 6.0), Align2::CENTER_BOTTOM, texte, petit, st.accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_trace_is_found_across_the_closing_side() {
        let v = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        assert!((distance(pos2(-2.0, 5.0), &v, true) - 2.0).abs() < 1e-4);
        assert!(distance(pos2(-2.0, 5.0), &v, false) > 5.0);
    }

    #[test]
    fn four_tabs_sit_in_the_middle_of_each_side_and_more_go_to_the_long_ones() {
        assert_eq!(places(4), [(0, 0.5), (1, 0.5), (2, 0.5), (3, 0.5)]);
        let six = places(6);
        assert_eq!(six.iter().filter(|p| p.0 < 2).count(), 4);
        assert_eq!(places(10).len(), 10);
    }
}
