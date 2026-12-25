//! Vue 2D du dessin, pilotée par le moteur de CadCraft : on clique les points des commandes
//! (accroches sur les extrémités, milieux, centres, intersections), on tape des valeurs ou des
//! commandes dans la ligne de commande, Entrée valide, Échap annule, Suppr efface la sélection.
//! Molette : zoom autour du curseur ; bouton du milieu (ou clic gauche hors commande) : déplacer.

use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, CornerRadius, Key, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use makercraft_assistant_ui::champs::Unite as _;
use makercraft_langue::{n, t, tf, unites};
use makercraft_dao::Sketch;
use makercraft_dao::sketch::engine::{Input, Prompt, Session, View, snap};
use makercraft_dao::sketch::{cgeom, doc, render};

use super::select_frame;
use crate::theme::{self, Palette};

/// Accroches actives : extrémité, milieu, centre, intersection, quadrant.
const OSMODE: u32 = 1 | 2 | 4 | 16 | 32;
/// Rayon de capture des accroches et des objets (pixels).
const APERTURE_PX: f64 = 10.0;
const CMDLINE_H: f32 = 34.0;

type WVec = cgeom::Vec2;

/// Transformation monde (mm) <-> écran pour la vue courante.
#[derive(Clone, Copy)]
pub struct Xf {
    rect: Rect,
    center: WVec,
    /// pixels par mm
    scale: f64,
}

impl Xf {
    pub fn to_screen(self, p: WVec) -> Pos2 {
        let c = self.rect.center();
        pos2(c.x + ((p.x - self.center.x) * self.scale) as f32, c.y - ((p.y - self.center.y) * self.scale) as f32)
    }

    pub fn to_world(self, s: Pos2) -> WVec {
        let c = self.rect.center();
        WVec::new(self.center.x + f64::from(s.x - c.x) / self.scale, self.center.y - f64::from(s.y - c.y) / self.scale)
    }
}

/// Aides au tracé (barre en bas à gauche de la vue, F3 / F8 / F9 / F10).
#[derive(Debug, Clone, Copy, Default)]
pub struct Aids {
    /// Accroches coupées (F3).
    pub osnap_off: bool,
    /// Types d'accroches (masque AutoCAD) ; 0 : celles par défaut.
    pub osmode: u32,
    /// Ortho (F8) : horizontal ou vertical depuis le point précédent.
    pub ortho: bool,
    /// Grille magnétique (F9) et son pas en mm (0 : 5 mm, ou 1/4 de pouce).
    pub grid_snap: bool,
    pub grid_step: f64,
    /// Polaire (F10) et son pas d'angle (0 : 15°).
    pub polar: bool,
    pub polar_step: f64,
}

/// Types d'accroches proposés : (bit AutoCAD, libellé).
const SNAP_KINDS: [(u32, &str); 8] = [
    (1, n!("Extrémité")),
    (2, n!("Milieu")),
    (4, n!("Centre")),
    (16, n!("Quadrant")),
    (32, n!("Intersection")),
    (128, n!("Perpendiculaire")),
    (256, n!("Tangente")),
    (512, n!("Proche")),
];

impl Aids {
    pub fn osmode(&self) -> u32 {
        if self.osmode == 0 { OSMODE } else { self.osmode }
    }

    fn grid(&self) -> f64 {
        match self.grid_step {
            g if g > 0.0 => g,
            _ if unites::pouces() => unites::POUCE / 4.0,
            _ => 5.0,
        }
    }

    /// Pas proposés pour la grille, en mm : des fractions rondes de l'unité affichée.
    fn grilles() -> [f64; 6] {
        if unites::pouces() { [32.0, 16.0, 8.0, 4.0, 2.0, 1.0].map(|d| unites::POUCE / d) } else { [0.5, 1.0, 2.0, 2.5, 5.0, 10.0] }
    }

    fn polar_deg(&self) -> f64 {
        if self.polar_step > 0.0 { self.polar_step } else { 15.0 }
    }

    /// Point `w` contraint par la grille, puis par ortho ou polaire depuis `base`.
    pub fn constrain(&self, w: WVec, base: Option<WVec>) -> WVec {
        let mut p = w;
        if self.grid_snap {
            let g = self.grid();
            p = WVec::new((p.x / g).round() * g, (p.y / g).round() * g);
        }
        if let Some(b) = base {
            let d = p - b;
            if self.ortho {
                p = if d.x.abs() >= d.y.abs() { WVec::new(p.x, b.y) } else { WVec::new(b.x, p.y) };
            } else if self.polar {
                let len = (d.x * d.x + d.y * d.y).sqrt();
                let step = self.polar_deg().to_radians();
                let a = (d.y.atan2(d.x) / step).round() * step;
                p = b + WVec::new(len * a.cos(), len * a.sin());
            }
        }
        p
    }
}

/// Point de départ des aides ortho et polaire : la base de l'invite, sauf pour un coin opposé
/// (rectangle, fenêtre de sélection) où F8 rendrait le rectangle plat.
/// Clé d'un état du dessin : le pointeur seul ne suffit pas, une commande en cours (polyligne)
/// modifie le dessin sur place, seule la révision change.
fn doc_key(s: &Session) -> (u64, usize) {
    s.state().map_or((0, 0), |st| (st.revision, Arc::as_ptr(&st.doc) as usize))
}

fn aid_base(s: &Session) -> Option<WVec> {
    s.current_prompt().filter(|p| !p.corner).and_then(|p| p.base)
}

/// Ce que la vue rapporte à l'atelier.
#[derive(Default)]
pub struct Outcome {
    /// Le dessin a changé.
    pub changed: bool,
    pub status: Option<String>,
    /// Ouvrir la boîte des cotes de la sélection (Entrée).
    pub open_dims: bool,
    /// Commande demandée par un menu, à lancer par l'atelier (mêmes règles que le ruban).
    pub command: Option<&'static str>,
    /// Pont ajouté, déplacé ou supprimé.
    pub mark: Option<MarkEdit>,
    /// Nouveau rayon ou chanfrein du rectangle en cours.
    pub coins: Option<f64>,
}

/// Geste sur les ponts d'un parcours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MarkEdit {
    /// Clic hors des ponts : point visé et portée du clic (mm).
    Add(WVec, f64),
    Move(usize, WVec),
    Remove(usize),
    /// Clic sur un repère qui ne se déplace pas.
    Click(usize),
}

/// Rayon d'un pont à l'écran, et portée de la souris autour (pixels).
const MARK_PX: f32 = 5.0;
const MARK_HIT_PX: f32 = 10.0;

/// État du dessin déjà mis en liste : sa version, et l'unité affichée (pouces ou non).
type CleCache = ((u64, usize), bool);

#[derive(Default)]
pub struct SketchView {
    pub cmdline: String,
    /// Liste d'affichage en cache : dessin (pointeur), unité des cotes et finesse.
    cache: Option<(CleCache, f64, Arc<render::DisplayList>)>,
    snap: Option<snap::SnapHit>,
    cursor: Option<WVec>,
    /// Une vue a été choisie (sinon : cadrer au premier affichage).
    framed: bool,
    /// Le dessin se modifie (étape Dessin) ; sinon on ne fait que regarder.
    pub editable: bool,
    /// Ne pas marquer l'origine (zéro pièce) dans la vue.
    pub hide_origin: bool,
    /// Aides au tracé : accroches, grille, ortho, polaire.
    pub aids: Aids,
    /// Point du sommet visé par le dernier clic droit en édition des nœuds.
    node_menu: Option<WVec>,
    /// Édition des nœuds (double-clic sur un objet) : l'objet, et la poignée glissée.
    nodes: Option<doc::Handle>,
    node_drag: Option<usize>,
    /// Proportions déliées (Propriétés) : les poignées étirent sur un axe ; Ctrl inverse.
    pub free_scale: bool,
    /// Commandes de CadCraft refusées dans la ligne de commande (Options) : seules les valeurs
    /// demandées par une commande en cours y passent.
    pub no_commands: bool,
    /// Rectangle en cours à coins cassés : (chanfrein, valeur), réglable dans la barre.
    pub coins: Option<(bool, f64)>,
    /// Dessin masqué (étape Brut).
    pub sans_dessin: bool,
    /// La commande en cours se répète jusqu'à Échap.
    pub verrou: bool,
    /// Cotes tapées pour l'outil en boucle, reprises à chaque tracé (t385).
    pub reprises: Reprises,
    /// Geste en cours sur le cadre de sélection.
    drag: Option<select_frame::Drag>,
    /// Coin de départ (écran) d'un rectangle de sélection.
    window: Option<Pos2>,
    /// Menu des vues : position et passe d'ouverture.
    zoom_menu: Option<(Pos2, u64)>,
    /// Messages de CadCraft déjà montrés (résultats de mesure...).
    log_seen: usize,
    /// Brut (xmin, ymin, xmax, ymax), pour ses accroches et les variables W, H des expressions.
    pub stock: [f64; 4],
    /// Accroche sur un coin, un milieu de bord ou le centre du brut.
    stock_snap: Option<(WVec, &'static str)>,
    /// Ponts du parcours choisi, déplaçables à la souris (étape Parcours) ; `None` : rien.
    pub marks: Option<Vec<WVec>>,
    /// Les repères se cliquent mais ne se déplacent pas (coins à dégager).
    pub marks_fixed: bool,
    mark_sel: Option<usize>,
    mark_drag: Option<usize>,
    /// Finesse et transformation du dernier affichage.
    tol: f64,
    xf: Option<Xf>,
}

impl SketchView {
    /// Recadre la vue sur `b` (xmin, ymin, xmax, ymax) au prochain affichage.
    pub fn frame(&mut self, sketch: &mut Sketch, b: [f64; 4], rect_aspect: f64) {
        let w = (b[2] - b[0]).max(1.0);
        let h = (b[3] - b[1]).max(1.0);
        let height = (h.max(w / rect_aspect.max(0.1))) * 1.15;
        if let Ok(st) = sketch.session.state_mut() {
            st.set_view_quiet(View { center: WVec::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0), height, twist: 0.0 });
        }
        self.framed = true;
    }

    pub fn needs_frame(&self) -> bool {
        !self.framed
    }

    pub fn reset(&mut self) {
        self.cache = None;
        self.framed = false;
        self.cmdline.clear();
    }

