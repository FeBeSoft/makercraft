//! Fenêtres « Texte à usiner » et « Boîte à entures » : réglages, aperçu, puis pose dans le
//! dessin. Les calculs sont dans `makercraft-dao` (`text`, `fingers`).

use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Sense, Stroke as Trait, Ui, Vec2, vec2};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_dao::fingers::{self, BoxSpec, Fingers, Lid};
use makercraft_dao::text::{self, Align, Font, Stroke, Support, TextSpec};
use makercraft_geom::Vec2 as P2;

use crate::aide;

/// Aperçu de tracés dans un cadre de hauteur `h`, à l'échelle.
pub(super) fn apercu(ui: &mut Ui, st: &Style, h: f32, traces: &[Stroke], fond: Option<&Stroke>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, CornerRadius::same(8), st.carte);
    let all = || traces.iter().chain(fond).flat_map(|s| &s.points);
    let (mut lo, mut hi) = (P2::new(f64::MAX, f64::MAX), P2::new(f64::MIN, f64::MIN));
    for q in all() {
        lo = P2::new(lo.x.min(q.x), lo.y.min(q.y));
        hi = P2::new(hi.x.max(q.x), hi.y.max(q.y));
    }
    if lo.x > hi.x {
        return;
    }
    let (w, d) = ((hi.x - lo.x).max(0.1), (hi.y - lo.y).max(0.1));
    let k = ((f64::from(r.width()) - 24.0) / w).min((f64::from(r.height()) - 34.0) / d);
    let c = r.center() - vec2(0.0, 6.0);
    let at = |q: &P2| Pos2::new(c.x + ((q.x - (lo.x + hi.x) / 2.0) * k) as f32, c.y - ((q.y - (lo.y + hi.y) / 2.0) * k) as f32);
    for (s, t) in fond.map(|s| (s, Trait::new(1.0, st.filet))).into_iter().chain(traces.iter().map(|s| (s, Trait::new(1.3, st.texte)))) {
        let v: Vec<Pos2> = s.points.iter().map(at).collect();
        p.add(if s.closed { egui::Shape::closed_line(v, t) } else { egui::Shape::line(v, t) });
    }
    p.text(r.right_bottom() - vec2(8.0, 5.0), Align2::RIGHT_BOTTOM, format!("{w:.1} x {d:.1} mm"), FontId::proportional(12.0), st.faible);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Genre {
    Droit,
    Cercle,
    Trace,
}

pub(super) struct Texte {
    pub spec: TextSpec,
    angle: f64,
    rayon: f64,
    bas: bool,
    genre: Genre,
    /// Tracé sélectionné dans le dessin à l'ouverture.
    trace: Option<(Vec<P2>, bool)>,
    autre_sens: bool,
    polices: Vec<String>,
    resultat: Result<(Vec<Stroke>, String), String>,
    calcule: Option<TextSpec>,
}

impl Texte {
    pub(super) fn new(avant: Option<TextSpec>, centre: P2, trace: Option<(Vec<P2>, bool)>) -> Self {
        let spec = avant.unwrap_or(TextSpec { text: String::new(), font: Font::Stroke(1), height: 15.0, spacing: 0.0, align: Align::Center, support: Support::Line(0.0), center: centre, lift: 0.0 });
        let (mut angle, mut rayon, mut bas, mut genre) = (0.0, 40.0, false, Genre::Droit);
        match &spec.support {
            Support::Line(a) => angle = *a,
            Support::Circle { radius, bottom } => (rayon, bas, genre) = (*radius, *bottom, Genre::Cercle),
            Support::Path { .. } => {}
        }
        if trace.is_some() {
            genre = Genre::Trace;
        }
        Self { spec, angle, rayon, bas, genre, trace, autre_sens: false, polices: text::system_fonts(), resultat: Err(String::new()), calcule: None }
    }

