//! Panneau de droite de l'étape Dessin : Propriétés de la sélection (position, taille, rayon,
//! rotation, point de référence), vue 3D et Commentaires du contour. Les mêmes champs servent
//! à la boîte des cotes ouverte par Entrée, à la manière de Galaad.

use makercraft_langue::unites;
use makercraft_assistant_ui::champs::Unite as _;
use std::collections::BTreeMap;

use eframe::egui::{self, Align2, CornerRadius, DragValue, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use makercraft_langue::{t, tf};
use makercraft_dao::Sketch;
use makercraft_dao::coins::{Coins, Taille};
use makercraft_dao::sketch::{cgeom, doc};
use serde_json::json;

use super::select_frame::{BBox, Xform};
use crate::theme::{self, Palette};

type WVec = cgeom::Vec2;

/// Onglets du panneau de droite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SideTab {
    #[default]
    Props,
    View3d,
    Comments,
}

impl SideTab {
    pub const ALL: [SideTab; 3] = [Self::Props, Self::View3d, Self::Comments];

    pub fn label(self) -> &'static str {
        match self {
            Self::Props => t!("Propriétés"),
            Self::View3d => "3D",
            Self::Comments => t!("Commentaires"),
        }
    }
}

/// Champs de la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    X,
    Y,
    W,
    H,
    Radius,
    Diameter,
    CoinX,
    CoinY,
    CoinAngle,
    Turn,
    Cols,
    Rows,
    ColSpacing,
    RowSpacing,
    Items,
    Fill,
}

/// État des champs entre deux images.
#[derive(Debug, Clone, Copy)]
pub struct PropsState {
    /// Point de référence, 0 à 8 de gauche à droite et de haut en bas (4 : milieu).
    pub anchor: u8,
    /// Valeur en cours de saisie (pas encore appliquée).
    edit: Option<(Field, f64)>,
    /// Proportions liées : largeur et hauteur changent ensemble (échelle uniforme).
    pub linked: bool,
    /// Chanfrein aux deux cotes libres, même quand elles sont égales.
    chanfrein_libre: bool,
}

impl Default for PropsState {
    fn default() -> Self {
        Self { anchor: 4, edit: None, linked: true, chanfrein_libre: false }
    }
}

impl PropsState {
    /// Point de référence dans la boîte `b`.
    fn point(&self, b: BBox) -> WVec {
        let (col, row) = (f64::from(self.anchor % 3), f64::from(self.anchor / 3));
        WVec::new(b[0] + (b[2] - b[0]) * col / 2.0, b[3] - (b[3] - b[1]) * row / 2.0)
    }
}