    fn list(&mut self, sketch: &Sketch, tol: f64) -> Arc<render::DisplayList> {
        let key = (doc_key(&sketch.session), unites::pouces());
        if let Some((k, t, l)) = &self.cache
            && *k == key
            && (*t / tol - 1.0).abs() < 0.5
        {
            return l.clone();
        }
        let l = Arc::new(sketch.display(tol));
        self.cache = Some((key, tol, l.clone()));
        l
    }

    /// Repère choisi d'un clic (une copie à l'étape Imbrication).
    pub fn mark_selected(&self) -> Option<usize> {
        self.mark_sel
    }

    pub fn select_mark(&mut self, i: Option<usize>) {
        self.mark_sel = i;
    }

    /// Souris et clavier sur les ponts : clic pour choisir ou ajouter, glisser, Suppr.
    fn marks_input(&mut self, ui: &Ui, resp: &egui::Response, xf: &Xf, out: &mut Outcome) {
        let Some(marks) = &self.marks else {
            self.mark_sel = None;
            self.mark_drag = None;
            return;
        };
        self.mark_sel = self.mark_sel.filter(|i| *i < marks.len());
        self.mark_drag = self.mark_drag.filter(|i| *i < marks.len());
        let hit = |at: Pos2| {
            let near = marks.iter().enumerate().map(|(i, m)| (i, xf.to_screen(*m).distance(at))).min_by(|a, b| a.1.total_cmp(&b.1));
            near.filter(|(_, d)| *d <= MARK_HIT_PX).map(|(i, _)| i)
        };
        if self.marks_fixed {
            self.mark_sel = None;
            self.mark_drag = None;
            if resp.hover_pos().is_some_and(|p| hit(p).is_some()) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                out.mark = resp.interact_pointer_pos().and_then(hit).map(MarkEdit::Click);
            }
            return;
        }
        if resp.hover_pos().is_some_and(|p| hit(p).is_some()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let (origin, pointer, del) = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos(), i.key_pressed(Key::Delete)));
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.mark_drag = origin.and_then(hit);
        }
        if resp.drag_stopped()
            && let (Some(i), Some(p)) = (self.mark_drag.take(), pointer)
        {
            self.mark_sel = None;
            out.mark = Some(MarkEdit::Move(i, xf.to_world(p)));
        }
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            match hit(p) {
                Some(i) => self.mark_sel = if self.mark_sel == Some(i) { None } else { Some(i) },
                None => {
                    self.mark_sel = None;
                    out.mark = Some(MarkEdit::Add(xf.to_world(p), APERTURE_PX / xf.scale));
                }
            }
        }
        if del
            && resp.hovered()
            && let Some(i) = self.mark_sel.take()
        {
            out.mark = Some(MarkEdit::Remove(i));
        }
    }

    /// Affiche la vue dans `rect`. `under` dessine par-dessous le dessin (brut, brides) et
    /// `over` par-dessus (trajectoires).
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        pal: &Palette,
        sketch: &mut Sketch,
        under: impl FnOnce(&Painter, &Xf),
        over: impl FnOnce(&Painter, &Xf),
    ) -> Outcome {
        let mut out = Outcome::default();
        let editable = self.editable;
        let canvas = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - if editable { CMDLINE_H + 6.0 } else { 0.0 }));
        let resp = ui.interact(canvas, ui.scope_id().with("dessin-2d"), Sense::click_and_drag());
        sketch.session.viewport_px = (f64::from(canvas.width()), f64::from(canvas.height()));
        let view = sketch.session.state().map(|st| st.view()).unwrap_or_default();
        let xf = Xf { rect: canvas, center: view.center, scale: f64::from(canvas.height()) / view.height.max(1e-9) };
        self.xf = Some(xf);
        let before = doc_key(&sketch.session);
        let tol = 0.5 / xf.scale;
        self.tol = tol;
        let list = self.list(sketch, tol);
        let running = sketch.session.running.is_some();
        // cadre de sélection : objets choisis, modifiables, hors commande
        // l'objet en édition des nœuds doit rester modifiable et choisi
        if let Some(h) = self.nodes
            && (running || sketch.editable(&[h]).is_empty() || sketch.session.selection() != [h])
        {
            self.nodes = None;
            self.node_drag = None;
        }
        let frame_sel = if editable && !running && self.nodes.is_none() { sketch.editable(&sketch.session.selection()) } else { Vec::new() };
        let frame = if frame_sel.is_empty() { None } else { select_frame::bbox(&list, &frame_sel) };
        let (shift, ctrl, pointer) = ui.input(|i| (i.modifiers.shift, i.modifiers.command, i.pointer.interact_pos()));
        let free = self.free_scale != ctrl;
        let cmd_id = ui.scope_id().with("ligne-de-commande");
        let typing = ui.memory(|m| m.has_focus(cmd_id));

        // ----------------------------------------------------------------- souris
        let s = &mut sketch.session;
        if let Some(hp) = resp.hover_pos() {
            let w = xf.to_world(hp);
            s.cursor = w;
            self.cursor = Some(w);
            self.snap = None;
            self.stock_snap = None;
            if editable
                && ((running && !s.picking_objects()) || self.node_drag.is_some())
                && let Ok(d) = s.doc()
            {
                let base = s.current_prompt().and_then(|p| p.base);
                if !self.aids.osnap_off {
                    self.snap = snap::osnap(d, &doc::Space::Model, w, APERTURE_PX / xf.scale, self.aids.osmode(), base, false);
                    self.stock_snap = if self.snap.is_none() { stock_point(self.stock, w, APERTURE_PX / xf.scale) } else { None };
                }
            }
            if self.drag.is_none()
                && let Some(b) = frame
                && let Some(g) = select_frame::hit(&xf, b, hp)
            {
                ui.ctx().set_cursor_icon(g.cursor());
            }
            let scroll = crate::souris::courante().molette(ui.input(|i| i.smooth_scroll_delta.y));
            if scroll != 0.0 {
                zoom_at(s, view, w, (-scroll / 300.0).exp());
            }
        } else {
            self.cursor = None;
            self.snap = None;
        }
        if editable
            && !running
            && resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(o) = ui.input(|i| i.pointer.press_origin())
        {
            let node = self.nodes.and_then(|h| s.grips_of(h).ok()).and_then(|g| g.iter().position(|q| xf.to_screen(*q).distance(o) <= 8.0));
            if node.is_some() {
                self.node_drag = node;
            } else if self.nodes.is_some() {
                self.window = Some(o);
            } else {
                match frame.and_then(|b| select_frame::hit(&xf, b, o).map(|g| (b, g))) {
                    Some((bbox, grip)) => self.drag = Some(select_frame::Drag { grip, start: xf.to_world(o), bbox }),
                    None => self.window = Some(o),
                }
            }
        }
        self.marks_input(ui, &resp, &xf, &mut out);
        let pan =
            resp.dragged_by(egui::PointerButton::Middle) || (resp.dragged_by(egui::PointerButton::Primary) && !editable && self.mark_drag.is_none());
        if pan {
            let d = resp.drag_delta();
            let v = View { center: view.center - WVec::new(f64::from(d.x), -f64::from(d.y)) / xf.scale, ..view };
            if let Ok(st) = s.state_mut() {
                st.set_view_quiet(v);
            }
        }
        let active = self.drag.zip(pointer).map(|(d, p)| d.xform(xf.to_world(p), shift, free));
        if resp.drag_stopped() {
            if let (Some(i), Some(h), Some(p)) = (self.node_drag.take(), self.nodes, pointer) {
                // sommet déplacé : accroche, sinon aides au tracé (grille...)
                let w = self
                    .snap
                    .as_ref()
                    .map(|hit| hit.point)
                    .or(self.stock_snap.map(|(q, _)| q))
                    .unwrap_or_else(|| self.aids.constrain(xf.to_world(p), None));
                let depart = sketch.session.grips_of(h).ok().and_then(|g| g.get(i).copied());
                let fait = depart.and_then(|q| sketch.tirer_rectangle(h, q, w)).unwrap_or_else(|| {
                    sketch.session.grip_edit(h, i, w, makercraft_dao::sketch::engine::grips::GripMode::Stretch).map(|_| ()).map_err(|e| e.to_string())
                });
                if let Err(e) = fait {
                    out.status = Some(e);
                }
            } else if let (Some(x), Some(_)) = (active, self.drag.take()) {
                if let Err(e) = x.execute(sketch, &frame_sel) {
                    out.status = Some(e);
                }
            } else if let (Some(a), Some(b)) = (self.window.take(), pointer) {
                let mut pick = sketch.editable(&select_frame::window_pick(&list, xf.to_world(a), xf.to_world(b)));
                if shift {
                    for h in sketch.session.selection() {
                        if !pick.contains(&h) {
                            pick.push(h);
                        }
                    }
                }
                sketch.session.set_selection(pick);
            }
        }
        let s = &mut sketch.session;
        if editable
            && resp.clicked()
            && let Some(hp) = resp.interact_pointer_pos()
        {
            let w = xf.to_world(hp);
            let r = if s.running.is_some() {
                if s.picking_objects() {
                    match s.pick_object(&doc::Space::Model, w, APERTURE_PX / xf.scale) {
                        Ok(Some(h)) => s.input_object(h, Some(w)),
                        _ => Ok(()),
                    }
                } else if s.current_prompt().is_some_and(|p| !p.accept.point && !p.accept.select) {
                    // une valeur est attendue : un clic effacerait la question sans y répondre
                    out.status = Some(t!("Taper la valeur demandée dans la ligne de commande, puis Entrée").into());
                    Ok(())
                } else if let Some(hit) = self.snap {
                    s.input_snapped(hit)
                } else if let Some((q, _)) = self.stock_snap {
                    s.input(Input::Point(q))
                } else {
                    s.input(Input::Point(self.aids.constrain(w, aid_base(s))))
                }
            } else {
                // hors commande : un clic choisit l'objet sous le curseur (et lui seul), dans le
                // vide il vide la sélection ; Maj ajoute ou retire l'objet (Carbide Create, Galaad)
                match s.pick_object(&doc::Space::Model, w, APERTURE_PX / xf.scale) {
                    Ok(hit) => {
                        let mut sel = if shift { s.selection() } else { Vec::new() };
                        if let Some(h) = hit {
                            match sel.iter().position(|x| *x == h) {
                                Some(i) => {
                                    sel.remove(i);
                                }
                                None => sel.push(h),
                            }
                        }
                        s.set_selection(sel);
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            };
            if let Err(e) = r {
                out.status = Some(e.to_string());
            }
        }
        // double-clic sur un objet : édition de ses nœuds (sommets, milieux, centre)
        if editable
            && !running
            && resp.double_clicked()
            && let Some(hp) = resp.interact_pointer_pos()
            && let Ok(Some(h)) = sketch.session.pick_object(&doc::Space::Model, xf.to_world(hp), APERTURE_PX / xf.scale)
            && !sketch.editable(&[h]).is_empty()
        {
            self.nodes = Some(h);
            sketch.session.set_selection(vec![h]);
            out.status = Some(t!("Édition des nœuds : glisser un sommet ; Échap ou clic dans le vide pour finir").into());
        }
        let s = &mut sketch.session;
        // bouton du milieu : menu des vues (le glissement, lui, déplace la vue)
        if resp.clicked_by(egui::PointerButton::Middle) {
            self.zoom_menu = resp.interact_pointer_pos().map(|p| (p, ui.ctx().cumulative_pass_nr()));
        }

        // ----------------------------------------------------------------- clavier
        if editable && (resp.hovered() || typing) {
            // Échap : d'abord le geste en cours, sinon la commande et la sélection
            if ui.input(|i| i.key_pressed(Key::Escape)) && self.drag.take().is_none() && self.window.take().is_none() && self.nodes.take().is_none() {
                s.cancel();
                s.set_selection(Vec::new());
                self.cmdline.clear();
            }
            if !typing && ui.input(|i| i.key_pressed(Key::Delete)) && !s.selection().is_empty() && s.running.is_none() {
                out.status = s.cmdline("erase").err().map(|e| e.to_string());
                if s.running.is_some() {
                    let _ = s.input(Input::Enter);
                }
            }
            if !typing && frame.is_some() && ui.input(|i| i.key_pressed(Key::Enter)) {
                out.open_dims = true;
            }
        }

        // ----------------------------------------------------------------- dessin
        let p = ui.painter_at(canvas);
        p.rect_filled(canvas, CornerRadius::same(10), pal.canvas);
        grid(&p, &xf, pal);
        under(&p, &xf);
        let list = self.list(sketch, tol);
        let sel = sketch.session.selection();
        if !self.sans_dessin {
            paint_list(&p, &xf, &list, pal, &sel);
        }
        over(&p, &xf);
        if !self.hide_origin {
            let o = xf.to_screen(WVec::new(0.0, 0.0));
            origin_symbol(&p, o, pal);
            let zone = egui::Rect::from_center_size(o, vec2(22.0, 22.0));
            if canvas.contains(o) {
                ui.interact(zone, ui.scope_id().with("zero-piece"), egui::Sense::hover())
                    .on_hover_text(t!("Zéro pièce : X0 Y0 ici, Z0 sur le dessus du brut (ou sur le martyr, selon le projet)."));
            }
        }
        for (i, m) in self.marks.iter().flatten().enumerate() {
            let c = match (self.mark_drag == Some(i), pointer) {
                (true, Some(q)) => q,
                _ => xf.to_screen(*m),
            };
            let on = self.mark_sel == Some(i) || self.mark_drag == Some(i);
            p.circle(c, MARK_PX, if on { pal.orange } else { pal.canvas }, Stroke::new(2.0, pal.orange));
        }
        let frame_sel = if editable && sketch.session.running.is_none() { sketch.editable(&sel) } else { Vec::new() };
        if let Some(b) = select_frame::bbox(&list, &frame_sel) {
            select_frame::paint(&p, &xf, b, pal.orange, pal.canvas, &list, &frame_sel, active);
        }
        if let (Some(a), Some(b)) = (self.window, pointer) {
            select_frame::paint_window(&p, a, b, pal.blue);
        }
        if let Some(h) = self.nodes
            && let Ok(g) = sketch.session.grips_of(h)
        {
            for (k, q) in g.iter().enumerate() {
                let c = xf.to_screen(*q);
                let hot = pointer.is_some_and(|m| m.distance(c) <= 8.0) || self.node_drag == Some(k);
                p.rect(
                    Rect::from_center_size(c, vec2(9.0, 9.0)),
                    CornerRadius::same(1),
                    if hot { pal.orange } else { pal.canvas },
                    Stroke::new(1.5, pal.orange),
                    StrokeKind::Middle,
                );
            }
            if let (Some(k), Some(m)) = (self.node_drag, pointer)
                && let Some(q) = g.get(k)
            {
                let to = self.snap.as_ref().map_or(m, |hit| xf.to_screen(hit.point));
                p.extend(egui::Shape::dashed_line(&[xf.to_screen(*q), to], Stroke::new(1.2, pal.orange), 5.0, 4.0));
                p.rect_stroke(Rect::from_center_size(to, vec2(9.0, 9.0)), CornerRadius::same(1), Stroke::new(1.5, pal.orange), StrokeKind::Middle);
            }
        }
        let s = &mut sketch.session;
        if editable
            && s.running.is_some()
            && let Some(c) = self.cursor
            && let Ok(d) = s.doc()
        {
            let preview = s.preview(
                self.snap.as_ref().map(|h| h.point).or(self.stock_snap.map(|(q, _)| q)).unwrap_or_else(|| self.aids.constrain(c, aid_base(s))),
            );
            if !preview.is_empty() {
                let opts = render::Options { tolerance: tol, ..render::Options::default() };
                let pl = render::build_entities(d, preview.iter(), &opts);
                paint_rubber(&p, &xf, &pl, pal.orange);
            }
        }
        if let Some(h) = &self.snap {
            let c = xf.to_screen(h.point);
            p.rect_stroke(Rect::from_center_size(c, vec2(11.0, 11.0)), CornerRadius::ZERO, Stroke::new(1.6, pal.orange), StrokeKind::Middle);
            p.text(c + vec2(10.0, -10.0), Align2::LEFT_BOTTOM, snap_label(h.name), theme::regular(11.5), pal.orange);
        }
        // point qui sera pris (grille, ortho, polaire), quand aucune accroche ne le capte
        if editable
            && self.snap.is_none()
            && self.stock_snap.is_none()
            && (self.aids.grid_snap || self.aids.ortho || self.aids.polar)
            && let Some(c) = self.cursor
            && sketch.session.running.is_some()
        {
            let q = xf.to_screen(self.aids.constrain(c, aid_base(&sketch.session)));
            p.line_segment([q - vec2(6.0, 0.0), q + vec2(6.0, 0.0)], Stroke::new(1.4, pal.blue));
            p.line_segment([q - vec2(0.0, 6.0), q + vec2(0.0, 6.0)], Stroke::new(1.4, pal.blue));
        }
        if let Some((q, name)) = self.stock_snap {
            let c = xf.to_screen(q);
            p.rect_stroke(Rect::from_center_size(c, vec2(11.0, 11.0)), CornerRadius::ZERO, Stroke::new(1.6, pal.orange), StrokeKind::Middle);
            p.text(c + vec2(10.0, -10.0), Align2::LEFT_BOTTOM, name, theme::regular(11.5), pal.orange);
        }
        if let Some(c) = self.cursor {
            let pos = self.snap.as_ref().map_or(c, |h| h.point);
            p.text(
                canvas.right_bottom() - vec2(12.0, 10.0),
                Align2::RIGHT_BOTTOM,
                position(pos),
                theme::mono(12.0),
                pal.weak,
            );
        }
        p.rect_stroke(canvas, CornerRadius::same(10), Stroke::new(1.0, pal.card_line), StrokeKind::Inside);

        // ----------------------------------------------------------------- aides au tracé
        if editable {
            self.aids_bar(ui, canvas, pal);
        }

        // ----------------------------------------------------------------- menus
        if editable {
            if resp.secondary_clicked() {
                self.node_menu = self
                    .nodes
                    .zip(resp.interact_pointer_pos())
                    .and_then(|(h, m)| sketch.session.grips_of(h).ok()?.into_iter().find(|q| xf.to_screen(*q).distance(m) <= 8.0));
            }
            let node = self.nodes.zip(self.node_menu);
            resp.context_menu(|ui| match node {
                Some((h, at)) => vertex_menu(ui, sketch, h, at, &mut out),
                None => context_menu(ui, sketch, &list, &mut out),
            });
        }
        self.zoom_popup(ui, sketch, &list, view);

        // ----------------------------------------------------------------- ligne de commande
        if editable {
            let cr = Rect::from_min_max(pos2(rect.left(), canvas.bottom() + 6.0), rect.max);
            self.command_line(ui, cr, pal, sketch, cmd_id, &mut out);
        }
        // résultats et messages de CadCraft (distance, aire...) : le dernier, sous la vue
        let n = sketch.session.log.len();
        if n > self.log_seen {
            if out.status.is_none()
                && let Some(m) = sketch.session.log.last()
            {
                out.status = Some(translate(&resultat(m)));
            }
            self.log_seen = n;
        }
        // saisie au curseur : longueur et angle depuis le point précédent
        if editable
            && let Some(c) = self.cursor
            && let Some(base) = sketch.session.current_prompt().and_then(|p| p.base)
            && let Some(m) = pointer
        {
            let to = self
                .snap
                .as_ref()
                .map(|h| h.point)
                .or(self.stock_snap.map(|(q, _)| q))
                .unwrap_or_else(|| self.aids.constrain(c, aid_base(&sketch.session)));
            let d = to - base;
            let text = format!(
                "L {}   {}°",
                fmt_long(d.x.hypot(d.y)),
                fmt_num((d.y.atan2(d.x).to_degrees() * 10.0).round() / 10.0)
            );
            let font = theme::mono(11.5);
            let g = ui.painter().layout_no_wrap(text, font, pal.text);
            let r = Rect::from_min_size(m + vec2(16.0, 14.0), g.size() + vec2(10.0, 6.0));
            let p = ui.painter_at(canvas);
            p.rect(r, CornerRadius::same(4), pal.card, Stroke::new(1.0, pal.blue), StrokeKind::Inside);
            p.galley(r.min + vec2(5.0, 3.0), g, pal.text);
        }
        let after = doc_key(&sketch.session);
        out.changed = before != after;
        out
    }

    /// Barre des aides au tracé, en bas à gauche de la vue ; clic : marche / arrêt, clic droit :
    /// réglages. F3 accroches, F8 ortho, F9 grille, F10 polaire.
    fn aids_bar(&mut self, ui: &mut Ui, canvas: Rect, pal: &Palette) {
        let a = &mut self.aids;
        if !ui.ctx().egui_wants_keyboard_input() {
            ui.input(|i| {
                if i.key_pressed(Key::F3) {
                    a.osnap_off = !a.osnap_off;
                }
                if i.key_pressed(Key::F8) {
                    a.ortho = !a.ortho;
                    a.polar &= !a.ortho;
                }
                if i.key_pressed(Key::F9) {
                    a.grid_snap = !a.grid_snap;
                }
                if i.key_pressed(Key::F10) {
                    a.polar = !a.polar;
                    a.ortho &= !a.polar;
                }
            });
        }
        let labels = [
            (t!("Accroches"), !a.osnap_off, t!("F3 : accroches aux objets ; clic droit : types d'accroches")),
            (t!("Grille"), a.grid_snap, t!("F9 : points sur la grille ; clic droit : pas")),
            (t!("Ortho"), a.ortho, t!("F8 : traits horizontaux ou verticaux")),
            (t!("Polaire"), a.polar, t!("F10 : angles par pas ; clic droit : pas d'angle")),
        ];
        let font = theme::regular(11.5);
        let mut x = canvas.left() + 10.0;
        let y = canvas.bottom() - 30.0;
        for (k, (label, on, tip)) in labels.iter().enumerate() {
            let text = match k {
                1 => format!("{label} {}", unites::longueur(a.grid())),
                3 => format!("{label} {}°", fmt_num(a.polar_deg())),
                _ => (*label).to_owned(),
            };
            let w = ui.painter().layout_no_wrap(text.clone(), font.clone(), pal.text).size().x + 16.0;
            let r = Rect::from_min_size(pos2(x, y), vec2(w, 22.0));
            let resp = ui.interact(r, ui.scope_id().with(("aide-trace", k)), Sense::click()).on_hover_text(*tip);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, *label));
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::same(5), if *on { theme::mix(pal.card, pal.blue, 0.25) } else { pal.card });
            p.rect_stroke(r, CornerRadius::same(5), Stroke::new(1.0, if *on { pal.blue } else { pal.card_line }), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, text, font.clone(), if *on { pal.text } else { pal.weak });
            if resp.clicked() {
                match k {
                    0 => a.osnap_off = !a.osnap_off,
                    1 => a.grid_snap = !a.grid_snap,
                    2 => {
                        a.ortho = !a.ortho;
                        a.polar &= !a.ortho;
                    }
                    _ => {
                        a.polar = !a.polar;
                        a.ortho &= !a.polar;
                    }
                }
            }
            resp.context_menu(|ui| match k {
                0 => {
                    let mut m = a.osmode();
                    for (bit, name) in SNAP_KINDS {
                        let mut on = m & bit != 0;
                        if ui.checkbox(&mut on, name).changed() {
                            m = if on { m | bit } else { m & !bit };
                            a.osmode = m.max(1);
                        }
                    }
                }
                1 => {
                    for g in Aids::grilles() {
                        if ui.radio(a.grid() == g, unites::longueur(g)).clicked() {
                            a.grid_step = g;
                            a.grid_snap = true;
                        }
                    }
                }
                3 => {
                    for g in [5.0, 10.0, 15.0, 30.0, 45.0, 90.0] {
                        if ui.radio(a.polar_deg() == g, format!("{}°", fmt_num(g))).clicked() {
                            a.polar_step = g;
                            a.polar = true;
                            a.ortho = false;
                        }
                    }
                }
                _ => {
                    ui.label(t!("Pas de réglage"));
                }
            });
            x = r.right() + 4.0;
        }
    }

    /// Boîte englobante des objets `hs` (mm), d'après le dernier affichage.
    pub fn bbox_of(&mut self, sketch: &Sketch, hs: &[doc::Handle]) -> Option<select_frame::BBox> {
        let list = self.list(sketch, self.tol.max(1e-6));
        select_frame::bbox(&list, hs)
    }

    /// Recadre la vue sur `b` (mm), avec une marge.
    pub fn zoom_to(&mut self, sketch: &mut Sketch, b: [f64; 4]) {
        let aspect = self.xf.map_or(1.5, |x| f64::from(x.rect.width() / x.rect.height().max(1.0)));
        self.frame(sketch, b, aspect);
    }

    /// Menu des vues ouvert par un clic du bouton du milieu.
    fn zoom_popup(&mut self, ui: &mut Ui, sketch: &mut Sketch, list: &render::DisplayList, view: View) {
        let Some((at, opened)) = self.zoom_menu else { return };
        let mut pick = None;
        let r = egui::Area::new(ui.scope_id().with("menu-vues")).order(egui::Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(170.0);
                for (k, label) in
                    [(0, t!("Tout voir")), (1, t!("Cadrer la sélection")), (2, t!("Cadrer le brut et le dessin")), (3, t!("Zoom avant")), (4, t!("Zoom arrière"))]
                {
                    if ui.button(label).clicked() {
                        pick = Some(k);
                    }
                }
            });
        });
        let center = view.center;
        match pick {
            Some(0) => {
                let b = sketch.bounds();
                if !b.is_empty() {
                    self.zoom_to(sketch, [b.min.x, b.min.y, b.max.x, b.max.y]);
                }
            }
            Some(1) => {
                let sel = sketch.session.selection();
                if let Some(b) = select_frame::bbox(list, &sel) {
                    self.zoom_to(sketch, b);
                }
            }
            Some(2) => self.framed = false,
            Some(3) => zoom_at(&mut sketch.session, view, center, 0.5),
            Some(4) => zoom_at(&mut sketch.session, view, center, 2.0),
            _ => {}
        }
        let new_click = ui.ctx().cumulative_pass_nr() > opened && r.response.clicked_elsewhere();
        if pick.is_some() || new_click || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.zoom_menu = None;
        }
    }

    /// Champs des cotes reprises par l'outil en boucle : une autre valeur vaut pour les suivants.
    fn champs_repris(&mut self, ui: &mut Ui, pal: &Palette) {
        let mut oublier = false;
        for (_, texte) in self.reprises.cotes.iter_mut() {
            let Reponse::Texte(texte) = texte else { continue };
            // une cote seule, ou un écart @dx,dy
            let (tete, corps) = texte.strip_prefix('@').map_or(("", texte.as_str()), |c| ("@", c));
            let Some(mut v) = corps.split(',').map(|n| n.trim().parse::<f64>().ok()).collect::<Option<Vec<f64>>>() else {
                ui.label(RichText::new(texte.as_str()).font(theme::mono(12.0)).color(pal.weak));
                continue;
            };
            let mut change = false;
            for x in &mut v {
                let r = ui.add(egui::DragValue::new(x).custom_parser(makercraft_assistant_ui::champs::lire_nombre).speed(0.1).max_decimals(3).update_while_editing(false));
                change |= r.on_hover_text(t!("Cote reprise pour les tracés suivants ; tape une autre valeur pour en changer")).changed();
            }
            if change && v.iter().all(|x| x.is_finite() && x.abs() > 1e-6) {
                *texte = format!("{tete}{}", v.iter().map(|x| trim_num(*x)).collect::<Vec<_>>().join(","));
            }
        }
        if self.reprises.cotes.iter().any(|c| matches!(c.1, Reponse::Texte(_))) {
            oublier = ui.small_button(t!("À la souris")).on_hover_text(t!("Oublier ces cotes : les tracés suivants se dimensionnent à la souris")).clicked();
        }
        if oublier {
            self.reprises = Reprises::default();
        }
    }

    fn command_line(&mut self, ui: &mut Ui, r: Rect, pal: &Palette, sketch: &mut Sketch, id: egui::Id, out: &mut Outcome) {
        let s = &mut sketch.session;
        let mut c = ui.new_child(UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
        // ligne de commande vide et active : Ctrl+Z / Ctrl+Y annulent et rétablissent le dessin
        if self.cmdline.is_empty() && s.running.is_none() && c.memory(|m| m.has_focus(id)) {
            let shortcut = |m: egui::Modifiers, k: Key| egui::KeyboardShortcut::new(m, k);
            let redo = c.input_mut(|i| {
                i.consume_shortcut(&shortcut(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::Z))
                    || i.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, Key::Y))
            });
            let undo = !redo && c.input_mut(|i| i.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, Key::Z)));
            if undo || redo {
                out.status = s.cmdline(if undo { "undo" } else { "redo" }).err().map(|e| e.to_string());
            }
        }
        if self.verrou
            && let Err(e) = self.reprises.appliquer(s)
        {
            out.status = Some(e);
        }
        let prompt = s.current_prompt();
        let msg = prompt.as_ref().map_or_else(|| t!("Commande").to_owned(), |p| translate(&p.message));
        c.label(RichText::new(msg).font(theme::bold(13.0)).color(if prompt.is_some() { pal.orange } else { pal.weak }));
        if self.verrou {
            c.label(RichText::new(t!("En boucle, Échap pour finir")).font(theme::regular(12.0)).color(pal.blue));
            self.champs_repris(&mut c, pal);
        }
        if let Some((chanfrein, valeur)) = self.coins {
            let mut v = valeur;
            c.label(if chanfrein { t!("Chanfrein") } else { t!("Rayon") });
            let r = c.add(egui::DragValue::new(&mut v).range(0.1..=500.0).speed(0.1).max_decimals(2).unite(" mm"));
            if r.on_hover_text(t!("Coins de ce rectangle et des suivants")).changed() {
                out.coins = Some(v);
            }
        }
        let mut kw_clicked = None;
        if let Some(p) = &prompt {
            for k in &p.keywords {
                if c.small_button(option_fr(k)).on_hover_text(tf!("Option de la commande (au clavier : {k})")).clicked() {
                    kw_clicked = Some(k.clone());
                }
            }
        }
        let te = egui::TextEdit::singleline(&mut self.cmdline)
            .id(id)
            .font(theme::mono(13.0))
            .hint_text(if prompt.is_some() {
                t!("valeur, x,y ou @dx,dy (calculs : W/2+5), Entrée")
            } else if self.no_commands {
                t!("commandes du ruban (commandes tapées : voir Options)")
            } else {
                t!("commande (ligne, cercle, rect...)")
            })
            .desired_width(c.available_width());
        let resp = c.add(te);
        let s = &mut sketch.session;
        if let Some(k) = kw_clicked {
            out.status = self.reprises.repondre(s, Reponse::Option(k)).err();
        }
        if resp.lost_focus() && c.input(|i| i.key_pressed(Key::Enter)) {
            let text = self.cmdline.trim().to_owned();
            self.cmdline.clear();
            let r = if text.is_empty() {
                if s.running.is_some() {
                    s.input(Input::Enter).map_err(|e| e.to_string())
                } else {
                    // Entrée sur une ligne vide, hors commande : cotes de la sélection
                    out.open_dims = !s.selection().is_empty();
                    Ok(())
                }
            } else if s.running.is_some() {
                // valeur demandée par la commande : expressions évaluées (W, H : brut)
                let (w, h) = (self.stock[2] - self.stock[0], self.stock[3] - self.stock[1]);
                // option tapée en français
                let fr = s.current_prompt().and_then(|p| p.keywords.into_iter().find(|k| option_fr(k).to_lowercase() == text.to_lowercase()));
                let longueur = s.current_prompt().is_none_or(|p| attend_longueur(&p));
                match with_expressions(&text, w, h, longueur) {
                    _ if fr.is_some() => self.reprises.repondre(s, Reponse::Option(fr.unwrap_or_default())),
                    Ok(t) => self.reprises.repondre(s, Reponse::Texte(t)),
                    Err(e) => Err(e),
                }
            } else if self.no_commands {
                Err(t!("commandes de CadCraft désactivées (Options > Général > Dessin) : utiliser le ruban").to_owned())
            } else {
                commande(s, &text)
            };
            out.status = r.err();
            resp.request_focus();
        }
    }
}

