//! Fenêtres « Texte à usiner » et « Boîte à tenons » : réglages, aperçu, puis pose dans le
//! dessin. Les calculs sont dans `makercraft-dao` (`text`, `fingers`).

use makercraft_langue::unites;
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Sense, Stroke as Trait, Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_dao::fingers::{self, BoxSpec, Fingers, Lid};
use makercraft_dao::text::{self, Align, Font, Stroke, Support, TextSpec};
use makercraft_geom::Vec2 as P2;

use makercraft_mkc::{PathKind, SerieTexte};

use super::serie;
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
    p.text(r.right_bottom() - vec2(8.0, 5.0), Align2::RIGHT_BOTTOM, unites::texte(format!("{w:.1} x {d:.1} mm")), FontId::proportional(12.0), st.faible);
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
    /// Un texte différent sur chaque copie (t151) : liste, et rang de celui que porte le dessin.
    pub par_copie: bool,
    pub liste: String,
    pub debut: u32,
    /// Série rouverte : son calque reçoit le nouveau texte.
    pub remplace: Option<String>,
    /// Contour existant qui reçoit le texte ; `None` : un nouveau contour à son nom.
    pub contour: Option<String>,
    /// Contours proposés dans la liste.
    pub contours: Vec<String>,
    /// Contours déjà usinés, et le parcours qui s'en charge.
    pub usines: Vec<(String, String)>,
    /// Parcours à régler ensuite, choisi à la main ; sinon celui que la police appelle.
    apres: Option<Option<PathKind>>,
    lecture: Option<String>,
}

impl Texte {
    /// Rouvre un texte par copie déjà posé.
    pub(super) fn rouvrir(mut self, s: &SerieTexte) -> Self {
        let guillemets = |c: &String| if c.contains([';', '"']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() };
        let ligne = |l: &Vec<String>| l.iter().map(guillemets).collect::<Vec<_>>().join(";");
        self.par_copie = true;
        self.liste = std::iter::once(&s.fields).chain(&s.rows).map(ligne).collect::<Vec<_>>().join("\n");
        self.debut = u32::try_from(s.first + 1).unwrap_or(1);
        self.remplace = Some(s.layer.clone());
        self
    }

    /// Champs et lignes de la liste.
    pub(super) fn table(&self) -> (Vec<String>, Vec<Vec<String>>) {
        serie::lire_liste(&self.liste, &self.spec.text)
    }

    /// Texte que porte le dessin : le modèle, ou le modèle rempli.
    pub(super) fn pose(&self) -> TextSpec {
        let mut s = self.spec.clone();
        if self.par_copie {
            let (champs, lignes) = self.table();
            s.text = lignes.get(self.debut.saturating_sub(1) as usize).map_or_else(String::new, |l| serie::remplir(&s.text, &champs, l));
        }
        s
    }