/// Champs de la sélection `sel` (objets modifiables) de boîte `b`. Renvoie un message
/// d'erreur si une modification échoue.
pub fn editor(ui: &mut Ui, pal: &Palette, st: &mut PropsState, sketch: &mut Sketch, sel: &[doc::Handle], b: Option<BBox>) -> Option<String> {
    let mut msg = None;
    if sketch.array_editing() {
        // forme d'origine d'un réseau sortie pour modification : la rentrer met le réseau à jour
        ui.label(RichText::new(t!("Forme d'origine du réseau en cours de modification : modifiez-la, puis terminez pour mettre à jour tous les exemplaires.")).size(12.5).color(pal.orange));
        if ui.button(t!("Terminer la modification de la forme")).clicked()
            && let Err(e) = sketch.session.execute("arrayclose", &json!({ "save": true }))
        {
            msg = Some(e.to_string());
        }
        ui.separator();
    }
    let Some(b) = b.filter(|_| !sel.is_empty()) else {
        ui.label(RichText::new(t!("Aucune sélection. Cliquer un objet, ou glisser un rectangle dans la vue (vers la droite : objets entièrement dedans ; vers la gauche : objets touchés).")).size(12.5).color(pal.weak));
        return msg;
    };
    // un réseau choisi seul : ses paramètres seulement ; la forme se modifie par « Modifier la
    // forme d'origine »
    if let [one] = sel
        && let Some(a) = sketch.array_of(*one)
    {
        if let Some(e) = array_fields(ui, pal, st, sketch, *one, &a) {
            msg = Some(e);
        }
        ui.label(RichText::new(t!("Entrée ou sortie du champ : appliqué à tous les exemplaires (annulable).")).size(12.0).color(pal.weak));
        return msg;
    }
    let mut layers: Vec<String> = sel.iter().filter_map(|h| sketch.layer_of(*h)).collect();
    layers.sort();
    layers.dedup();
    ui.label(RichText::new(tf!("{} objet(s) sur {}", sel.len(), layers.join(", "))).font(theme::bold(13.0)));

    if let [one] = sel
        && let Some((c, r)) = sketch.circle_of(*one)
    {
        return circle_fields(ui, pal, st, sketch, *one, WVec::new(c.x, c.y), r).or(msg);
    }
    ui.horizontal(|ui| {
        anchor_grid(ui, pal, &mut st.anchor);
        ui.label(RichText::new(t!("Point de référence des cotes X, Y et de la mise à l'échelle.")).size(12.0).color(pal.weak));
    });
    let a = st.point(b);
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let mut todo = None;

    if let Some(v) = field(ui, st, Field::X, "X", a.x, -1e6, " mm", true) {
        todo = Some(Xform::Move(WVec::new(v - a.x, 0.0)));
    }
    if let Some(v) = field(ui, st, Field::Y, "Y", a.y, -1e6, " mm", true) {
        todo = Some(Xform::Move(WVec::new(0.0, v - a.y)));
    }
    let linked = st.linked;
    let size = |k: f64, horizontal: bool| match (linked, horizontal) {
        (true, _) => Xform::Scale { base: a, factor: k },
        (false, true) => Xform::Stretch { base: a, sx: k, sy: 1.0 },
        (false, false) => Xform::Stretch { base: a, sx: 1.0, sy: k },
    };
    // un trait seul peut être mis d'aplomb : 0 en largeur le rend vertical, 0 en hauteur horizontal
    let line = matches!(sel, [one] if sketch.is_line(*one));
    let min = |other: f64| if line && other > 1e-9 { 0.0 } else { 1e-3 };
    if let Some(v) = field(ui, st, Field::W, t!("Largeur"), w, min(h), " mm", w > 1e-9) {
        todo = Some(if v <= 0.0 { Xform::Stretch { base: a, sx: 0.0, sy: 1.0 } } else { size(v / w, true) });
    }
    if let Some(v) = field(ui, st, Field::H, t!("Hauteur"), h, min(w), " mm", h > 1e-9) {
        todo = Some(if v <= 0.0 { Xform::Stretch { base: a, sx: 1.0, sy: 0.0 } } else { size(v / h, false) });
    }
    ui.horizontal(|ui| {
        ui.add_space(94.0);
        let (b, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(b, CornerRadius::same(5), pal.hover);
        }
        crate::icons::paint(ui.painter(), b.shrink(3.0), crate::icons::Icon::Link, if st.linked { pal.blue } else { pal.dim });
        if resp.on_hover_text(t!("Proportions liées : largeur et hauteur changent ensemble (Ctrl inverse sur les poignées)")).clicked() {
            st.linked = !st.linked;
        }
        ui.label(RichText::new(if st.linked { t!("Proportions liées") } else { t!("Proportions libres : un cercle étiré devient une ellipse") }).size(12.0).color(pal.weak));
    });
    if let [one] = sel
        && let Some(r) = sketch.radius_of(*one)
        && let Some(v) = field(ui, st, Field::Radius, t!("Rayon"), r, 1e-3, " mm", true)
        && let Err(e) = sketch.session.execute("properties.set", &json!({ "handles": [one.hex()], "radius": v }))
    {
        msg = Some(e.to_string());
    }
    if let [one] = sel
        && let Some(c) = sketch.coins_de(*one)
        && let Some(t) = corner_fields(ui, st, &c)
        && let Err(e) = sketch.changer_coins(*one, t)
    {
        msg = Some(e);
    }
    if let Some(v) = field(ui, st, Field::Turn, t!("Tourner de"), 0.0, -360.0, "°", true) {
        todo = Some(Xform::Rotate { base: a, deg: v });
    }
    if let Some(x) = todo
        && let Err(e) = x.execute(sketch, sel)
    {
        msg = Some(e);
    }
    ui.label(RichText::new(t!("Entrée ou sortie du champ : appliqué (annulable).")).size(12.0).color(pal.weak));
    msg
}