/// Réponse donnée à une question de la commande en cours.
#[derive(Debug, Clone, PartialEq)]
pub enum Reponse {
    /// Valeur tapée, en mm.
    Texte(String),
    /// Option de la commande (Diamètre...).
    Option(String),
}

impl Reponse {
    /// Une cote se reprend d'un tracé à l'autre ; un point du dessin, non.
    fn reprise(&self) -> bool {
        match self {
            Self::Texte(t) => t.starts_with('@') || t.parse::<f64>().is_ok(),
            Self::Option(_) => true,
        }
    }

    fn donner(&self, s: &mut Session) -> Result<(), String> {
        match self {
            Self::Texte(t) => s.cmdline(t).map(|_| ()),
            Self::Option(k) => s.input(Input::Keyword(k.clone())).map(|_| ()),
        }
        .map_err(|e| e.to_string())
    }
}

/// Mémoire d'un outil en boucle : ce qui a été répondu à chaque question, par son texte.
#[derive(Debug, Clone, Default)]
pub struct Reprises {
    /// Réponses des tracés précédents.
    cotes: Vec<(String, Reponse)>,
    /// Réponses du tracé en cours.
    donnees: Vec<(String, Reponse)>,
    /// Questions déjà remplies d'office pendant ce tracé : jamais deux fois.
    remplies: Vec<String>,
}

