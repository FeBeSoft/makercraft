//! Fenêtres « Touche de guitare » et « Incrustation en V » (t125) : elles dessinent les tracés, et
//! la seconde crée aussi les deux gravures qui s'emboîtent.
//!
//! L'incrustation : le creux est gravé en V dans la plaque, le tampon est le motif en miroir,
//! dégagé tout autour avec la même fraise. Le tampon retourné descend jusqu'à ce que ses flancs
//! touchent ceux du creux ; il reste un jeu de colle au fond, et de quoi scier au-dessus.

use eframe::egui::{self, Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_parcours::OutilDispo;
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_dao::lutherie::{Board, Fretboard};
use makercraft_dao::text::Stroke;
use makercraft_geom::{Bounds2, Vec2 as P2};
use makercraft_mkc::{PathKind, Toolpath};

use super::fenetres::Ouverte;
use super::texte::apercu;
use super::{Cnc, Request, Step};
use crate::aide;

pub(super) struct Touche {
    pub spec: Fretboard,
    brut: [f64; 2],
    resultat: Result<Board, String>,
}

impl Touche {
    fn new(avant: Option<Fretboard>, brut: [f64; 2]) -> Self {
        let spec = avant.unwrap_or(Fretboard { scale: 648.0, frets: 22, nut: 43.0, twelfth: 52.0, tail: 8.0, inset: 0.0, zero: false, dots: 6.0 });
        Self { resultat: spec.build(), spec, brut }
    }
}

impl Assistant for Touche {
    fn titre(&self) -> String {
        t!("Touche de guitare").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("touche", t!("Touche"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Trois contours sont posés : le tour, les frettes et les repères.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let s = &mut self.spec;
        champs::ligne(ui, st, t!("Diapason"), |ui| champs::nombre(ui, &mut s.scale, 100.0, 1500.0, "mm"));
        champs::ligne(ui, st, t!("Frettes"), |ui| champs::entier(ui, &mut s.frets, 1, 36, ""));
        champs::ligne(ui, st, t!("Largeur au sillet"), |ui| champs::nombre(ui, &mut s.nut, 10.0, 200.0, "mm"));
        champs::ligne(ui, st, t!("Largeur à la 12e frette"), |ui| champs::nombre(ui, &mut s.twelfth, 10.0, 200.0, "mm"));
        champs::ligne(ui, st, t!("Après la dernière frette"), |ui| champs::nombre(ui, &mut s.tail, 0.0, 200.0, "mm"));
        champs::ligne(ui, st, t!("Retrait des traits au bord"), |ui| champs::nombre(ui, &mut s.inset, 0.0, 20.0, "mm"));
        champs::ligne(ui, st, t!("Sillet"), |ui| champs::coche(ui, st, &mut s.zero, t!("Frette zéro"), t!("Sans trait")));
        champs::ligne(ui, st, t!("Diamètre des repères"), |ui| champs::nombre(ui, &mut s.dots, 0.0, 20.0, t!("mm, 0 : aucun")));
        self.resultat = s.build();
        ui.add_space(6.0);
        match &self.resultat {
            Ok(b) => {
                champs::note(ui, st, &tf!("Longueur {:.1} mm, 12e frette à {:.2} mm, {:.1} mm de large au bout.", b.length, s.position(12), b.end_width));
                if b.length > self.brut[0] || b.end_width.max(s.nut) > self.brut[1] {
                    champs::alerte(ui, st, t!("Plus grande que le brut du projet : l'agrandir à l'étape Brut."));
                }
                let v: Vec<Stroke> = b.frets.iter().chain(&b.dots).cloned().collect();
                apercu(ui, st, 130.0, &v, Some(&b.outline));
            }
            Err(e) => champs::alerte(ui, st, e),
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.resultat.as_ref().err().cloned()
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: t!("Les traits se gravent en un passage, avec une fraise de la largeur du tenon des frettes, souvent 0,6 mm.").to_owned(), page: Some(aide::url("cnc.touche")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Placer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.resultat = self.spec.build();
        self.resultat.as_ref().map(|_| ()).map_err(Clone::clone)
    }

    fn taille(&self) -> Vec2 {
        vec2(680.0, 640.0)
    }
}

pub(super) struct Incrustation {
    /// Contours du dessin qui portent le motif.
    pub calques: Vec<String>,
    motif: Vec<Stroke>,
    outils: Vec<OutilDispo>,
    choisi: usize,
    epaisseur: f64,
    /// Bord droit libre du dessin : le tampon se pose après.
    libre: f64,
    /// Profondeur du creux, jeu de colle au fond, reste à scier, marge autour du motif (mm).
    pub creux: f64,
    pub colle: f64,
    pub scie: f64,
    pub marge: f64,
}

impl Incrustation {
    fn new(calques: Vec<String>, motif: Vec<Stroke>, outils: Vec<OutilDispo>, epaisseur: f64, libre: f64) -> Self {
        let choisi = 0;
        let mut i = Self { calques, motif, outils, choisi, epaisseur, libre, creux: (epaisseur / 2.0).clamp(1.0, 4.0), colle: 0.3, scie: 1.5, marge: 8.0 };
        // une fraise retenue pour la pièce, sinon une de l'atelier, qui ouvre assez large ; à
        // défaut, un creux moins profond
        while i.creux > 0.9 {
            let bonnes: Vec<usize> = (0..i.outils.len())
                .filter(|k| {
                    i.choisi = *k;
                    i.souci().is_none()
                })
                .collect();
            if let Some(k) = bonnes.into_iter().min_by_key(|k| (!i.outils[*k].retenu, !i.outils[*k].atelier)) {
                i.choisi = k;
                return i;
            }
            i.creux -= 0.5;
        }
        i.choisi = 0;
        i
    }

    /// Profondeur où le tampon a exactement le contour du motif.
    fn appui(&self) -> f64 {
        self.creux - self.colle
    }

    fn fond(&self) -> f64 {
        self.appui() + self.scie
    }

    fn souci(&self) -> Option<String> {
        let Some(o) = self.outils.get(self.choisi) else { return Some(t!("Il faut une fraise en V dans la banque d'outils").to_owned()) };
        if self.appui() < 0.2 {
            return Some(t!("Le jeu de colle prend presque toute la profondeur du creux").to_owned());
        }
        if self.creux > self.epaisseur || self.fond() > self.epaisseur {
            return Some(tf!("Le brut ne fait que {:.1} mm d'épaisseur", self.epaisseur));
        }
        let portee = (o.outil.angle / 2.0).to_radians().tan() * self.fond().max(self.creux);
        if portee > o.outil.diameter / 2.0 {
            return Some(tf!("À cette profondeur, la fraise ouvre {:.1} mm de large : plus que son diamètre", 2.0 * portee));
        }
        None
    }

    /// Motif retourné et son cadre, posés à droite du dessin.
    pub(super) fn tampon(&self) -> Vec<Stroke> {
        let mut b = Bounds2::default();
        self.motif.iter().flat_map(|s| &s.points).for_each(|p| b.include(*p));
        let m = self.marge;
        // le point le plus à droite passe à gauche : x' = d - x
        let d = self.libre + 10.0 + m + b.max.x;
        let mut v: Vec<Stroke> = self.motif.iter().map(|s| Stroke { points: s.points.iter().rev().map(|p| P2::new(d - p.x, p.y)).collect(), closed: true }).collect();
        let (x0, x1, y0, y1) = (d - b.max.x - m, d - b.min.x + m, b.min.y - m, b.max.y + m);
        v.push(Stroke { points: vec![P2::new(x0, y0), P2::new(x1, y0), P2::new(x1, y1), P2::new(x0, y1)], closed: true });
        v
    }

    /// Les deux gravures, à partir du parcours modèle.
    pub(super) fn parcours(&self, modele: &Toolpath, calque_tampon: &str) -> Vec<Toolpath> {
        let Some(o) = self.outils.get(self.choisi) else { return Vec::new() };
        let mut tp = Toolpath { tool: o.outil.clone(), ..modele.clone() };
        if let Some(c) = &o.coupe {
            (tp.stepdown, tp.feed, tp.plunge, tp.rpm) = (c.stepdown, c.feed, c.plunge, c.rpm);
        }
        tp.stepover = tp.stepover.clamp(0.1, 0.5);
        vec![
            Toolpath { name: t!("Incrustation, creux").into(), layers: self.calques.clone(), start_depth: 0.0, depth: self.creux, ..tp.clone() },
            Toolpath { name: t!("Incrustation, tampon").into(), layers: vec![calque_tampon.to_owned()], start_depth: self.appui(), depth: self.fond(), plug: true, ..tp },
        ]
    }
}

impl Assistant for Incrustation {
    fn titre(&self) -> String {
        t!("Incrustation en V").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("incrustation", t!("Réglages"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Un creux et un tampon qui s'emboîtent, gravés avec la même fraise en V.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        champs::ligne(ui, st, t!("Motif"), |ui| ui.label(tf!("{} ({} forme(s) fermée(s))", self.calques.join(", "), self.motif.len())));
        champs::ligne(ui, st, t!("Fraise en V"), |ui| {
            let nom = |o: &OutilDispo| format!("{} ({:.0}°)", makercraft_langue::banque(&o.outil.name), o.outil.angle);
            egui::ComboBox::from_id_salt("incrustation-outil").width(300.0).selected_text(self.outils.get(self.choisi).map(nom).unwrap_or_default()).show_ui(ui, |ui| {
                for (i, o) in self.outils.iter().enumerate() {
                    ui.selectable_value(&mut self.choisi, i, nom(o));
                }
            });
        });
        champs::ligne(ui, st, t!("Profondeur du creux"), |ui| champs::nombre(ui, &mut self.creux, 0.3, 50.0, "mm"));
        champs::ligne(ui, st, t!("Jeu de colle au fond"), |ui| champs::nombre(ui, &mut self.colle, 0.0, 5.0, "mm"));
        champs::ligne(ui, st, t!("Reste à scier au-dessus"), |ui| champs::nombre(ui, &mut self.scie, 0.2, 20.0, "mm"));
        champs::ligne(ui, st, t!("Marge autour du tampon"), |ui| champs::nombre(ui, &mut self.marge, 2.0, 100.0, "mm"));
        ui.add_space(4.0);
        champs::note(ui, st, &tf!("Le tampon s'enfonce de {:.1} mm. Son dessus est retourné sur le creux, puis le support est scié à {:.1} mm de la plaque et l'excédent poncé.", self.appui().max(0.0), self.scie));
        if let Some(e) = self.souci() {
            champs::alerte(ui, st, &e);
        }
        let mut v = self.motif.clone();
        v.extend(self.tampon());
        apercu(ui, st, 230.0, &v, None);
        champs::note(ui, st, t!("À gauche le creux, à droite le tampon en miroir. Il se fait souvent dans un autre bois : n'activez alors qu'un des deux parcours à la fois."));
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.souci()
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: t!("Une fraise étroite (60° ou moins) donne des bords plus droits et un collage plus sûr.").to_owned(), page: Some(aide::url("cnc.incrustation")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Créer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.souci().map_or(Ok(()), Err)
    }

    fn taille(&self) -> Vec2 {
        vec2(700.0, 690.0)
    }
}

impl Cnc {
    pub(super) fn ouvrir_touche(&mut self) {
        self.step = Step::Dessin;
        let s = self.project.stock.size;
        self.ouvrir(Ouverte::Touche(Box::new(Touche::new(self.derniere_touche, [s[0], s[1]]))), "cnc-touche");
    }

    pub(super) fn poser_touche(&mut self, t: &Touche, req: &mut Vec<Request>) {
        let Ok(b) = &t.resultat else { return };
        self.derniere_touche = Some(t.spec);
        let r = self.stock_rect();
        // centrée dans la largeur du brut, et au milieu de sa longueur si elle y tient
        let d = P2::new(r[0] + ((r[2] - r[0] - b.length) / 2.0).max(0.0), (r[1] + r[3]) / 2.0);
        let place = |v: &[Stroke]| -> Vec<Stroke> { v.iter().map(|s| Stroke { points: s.points.iter().map(|p| *p + d).collect(), closed: s.closed }).collect() };
        let mut noms = Vec::new();
        for (nom, v) in [(t!("Touche tour"), std::slice::from_ref(&b.outline)), (t!("Touche frettes"), &b.frets), (t!("Touche repères"), &b.dots)] {
            if v.is_empty() {
                continue;
            }
            let calque = self.sketch.free_layer_name(nom);
            if let Err(e) = self.sketch.add_strokes(t!("Touche de guitare"), &calque, &place(v)) {
                req.push(Request::Status(e));
                return;
            }
            noms.push(tf!("« {calque} »"));
        }
        req.push(Request::Status(tf!("Touche posée sur les contours {}", noms.join(", "))));
    }

    /// Contours de la sélection et leurs formes fermées.
    pub(super) fn motif(&self) -> (Vec<String>, Vec<Stroke>) {
        let mut calques: Vec<String> = Vec::new();
        for c in self.sketch.session.selection().iter().filter_map(|h| self.sketch.layer_of(*h)) {
            if !calques.contains(&c) {
                calques.push(c);
            }
        }
        let fermes = calques.iter().flat_map(|c| self.sketch.contours(c, super::toolpaths::TOLERANCE)).filter(|p| p.closed);
        let motif = fermes.map(|p| Stroke { points: p.points, closed: true }).collect();
        (calques, motif)
    }

    pub(super) fn ouvrir_incrustation(&mut self, req: &mut Vec<Request>) {
        let (calques, motif) = self.motif();
        if motif.is_empty() {
            req.push(Request::Status(t!("Incrustation : sélectionnez d'abord le motif, en formes fermées").into()));
            return;
        }
        let mut b = Bounds2::default();
        self.sketch.all_contours(0.05).iter().flat_map(|p| &p.points).for_each(|p| b.include(*p));
        let mut outils = self.contexte().outils;
        outils.retain(|o| matches!(o.outil.kind.as_str(), "vbit" | "engraver") && o.outil.angle > 0.0 && (o.souci.is_none() || o.gros));
        self.ouvrir(Ouverte::Incrustation(Box::new(Incrustation::new(calques, motif, outils, self.project.stock.size[2], b.max.x))), "cnc-incrustation");
    }

    pub(super) fn poser_incrustation(&mut self, i: &Incrustation, req: &mut Vec<Request>) {
        let calque = self.sketch.free_layer_name(t!("Incrustation tampon"));
        let v = i.tampon();
        if let Err(e) = self.sketch.add_strokes(t!("Incrustation"), &calque, &v) {
            req.push(Request::Status(e));
            return;
        }
        let modele = self.modele_parcours(PathKind::GravureV);
        self.retenir("incrustation");
        let r = self.stock_rect();
        let dehors = v.iter().flat_map(|s| &s.points).any(|p| p.x < r[0] || p.y < r[1] || p.x > r[2] || p.y > r[3]);
        for tp in i.parcours(&modele, &calque) {
            self.retenir_outil(&tp.tool);
            self.project.toolpaths.push(tp);
        }
        self.selected_path = Some(self.project.toolpaths.len() - 1);
        self.step = Step::Parcours;
        let suite = if dehors { t!(". Le tampon sort du brut : déplacez-le ou agrandissez la plaque") } else { "" };
        req.push(Request::Status(tf!("Incrustation : deux gravures en V ajoutées{suite}")));
    }
}