/// Coins d'un rectangle (droits, arrondis, chanfreinés) ou rayon des coins d'une autre forme.
fn corner_fields(ui: &mut Ui, st: &mut PropsState, c: &Coins) -> Option<Taille> {
    let mut vers = None;
    if c.rectangle {
        let genre = |t: Taille| match t {
            Taille::Droit => 0,
            Taille::Arrondi(_) => 1,
            Taille::Chanfrein(..) => 2,
        };
        let noms = [t!("Droits"), t!("Arrondis"), t!("Chanfreinés")];
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(90.0, 20.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, t!("Coins"), theme::regular(13.0), ui.visuals().weak_text_color());
            egui::ComboBox::from_id_salt("props-coins").selected_text(noms[genre(c.taille)]).show_ui(ui, |ui| {
                // la cote en place sert de départ à l'autre genre
                let k = match c.taille {
                    Taille::Droit => (c.petit_cote() / 4.0).min(5.0),
                    Taille::Arrondi(r) => r,
                    Taille::Chanfrein(x, y) => x.min(y),
                };
                for t in [Taille::Droit, Taille::Arrondi(k), Taille::Chanfrein(k, k)] {
                    if ui.selectable_label(genre(t) == genre(c.taille), noms[genre(t)]).clicked() && genre(t) != genre(c.taille) {
                        vers = Some(t);
                    }
                }
            });
        });
    }
    match c.taille {
        Taille::Droit => {}
        Taille::Arrondi(r) => {
            if let Some(v) = field(ui, st, Field::Radius, t!("Rayon coins"), r, 1e-2, " mm", true) {
                vers = Some(Taille::Arrondi(v));
            }
        }
        Taille::Chanfrein(x, y) => {
            let egaux = (x - y).abs() < 1e-3;
            let mut sym = egaux && !st.chanfrein_libre;
            if let Some(v) = field(ui, st, Field::CoinX, t!("Chanfrein X"), x, 1e-2, " mm", true) {
                vers = Some(Taille::Chanfrein(v, if sym { v } else { y }));
            }
            if let Some(v) = field(ui, st, Field::CoinY, t!("Chanfrein Y"), y, 1e-2, " mm", true) {
                vers = Some(Taille::Chanfrein(if sym { v } else { x }, v));
            }
            if let Some(a) = field(ui, st, Field::CoinAngle, t!("Angle"), y.atan2(x).to_degrees(), 1.0, "°", !sym) {
                vers = Some(Taille::Chanfrein(x, x * a.clamp(1.0, 89.0).to_radians().tan()));
            }
            if ui.checkbox(&mut sym, t!("Symétrique (X = Y, 45°)")).on_hover_text(t!("Décoché : X et Y séparés, ou X et l'angle. Les quatre coins restent en miroir.")).changed() {
                st.chanfrein_libre = !sym;
                if sym && !egaux {
                    vers = Some(Taille::Chanfrein(x, x));
                }
            }
        }
    }
    vers
}

/// Un cercle seul : son centre, son rayon et son diamètre (l'un entraîne l'autre).
fn circle_fields(ui: &mut Ui, pal: &Palette, st: &mut PropsState, sketch: &mut Sketch, h: doc::Handle, c: WVec, r: f64) -> Option<String> {
    let mut msg = None;
    let mut vers = None;
    if let Some(v) = field(ui, st, Field::X, t!("Centre X"), c.x, -1e6, " mm", true) {
        vers = Some(WVec::new(v - c.x, 0.0));
    }
    if let Some(v) = field(ui, st, Field::Y, t!("Centre Y"), c.y, -1e6, " mm", true) {
        vers = Some(WVec::new(0.0, v - c.y));
    }
    let mut rayon = field(ui, st, Field::Radius, t!("Rayon"), r, 1e-3, " mm", true);
    if let Some(d) = field(ui, st, Field::Diameter, t!("Diamètre"), 2.0 * r, 2e-3, " mm", true) {
        rayon = Some(d / 2.0);
    }
    if let Some(d) = vers
        && let Err(e) = Xform::Move(d).execute(sketch, &[h])
    {
        msg = Some(e);
    }
    if let Some(v) = rayon
        && let Err(e) = sketch.session.execute("properties.set", &json!({ "handles": [h.hex()], "radius": v }))
    {
        msg = Some(e.to_string());
    }
    ui.label(RichText::new(t!("Entrée ou sortie du champ : appliqué (annulable).")).size(12.0).color(pal.weak));
    msg
}