impl Reprises {
    /// Commandes qui finissent d'elles-mêmes, où chaque question n'est posée qu'une fois.
    pub fn concerne(commande: &str) -> bool {
        ["circle", "rectang", "polygon", "ellipse", "donut"].iter().any(|c| commande.starts_with(c))
    }

    pub fn repondre(&mut self, s: &mut Session, r: Reponse) -> Result<(), String> {
        let question = s.current_prompt().map(|p| p.message);
        r.donner(s)?;
        if let Some(q) = question.filter(|_| r.reprise()) {
            self.donnees.retain(|d| d.0 != q);
            self.donnees.push((q, r));
        }
        Ok(())
    }

    /// L'outil repart pour un tracé : ce qui vient d'être tapé sert au suivant.
    pub fn tour(&mut self) {
        self.remplies.clear();
        for (q, r) in std::mem::take(&mut self.donnees) {
            match self.cotes.iter_mut().find(|c| c.0 == q) {
                Some(c) => c.1 = r,
                None => self.cotes.push((q, r)),
            }
        }
    }

    /// Répond d'office aux questions connues, jusqu'à la première qui ne l'est pas.
    pub fn appliquer(&mut self, s: &mut Session) -> Result<(), String> {
        while s.running.is_some()
            && let Some(q) = s.current_prompt().map(|p| p.message)
            && !self.remplies.contains(&q)
            && let Some(i) = self.cotes.iter().position(|c| c.0 == q)
        {
            self.remplies.push(q);
            if let Err(e) = self.cotes[i].1.donner(s) {
                // cote refusée : la question reste posée
                self.cotes.remove(i);
                return Err(e);
            }
        }
        Ok(())
    }
}