    /// Parcours qui conviennent à la police.
    fn usinages(&self) -> &'static [PathKind] {
        match self.spec.font {
            Font::Stroke(_) => &[PathKind::Gravure],
            Font::Stencil(_) => &[PathKind::ContourInterieur, PathKind::Poche],
            Font::System(_) => &[PathKind::GravureV, PathKind::Poche, PathKind::Gravure, PathKind::ContourExterieur],
        }
    }

    /// Parcours qui usine déjà le contour du texte.
    fn deja_usine(&self) -> Option<&str> {
        let c = self.remplace.as_ref().or(self.contour.as_ref().filter(|_| !self.par_copie))?;
        self.usines.iter().find(|(l, _)| l == c).map(|(_, nom)| nom.as_str())
    }

    /// Parcours à régler une fois le texte posé ; `None` : seulement le dessin.
    pub(super) fn usinage(&self) -> Option<PathKind> {
        let possibles = self.usinages();
        match self.apres {
            Some(None) => None,
            Some(Some(k)) if possibles.contains(&k) => Some(k),
            _ if self.deja_usine().is_some() => None,
            _ => possibles.first().copied(),
        }
    }

    fn page_liste(&mut self, ui: &mut Ui, st: &Style) {
        champs::note(ui, st, t!("Une ligne par pièce. Plusieurs champs : une colonne par champ, séparées par un point-virgule, avec ou sans ligne de titres."));
        ui.horizontal(|ui| {
            if champs::bouton(ui, st, t!("Lire un fichier..."), false, true).clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter(t!("Liste (texte ou CSV)"), &["csv", "txt"]).pick_file()
            {
                self.lecture = match std::fs::read(&f) {
                    Ok(b) => {
                        self.liste = serie::texte_de(&b);
                        None
                    }
                    Err(e) => Some(tf!("Liste illisible : {e}")),
                };
            }
        });
        if let Some(e) = &self.lecture {
            champs::alerte(ui, st, e);
        }
        egui::ScrollArea::vertical().id_salt("texte-liste").max_height(230.0).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.liste).hint_text(t!("Zoé\nLéo\nInès")).desired_rows(10).desired_width(f32::INFINITY));
        });
        let (noms, lignes) = self.table();
        let n = lignes.len();
        champs::ligne(ui, st, t!("Commencer à la ligne"), |ui| champs::entier(ui, &mut self.debut, 1, serie::MAX_LIGNES as u32, t!("de la liste")));
        champs::note(ui, st, &tf!("{n} ligne(s), champs : {}. La plaque prend une ligne par copie ; pour la suivante, commencez plus loin.", if noms.is_empty() { t!("aucun").to_owned() } else { noms.join(", ") }));
        let inconnus: Vec<String> = serie::champs_du(&self.spec.text).into_iter().filter(|c| !noms.contains(c)).collect();
        if !inconnus.is_empty() {
            champs::alerte(ui, st, &tf!("Champ absent de la liste : {}", inconnus.join(", ")));
        }
        self.calculer();
        let t = self.pose().text;
        champs::ligne(ui, st, t!("Texte du dessin"), |ui| ui.label(t.replace('\n', " / ")));
        champs::note(ui, st, t!("Les noms sont enregistrés dans le projet .mkc."));
    }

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
        Self { spec, angle, rayon, bas, genre, trace, autre_sens: false, polices: text::system_fonts(), resultat: Err(String::new()), calcule: None, par_copie: false, liste: String::new(), debut: 1, remplace: None, contour: None, contours: Vec::new(), usines: Vec::new(), apres: None, lecture: None }
    }

    fn calculer(&mut self) {
        self.spec.support = match (self.genre, &self.trace) {
            (Genre::Cercle, _) => Support::Circle { radius: self.rayon, bottom: self.bas },
            (Genre::Trace, Some((points, closed))) => Support::Path { points: points.clone(), closed: *closed, flip: self.autre_sens },
            (Genre::Trace, None) => Support::Path { points: Vec::new(), closed: false, flip: false },
            (Genre::Droit, _) => Support::Line(self.angle),
        };
        let s = self.pose();
        if self.calcule.as_ref() != Some(&s) {
            self.resultat = text::trace(&s);
            self.calcule = Some(s);
        }
    }

    pub(super) fn traces(self) -> Vec<Stroke> {
        self.resultat.map(|r| r.0).unwrap_or_default()
    }

    fn page_texte(&mut self, ui: &mut Ui, st: &Style) {
        ui.add(egui::TextEdit::multiline(&mut self.spec.text).hint_text(t!("Texte, une ou plusieurs lignes")).desired_rows(4).desired_width(f32::INFINITY));
        champs::ligne(ui, st, t!("Sur les copies"), |ui| {
            if champs::coche(ui, st, &mut self.par_copie, t!("Un texte différent par copie"), t!("Le même texte partout")).changed() && self.par_copie && serie::champs_du(&self.spec.text).is_empty() {
                self.spec.text = "!!nom!!".to_owned();
            }
        });
        if self.par_copie {
            champs::note(ui, st, t!("!!nom!! sera remplacé par chaque ligne de la liste, à l'étape suivante."));
        } else if self.remplace.is_none() {
            champs::ligne(ui, st, t!("Contour"), |ui| {
                let nouveau = t!("Nouveau, au nom du texte");
                egui::ComboBox::from_id_salt("texte-contour").width(220.0).selected_text(self.contour.as_deref().unwrap_or(nouveau)).show_ui(ui, |ui| {
                    for c in &self.contours {
                        ui.selectable_value(&mut self.contour, Some(c.clone()), c.as_str());
                    }
                    ui.selectable_value(&mut self.contour, None, nouveau);
                });
            });
        }
    }

    fn page_position(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Écrit"), |ui| {
            for (g, n) in [(Genre::Droit, t!("droit")), (Genre::Cercle, t!("sur un cercle")), (Genre::Trace, t!("le long d'un tracé"))] {
                ui.selectable_value(&mut self.genre, g, n);
            }
        });
        champs::ligne(ui, st, t!("Alignement"), |ui| {
            for (a, n) in [(Align::Left, t!("Gauche")), (Align::Center, t!("Centre")), (Align::Right, t!("Droite"))] {
                ui.selectable_value(&mut self.spec.align, a, n);
            }
        });
        match self.genre {
            Genre::Droit => {
                champs::ligne(ui, st, t!("Angle"), |ui| champs::nombre(ui, &mut self.angle, -360.0, 360.0, "°"));
            }
            Genre::Cercle => {
                champs::ligne(ui, st, t!("Rayon"), |ui| champs::nombre(ui, &mut self.rayon, 1.0, 5000.0, "mm"));
                champs::ligne(ui, st, t!("Position"), |ui| champs::coche(ui, st, &mut self.bas, t!("En bas du cercle"), t!("En haut du cercle")));
            }
            Genre::Trace if self.trace.is_none() => champs::alerte(ui, st, t!("Sélectionner d'abord un tracé du dessin, puis rouvrir cette fenêtre.")),
            Genre::Trace => {
                champs::ligne(ui, st, t!("Côté"), |ui| champs::coche(ui, st, &mut self.autre_sens, t!("Autre côté du tracé"), t!("Dans le sens du tracé")));
            }
        }
        if self.genre != Genre::Droit {
            champs::ligne(ui, st, t!("Écart au tracé"), |ui| champs::nombre(ui, &mut self.spec.lift, -500.0, 500.0, "mm"));
        }
        if self.genre != Genre::Trace {
            champs::ligne(ui, st, if self.genre == Genre::Cercle { t!("Centre du cercle") } else { t!("Milieu du texte") }, |ui| {
                champs::nombre(ui, &mut self.spec.center.x, -1e5, 1e5, "mm");
                champs::nombre(ui, &mut self.spec.center.y, -1e5, 1e5, "mm");
            });
        }
    }

    fn page_usinage(&mut self, ui: &mut Ui, st: &Style) {
        if let Some(k) = makercraft_assistant_parcours::cartes_types(ui, st, self.usinages(), self.usinage()) {
            self.apres = Some(k);
        }
        if let Some(nom) = self.deja_usine() {
            champs::note(ui, st, &tf!("« {nom} » usine déjà ce contour : le texte sera usiné avec lui."));
        }
    }

    fn page_police(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Genre de police"), |ui| {
            let genre = std::mem::discriminant(&self.spec.font);
            let arial = self.polices.iter().find(|n| n.eq_ignore_ascii_case("arial.ttf")).or(self.polices.first());
            let choix = [(Some(Font::Stroke(1)), t!("Trait unique")), (Some(Font::Stencil(0)), t!("Pochoir")), (arial.map(|n| Font::System(n.clone())), t!("Police du poste"))];
            for (f, nom) in choix {
                let Some(f) = f else { continue };
                let actuel = std::mem::discriminant(&f) == genre;
                if ui.selectable_label(actuel, nom).clicked() && !actuel {
                    self.spec.font = f;
                }
            }
        });
        champs::ligne(ui, st, t!("Police"), |ui| match &mut self.spec.font {
            Font::Stroke(i) => {
                egui::ComboBox::from_id_salt("texte-trait").width(260.0).selected_text(text::stroke_fonts().nth(*i).unwrap_or_default()).show_ui(ui, |ui| {
                    for (k, n) in text::stroke_fonts().enumerate() {
                        ui.selectable_value(i, k, n);
                    }
                });
            }
            Font::Stencil(i) => {
                egui::ComboBox::from_id_salt("texte-pochoir").width(260.0).selected_text(text::stencil_fonts().nth(*i).unwrap_or_default()).show_ui(ui, |ui| {
                    for (k, n) in text::stencil_fonts().enumerate() {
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
        champs::note(
            ui,
            st,
            match self.spec.font {
                Font::Stroke(_) => t!("Un seul passage de l'outil par trait : à graver."),
                Font::Stencil(_) => t!("À découper de part en part : l'intérieur des lettres reste attaché."),
                Font::System(_) => t!("Contours fermés : à vider en poche, à graver en V ou à détourer."),
            },
        );
        champs::ligne(ui, st, t!("Hauteur des capitales"), |ui| champs::nombre(ui, &mut self.spec.height, 0.5, 2000.0, "mm"));
        champs::ligne(ui, st, t!("Espace en plus"), |ui| champs::nombre(ui, &mut self.spec.spacing, -50.0, 200.0, "mm"));
    }
}

impl Assistant for Texte {
    fn titre(&self) -> String {
        t!("Texte à usiner").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![
            Etape::new("texte", t!("Texte"), true),
            Etape::new("liste", t!("Liste"), self.par_copie),
            Etape::new("police", t!("Police"), true),
            Etape::new("position", t!("Position"), true),
            Etape::new("usinage", t!("Usinage"), true),
        ]
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "liste" => t!("Chaque copie de la plaque reçoit la ligne suivante de la liste."),
            "police" => t!("La police décide de l'usinage : un trait se grave, une lettre pleine se vide ou se découpe."),
            "position" => t!("Droit, autour d'un cercle ou le long d'un tracé du dessin."),
            "usinage" => t!("Le parcours choisi s'ouvre une fois le texte posé, avec son contour déjà coché."),
            _ => t!("Le texte devient des tracés ordinaires, sur le contour choisi."),
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        match etape {
            "liste" => self.page_liste(ui, st),
            "police" => self.page_police(ui, st),
            "position" => self.page_position(ui, st),
            "usinage" => self.page_usinage(ui, st),
            _ => self.page_texte(ui, st),
        }
    }

    fn a_illustration(&self, _etape: &str) -> bool {
        true
    }

    fn largeur_illustration(&self, _etape: &str) -> f32 {
        380.0
    }

    fn illustration(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        self.calculer();
        let fond = self.trace.as_ref().filter(|_| self.genre == Genre::Trace).map(|(p, c)| Stroke { points: p.clone(), closed: *c });
        match &self.resultat {
            Ok((v, absents)) => {
                apercu(ui, st, 380.0, v, fond.as_ref());
                if !absents.is_empty() {
                    champs::alerte(ui, st, &tf!("Absents de cette police : {absents}"));
                }
            }
            Err(e) if !self.spec.text.trim().is_empty() && !self.par_copie => champs::alerte(ui, st, e),
            Err(_) => apercu(ui, st, 380.0, &[], fond.as_ref()),
        }
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        if self.par_copie {
            if serie::champs_du(&self.spec.text).is_empty() {
                return Some(t!("Mettre un champ dans le texte, comme !!nom!!").to_owned());
            }
            // la liste vient à l'étape suivante
            if etape == "texte" {
                return None;
            }
            if self.table().1.len() < self.debut as usize {
                return Some(t!("Remplir la liste").to_owned());
            }
        }
        if !self.par_copie && self.spec.text.trim().is_empty() {
            return Some(t!("Écrire un texte").to_owned());
        }
        // texte et police se règlent avant de savoir s'il tient sur son tracé
        if matches!(etape, "texte" | "liste" | "police") && self.genre != Genre::Droit {
            return None;
        }
        self.resultat.as_ref().err().map(|e| if self.spec.text.trim().is_empty() { t!("Écrire un texte").to_owned() } else { e.clone() })
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: t!("Pour corriger un texte posé, annuler (Ctrl+Z) et rouvrir la fenêtre : elle garde les derniers réglages.").to_owned(), page: Some(aide::url("cnc.texte")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Placer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.calculer();
        if self.par_copie && self.pose().text.trim().is_empty() {
            return Err(t!("la ligne de départ de la liste est vide").to_owned());
        }
        self.resultat.as_ref().map(|_| ()).map_err(Clone::clone)
    }

    fn taille(&self) -> Vec2 {
        vec2(1060.0, 700.0)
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
        t!("Boîte à tenons").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("boite", t!("Panneaux"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Les encoches suivent l'épaisseur réelle de la plaque : mesurez-la au pied à coulisse.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let s = &mut self.spec;
        champs::ligne(ui, st, t!("Épaisseur mesurée"), |ui| champs::nombre(ui, &mut s.thickness, 0.5, 50.0, "mm"));
        champs::ligne(ui, st, t!("Cotes"), |ui| champs::coche(ui, st, &mut s.inside, t!("Intérieures"), t!("Extérieures")));
        // sur une ligne : l'aperçu et les alertes restent visibles sans défiler
        champs::ligne(ui, st, t!("Largeur, profondeur, hauteur"), |ui| {
            for v in &mut s.size {
                champs::nombre(ui, v, 5.0, 5000.0, "mm");
            }
        });
        champs::ligne(ui, st, t!("Dessus"), |ui| {
            for (l, n) in [(Lid::Laid, t!("posé")), (Lid::Jointed, t!("à tenons")), (Lid::None, t!("ouvert"))] {
                ui.selectable_value(&mut s.lid, l, n);
            }
        });
        champs::ligne(ui, st, t!("Largeur des tenons"), |ui| champs::nombre(ui, &mut s.finger, 1.0, 500.0, "mm"));
        champs::ligne(ui, st, t!("Jeu d'assemblage"), |ui| champs::nombre(ui, &mut s.gap, 0.0, 2.0, "mm"));
        champs::ligne(ui, st, t!("Fraise prévue"), |ui| champs::nombre(ui, &mut self.fraise, 0.1, 20.0, "mm"));
        champs::ligne(ui, st, t!("Ensuite"), |ui| champs::coche(ui, st, &mut self.decouper, t!("Régler le parcours de découpe"), t!("Seulement le dessin")));
        self.calculer();
        ui.add_space(6.0);
        let (v, size) = self.panneaux();
        match &self.resultat {
            Ok(b) => {
                let o = b.outer;
                champs::note(ui, st, &tf!("Extérieur {:.1} x {:.1} x {:.1} mm, {} panneaux, tenons de {:.1} mm au plus petit.", o[0], o[1], o[2], b.panels.len(), b.smallest));
                if b.smallest < self.fraise * 1.05 {
                    champs::alerte(ui, st, t!("La fraise n'entre pas dans les encoches : élargir les tenons ou prendre une fraise plus fine."));
                }
                if size[0] > self.plaque[0] + 1e-6 || size[1] > self.plaque[1] + 1e-6 {
                    champs::alerte(ui, st, &tf!("Il faut une plaque d'au moins {:.0} x {:.0} mm ; celle du projet fait {:.0} x {:.0} mm.", size[0], size[1], self.plaque[0], self.plaque[1]));
                }
                if (self.spec.thickness - self.epaisseur_brut).abs() > 1e-6 {
                    champs::note(ui, st, t!("L'épaisseur du brut du projet prendra cette valeur."));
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
        Aide { texte: t!("Une fraise ronde laisse un arrondi au fond des encoches. Le parcours de découpe proposé dégage ces angles.").to_owned(), page: Some(aide::url("cnc.boite")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Placer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.calculer();
        self.resultat.as_ref().map(|_| ()).map_err(Clone::clone)
    }

    fn taille(&self) -> Vec2 {
        vec2(680.0, 720.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_goes_through_every_step() {
        let mut t = Texte::new(None, P2::new(0.0, 0.0), None);
        assert!(t.bloque("texte").is_some());
        t.spec.text = "Zoé".into();
        t.calculer();
        let etapes: Vec<_> = t.etapes().into_iter().filter(|e| e.active).map(|e| e.id).collect();
        assert_eq!(etapes, ["texte", "police", "position", "usinage"]);
        for e in &etapes {
            assert_eq!(t.bloque(e), None, "{e}");
        }
        assert_eq!(t.usinage(), Some(PathKind::Gravure));
        assert!(t.terminer().is_ok());
        // un contour déjà usiné ne reçoit pas un second parcours d'office
        t.contour = Some("Trou".into());
        t.usines = vec![("Trou".into(), "Perçage 1".into())];
        assert_eq!(t.usinage(), None);
    }
}