    fn calculer(&mut self) {
        self.spec.support = match (self.genre, &self.trace) {
            (Genre::Cercle, _) => Support::Circle { radius: self.rayon, bottom: self.bas },
            (Genre::Trace, Some((points, closed))) => Support::Path { points: points.clone(), closed: *closed, flip: self.autre_sens },
            (Genre::Trace, None) => Support::Path { points: Vec::new(), closed: false, flip: false },
            (Genre::Droit, _) => Support::Line(self.angle),
        };
        if self.calcule.as_ref() != Some(&self.spec) {
            self.resultat = text::trace(&self.spec);
            self.calcule = Some(self.spec.clone());
        }
    }

    pub(super) fn traces(self) -> Vec<Stroke> {
        self.resultat.map(|r| r.0).unwrap_or_default()
    }

    fn police(&mut self, ui: &mut Ui, st: &Style) {
        let mut trait_unique = matches!(self.spec.font, Font::Stroke(_));
        champs::ligne(ui, st, "Genre de police", |ui| {
            if champs::coche(ui, st, &mut trait_unique, "Trait unique", "Police du poste").changed() {
                let arial = self.polices.iter().find(|n| n.eq_ignore_ascii_case("arial.ttf")).or(self.polices.first());
                self.spec.font = if trait_unique { Font::Stroke(1) } else { arial.map_or(Font::Stroke(1), |n| Font::System(n.clone())) };
            }
        });
        champs::ligne(ui, st, "Police", |ui| match &mut self.spec.font {
            Font::Stroke(i) => {
                egui::ComboBox::from_id_salt("texte-trait").width(260.0).selected_text(text::stroke_fonts().nth(*i).unwrap_or_default()).show_ui(ui, |ui| {
                    for (k, n) in text::stroke_fonts().enumerate() {
                        ui.selectable_value(i, k, n);
                    }
                });
            }
            Font::System(n) => {
                egui::ComboBox::from_id_salt("texte-poste").width(260.0).selected_text(n.clone()).show_ui(ui, |ui| {
                    for f in &self.polices {
                        ui.selectable_value(n, f.clone(), f);
                    }
                });
            }
        });
        champs::note(ui, st, if trait_unique { "Un seul passage de l'outil par trait : à graver." } else { "Contours fermés : à vider en poche, à graver en V ou à détourer." });
    }
}