/// Noms de commandes français acceptés dans la ligne de commande.
fn command_alias(t: &str) -> String {
    let lower = t.to_lowercase();
    let cmd = match lower.as_str() {
        "ligne" | "l" => "line",
        "polyligne" | "pl" => "pline",
        "rectangle" | "rect" => "rectang",
        "cercle" | "c" => "circle",
        "arc" | "a" => "arc",
        "effacer" | "supprimer" | "eff" => "erase",
        "deplacer" | "déplacer" | "dep" => "move",
        "copier" | "cp" => "copy",
        "rotation" | "ro" => "rotate",
        "miroir" | "mi" => "mirror",
        "decaler" | "décaler" | "dec" => "offset",
        "ajuster" | "aj" => "trim",
        "raccord" | "rac" => "fillet",
        "ellipse" | "el" => "ellipse",
        "polygone" | "pol" => "polygon",
        "echelle" | "échelle" | "ech" => "scale",
        "couper" | "cou" => "break",
        "prolonger" | "pro" => "extend",
        "joindre" | "jo" => "join",
        "decomposer" | "décomposer" | "dcp" => "explode",
        "chanfrein" | "cha" => "chamfer",
        "reseau" | "réseau" | "res" => "arrayrect",
        "diviser" | "div" => "divide",
        "jalonner" => "measure",
        "allonger" | "all" => "lengthen",
        "inverser" | "inv" => "reverse",
        "doublons" => "overkill",
        "construction" | "xl" => "xline",
        "cote" => "dimlinear",
        "distance" | "mesurer" | "di" => "dist",
        "aire" => "area",
        "annuler" | "u" => "undo",
        "retablir" | "rétablir" => "redo",
        _ => return t.to_owned(),
    };
    cmd.to_owned()
}

/// Invites de CadCraft dans la langue choisie (celles qui n'ont pas de traduction restent en anglais).
pub(super) fn translate(msg: &str) -> String {
    const T: &[(&str, &str)] = &[
        ("Specify first point", n!("Premier point")),
        ("Specify next point", n!("Point suivant")),
        ("Specify start point of arc", n!("Point de départ de l'arc")),
        ("Specify second point of arc", n!("Deuxième point de l'arc")),
        ("Specify end point of arc (hold Ctrl to switch direction)", n!("Extrémité de l'arc (Ctrl : inverser le sens)")),
        ("Specify end point of arc", n!("Extrémité de l'arc")),
        ("Specify endpoint of arc", n!("Extrémité de l'arc")),
        ("Specify center point of arc", n!("Centre de l'arc")),
        ("Specify radius of arc", n!("Rayon de l'arc")),
        ("Specify included angle", n!("Angle de l'arc")),
        ("Specify center point for circle", n!("Centre du cercle")),
        ("Specify radius of circle", n!("Rayon du cercle")),
        ("Specify diameter of circle", n!("Diamètre du cercle")),
        ("Specify first point on circle", n!("Premier point du cercle")),
        ("Specify second point on circle", n!("Deuxième point du cercle")),
        ("Specify third point on circle", n!("Troisième point du cercle")),
        ("Specify first corner point", n!("Premier coin")),
        ("Specify other corner point", n!("Coin opposé")),
        ("Specify center point for rectangle", n!("Centre du rectangle")),
        ("Specify fillet radius for rectangles", n!("Rayon des congés")),
        ("Specify rotation angle", n!("Angle de rotation")),
        ("Enter rectangle length", n!("Longueur du rectangle")),
        ("Enter rectangle width", n!("Largeur du rectangle")),
        ("Specify start point", n!("Point de départ")),
        ("Specify second point", n!("Deuxième point")),
        ("Specify base point", n!("Point de base")),
        ("Select objects", n!("Choisir les objets")),
        ("Specify offset distance", n!("Distance de décalage")),
    ];
    let m = msg.trim_end_matches(':').trim();
    // les invites de CadCraft sont écrites en anglais
    if makercraft_langue::code() == "en" {
        return m.to_owned();
    }
    if let Some((_, fr)) = T.iter().find(|(en, _)| m.starts_with(en)) {
        return t!(fr).to_owned();
    }
    if makercraft_langue::code() != makercraft_langue::SOURCE {
        return m.to_owned();
    }
    let cat = catalogue();
    if let Some(fr) = cat.get(m).or_else(|| cat.get(format!("{m}:").as_str())) {
        return fr.trim_end_matches(':').trim().to_owned();
    }
    // « Specify ... or [Undo] » : on traduit la partie avant les options
    for sep in [" or [", " [", " <"] {
        if let Some((head, tail)) = m.split_once(sep)
            && let Some(fr) = cat.get(head.trim())
        {
            return format!("{}{sep}{tail}", fr.trim_end_matches(':').trim());
        }
    }
    m.to_owned()
}

