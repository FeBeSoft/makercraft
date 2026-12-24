//! Onglet Pilotage, sur le modèle de l'image de référence du 16/11 : cartes d'axes en couleur
//! (pièce et table), bandeau d'alarme ou de changement d'outil, déplacement manuel | broche et
//! arrêt logiciel | vue 3D / 2D / caméra, rangée de commandes Grbl, programme et console.

use makercraft_langue::unites;
use makercraft_assistant_ui::champs::Unite as _;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Key, Rect, Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, pos2, vec2,
};
use makercraft_langue::{t, tc, tf};

use super::equip::Reference;
use super::fiche::badge;
use super::vue::{self, Scene, View};
use super::{Machines, Request, Run};
use crate::icons::{self, Icon};
use crate::prefs::{Mode, Units};
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Gros bouton à icône et libellé, avec une petite ligne d'explication éventuelle.
#[allow(clippy::too_many_arguments)]
fn big(ui: &mut Ui, pal: &Palette, size: egui::Vec2, icon: Option<Icon>, text: &str, sub: &str, kind: Kind, enabled: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    let (bg, fg, line) = match kind {
        Kind::Primary => (pal.blue, pal.on_blue, pal.blue),
        Kind::Danger => (pal.bad, Color32::WHITE, pal.bad),
        // t239 : aspect standard, icône et texte orange pour un bouton « composant »
        Kind::Plain | Kind::Component => (pal.panel, pal.text, pal.card_line),
    };
    let neutre = matches!(kind, Kind::Plain | Kind::Component);
    let hovered = enabled && resp.hovered();
    let bg = if !enabled {
        theme::alpha(bg, 0.35)
    } else if hovered && kind == Kind::Plain {
        pal.blue_soft
    } else if hovered && kind == Kind::Component {
        theme::alpha(pal.orange, 0.12)
    } else if hovered {
        bg.gamma_multiply(0.9)
    } else {
        bg
    };
    let fg = if !enabled {
        theme::alpha(if neutre { pal.weak } else { fg }, 0.6)
    } else if kind == Kind::Component {
        pal.orange
    } else {
        fg
    };
    let line = match kind {
        Kind::Plain if hovered => pal.blue,
        Kind::Component if hovered => pal.orange,
        _ => line,
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), bg);
    p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, line), StrokeKind::Inside);
    let has_sub = !sub.is_empty();
    let mut cy = rect.center().y - if has_sub { 7.0 } else { 0.0 };
    if let Some(i) = icon {
        let s = 20.0;
        let iy = if text.is_empty() { cy - s / 2.0 } else { cy - s - 1.0 };
        icons::paint(p, Rect::from_min_size(pos2(rect.center().x - s / 2.0, iy), vec2(s, s)), i, fg);
        if !text.is_empty() {
            cy += 10.0;
        }
    }
    if !text.is_empty() {
        p.text(pos2(rect.center().x, cy), Align2::CENTER_CENTER, text, theme::bold(13.5), fg);
    }
    if has_sub {
        p.text(pos2(rect.center().x, rect.bottom() - 11.0), Align2::CENTER_CENTER, sub, theme::regular(10.5), theme::alpha(fg, 0.75));
    }
    resp
}

/// Contrôle segmenté (pas, vue) : renvoie l'index cliqué.
fn segmented(ui: &mut Ui, pal: &Palette, labels: &[String], current: Option<usize>, enabled: &[bool], height: f32) -> (Option<usize>, Option<usize>) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(8), pal.panel);
    ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
    let n = labels.len().max(1) as f32;
    let cw = rect.width() / n;
    let (mut clicked, mut secondary) = (None, None);
    for (i, l) in labels.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + i as f32 * cw, rect.top()), vec2(cw, height));
        let on = enabled.get(i).copied().unwrap_or(true);
        let resp = ui.interact(r, ui.make_persistent_id(("seg", l, i)), if on { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, on, current == Some(i), l));
        let sel = current == Some(i);
        if sel {
            ui.painter().rect_filled(r.shrink(2.0), CornerRadius::same(6), theme::mix(pal.blue, pal.panel, 0.25));
        } else if on && resp.hovered() {
            ui.painter().rect_filled(r.shrink(2.0), CornerRadius::same(6), pal.hover);
        }
        if i > 0 && !sel && current != Some(i - 1) {
            ui.painter().vline(r.left(), r.y_range().shrink(8.0), Stroke::new(1.0, pal.card_line));
        }
        let c = if !on {
            pal.dim
        } else if sel {
            pal.on_blue
        } else {
            pal.text
        };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, l, theme::bold(13.5), c);
        if resp.clicked() {
            clicked = Some(i);
        }
        if resp.secondary_clicked() {
            secondary = Some(i);
        }
    }
    (clicked, secondary)
}