impl Assistant for Texte {
    fn titre(&self) -> String {
        "Texte à usiner".to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("texte", "Texte", true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        "Le texte devient des tracés ordinaires, sur un contour à son nom.".to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        ui.add(egui::TextEdit::multiline(&mut self.spec.text).hint_text("Texte, une ou plusieurs lignes").desired_rows(2).desired_width(f32::INFINITY));
        self.police(ui, st);
        champs::ligne(ui, st, "Hauteur des capitales", |ui| champs::nombre(ui, &mut self.spec.height, 0.5, 2000.0, "mm"));
        champs::ligne(ui, st, "Espace en plus", |ui| champs::nombre(ui, &mut self.spec.spacing, -50.0, 200.0, "mm"));
        champs::ligne(ui, st, "Alignement", |ui| {
            for (a, n) in [(Align::Left, "Gauche"), (Align::Center, "Centre"), (Align::Right, "Droite")] {
                ui.selectable_value(&mut self.spec.align, a, n);
            }
        });
        champs::ligne(ui, st, "Écrit", |ui| {
            for (g, n) in [(Genre::Droit, "droit"), (Genre::Cercle, "sur un cercle"), (Genre::Trace, "le long d'un tracé")] {
                ui.selectable_value(&mut self.genre, g, n);
            }
        });
        match self.genre {
            Genre::Droit => {
                champs::ligne(ui, st, "Angle", |ui| champs::nombre(ui, &mut self.angle, -360.0, 360.0, "°"));
            }
            Genre::Cercle => {
                champs::ligne(ui, st, "Rayon", |ui| champs::nombre(ui, &mut self.rayon, 1.0, 5000.0, "mm"));
                champs::ligne(ui, st, "Position", |ui| champs::coche(ui, st, &mut self.bas, "En bas du cercle", "En haut du cercle"));
            }
            Genre::Trace if self.trace.is_none() => champs::alerte(ui, st, "Sélectionner d'abord un tracé du dessin, puis rouvrir cette fenêtre."),
            Genre::Trace => {
                champs::ligne(ui, st, "Côté", |ui| champs::coche(ui, st, &mut self.autre_sens, "Autre côté du tracé", "Dans le sens du tracé"));
            }
        }
        if self.genre != Genre::Droit {
            champs::ligne(ui, st, "Écart au tracé", |ui| champs::nombre(ui, &mut self.spec.lift, -500.0, 500.0, "mm"));
        }
        if self.genre != Genre::Trace {
            champs::ligne(ui, st, if self.genre == Genre::Cercle { "Centre du cercle" } else { "Milieu du texte" }, |ui| {
                champs::nombre(ui, &mut self.spec.center.x, -1e5, 1e5, "mm");
                champs::nombre(ui, &mut self.spec.center.y, -1e5, 1e5, "mm");
            });
        }
        self.calculer();
        ui.add_space(6.0);
        let fond = self.trace.as_ref().filter(|_| self.genre == Genre::Trace).map(|(p, c)| Stroke { points: p.clone(), closed: *c });
        match &self.resultat {
            Ok((v, absents)) => {
                apercu(ui, st, 170.0, v, fond.as_ref());
                if !absents.is_empty() {
                    champs::alerte(ui, st, &format!("Absents de cette police : {absents}"));
                }
            }
            Err(e) if !self.spec.text.trim().is_empty() => champs::alerte(ui, st, e),
            Err(_) => {}
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.resultat.as_ref().err().map(|e| if self.spec.text.trim().is_empty() { "Écrire un texte".to_owned() } else { e.clone() })
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: "Pour corriger un texte posé, annuler (Ctrl+Z) et rouvrir la fenêtre : elle garde les derniers réglages.".to_owned(), page: Some(aide::url("cnc.texte")) }
    }

    fn libelle_fin(&self) -> String {
        "Placer".to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.calculer();
        self.resultat.as_ref().map(|_| ()).map_err(Clone::clone)
    }

    fn taille(&self) -> Vec2 {
        vec2(700.0, 690.0)
    }
}

pub(super) struct Boite {
    pub spec: BoxSpec,
    /// Largeur du brut utile et diamètre de la fraise prévue.
    plaque: [f64; 2],
    pub fraise: f64,
    /// Épaisseur du brut du projet, quand la boîte en demande une autre.
    epaisseur_brut: f64,
    /// Ouvrir ensuite l'assistant du parcours de découpe.
    pub decouper: bool,
    resultat: Result<Fingers, String>,
    calcule: Option<BoxSpec>,
}

impl Boite {
    pub(super) fn new(avant: Option<BoxSpec>, brut: [f64; 3], fraise: f64) -> Self {
        let mut spec = avant.unwrap_or(BoxSpec { size: [120.0, 80.0, 60.0], inside: false, thickness: brut[2], finger: 12.0, gap: 0.1, lid: Lid::Laid });
        // l'épaisseur est celle de la plaque du projet, déjà mesurée pour le brut
        spec.thickness = brut[2];
        Self { spec, plaque: [brut[0], brut[1]], fraise, epaisseur_brut: brut[2], decouper: true, resultat: Err(String::new()), calcule: None }
    }

    /// Écart entre panneaux : deux passages de fraise et un peu de matière pour les ponts.
    fn ecart(&self) -> f64 {
        (2.0 * self.fraise + 4.0).max(6.0)
    }

    fn calculer(&mut self) {
        if self.calcule != Some(self.spec) {
            self.resultat = fingers::finger_box(&self.spec);
            self.calcule = Some(self.spec);
        }
    }