/// Options des commandes de CadCraft en français. Les majuscules de CadCraft (l'abréviation à taper)
/// ne comptent pas ; une option inconnue reste en anglais.
fn option_fr(k: &str) -> &str {
    const T: &[(&str, &str)] = &[
        ("yes", n!("Oui")),
        ("no", n!("Non")),
        ("undo", n!("Annuler le dernier")),
        ("close", n!("Fermer")),
        ("exit", n!("Terminer")),
        ("multiple", n!("Plusieurs")),
        ("single", n!("Un seul")),
        ("total", n!("Total")),
        ("arc", n!("Arc")),
        ("line", n!("Ligne")),
        ("length", n!("Longueur")),
        ("width", n!("Largeur")),
        ("halfwidth", n!("Demi-largeur")),
        ("height", n!("Hauteur")),
        ("angle", n!("Angle")),
        ("ang", n!("Angle")),
        ("angular", n!("Angulaire")),
        ("direction", n!("Direction")),
        ("radius", n!("Rayon")),
        ("diameter", n!("Diamètre")),
        ("center", n!("Centre")),
        ("second pt", n!("Deuxième point")),
        ("first point", n!("Premier point")),
        ("2p", n!("2 points")),
        ("3p", n!("3 points")),
        ("ttr (tan tan radius)", n!("Tangent, tangent, rayon")),
        ("chamfer", n!("Chanfrein")),
        ("fillet", n!("Congé")),
        ("elevation", n!("Élévation")),
        ("thickness", n!("Épaisseur")),
        ("area", n!("Aire")),
        ("dimensions", n!("Dimensions")),
        ("rotation", n!("Rotation")),
        ("pick points", n!("Choisir des points")),
        ("isocircle", n!("Cercle isométrique")),
        ("circumscribed about circle", n!("Circonscrit au cercle")),
        ("inscribed in circle", n!("Inscrit dans le cercle")),
        ("edge", n!("Côté")),
        ("through", n!("Par un point")),
        ("erase", n!("Effacer l'original")),
        ("layer", n!("Calque")),
        ("source", n!("Origine")),
        ("current", n!("Courant")),
        ("trim", n!("Ajuster")),
        ("no trim", n!("Sans ajuster")),
        ("polyline", n!("Polyligne")),
        ("distance", n!("Distance")),
        ("method", n!("Méthode")),
        ("copy", n!("Copier")),
        ("reference", n!("Référence")),
        ("displacement", n!("Déplacement")),
        ("array", n!("Réseau")),
        ("fit", n!("Lisser")),
        ("points", n!("Points")),
        ("delta", n!("Écart")),
        ("dynamic", n!("À la souris")),
        ("percent", n!("Pourcentage")),
        ("hor", n!("Horizontale")),
        ("ver", n!("Verticale")),
        ("horizontal", n!("Horizontal")),
        ("vertical", n!("Vertical")),
        ("bisect", n!("Bissectrice")),
        ("offset", n!("Décalée")),
        ("object", n!("Objet")),
        ("block", n!("Bloc")),
        ("associative", n!("Associatif")),
        ("angle between", n!("Angle entre éléments")),
        ("axis of rotation", n!("Axe de rotation")),
        ("base point", n!("Point de base")),
        ("base", n!("Base")),
        ("columns", n!("Colonnes")),
        ("rows", n!("Rangées")),
        ("count", n!("Nombre")),
        ("fill angle", n!("Angle à remplir")),
        ("items", n!("Éléments")),
        ("key point", n!("Point clé")),
        ("levels", n!("Niveaux")),
        ("path", n!("Chemin")),
        ("polar", n!("Polaire")),
        ("rectangular", n!("Rectangulaire")),
        ("rotate items", n!("Tourner les éléments")),
        ("spacing", n!("Espacement")),
        ("unit cell", n!("Cellule")),
        ("rotate", n!("Tourner")),
        ("rotated", n!("Tournée")),
        ("scale", n!("Échelle")),
        ("move", n!("Déplacer")),
        ("mtext", n!("Texte long")),
        ("text", n!("Texte")),
        ("select", n!("Choisir")),
        ("xdatum", n!("Abscisse")),
        ("ydatum", n!("Ordonnée")),
        ("continuity", n!("Continuité")),
        ("smooth", n!("Lisse")),
        ("tangent", n!("Tangent")),
        ("tangents", n!("Tangentes")),
        ("break", n!("Couper")),
        ("decurve", n!("Enlever les courbes")),
        ("edit vertex", n!("Modifier un sommet")),
        ("go", n!("Exécuter")),
        ("insert", n!("Insérer")),
        ("join", n!("Joindre")),
        ("ltype gen", n!("Type de ligne continu")),
        ("next", n!("Suivant")),
        ("previous", n!("Précédent")),
        ("regen", n!("Régénérer")),
        ("reverse", n!("Inverser")),
        ("spline", n!("Spline")),
        ("straighten", n!("Redresser")),
        ("cv", n!("Points de contrôle")),
        ("knots", n!("Nœuds")),
        ("end tangency", n!("Tangence de fin")),
        ("start tangency", n!("Tangence de départ")),
        ("tolerance", n!("Tolérance")),
        ("chord", n!("Corde")),
        ("square root", n!("Racine carrée")),
        ("uniform", n!("Uniforme")),
        ("multiple points", n!("Plusieurs points")),
        ("settings", n!("Réglages")),
        ("style", n!("Style")),
        ("justify", n!("Justification")),
        ("add", n!("Ajouter")),
        ("remove", n!("Retirer")),
        ("all", n!("Tout")),
        ("none", n!("Aucun")),
        ("last", n!("Dernier")),
        ("on", n!("Oui")),
        ("off", n!("Non")),
        ("auto", n!("Auto")),
        ("mode", n!("Mode")),
        ("point", n!("Point")),
        ("intersection", n!("Intersection")),
        ("volume", n!("Volume")),
    ];
    if makercraft_langue::code() == "en" {
        return k;
    }
    let lower = k.to_lowercase();
    T.iter().find(|(en, _)| *en == lower).map_or(k, |(_, fr)| t!(fr))
}

/// Catalogue français de CadCraft (`crates/ui-egui/src/i18n/fr.tsv` de CadCraft 0.20.1,
/// MIT OR Apache-2.0, traductions originales de @pechnikov2026-star), copié dans
/// `assets/cadcraft-fr.tsv` : anglais -> français, lignes sans contexte seulement.
fn catalogue() -> &'static std::collections::HashMap<&'static str, &'static str> {
    static CAT: std::sync::OnceLock<std::collections::HashMap<&'static str, &'static str>> = std::sync::OnceLock::new();
    CAT.get_or_init(|| {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cadcraft-fr.tsv"))
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut it = l.split('\t');
                let (ctx, en, fr) = (it.next()?, it.next()?, it.next()?);
                (ctx.is_empty() && !fr.is_empty()).then_some((en.trim(), fr))
            })
            .collect()
    })
}

/// Zoom de `k` (moins de 1 : avant) autour du point `w` (mm).
fn zoom_at(s: &mut Session, view: View, w: WVec, k: f64) {
    let v = View { center: w + (view.center - w) * k, height: (view.height * k).clamp(0.01, 1e7), twist: 0.0 };
    if let Ok(st) = s.state_mut() {
        st.set_view_quiet(v);
    }
}

/// Menu du clic droit : celui de la commande en cours, sinon celui de la sélection, sinon les
/// tracés.
fn context_menu(ui: &mut Ui, sketch: &mut Sketch, list: &render::DisplayList, out: &mut Outcome) {
    ui.set_min_width(190.0);
    if sketch.session.running.is_some() {
        let s = &mut sketch.session;
        if ui.button(t!("Valider (Entrée)")).clicked() {
            out.status = status(s.input(Input::Enter));
        }
        let keywords = s.current_prompt().map(|p| p.keywords).unwrap_or_default();
        if !keywords.is_empty() {
            ui.separator();
        }
        for k in keywords {
            if ui.button(option_fr(&k)).clicked() {
                out.status = status(s.input(Input::Keyword(k)));
            }
        }
        ui.separator();
        if ui.button(t!("Annuler la commande (Échap)")).clicked() {
            s.cancel();
        }
        return;
    }
    let sel = sketch.editable(&sketch.session.selection());

    if sel.is_empty() {
        for (label, cmd) in [(t!("Ligne"), "line"), (t!("Polyligne"), "pline"), (t!("Rectangle"), "rectang"), (t!("Cercle"), "circle"), (t!("Arc"), "arc")] {
            if ui.button(label).clicked() {
                run_cmd(sketch, cmd, out);
            }
        }
        ui.separator();
        if ui.button(t!("Tout sélectionner")).clicked() {
            let mut all: Vec<doc::Handle> = Vec::new();
            for p in &list.prims {
                if !all.contains(&p.handle) {
                    all.push(p.handle);
                }
            }
            let all = sketch.editable(&all);
            sketch.session.set_selection(all);
        }
        ui.separator();
        if ui.button(t!("Annuler")).clicked() {
            run_cmd(sketch, "undo", out);
        }
        if ui.button(t!("Rétablir")).clicked() {
            run_cmd(sketch, "redo", out);
        }
        return;
    }
    if ui.button(t!("Cotes de la sélection... (Entrée)")).clicked() {
        out.open_dims = true;
    }
    ui.separator();
    for (label, cmd) in [
        (t!("Déplacer"), "move"),
        (t!("Copier"), "copy"),
        (t!("Rotation"), "rotate"),
        (t!("Miroir"), "mirror"),
        (t!("Échelle"), "scale"),
        (t!("Décaler"), "offset"),
        (t!("Décomposer"), "explode"),
    ] {
        if ui.button(label).clicked() {
            out.command = Some(cmd);
        }
    }
    ui.separator();
    // changer les objets de contour (calque)
    let here: Vec<String> = sel.iter().filter_map(|h| sketch.layer_of(*h)).collect();
    let targets: Vec<String> = sketch
        .layers()
        .into_iter()
        .map(|l| l.name)
        .filter(|n| n != "Defpoints" && !(here.len() == sel.len() && here.iter().all(|h| h == n)))
        .collect();
    ui.menu_button(t!("Envoyer dans le contour"), |ui| {
        for t in &targets {
            if ui.button(t).clicked() {
                let hs: Vec<String> = sel.iter().map(|h| h.hex()).collect();
                out.status = status(sketch.session.execute("properties.set", &serde_json::json!({ "handles": hs, "layer": t })));
            }
        }
    });
    ui.separator();
    if ui.button(t!("Supprimer (Suppr)")).clicked() {
        run_cmd(sketch, "erase", out);
    }
    if ui.button(t!("Tout désélectionner (Échap)")).clicked() {
        sketch.session.set_selection(Vec::new());
    }
}