/// Un pas de déplacement en mm ; en pouces, un pas rond du même ordre.
pub(super) fn pas_rond(mm: f64) -> f64 {
    const VOISINS: [(f64, f64); 6] = [(0.01, 0.0005), (0.1, 0.002), (0.5, 0.01), (1.0, 0.02), (5.0, 0.1), (10.0, 0.25)];
    let rond = VOISINS.iter().find(|(m, _)| (m - mm).abs() < 1e-9).filter(|_| unites::pouces());
    rond.map_or(mm, |(_, p)| p * unites::POUCE)
}

pub(super) fn step_label(s: f64) -> String {
    let t = format!("{s:.3}");
    makercraft_langue::decimale(t.trim_end_matches('0').trim_end_matches('.'))
}

/// Valeur d'axe : 3 décimales et virgule en mm, 4 décimales en pouces.
fn axis_value(units: Units, mm: f64) -> (String, &'static str) {
    match units {
        Units::Mm => (makercraft_langue::decimale(&format!("{mm:.3}")), "mm"),
        Units::Inch => (makercraft_langue::decimale(&format!("{:.4}", mm / 25.4)), "in"),
    }
}

impl Machines {
    pub(super) fn pilotage_ui(&mut self, ui: &mut Ui, pal: &Palette, units: Units, req: &mut Vec<Request>) {
        self.pas_de_l_unite();
        self.keyboard_jog(ui);
        ScrollArea::vertical().id_salt("mach-pilotage").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            self.axes_row(ui, pal, units);
            self.banner_ui(ui, pal);
            self.middle_row(ui, pal, req);
            self.actions_row(ui, pal, req);
            self.program_card(ui, pal, req);
            if self.console_open {
                self.console_card(ui, pal);
            }
        });
        self.step_window(ui.ctx(), pal);
        self.reprise_window(ui.ctx(), pal);
    }

    /// Reprise après un arrêt (t074) : la ligne, ce que la machine va faire, puis l'envoi.
    fn reprise_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(mut k) = self.reprise else { return };
        let Some(p) = &self.program else {
            self.reprise = None;
            return;
        };
        let texte = p.entier.as_ref().unwrap_or(&p.text);
        let n = texte.lines.len();
        let essai = texte.resume(k);
        let (mut go, mut ferme) = (false, false);
        egui::Window::new(t!("Reprendre à une ligne")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                ui.label(t!("Ligne"));
                let mut l = k + 1;
                if ui.add(egui::DragValue::new(&mut l).range(1..=n.max(1))).changed() {
                    k = l - 1;
                }
                if ui.button(t!("Début de la passe")).on_hover_text(t!("Remonter au dernier déplacement rapide : la reprise ne marque pas la pièce")).clicked() {
                    k = texte.restart_line(k);
                }
            });
            for i in k.saturating_sub(3)..(k + 4).min(n) {
                let t = RichText::new(format!("{:<6} {}", i + 1, texte.lines[i])).font(theme::mono(12.5));
                ui.label(if i == k { t.color(pal.orange).strong() } else { t.color(pal.weak) });
            }
            ui.separator();
            match &essai {
                Ok(r) => {
                    let outil = if r.tool > 0 { tf!("avec T{} monté, ", r.tool) } else { String::new() };
                    let [x, y, z] = r.position.map(|v| unites::pres(v, 2));
                    ui.add(egui::Label::new(tf!("La broche remonte, tourne à {:.0} tr/min, va en X {x} Y {y}, puis descend à Z {z} {outil}et le programme continue.", r.spindle)).wrap());
                }
                Err(e) => {
                    ui.label(RichText::new(tf!("Reprise impossible : {e}.")).color(pal.bad));
                }
            }
            if self.reference == Reference::None {
                ui.add(egui::Label::new(RichText::new(t!("Un arrêt logiciel en plein mouvement peut faire perdre des pas. Refaire le zéro pièce, ou vérifier qu'il tombe toujours au bon endroit, avant de reprendre.")).color(pal.warn)).wrap());
            }
            if !self.emulator {
                ui.add(egui::Label::new(RichText::new(t!("La machine va bouger : brut bridé, zone dégagée, lunettes.")).color(pal.weak)).wrap());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = widgets::button(ui, pal, Some(Icon::Play), t!("Reprendre ici"), Kind::Component, essai.is_ok()).clicked();
                ferme = widgets::button(ui, pal, None, t!("Annuler"), Kind::Plain, true).clicked();
            });
        });
        self.reprise = (!go && !ferme).then_some(k);
        if go {
            self.reprendre(k);
        }
    }

    /// Commandes de la machine dans l'atelier CNC (t022, t072) : une fenêtre flottante, tant que la
    /// machine est connectée. Étape Machine : déplacements ; étape Usinage : programme, pause et
    /// arrêt. Un programme en cours garde sa pause et son arrêt sous la main à toutes les étapes.
    pub fn direct_ui(&mut self, ctx: &egui::Context, pal: &Palette, mode: Mode, reglages: &makercraft_assistant_ui::Reglages, (machine, usinage): (bool, bool)) {
        self.mode = mode;
        let marche = self.run == Run::Running;
        let coupee = self.panne.is_some();
        if !(coupee || self.connected() && (machine || usinage || marche)) {
            return;
        }
        egui::Window::new(t!("Machine en direct"))
            .id(egui::Id::unique("machine-direct"))
            .default_width(330.0)
            .resizable(false)
            .pivot(Align2::RIGHT_BOTTOM)
            .default_pos(ctx.content_rect().right_bottom() - vec2(24.0, 60.0))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                self.banner_ui(ui, pal);
                let w = &self.status.wpos;
                ui.label(RichText::new(tf!("X {}   Y {}   Z {}   (pièce)", unites::pres(w.x, 3), unites::pres(w.y, 3), unites::pres(w.z, 3))).font(theme::mono(13.0)));
                if self.connected() && (machine || self.pause_m0.is_some()) && !self.occupe() {
                    self.jog_ui(ui, pal);
                }
                if marche || (usinage && self.program.is_some()) {
                    let pr = self.progress;
                    let part = if pr.total == 0 { 0.0 } else { pr.acked as f32 / pr.total as f32 };
                    widgets::progress(ui, pal, part, &tf!("{} / {} lignes", pr.acked, pr.total));
                }
                self.stop_ui(ui, pal);
            });
        self.step_window(ctx, pal);
        self.surete_ui(ctx, pal);
        self.procedure_window(ctx, pal, reglages, &mut Vec::new());
        if self.proc.is_none() {
            self.confirm_window(ctx, pal);
        }
    }

    /// Flèches pour X et Y, Page préc. / Page suiv. pour Z, hors saisie de texte.
    fn keyboard_jog(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() || !self.connected() || self.confirm.is_some() || self.proc.is_some() || self.refus.is_some() {
            return;
        }
        let s = self.step;
        let keys = [
            (Key::ArrowUp, [0.0, s, 0.0]),
            (Key::ArrowDown, [0.0, -s, 0.0]),
            (Key::ArrowLeft, [-s, 0.0, 0.0]),
            (Key::ArrowRight, [s, 0.0, 0.0]),
            (Key::PageUp, [0.0, 0.0, s]),
            (Key::PageDown, [0.0, 0.0, -s]),
        ];
        for (k, d) in keys {
            if ui.input(|i| i.key_pressed(k)) {
                self.jog(d, false);
            }
        }
    }

    fn axes_row(&mut self, ui: &mut Ui, pal: &Palette, units: Units) {
        let on = self.connected() && !self.occupe();
        let connected = self.connected();
        let table = self.table_pos();
        let badge_text = match self.reference {
            Reference::None => t!("non référencé"),
            Reference::TableZero => t!("zéro table (manuel)"),
            Reference::Homed => t!("référencé ($H)"),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if big(ui, pal, vec2(110.0, 96.0), None, t!("Zéro XYZ"), "G10 L20", Kind::Component, on)
                .on_hover_text(t!("La position actuelle devient le zéro pièce (X0 Y0 Z0)"))
                .clicked()
            {
                self.command("machine.zero", &mut Vec::new());
            }
            let w = ((ui.available_width() - 24.0) / 3.0).max(180.0);
            let (wp, mp) = (&self.status.wpos, &self.status.mpos);
            let values = [("X", wp.x, mp.x, pal.red), ("Y", wp.y, mp.y, pal.green), ("Z", wp.z, mp.z, pal.blue)];
            for (i, (axis, wv, _mv, color)) in values.into_iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(w, 96.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(12), pal.card);
                p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
                // bandeau de l'axe
                let band = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
                p.rect_filled(band, CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, color);
                p.text(band.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, axis, theme::bold(22.0), Color32::WHITE);
                let g = p.layout_no_wrap(badge_text.to_owned(), theme::bold(11.5), Color32::WHITE);
                let br =
                    Rect::from_min_size(pos2(band.right() - g.size().x - 26.0, band.center().y - g.size().y / 2.0 - 4.0), g.size() + vec2(16.0, 8.0));
                p.rect_filled(br, CornerRadius::same(6), Color32::from_black_alpha(110));
                p.galley(br.min + vec2(8.0, 4.0), g, Color32::WHITE);
                // valeurs
                let x0 = rect.left() + 14.0;
                p.text(pos2(x0, band.bottom() + 18.0), Align2::LEFT_CENTER, t!("PIÈCE"), theme::bold(11.0), pal.weak);
                p.text(pos2(x0, band.bottom() + 42.0), Align2::LEFT_CENTER, t!("TABLE"), theme::bold(11.0), pal.weak);
                let vx = rect.left() + w * 0.62;
                let (v, u) = if connected { axis_value(units, wv) } else { ("-".to_owned(), "") };
                p.text(pos2(vx, band.bottom() + 18.0), Align2::RIGHT_CENTER, format!("{v} {u}"), theme::bold(21.0), pal.text);
                let t = match (connected, table) {
                    (true, Some(t)) => axis_value(units, t[i]).0,
                    (true, None) => t!("inconnue").to_owned(),
                    (false, _) => "-".to_owned(),
                };
                p.text(pos2(vx, band.bottom() + 42.0), Align2::RIGHT_CENTER, t, theme::regular(13.5), pal.weak);
                let zr = Rect::from_min_size(pos2(rect.right() - 84.0, band.bottom() + 14.0), vec2(72.0, 34.0));
                let id = ["machine.zero.x", "machine.zero.y", "machine.zero.z"][i];
                let resp = ui.interact(zr, ui.make_persistent_id(id), if on { Sense::click() } else { Sense::hover() });
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, tf!("Zéro {axis}")));
                let c = if on { color } else { theme::alpha(color, 0.35) };
                let c = if on && resp.hovered() { c.gamma_multiply(1.2) } else { c };
                ui.painter().rect_filled(zr, CornerRadius::same(8), c);
                ui.painter().text(zr.center(), Align2::CENTER_CENTER, tf!("Zéro {axis}"), theme::bold(13.0), Color32::WHITE);
                if resp.clicked() {
                    self.command(id, &mut Vec::new());
                }
            }
        });
    }

    /// Bandeau : alarme, ou changement d'outil avec « Refaire le Z ».
    fn banner_ui(&mut self, ui: &mut Ui, pal: &Palette) {
        let fixe = self.pause_m0.as_ref().and_then(|p| p.fixe.clone());
        let refait = self.pause_m0.as_ref().is_some_and(|p| p.z_refait);
        let grave = self.alarm.is_some() || self.panne.is_some();
        let tool_change = !grave && self.pause_note.as_ref().is_some_and(|n| super::est_changement_outil(n));
        let (color, icon, text) = if let Some((alarm, text)) = self.banner().filter(|(alarm, _)| *alarm || !tool_change) {
            if alarm { (pal.bad, Icon::Error, text) } else { (pal.warn, Icon::Warn, text) }
        } else if tool_change {
            let note = self.pause_note.clone().unwrap_or_default();
            let quoi = match &fixe {
                Some(e) => tf!("Changement d'outil. Ne pas bouger la machine : {e}"),
                None if refait => t!("Z refait : Reprendre pour continuer").to_owned(),
                None => t!("Changement d'outil : monter l'outil, refaire le Z (XY conservés), puis Reprendre").to_owned(),
            };
            (pal.orange, Icon::Warn, format!("{quoi}  -  {note}"))
        } else {
            return;
        };
        egui::Frame::new().fill(theme::alpha(color, 0.85)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                icons::paint(ui.painter(), r, icon, Color32::BLACK);
                ui.add(egui::Label::new(RichText::new(text).size(14.5).strong().color(Color32::BLACK)).wrap());
                if tool_change {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let idle = self.libre();
                        let r = widgets::button(ui, pal, Some(Icon::Down), t!("Refaire le Z"), Kind::Plain, idle);
                        let r = if idle { r } else { r.on_disabled_hover_text(t!("Possible quand la machine est immobile, si le programme sait revenir à sa place")) };
                        if r.clicked() {
                            self.ouvrir_refaire_z();
                        }
                    });
                }
            });
        });
    }

    fn middle_row(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let h = 400.0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let jog_w = 340.0_f32.min(row.width() * 0.32);
        let spin_w = 270.0_f32.min(row.width() * 0.25);
        let jog = Rect::from_min_size(row.min, vec2(jog_w, h));
        let spin = Rect::from_min_size(pos2(jog.right() + 12.0, row.top()), vec2(spin_w, h));
        let view = Rect::from_min_max(pos2(spin.right() + 12.0, row.top()), row.max);
        let mut j = ui.new_child(UiBuilder::new().max_rect(jog));
        widgets::card(&mut j, pal, None, |ui| self.jog_ui(ui, pal));
        let mut s = ui.new_child(UiBuilder::new().max_rect(spin));
        s.spacing_mut().item_spacing.y = 12.0;
        self.spindle_ui(&mut s, pal);
        self.stop_ui(&mut s, pal);
        self.view_ui(ui, pal, view, req);
    }

    /// Au changement d'unité, les pas d'origine suivent : 0,1 mm devient 0.001 in, etc. Un jeu de
    /// pas modifié par l'utilisateur est gardé.
    fn pas_de_l_unite(&mut self) {
        let (avant, voulu) = if unites::pouces() { (super::STEPS, super::STEPS_IN) } else { (super::STEPS_IN, super::STEPS) };
        if self.steps == avant {
            let i = self.steps.iter().position(|s| (self.step - s).abs() < 1e-9).unwrap_or(1);
            self.steps = voulu;
            self.step = voulu[i];
        }
    }

    fn jog_ui(&mut self, ui: &mut Ui, pal: &Palette) {
        let on = self.connected() && !self.occupe();
        let r = self.rights();
        super::fiche::heading(ui, pal, t!("Déplacement manuel"));
        let labels: Vec<String> = self.steps.iter().map(|s| unites::texte(format!("{} mm", step_label(*s)))).collect();
        let allowed: Vec<bool> = self.steps.iter().map(|s| *s <= r.max_step_mm).collect();
        let current = self.steps.iter().position(|s| (self.step - s).abs() < 1e-9);
        let (click, sec) = segmented(ui, pal, &labels, current, &allowed, 34.0);
        if let Some(i) = click {
            self.step = self.steps[i];
        }
        if let Some(i) = sec
            && r.edit_fiche
        {
            self.step_edit = Some((i, self.steps[i]));
        }
        ui.label(RichText::new(t!("PAS  clic droit sur un pas pour le modifier")).size(11.5).color(pal.weak));
        ui.add_space(4.0);
        let mut jog: Option<([f64; 3], bool)> = None;
        let s = self.step;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let b = vec2(64.0, 54.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.add_space(b.x + 6.0);
                    if big(ui, pal, b, Some(Icon::Up), "Y+", "", Kind::Plain, on).on_hover_text(t!("Y+ (flèche haut)")).clicked() {
                        jog = Some(([0.0, s, 0.0], false));
                    }
                });
                ui.horizontal(|ui| {
                    if big(ui, pal, b, Some(Icon::Left), "X-", "", Kind::Plain, on).on_hover_text(t!("X- (flèche gauche)")).clicked() {
                        jog = Some(([-s, 0.0, 0.0], false));
                    }
                    if big(ui, pal, b, None, t!("ORIGINE"), tc!("bouton", "PIÈCE"), Kind::Primary, on)
                        .on_hover_text(t!("Retour au zéro pièce en X et Y ($J=G90 X0 Y0)"))
                        .clicked()
                    {
                        jog = Some(([0.0; 3], true));
                    }
                    if big(ui, pal, b, Some(Icon::Right), "X+", "", Kind::Plain, on).on_hover_text(t!("X+ (flèche droite)")).clicked() {
                        jog = Some(([s, 0.0, 0.0], false));
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(b.x + 6.0);
                    if big(ui, pal, b, Some(Icon::Down), "Y-", "", Kind::Plain, on).on_hover_text(t!("Y- (flèche bas)")).clicked() {
                        jog = Some(([0.0, -s, 0.0], false));
                    }
                });
            });
            ui.add_space(4.0);
            ui.vertical(|ui| {
                let z = vec2((ui.available_width()).clamp(80.0, 130.0), 84.0);
                if big(ui, pal, z, None, "Z+", t!("MONTER"), Kind::Plain, on).on_hover_text(t!("Z+ (Page préc.)")).clicked() {
                    jog = Some(([0.0, 0.0, s], false));
                }
                if big(ui, pal, z, None, "Z-", t!("DESCENDRE"), Kind::Plain, on).on_hover_text(t!("Z- (Page suiv.)")).clicked() {
                    jog = Some(([0.0, 0.0, -s], false));
                }
            });
        });
        if let Some((d, abs)) = jog {
            self.jog(d, abs);
        }
        ui.add_space(4.0);
        let max = r.max_jog_feed;
        self.feed = self.feed.clamp(50.0, max);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("VITESSE")).font(theme::bold(12.0)).color(pal.text));
            ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(60.0);
            ui.add(egui::Slider::new(&mut self.feed, 50.0..=max).step_by(50.0).show_value(false));
        });
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(tf!("Vitesse : {}", if unites::pouces() { unites::avance(self.feed) } else { format!("{} mm/min", super::thousands(self.feed)) })).size(13.0));
        });
        if self.reference == Reference::None && !self.emulator && self.connected() {
            ui.label(RichText::new(t!("Sans zéro valable : libre sous 1 mm, au-delà une ou deux validations.")).size(11.5).color(pal.warn));
        }
    }

    fn spindle_ui(&mut self, ui: &mut Ui, pal: &Palette) {
        let r = self.rights();
        let on = self.connected() && self.run != Run::Running && !self.occupe();
        let rpm_max = self.rpm_max().max(1_000.0);
        widgets::card(ui, pal, None, |ui| {
            let turning = self.connected() && self.status.spindle > 0.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("BROCHE")).font(theme::bold(19.0)).color(pal.orange));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (t, bg, fg) = if turning { (t!("EN MARCHE"), pal.ok, Color32::BLACK) } else { (t!("ARRÊTÉE"), pal.line2, pal.text) };
                    badge(ui, t, bg, fg, false);
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let txt = if turning { tf!("{} tr/min", super::thousands(self.status.spindle)) } else { t!("arrêtée").to_owned() };
                ui.label(RichText::new(txt).size(15.0).color(if turning { pal.ok } else { pal.weak }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if big(ui, pal, vec2(46.0, 40.0), Some(Icon::Stop), "", "", Kind::Plain, self.connected())
                        .on_hover_text(t!("M5 : arrêt de la broche"))
                        .clicked()
                    {
                        self.command("machine.broche.arret", &mut Vec::new());
                    }
                    if big(ui, pal, vec2(46.0, 40.0), Some(Icon::Play), "", "", Kind::Plain, on && r.spindle)
                        .on_hover_text(t!("M3 : mise en marche (confirmation sur une vraie machine)"))
                        .clicked()
                    {
                        self.command("machine.broche.marche", &mut Vec::new());
                    }
                });
            });
            self.rpm = self.rpm.clamp(1_000.0, rpm_max);
            ui.spacing_mut().slider_width = ui.available_width();
            ui.add_enabled(r.spindle, egui::Slider::new(&mut self.rpm, 1_000.0..=rpm_max).step_by(500.0).show_value(false));
            ui.vertical_centered(|ui| {
                let t = if r.spindle { tf!("Vitesse : {} tr/min", super::thousands(self.rpm)) } else { t!("Broche réservée au prof").to_owned() };
                ui.label(RichText::new(t).size(13.0));
            });
        });
    }

    /// Arrêt logiciel, collé sous la broche : toujours disponible une fois connecté.
    fn stop_ui(&mut self, ui: &mut Ui, pal: &Palette) {
        let connected = self.connected();
        widgets::card(ui, pal, None, |ui| {
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    let tw = 90.0;
                    ui.add_space(((ui.available_width() - tw) / 2.0).max(0.0));
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    icons::paint(ui.painter(), r, Icon::Warn, pal.orange);
                    ui.label(RichText::new(t!("Arrêt")).font(theme::bold(17.0)).color(pal.orange));
                });
                let note = if self.equipment.estop {
                    t!("Arrêt logiciel - pour couper vraiment, arrêt d'urgence")
                } else {
                    t!("Arrêt logiciel - pour couper vraiment, débrancher l'alimentation")
                };
                ui.add(egui::Label::new(RichText::new(note).size(12.0).color(pal.weak)).wrap());
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let side = vec2(62.0, 56.0);
                let gap = ((ui.available_width() - 2.0 * side.x - 70.0) / 2.0 - 8.0).max(0.0);
                if big(ui, pal, side, Some(Icon::Pause), "", t!("Pause"), Kind::Plain, connected).on_hover_text(t!("! : suspendre (feed hold)")).clicked() {
                    if self.run == Run::Running {
                        self.command("machine.pause", &mut Vec::new());
                    } else if let Some(c) = &self.ctrl {
                        c.hold();
                    }
                }
                ui.add_space(gap);
                let (r, resp) = ui.allocate_exact_size(vec2(70.0, 70.0), if connected { Sense::click() } else { Sense::hover() });
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, connected, t!("ARRÊT")));
                let c = if connected { pal.bad } else { theme::alpha(pal.bad, 0.35) };
                let c = if connected && resp.hovered() { c.gamma_multiply(0.85) } else { c };
                ui.painter().circle_filled(r.center(), 34.0, c);
                ui.painter().circle_stroke(r.center(), 34.0, Stroke::new(2.0, theme::alpha(Color32::WHITE, 0.25)));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t!("ARRÊT"), theme::bold(14.0), Color32::WHITE);
                if resp.on_hover_text(t!("La machine freine, puis reset de la carte et broche coupée. Un second appui coupe net")).clicked() {
                    self.command("machine.arret", &mut Vec::new());
                }
                ui.add_space(gap);
                if big(ui, pal, side, Some(Icon::Play), "", t!("Reprendre"), Kind::Plain, self.peut_reprendre()).on_hover_text(t!("~ : reprendre")).clicked() {
                    self.command("machine.reprise", &mut Vec::new());
                }
            });
        });
    }

    fn view_ui(&mut self, ui: &mut Ui, pal: &Palette, rect: Rect, req: &mut Vec<Request>) {
        let mut v = ui.new_child(UiBuilder::new().max_rect(rect));
        widgets::card(&mut v, pal, None, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("Vue")).font(theme::bold(19.0)).color(pal.orange));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.allocate_ui(vec2(300.0, 34.0), |ui| {
                        let views = [View::Iso, View::Top, View::Camera, View::Split];
                        let labels = ["3D".to_owned(), "2D".to_owned(), t!("Caméra").to_owned(), "3D + cam.".to_owned()];
                        let current = views.iter().position(|v| *v == self.view);
                        let (click, _) = segmented(ui, pal, &labels, current, &[true; 4], 32.0);
                        if let Some(i) = click {
                            self.view = views[i];
                        }
                    });
                });
            });
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), (ui.available_height() - 4.0).max(200.0)), Sense::hover());
            let st = &self.status;
            let scene = Scene {
                travel: self.travel(),
                spoilboard_mm: self.equipment.spoilboard_mm,
                mpos: [st.mpos.x, st.mpos.y, st.mpos.z],
                wco: [st.wco.x, st.wco.y, st.wco.z],
                table_origin: self.table_origin,
                reference: self.reference,
                connected: self.connected(),
            };
            // t071 : la caméra seule, ou la 3D et la caméra côte à côte
            let camera = match self.view {
                View::Camera => Some(area),
                View::Split => Some(Rect::from_min_max(pos2(area.center().x + 4.0, area.top()), area.max)),
                _ => None,
            };
            if self.view != View::Camera {
                let a = if self.view == View::Split { Rect::from_min_max(area.min, pos2(area.center().x - 4.0, area.bottom())) } else { area };
                vue::paint(ui, pal, a, self.view, &scene);
            }
            if let Some(r) = camera {
                // sans caméra déclarée dans la fiche, la vue propose celles du poste
                if self.equipment.camera && !self.equipment.camera_url.trim().is_empty() {
                    self.camera.montrer(ui, pal, r, &self.equipment.camera_url);
                } else if let Some(u) = super::camera::choix(ui, pal, r) {
                    (self.equipment.camera, self.equipment.camera_url) = (true, u);
                    self.save_equipment(req);
                }
            }
        });
    }

    /// Rangée de commandes Grbl, six boutons de même largeur.
    fn actions_row(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let r = self.rights();
        let on = self.connected() && self.run != Run::Running && !self.occupe();
        let e = self.equipment.clone();
        let home_sub = if e.can_home() { "$H" } else { t!("fins de course à venir") };
        let probe_sub = if e.probe { t!("assistant à venir") } else { t!("sonde à venir") };
        let console = if self.console_open { t!("Replier la console") } else { t!("Console") };
        let items: [(&str, Icon, &str, &str, bool); 6] = [
            ("machine.reset", Icon::Undo, t!("Réinitialiser"), "Ctrl-X", on && r.unlock),
            ("machine.deverrouiller", Icon::Unlock, t!("Déverrouiller"), "$X", on && r.unlock),
            ("machine.origine", Icon::Home, t!("Origine machine"), home_sub, on && e.can_home()),
            ("machine.palper", Icon::Down, t!("Palper Z"), probe_sub, false),
            ("machine.lire", Icon::Info, t!("Lire position"), "?", self.connected()),
            ("console", Icon::File, console, "Grbl", true),
        ];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let w = (ui.available_width() - 5.0 * 8.0) / 6.0;
            for (id, icon, text, sub, enabled) in items {
                if big(ui, pal, vec2(w, 58.0), Some(icon), text, sub, Kind::Plain, enabled).clicked() {
                    if id == "console" {
                        self.console_open = !self.console_open;
                    } else {
                        self.command(id, req);
                    }
                }
            }
        });
    }

    fn program_card(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let r = self.rights();
        widgets::card(ui, pal, Some(t!("Programme")), |ui| {
            ui.horizontal(|ui| {
                let can_load = self.run != Run::Running;
                if widgets::button(ui, pal, Some(Icon::Open), t!("Ouvrir un .nc..."), Kind::Plain, can_load).clicked() {
                    self.command("machine.ouvrir", req);
                }
                match &self.program {
                    Some(p) => {
                        let name = p.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        ui.label(RichText::new(name).font(theme::mono(13.5)));
                        ui.label(RichText::new(tf!("{} lignes", p.text.lines.len())).color(pal.weak));
                    }
                    None => {
                        ui.label(RichText::new(t!("aucun programme chargé")).color(pal.weak));
                    }
                }
                let connected = self.connected();
                let running = self.run == Run::Running;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button(
                        ui,
                        pal,
                        Some(Icon::Play),
                        t!("Démarrer"),
                        Kind::Component,
                        self.lancement(),
                    )
                    .clicked()
                    {
                        self.command("machine.demarrer", req);
                    }
                    if widgets::button(ui, pal, None, t!("Reprendre à..."), Kind::Plain, connected && !running && !self.occupe() && self.program.is_some() && r.run_program)
                        .on_hover_text(t!("Reprendre un programme arrêté, à la ligne voulue"))
                        .clicked()
                        && let Some(p) = &self.program
                    {
                        let t = p.entier.as_ref().unwrap_or(&p.text);
                        // après une reprise, le compteur porte sur le programme raccourci
                        let fait = (self.progress.acked + t.lines.len()).saturating_sub(p.text.lines.len());
                        self.reprise = Some(t.restart_line(fait.min(t.lines.len().saturating_sub(1))));
                    }
                    if running
                        && widgets::button(ui, pal, Some(Icon::Stop), t!("Arrêt"), Kind::Danger, true)
                            .on_hover_text(t!("Arrêt logiciel : la machine freine, puis reset de la carte. Un second appui coupe net"))
                            .clicked()
                    {
                        self.command("machine.arret", req);
                    }
                    if !r.run_program {
                        ui.label(RichText::new(if self.validation { t!("mot de passe du prof demandé") } else { t!("lancement par le prof") }).size(12.0).color(pal.weak));
                    }
                });
            });
            let pr = self.progress;
            let frac = if pr.total == 0 { 0.0 } else { pr.acked as f32 / pr.total as f32 };
            let text = match self.run {
                Run::Idle => tf!("prêt  -  {} ligne(s)", pr.total),
                Run::Running if self.stop_demande => t!("arrêt en cours").to_owned(),
                Run::Running if self.paused => tf!("en pause  -  {} / {}", pr.acked, pr.total),
                Run::Running if pr.errors > 0 => tf!("{:.1} %  -  {} / {}  -  {} erreur(s)", pr.percent(), pr.acked, pr.total, pr.errors),
                Run::Running => format!("{:.1} %  -  {} / {}", pr.percent(), pr.acked, pr.total),
                Run::Finished => tf!("terminé  -  {} erreur(s)", pr.errors),
                Run::Aborted => tf!("arrêté à la ligne {}", pr.acked),
            };
            widgets::progress(ui, pal, frac, &text);
            if self.connected() {
                self.overrides_ui(ui, pal);
            }
        });
    }

    /// Corrections en direct (overrides Grbl 1.1) : avance et broche par 10 %, rapides 25 / 50 / 100 %.
    fn overrides_ui(&mut self, ui: &mut Ui, pal: &Palette) {
        use makercraft_ext_machine::protocol::rt;
        let (feed, rapid, spindle) = self.status.overrides;
        let mut envoi = None;
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(tf!("Avance {feed} %")).strong());
            for (t, b, tip) in [
                ("-10", rt::FEED_OV_MINUS_10, t!("Avance - 10 %")),
                ("100", rt::FEED_OV_RESET, t!("Avance programmée")),
                ("+10", rt::FEED_OV_PLUS_10, t!("Avance + 10 %")),
            ] {
                if widgets::button(ui, pal, None, t, Kind::Plain, true).on_hover_text(tip).clicked() {
                    envoi = Some((b, tip));
                }
            }
            ui.add_space(14.0);
            ui.label(RichText::new(tf!("Rapides {rapid} %")).strong());
            for (t, b, tip) in [
                ("25", rt::RAPID_OV_25, t!("Rapides à 25 % (conseillé pour la première pièce)")),
                ("50", rt::RAPID_OV_50, t!("Rapides à 50 %")),
                ("100", rt::RAPID_OV_100, t!("Rapides à 100 %")),
            ] {
                let k = if rapid == t.parse().unwrap_or(0) { Kind::Component } else { Kind::Plain };
                if widgets::button(ui, pal, None, t, k, true).on_hover_text(tip).clicked() {
                    envoi = Some((b, tip));
                }
            }
            ui.add_space(14.0);
            ui.label(RichText::new(tf!("Broche {spindle} %")).strong());
            for (t, b, tip) in [
                ("-10", rt::SPINDLE_OV_MINUS_10, t!("Broche - 10 %")),
                ("100", rt::SPINDLE_OV_RESET, t!("Vitesse programmée")),
                ("+10", rt::SPINDLE_OV_PLUS_10, t!("Broche + 10 %")),
            ] {
                if widgets::button(ui, pal, None, t, Kind::Plain, true).on_hover_text(tip).clicked() {
                    envoi = Some((b, tip));
                }
            }
        });
        if let Some((b, tip)) = envoi
            && let Some(c) = &self.ctrl
        {
            c.realtime(b);
            self.log(tf!("Correction : {tip}"));
        }
    }

    fn console_card(&mut self, ui: &mut Ui, pal: &Palette) {
        let input = self.rights().console_input;
        widgets::card(ui, pal, Some(t!("Console Grbl")), |ui| {
            ScrollArea::vertical().id_salt("console").max_height(220.0).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                for l in &self.log {
                    ui.label(RichText::new(l).font(theme::mono(12.5)));
                }
            });
            if !input {
                ui.label(RichText::new(t!("Console en lecture seule en mode élève.")).size(12.0).color(pal.weak));
                return;
            }
            ui.horizontal(|ui| {
                let on = self.connected() && !self.fige() && !self.stop_demande;
                let r = ui.add_enabled(
                    on,
                    TextEdit::singleline(&mut self.input)
                        .hint_text(t!("Commande Grbl (ex. ?, $X, M5, G10 L20 P1 X0), Entrée pour envoyer"))
                        .desired_width(ui.available_width() - 110.0),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let click = widgets::button(ui, pal, None, t!("Envoyer"), Kind::Plain, on).clicked();
                if (enter || click) && !self.input.trim().is_empty() {
                    let line = self.input.trim().to_owned();
                    if let Some(c) = &self.ctrl {
                        c.send(line.clone());
                    }
                    self.a_bouge();
                    self.log(format!("> {line}"));
                    self.input.clear();
                    r.request_focus();
                }
            });
        });
    }

    /// Fenêtre de modification d'un pas (clic droit).
    fn step_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some((i, mut v)) = self.step_edit else { return };
        let max = self.rights().max_step_mm.min(100.0);
        let mut done = None;
        egui::Window::new(t!("Modifier le pas")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.add(
                egui::DragValue::new(&mut v).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.01..=max).speed(0.05).unite(" mm"),
            );
            ui.horizontal(|ui| {
                if widgets::button(ui, pal, Some(Icon::Ok), t!("Valider"), Kind::Primary, true).clicked() {
                    done = Some(true);
                }
                if widgets::button(ui, pal, None, t!("Annuler"), Kind::Plain, true).clicked() {
                    done = Some(false);
                }
            });
        });
        match done {
            Some(true) => {
                if let Some(s) = self.steps.get_mut(i) {
                    if (self.step - *s).abs() < 1e-9 {
                        self.step = v;
                    }
                    *s = v;
                }
                self.step_edit = None;
            }
            Some(false) => self.step_edit = None,
            None => self.step_edit = Some((i, v)),
        }
    }
}