    /// Panneaux rangés sur la plaque, et leur encombrement avec la marge.
    pub(super) fn panneaux(&self) -> (Vec<Stroke>, [f64; 2]) {
        let Ok(b) = &self.resultat else { return (Vec::new(), [0.0; 2]) };
        let e = self.ecart();
        let (at, size) = fingers::arrange(&b.panels, self.plaque[0] - 2.0 * e, e);
        let v = b.panels.iter().zip(at).map(|(p, o)| Stroke { points: p.points.iter().map(|q| P2::new(q.x + o.x + e, q.y + o.y + e)).collect(), closed: true }).collect();
        (v, [size[0] + 2.0 * e, size[1] + 2.0 * e])
    }
}

impl Assistant for Boite {
    fn titre(&self) -> String {
        "Boîte à entures".to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("boite", "Panneaux", true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        "Les encoches suivent l'épaisseur réelle de la plaque : mesurez-la au pied à coulisse.".to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let s = &mut self.spec;
        champs::ligne(ui, st, "Épaisseur mesurée", |ui| champs::nombre(ui, &mut s.thickness, 0.5, 50.0, "mm"));
        champs::ligne(ui, st, "Cotes", |ui| champs::coche(ui, st, &mut s.inside, "Intérieures", "Extérieures"));
        // sur une ligne : l'aperçu et les alertes restent visibles sans défiler
        champs::ligne(ui, st, "Largeur, profondeur, hauteur", |ui| {
            for v in &mut s.size {
                champs::nombre(ui, v, 5.0, 5000.0, "mm");
            }
        });
        champs::ligne(ui, st, "Dessus", |ui| {
            for (l, n) in [(Lid::Laid, "posé"), (Lid::Jointed, "à entures"), (Lid::None, "ouvert")] {
                ui.selectable_value(&mut s.lid, l, n);
            }
        });
        champs::ligne(ui, st, "Largeur des tenons", |ui| champs::nombre(ui, &mut s.finger, 1.0, 500.0, "mm"));
        champs::ligne(ui, st, "Jeu d'assemblage", |ui| champs::nombre(ui, &mut s.gap, 0.0, 2.0, "mm"));
        champs::ligne(ui, st, "Fraise prévue", |ui| champs::nombre(ui, &mut self.fraise, 0.1, 20.0, "mm"));
        champs::ligne(ui, st, "Ensuite", |ui| champs::coche(ui, st, &mut self.decouper, "Régler le parcours de découpe", "Seulement le dessin"));
        self.calculer();
        ui.add_space(6.0);
        let (v, size) = self.panneaux();
        match &self.resultat {
            Ok(b) => {
                let o = b.outer;
                champs::note(ui, st, &format!("Extérieur {:.1} x {:.1} x {:.1} mm, {} panneaux, tenons de {:.1} mm au plus petit.", o[0], o[1], o[2], b.panels.len(), b.smallest));
                if b.smallest < self.fraise * 1.05 {
                    champs::alerte(ui, st, "La fraise n'entre pas dans les encoches : élargir les tenons ou prendre une fraise plus fine.");
                }
                if size[0] > self.plaque[0] + 1e-6 || size[1] > self.plaque[1] + 1e-6 {
                    champs::alerte(ui, st, &format!("Il faut une plaque d'au moins {:.0} x {:.0} mm ; celle du projet fait {:.0} x {:.0} mm.", size[0], size[1], self.plaque[0], self.plaque[1]));
                }
                if (self.spec.thickness - self.epaisseur_brut).abs() > 1e-6 {
                    champs::note(ui, st, "L'épaisseur du brut du projet prendra cette valeur.");
                }
                apercu(ui, st, 150.0, &v, None);
            }
            Err(e) => champs::alerte(ui, st, e),
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.resultat.as_ref().err().cloned()
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: "Une fraise ronde laisse un arrondi au fond des encoches. Le parcours de découpe proposé dégage ces angles.".to_owned(), page: Some(aide::url("cnc.boite")) }
    }

    fn libelle_fin(&self) -> String {
        "Placer".to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.calculer();
        self.resultat.as_ref().map(|_| ()).map_err(Clone::clone)
    }

    fn taille(&self) -> Vec2 {
        vec2(680.0, 720.0)
    }
}