/// Menu d'un sommet en édition des nœuds (clic droit sur une poignée).
fn vertex_menu(ui: &mut Ui, sketch: &mut Sketch, h: doc::Handle, at: WVec, out: &mut Outcome) {
    use makercraft_dao::sketch::VertexOp;
    ui.set_min_width(220.0);
    for (label, op) in [
        (t!("Supprimer le sommet"), VertexOp::Delete),
        (t!("Segment suivant en arc"), VertexOp::Arc),
        (t!("Segment suivant en droite"), VertexOp::Straight),
        (t!("Ajouter un sommet ici (milieu)"), VertexOp::Insert),
    ] {
        if ui.button(label).clicked() {
            out.status = sketch.vertex_op(h, at, op).err();
        }
    }
}

/// Lance la commande `cmd` (sur la sélection) ; Supprimer s'applique tout de suite.
fn run_cmd(sketch: &mut Sketch, cmd: &str, out: &mut Outcome) {
    let s = &mut sketch.session;
    out.status = status(s.cmdline(cmd));
    if cmd == "erase" && s.running.is_some() {
        out.status = status(s.input(Input::Enter));
    }
}

fn status<T, E: std::fmt::Display>(r: Result<T, E>) -> Option<String> {
    r.err().map(|e| e.to_string())
}

/// Accroche du brut la plus proche de `w` à moins de `ap` mm : coins, milieux des bords, centre.
fn stock_point(b: [f64; 4], w: WVec, ap: f64) -> Option<(WVec, &'static str)> {
    if b[2] - b[0] <= 0.0 || b[3] - b[1] <= 0.0 {
        return None;
    }
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let pts = [
        (b[0], b[1], t!("coin du brut")),
        (b[2], b[1], t!("coin du brut")),
        (b[2], b[3], t!("coin du brut")),
        (b[0], b[3], t!("coin du brut")),
        (cx, b[1], t!("milieu du bord")),
        (b[2], cy, t!("milieu du bord")),
        (cx, b[3], t!("milieu du bord")),
        (b[0], cy, t!("milieu du bord")),
        (cx, cy, t!("centre du brut")),
    ];
    pts.iter()
        .map(|&(x, y, n)| (WVec::new(x, y), n))
        .filter(|(q, _)| (q.x - w.x).hypot(q.y - w.y) <= ap)
        .min_by(|a, b| (a.0.x - w.x).hypot(a.0.y - w.y).total_cmp(&(b.0.x - w.x).hypot(b.0.y - w.y)))
}

/// Remplace dans une saisie (`x,y`, `@dx,dy`, `<angle`, `longueur`) chaque partie qui est un
/// calcul par sa valeur. `W` et `H` : largeur et hauteur du brut. Le point décimal est `.`, la
/// virgule séparant les coordonnées.
/// `longueur` : la commande attend une longueur ou un point ; l'affichage en pouces convertit
/// alors les nombres en mm, sauf l'angle d'une saisie `<angle`.
pub fn with_expressions(text: &str, w: f64, h: f64, longueur: bool) -> Result<String, String> {
    let pouces = longueur && unites::pouces();
    let k = if pouces { unites::POUCE } else { 1.0 };
    let parts: Vec<String> = text
        .split(',')
        .map(|part| {
            let t = part.trim();
            // `@longueur<angle` : seule la longueur change d'unité
            if longueur && let Some((l, a)) = t.split_once('<').filter(|(l, _)| !l.is_empty()) {
                let l = with_expressions(l, w, h, true)?;
                return Ok(format!("{l}<{a}"));
            }
            let (prefix, body) = match t.chars().next() {
                Some(c @ ('@' | '<')) => (c.to_string(), &t[1..]),
                _ => (String::new(), t),
            };
            let k = if prefix == "<" { 1.0 } else { k };
            // `3mm`, `0.5in`, et en pouces `1 1/2`
            if longueur
                && prefix != "<"
                && let Some(v) = unites::lire(body)
                && (body.ends_with(['m', 'n', '"']) || (pouces && body.contains(' ')))
            {
                return Ok(format!("{prefix}{}", trim_num(v)));
            }
            let nombre = body.parse::<f64>().ok().filter(|_| k != 1.0);
            if let Some(v) = nombre {
                return Ok(format!("{prefix}{}", trim_num(v * k)));
            }
            let calc =
                body.chars().any(|c| matches!(c, '+' | '*' | '/' | '(' | ')' | 'W' | 'H' | 'w' | 'h')) || body.trim_start_matches('-').contains('-');
            if !calc || body.chars().any(|c| c.is_alphabetic() && !matches!(c, 'W' | 'H' | 'w' | 'h')) {
                return Ok(part.to_owned());
            }
            eval(body, w / k, h / k).map(|v| format!("{prefix}{}", trim_num(v * k)))
        })
        .collect::<Result<_, _>>()?;
    Ok(parts.join(","))
}

/// Vrai si la valeur demandée est une longueur ou un point, et non un angle, un nombre ou un texte.
fn attend_longueur(p: &Prompt) -> bool {
    const AUTRES: [&str; 8] = ["angle", "factor", "number", "scale", "percent", "rotation", "rate", "ratio"];
    let m = p.message.to_lowercase();
    // un point accepte toujours une distance directe : « Specify second point or angle »
    p.accept.point && !AUTRES.iter().any(|a| m.contains(&format!("{a}:")) || m.trim_end().ends_with(a))
        || p.accept.number && !AUTRES.iter().any(|a| m.contains(a))
}