/// Paramètres d'un réseau associatif, modifiables : tous les exemplaires suivent (arrayedit).
fn array_fields(ui: &mut Ui, pal: &Palette, st: &mut PropsState, sketch: &mut Sketch, h: doc::Handle, a: &doc::ArrayParams) -> Option<String> {
    let mut edit = serde_json::Map::new();
    match &a.kind {
        doc::ArrayKind::Rect(r) => {
            ui.label(RichText::new(t!("Réseau rectangulaire, lié à sa forme d'origine")).font(theme::bold(13.0)));
            if let Some(v) = field(ui, st, Field::Cols, t!("Colonnes"), f64::from(r.cols), 1.0, "", true) {
                edit.insert("cols".into(), json!(v.round().max(1.0) as u32));
            }
            if let Some(v) = field(ui, st, Field::Rows, t!("Rangées"), f64::from(r.rows), 1.0, "", true) {
                edit.insert("rows".into(), json!(v.round().max(1.0) as u32));
            }
            if let Some(v) = field(ui, st, Field::ColSpacing, t!("Pas X"), r.col_spacing, -1e6, " mm", true) {
                edit.insert("colSpacing".into(), json!(v));
            }
            if let Some(v) = field(ui, st, Field::RowSpacing, t!("Pas Y"), r.row_spacing, -1e6, " mm", true) {
                edit.insert("rowSpacing".into(), json!(v));
            }
        }
        doc::ArrayKind::Polar(p) => {
            ui.label(RichText::new(t!("Réseau circulaire, lié à sa forme d'origine")).font(theme::bold(13.0)));
            if let Some(v) = field(ui, st, Field::Items, t!("Nombre"), f64::from(p.items), 1.0, "", true) {
                edit.insert("items".into(), json!(v.round().max(1.0) as u32));
            }
            if let Some(v) = field(ui, st, Field::Fill, t!("Angle couvert"), p.fill, -360.0, "°", true) {
                edit.insert("angle".into(), json!(v.clamp(-360.0, 360.0)));
            }
            let mut rot = p.rotate;
            if ui.checkbox(&mut rot, t!("Tourner les copies")).changed() {
                edit.insert("rotate".into(), json!(rot));
            }
            ui.label(RichText::new(tf!("Centre : {} ; {}", unites::pres(p.center.x, 3), unites::pres(p.center.y, 3))).size(12.0).color(pal.weak));
        }
    }
    let mut msg = None;
    if !edit.is_empty() {
        edit.insert("handle".into(), json!(h.hex()));
        if let Err(e) = sketch.session.execute("arrayedit", &serde_json::Value::Object(edit)) {
            msg = Some(e.to_string());
        }
    }
    if ui.button(t!("Modifier la forme d'origine")).on_hover_text(t!("La forme sort du réseau pour être modifiée ; « Terminer » met à jour tous les exemplaires")).clicked()
        && let Err(e) = sketch.session.execute("arrayedit", &json!({ "handle": h.hex(), "source": {} }))
    {
        msg = Some(e.to_string());
    }
    msg
}

/// Libellé français d'une étape d'annulation de CadCraft (nom de commande en anglais).
pub fn step_label(s: &str) -> String {
    let t = s.trim();
    let fr = match t.to_ascii_lowercase().as_str() {
        "line" => t!("Ligne"),
        "pline" | "polyline" => t!("Polyligne"),
        "rectang" | "rectangle" => t!("Rectangle"),
        "circle" => t!("Cercle"),
        "arc" => t!("Arc"),
        "ellipse" => t!("Ellipse"),
        "polygon" => t!("Polygone"),
        "spline" => t!("Spline"),
        "point" | "multiple point" => t!("Point"),
        "move" => t!("Déplacer"),
        "copy" => t!("Copier"),
        "rotate" => t!("Rotation"),
        "mirror" => t!("Miroir"),
        "scale" => t!("Échelle"),
        "offset" => t!("Décaler"),
        "trim" => t!("Ajuster"),
        "extend" => t!("Prolonger"),
        "fillet" => t!("Raccord"),
        "chamfer" => t!("Chanfrein"),
        "erase" => t!("Effacer"),
        "explode" => t!("Décomposer"),
        "join" => t!("Joindre"),
        "break" => t!("Couper"),
        "arrayrect" | "arraypolar" | "array" => t!("Réseau"),
        "arrayedit" => t!("Modifier le réseau"),
        "properties.set" | "properties" => t!("Propriétés"),
        "layer.set" => t!("Contour (visibilité, verrou, nom)"),
        "layer.delete" => t!("Supprimer un contour"),
        _ => return t.to_owned(),
    };
    fr.to_owned()
}