/// Lance une commande tapée. En pouces, les valeurs tapées à la suite du nom (`circle 0,0 1`)
/// passent une à une, chacune selon ce que la commande demande.
fn commande(s: &mut Session, text: &str) -> Result<(), String> {
    let suite = text.contains(' ') && !text.starts_with('(');
    if !unites::pouces() || !suite {
        return s.cmdline(&command_alias(text)).map_err(|e| e.to_string());
    }
    for (i, mot) in text.split_whitespace().enumerate() {
        let mot = match s.current_prompt() {
            _ if i == 0 => command_alias(mot),
            Some(p) if attend_longueur(&p) => with_expressions(mot, 0.0, 0.0, true)?,
            _ => mot.to_owned(),
        };
        s.cmdline(&mot).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Mesures affichées par CadCraft (`Distance = 25.4000`), dans l'unité choisie. Les valeurs que
/// l'on ne reconnaît pas (angle, volume) restent telles quelles.
fn resultat(m: &str) -> String {
    if !unites::pouces() {
        return m.to_owned();
    }
    let mut morceaux = m.split(" = ");
    let mut out = morceaux.next().unwrap_or_default().to_owned();
    for suite in morceaux {
        let nom = out.to_lowercase();
        let puissance = match nom.rsplit([' ', ',']).next().unwrap_or_default() {
            "distance" | "perimeter" | "length" | "circumference" | "radius" | "diameter" | "x" | "y" | "z" => 1,
            "area" => 2,
            _ => 0,
        };
        let fin = suite.find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.')).unwrap_or(suite.len());
        let (n, reste) = suite.split_at(fin);
        out.push_str(" = ");
        match n.trim_end_matches('.').parse::<f64>() {
            Ok(v) if puissance > 0 => out.push_str(&trim_num(v / unites::POUCE.powi(puissance))),
            _ => out.push_str(n),
        }
        out.push_str(reste);
    }
    out
}

/// Position du curseur, en bas de la vue.
fn position(p: WVec) -> String {
    let u = unites::valeur;
    if unites::pouces() { format!("X {:.3}   Y {:.3} in", u(p.x), u(p.y)) } else { format!("X {:.2}   Y {:.2}", p.x, p.y) }
}

/// Longueur au curseur : 2 décimales en mm, 4 en pouces.
fn fmt_long(v: f64) -> String {
    if unites::pouces() { unites::nombre(v) } else { fmt_num(v) }
}

fn trim_num(v: f64) -> String {
    let s = format!("{v:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Calcul simple : + - * / parenthèses, nombres (point décimal), W et H.
fn eval(s: &str, w: f64, h: f64) -> Result<f64, String> {
    let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut i = 0;
    let v = expr(&chars, &mut i, w, h)?;
    if i != chars.len() {
        return Err(tf!("calcul incompris : « {s} »"));
    }
    if v.is_finite() { Ok(v) } else { Err(tf!("calcul impossible : « {s} »")) }
}

fn expr(c: &[char], i: &mut usize, w: f64, h: f64) -> Result<f64, String> {
    let mut v = term(c, i, w, h)?;
    while let Some(op) = c.get(*i).copied().filter(|o| matches!(o, '+' | '-')) {
        *i += 1;
        let r = term(c, i, w, h)?;
        v = if op == '+' { v + r } else { v - r };
    }
    Ok(v)
}

fn term(c: &[char], i: &mut usize, w: f64, h: f64) -> Result<f64, String> {
    let mut v = factor(c, i, w, h)?;
    while let Some(op) = c.get(*i).copied().filter(|o| matches!(o, '*' | '/')) {
        *i += 1;
        let r = factor(c, i, w, h)?;
        v = if op == '*' { v * r } else { v / r };
    }
    Ok(v)
}

fn factor(c: &[char], i: &mut usize, w: f64, h: f64) -> Result<f64, String> {
    match c.get(*i) {
        Some('-') => {
            *i += 1;
            Ok(-factor(c, i, w, h)?)
        }
        Some('(') => {
            *i += 1;
            let v = expr(c, i, w, h)?;
            if c.get(*i) != Some(&')') {
                return Err(t!("parenthèse fermante manquante").into());
            }
            *i += 1;
            Ok(v)
        }
        Some('W' | 'w') => {
            *i += 1;
            Ok(w)
        }
        Some('H' | 'h') => {
            *i += 1;
            Ok(h)
        }
        _ => {
            let start = *i;
            while c.get(*i).is_some_and(|d| d.is_ascii_digit() || *d == '.') {
                *i += 1;
            }
            let n: String = c[start..*i].iter().collect();
            n.parse::<f64>().map_err(|_| t!("nombre attendu dans le calcul").to_owned())
        }
    }
}

/// Nombre sans zéros inutiles (2,5 ; 10).
fn fmt_num(v: f64) -> String {
    let s = format!("{v:.2}");
    makercraft_langue::decimale(s.trim_end_matches('0').trim_end_matches('.'))
}

fn snap_label(name: &str) -> &str {
    match name {
        "Endpoint" | "endpoint" => t!("extrémité"),
        "Midpoint" | "midpoint" => t!("milieu"),
        "Center" | "center" => t!("centre"),
        "Intersection" | "intersection" => t!("intersection"),
        "Quadrant" | "quadrant" => t!("quadrant"),
        other => other,
    }
}

fn grid(p: &Painter, xf: &Xf, pal: &Palette) {
    let r = p.clip_rect();
    // pas de grille : environ 24 px, multiple de 1, 2, 5
    let unite = if unites::pouces() { unites::POUCE } else { 1.0 };
    let target = 24.0 / xf.scale / unite;
    let mag = 10f64.powf(target.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].iter().map(|k| k * mag).find(|s| *s >= target).unwrap_or(mag * 10.0) * unite;
    let a = xf.to_world(r.left_bottom());
    let b = xf.to_world(r.right_top());
    let mut x = (a.x / step).floor() * step;
    let mut n = 0;
    while x <= b.x && n < 400 {
        let major = ((x / step).round() as i64) % 5 == 0;
        let sx = xf.to_screen(WVec::new(x, 0.0)).x;
        p.vline(sx, r.y_range(), Stroke::new(1.0, if major { pal.grid_major } else { pal.grid_minor }));
        x += step;
        n += 1;
    }
    let mut y = (a.y / step).floor() * step;
    n = 0;
    while y <= b.y && n < 400 {
        let major = ((y / step).round() as i64) % 5 == 0;
        let sy = xf.to_screen(WVec::new(0.0, y)).y;
        p.hline(r.x_range(), sy, Stroke::new(1.0, if major { pal.grid_major } else { pal.grid_minor }));
        y += step;
        n += 1;
    }
}

/// Symbole du zéro pièce (t311), dessiné par-dessus le brut, les brides et les parcours : rond à
/// quartiers, flèches X et Y nommées, Z vers l'opérateur. Taille constante à l'écran.
pub(crate) fn origin_symbol(p: &Painter, o: egui::Pos2, pal: &Palette) {
    let r = 8.0;
    let fond = pal.canvas;
    let fleche = |p: &Painter, a: egui::Pos2, b: egui::Pos2, c: Color32, nom: &str| {
        p.line_segment([a, b], Stroke::new(3.2, fond));
        p.line_segment([a, b], Stroke::new(1.8, c));
        let d = (b - a).normalized();
        let n = vec2(-d.y, d.x);
        p.add(egui::Shape::convex_polygon(vec![b + d * 2.0, b - d * 7.0 + n * 4.0, b - d * 7.0 - n * 4.0], c, Stroke::new(1.0, fond)));
        p.text(b + d * 9.0, egui::Align2::CENTER_CENTER, nom, egui::FontId::proportional(13.0), c);
    };
    fleche(p, o + vec2(r, 0.0), o + vec2(44.0, 0.0), pal.red, "X");
    fleche(p, o - vec2(0.0, r), o - vec2(0.0, 44.0), pal.green, "Y");
    // rond à quartiers : deux quarts pleins, deux vides
    p.circle_filled(o, r + 1.5, fond);
    p.circle_filled(o, r, Color32::WHITE);
    for q in [0.0_f32, std::f32::consts::PI] {
        let mut pts = vec![o];
        for i in 0..=8 {
            let a = q + std::f32::consts::FRAC_PI_2 * i as f32 / 8.0;
            pts.push(o + vec2(a.cos(), -a.sin()) * r);
        }
        p.add(egui::Shape::convex_polygon(pts, Color32::from_gray(20), Stroke::NONE));
    }
    p.circle_stroke(o, r, Stroke::new(1.4, Color32::from_gray(20)));
    p.text(o + vec2(-r - 4.0, r + 4.0), egui::Align2::RIGHT_TOP, "Z", egui::FontId::proportional(12.0), pal.blue);
}

fn color_of(pal: &Palette, prim: &render::DPrim) -> Color32 {
    if prim.aci7 { pal.drawing } else { Color32::from_rgb(prim.color.0, prim.color.1, prim.color.2) }
}

fn paint_list(p: &Painter, xf: &Xf, list: &render::DisplayList, pal: &Palette, sel: &[doc::Handle]) {
    for prim in &list.prims {
        let selected = sel.contains(&prim.handle);
        let col = if selected { pal.blue } else { color_of(pal, prim) };
        let w = if selected { 2.4 } else { 1.4 };
        let (s, n) = (prim.start as usize, prim.len as usize);
        match prim.kind {
            render::Kind::Polyline => {
                if let Some(pts) = list.verts.get(s..s + n) {
                    let pts: Vec<Pos2> = pts.iter().map(|v| xf.to_screen(*v)).collect();
                    p.add(egui::Shape::line(pts, Stroke::new(w, col)));
                }
            }
            render::Kind::Tris => {
                if let Some(t) = list.tris.get(s..s + n) {
                    for tri in t.as_chunks::<3>().0 {
                        p.add(egui::Shape::convex_polygon(tri.iter().map(|v| xf.to_screen(*v)).collect(), col, Stroke::NONE));
                    }
                }
            }
            render::Kind::Point => {
                if let Some(v) = list.verts.get(s) {
                    p.circle_filled(xf.to_screen(*v), 2.0, col);
                }
            }
            _ => {}
        }
    }
}

fn paint_rubber(p: &Painter, xf: &Xf, list: &render::DisplayList, col: Color32) {
    for prim in &list.prims {
        if prim.kind != render::Kind::Polyline {
            continue;
        }
        let (s, n) = (prim.start as usize, prim.len as usize);
        if let Some(pts) = list.verts.get(s..s + n) {
            let pts: Vec<Pos2> = pts.iter().map(|v| xf.to_screen(*v)).collect();
            p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.4, col), 6.0, 4.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_roundtrips() {
        let xf = Xf { rect: Rect::from_min_size(pos2(10.0, 20.0), vec2(400.0, 300.0)), center: WVec::new(50.0, 25.0), scale: 3.0 };
        let w = WVec::new(12.5, -4.0);
        let back = xf.to_world(xf.to_screen(w));
        assert!((back.x - w.x).abs() < 1e-3 && (back.y - w.y).abs() < 1e-3);
    }

    #[test]
    fn expressions_in_input() {
        assert_eq!(with_expressions("W/2+5,H/2", 100.0, 60.0, true).as_deref(), Ok("55,30"));
        assert_eq!(with_expressions("@(10+5)*2,-3", 0.0, 0.0, true).as_deref(), Ok("@30,-3"));
        assert_eq!(with_expressions("25.4", 0.0, 0.0, true).as_deref(), Ok("25.4"));
        assert_eq!(with_expressions("<45", 0.0, 0.0, true).as_deref(), Ok("<45"));
        assert!(with_expressions("W/(2", 100.0, 0.0, true).is_err());
        assert_eq!(with_expressions("0.5in,3mm", 0.0, 0.0, true).as_deref(), Ok("12.7,3"));
    }

    #[test]
    fn valeurs_tapees_en_pouces() {
        let lu = |t: &str, longueur| unites::avec(true, || with_expressions(t, 254.0, 127.0, longueur)).unwrap_or_else(|e| e);
        assert_eq!(["1", "1,2", "@0.5,-1/4", "W/2+1,H", "3mm", "1 1/2", "@2<45", "<30"].map(|t| lu(t, true)), [
            "25.4", "25.4,50.8", "@12.7,-6.35", "152.4,127", "3", "38.1", "@50.8<45", "<30",
        ]);
        assert_eq!([lu("45", false), lu("90/2", false)], ["45", "45"]);
        assert_eq!(unites::avec(true, || resultat("Distance = 25.4000,  Angle in XY Plane = 90")), "Distance = 1,  Angle in XY Plane = 90");
        assert_eq!(unites::avec(true, || resultat("Area = 645.16, Perimeter = 101.6")), "Area = 1, Perimeter = 4");
    }

    #[test]
    fn stock_snaps_corners_and_centre() {
        let b = [0.0, 0.0, 100.0, 60.0];
        assert_eq!(stock_point(b, WVec::new(99.0, 1.0), 3.0).map(|p| p.1), Some("coin du brut"));
        assert_eq!(stock_point(b, WVec::new(50.5, 30.0), 3.0).map(|p| p.1), Some("centre du brut"));
        assert!(stock_point(b, WVec::new(20.0, 20.0), 3.0).is_none());
    }

    /// Toutes les options du rectangle, de la ligne et du cercle sont traduites (Manu, 12/12/2026).
    #[test]
    fn command_options_are_in_french() {
        for (cmd, points, options) in [
            ("rectang", vec![], vec!["Chanfrein", "Centre", "Élévation", "Congé", "Épaisseur", "Largeur"]),
            ("line", vec!["0,0", "10,0", "10,10"], vec!["Fermer", "Annuler le dernier"]),
            ("circle", vec![], vec!["3 points", "2 points", "Tangent, tangent, rayon"]),
        ] {
            let mut s = Sketch::new();
            for t in std::iter::once(cmd).chain(points) {
                s.session.cmdline(t).unwrap_or_else(|e| panic!("{t} : {e}"));
            }
            let k = s.session.current_prompt().map(|p| p.keywords).unwrap_or_default();
            assert_eq!(k.iter().map(|k| option_fr(k)).collect::<Vec<_>>(), options, "{k:?}");
        }
        assert_eq!(option_fr("eXit"), "Terminer");
    }

    #[test]
    fn french_aliases_and_prompts() {
        assert_eq!(command_alias("Cercle"), "circle");
        assert_eq!(command_alias("Décomposer"), "explode");
        // invite reprise du catalogue français de CadCraft
        assert_eq!(translate("Specify a point:"), "Spécifier un point");
        assert_eq!(translate("Specify axis endpoint of ellipse"), "Spécifier l'extrémité de l'axe de l'ellipse");
        assert_eq!(command_alias("10,20"), "10,20");
        assert_eq!(translate("Specify next point"), "Point suivant");
        assert_eq!(translate("Something else:"), "Something else");
    }
}