/// Un champ numérique ; renvoie la valeur quand elle est validée.
#[allow(clippy::too_many_arguments)]
fn field(ui: &mut Ui, st: &mut PropsState, f: Field, label: &str, value: f64, min: f64, suffix: &str, enabled: bool) -> Option<f64> {
    let mut v = match st.edit {
        Some((k, e)) if k == f => e,
        _ => value,
    };
    let mut commit = None;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(90.0, 20.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, theme::regular(13.0), ui.visuals().weak_text_color());
        if !enabled {
            // largeur ou hauteur nulle (trait horizontal ou vertical) : rien à mettre à l'échelle
            ui.label(RichText::new(unites::texte(makercraft_langue::decimale(&format!("{value:.3}{suffix}")))).color(ui.visuals().weak_text_color()));
            return;
        }
        // pas de rabot silencieux d'une valeur hors limites : seule une saisie modifie le dessin
        let dv = DragValue::new(&mut v).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(min..=1e6).clamp_existing_to_range(false).speed(0.1).max_decimals(3).unite(suffix).update_while_editing(false);
        let resp = ui.add(dv);
        if resp.changed() {
            st.edit = Some((f, v));
        }
        if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
            st.edit = None;
            if v.is_finite() && (v - value).abs() > 1e-9 {
                commit = Some(v);
            }
        }
    });
    commit
}

/// Grille 3 x 3 du point de référence.
fn anchor_grid(ui: &mut Ui, pal: &Palette, anchor: &mut u8) {
    let (r, resp) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::click());
    let p = ui.painter();
    p.rect_stroke(r.shrink(6.0), CornerRadius::ZERO, Stroke::new(1.0, pal.line2), StrokeKind::Middle);
    let cell = |i: u8| {
        let (c, l) = (f32::from(i % 3), f32::from(i / 3));
        r.min + vec2(6.0 + c * 18.0, 6.0 + l * 18.0)
    };
    for i in 0..9 {
        let at = cell(i);
        let on = i == *anchor;
        p.rect(Rect::from_center_size(at, vec2(8.0, 8.0)), CornerRadius::same(1), if on { pal.orange } else { pal.canvas }, Stroke::new(1.2, if on { pal.orange } else { pal.weak }), StrokeKind::Middle);
    }
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some(i) = (0..9).min_by(|a, b| cell(*a).distance(pos).total_cmp(&cell(*b).distance(pos)))
    {
        *anchor = i;
    }
    resp.on_hover_text(t!("Point de référence"));
}

/// Commentaires libres du contour `layer`, enregistrés dans le projet.
pub fn comments(ui: &mut Ui, pal: &Palette, all: &mut BTreeMap<String, String>, layer: &str) {
    ui.label(RichText::new(tf!("Contour {layer}")).font(theme::bold(13.0)));
    let mut text = all.get(layer).cloned().unwrap_or_default();
    let resp = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(10).desired_width(f32::INFINITY).hint_text(t!("Notes sur ce contour : intention, cotes à respecter, outil prévu...")));
    if resp.changed() {
        if text.trim().is_empty() {
            all.remove(layer);
        } else {
            all.insert(layer.to_owned(), text);
        }
    }
    ui.label(RichText::new(t!("Contour courant ou celui de l'objet choisi. Les commentaires s'enregistrent dans le projet .mkc.")).size(12.0).color(pal.weak));
    let others: Vec<&String> = all.keys().filter(|k| k.as_str() != layer).collect();
    if !others.is_empty() {
        ui.label(RichText::new(tf!("Autres contours commentés : {}", others.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))).size(12.0).color(pal.weak));
    }
}
