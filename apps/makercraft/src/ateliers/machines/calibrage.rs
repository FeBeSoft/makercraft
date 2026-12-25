//! Onglet Calibrage : zéro table guidé (t026j) et résultats enregistrés de chaque procédure
//! (t179). Les fenêtres des procédures sont dans `procedures`.
//!
//! Le zéro table se prend au coin avant gauche du martyr : X et Y au laser croix (son décalage
//! par rapport à la broche est déduit) ou à la pointe de l'outil, puis Z à la cale (feuille ou
//! lame, épaisseur déduite). On peut ensuite aller vérifier les trois autres coins.

use makercraft_assistant_ui::dessins::{Etat, Planche};
use makercraft_langue::unites;
use makercraft_assistant_ui::champs::Unite as _;
use eframe::egui::{self, Color32, RichText, ScrollArea, Ui};
use makercraft_langue::{t, tf};
use makercraft_ext_machine::Pilote;

use super::equip::{Procedure, Reference};
use super::fiche::badge;
use super::pilotage::{pas_rond, step_label};
use super::{Machines, Request, Run};
use crate::icons::Icon;
use crate::theme::Palette;
use crate::widgets::{self, Kind};

/// Étape du zéro table guidé.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ZeroStep {
    /// Amener le laser croix (ou la pointe de l'outil) sur le coin avant gauche.
    Xy,
    /// Descendre l'outil à la cale ; `xy` est le coin retenu, en coordonnées machine.
    Z { xy: [f64; 2] },
    /// Zéro pris : vérification des trois autres coins.
    Corners,
}

/// Hauteur de dégagement au-dessus du martyr pour passer d'un coin à l'autre (mm).
const SAFE_Z_MM: f64 = 5.0;

/// Texte, fond et encre d'un badge de procédure, et ce que dit son info-bulle.
pub(super) struct CalBadge {
    pub text: String,
    pub bg: Color32,
    pub fg: Color32,
    pub hover: Option<String>,
}

/// Côté de l'icône d'une procédure : la hauteur de sa carte, marges déduites.
const COTE_ICONE: f32 = 88.0;
/// Les huit dessins des procédures, côte à côte. Le rouge porte l'encre orange, le vert l'encre
/// neutre : chacune prend la couleur du thème.
const DESSINS: &[u8] = include_bytes!("../../../../../assets/branding/calibrage.png");

/// Rang du dessin d'une procédure ; la vérification de la sonde n'en a pas.
fn dessin(p: Procedure) -> Option<usize> {
    Procedure::ALL.into_iter().filter(|q| *q != Procedure::ProbeHeight).position(|q| q == p)
}

/// Bouton carré d'une procédure : son dessin dans un cadre orange. Une seule image sert à tous les
/// états : éclairci au survol, assombri et enfoncé tant que le bouton est tenu, gris et pâle quand
/// la procédure n'est pas possible.
fn bouton_procedure(ui: &mut Ui, pal: &Palette, p: Procedure, geste: &str, actif: bool) -> egui::Response {
    let sens = if actif { egui::Sense::click() } else { egui::Sense::hover() };
    let (place, resp) = ui.allocate_exact_size(egui::Vec2::splat(COTE_ICONE), sens);
    let nom = format!("{geste} : {}", p.label());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, actif, &nom));
    let etat = Etat::de(&resp, actif);
    let teinte = |c: Color32| etat.teinte(c, pal.weak);
    let fond = match etat {
        Etat::Enfonce => crate::theme::alpha(pal.orange, 0.26),
        Etat::Survole => crate::theme::alpha(pal.orange, 0.14),
        _ => pal.panel,
    };
    let r = etat.place(place);
    let coin = egui::CornerRadius::same(10);
    ui.painter().rect_filled(r, coin, fond);
    ui.painter().rect_stroke(r, coin, egui::Stroke::new(2.0, teinte(pal.orange)), egui::StrokeKind::Inside);
    if resp.has_focus() {
        ui.painter().rect_stroke(place, coin, egui::Stroke::new(1.5, pal.text), egui::StrokeKind::Outside);
    }
    match dessin(p).zip(Planche::charger(ui.ctx(), "calibrage", DESSINS)) {
        Some((k, t)) => t.peindre(ui.painter(), r.shrink(6.0), k, [teinte(pal.orange), teinte(pal.text), teinte(pal.blue)]),
        None => crate::icons::paint(ui.painter(), r.shrink(22.0), Icon::Down, teinte(pal.orange)),
    }
    if actif { resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(nom) } else { resp.on_hover_text(nom) }
}

impl Machines {
    /// Décalage du laser croix s'il sert au repérage XY (déclaré dans la fiche), sinon nul.
    fn laser_offset(&self) -> [f64; 2] {
        if self.equipment.laser_cross { self.equipment.laser_offset_mm } else { [0.0, 0.0] }
    }

    /// Étape XY validée : le coin avant gauche en coordonnées machine. Avec le laser croix sur
    /// la croix gravée, la broche est à côté du coin : on ajoute le décalage laser / broche.
    pub(super) fn zero_validate_xy(&mut self) {
        let m = self.status.mpos;
        let off = self.laser_offset();
        let xy = [m.x + off[0], m.y + off[1]];
        self.log(tf!("Zéro table guidé : coin avant gauche retenu en X {}, Y {} (machine)", unites::pres(xy[0], 3), unites::pres(xy[1], 3)));
        self.zero_step = Some(ZeroStep::Z { xy });
    }

    /// Étape Z validée : la cale est déduite et le zéro table est pris, puis enregistré.
    pub(super) fn zero_validate_z(&mut self, req: &mut Vec<Request>) {
        let Some(ZeroStep::Z { xy }) = self.zero_step else { return };
        let z = self.status.mpos.z - self.shim_mm;
        let how = if self.equipment.laser_cross { t!("XY au laser croix (décalage déduit)") } else { t!("XY à la pointe de l'outil") };
        let measure = tf!("{how}, Z à la cale de {} mm (déduite)", step_label(self.shim_mm));
        self.set_table_zero([xy[0], xy[1], z], measure, req);
        self.zero_step = Some(ZeroStep::Corners);
    }

    /// Va au-dessus d'un coin de la table (`at` en coordonnées table) : remontée à 5 mm au-dessus
    /// du martyr, puis déplacement X Y en coordonnées machine (G53). Avec le laser croix, c'est
    /// le laser qui vient sur le coin.
    pub(super) fn zero_goto_corner(&mut self, name: &str, at: [f64; 2]) {
        if self.reference != Reference::TableZero || self.run == Run::Running || self.occupe() {
            return;
        }
        let o = self.table_origin;
        let off = self.laser_offset();
        let (x, y, z) = (o[0] + at[0] - off[0], o[1] + at[1] - off[1], o[2] + SAFE_Z_MM);
        let feed = self.feed.min(self.rights().max_jog_feed);
        let Some(c) = &self.ctrl else { return };
        // Z d'abord (dégagement), puis X et Y, en coordonnées machine
        c.jog_to_machine(Some(x), Some(y), Some(z), feed);
        self.log(tf!("Vérification du coin {} : X {}, Y {} sur la table", name.to_lowercase(), unites::pres(at[0], 1), unites::pres(at[1], 1)));
    }

    /// Badge d'une procédure dans la carte Calibrage de la Fiche et dans l'onglet Calibrage.
    /// Le zéro table montre l'état de la séance ; les autres, leur dernier résultat.
    pub(super) fn cal_badge(&self, p: Procedure, pal: &Palette) -> CalBadge {
        let last = self.equipment.result(p);
        let detail = last.map(|r| {
            let fix = r.correction.as_ref().map(|c| tf!(" Correction : {c}.")).unwrap_or_default();
            tf!("Le {} : {}.{fix}", r.date_fr(), r.measure)
        });
        if p == Procedure::TableZero {
            let (text, bg, fg) = match self.reference {
                // jamais pris sur cette machine, ou perdu depuis (alarme, arrêt, liaison coupée)
                Reference::None if last.is_none() => (t!("jamais fait"), pal.bad, Color32::WHITE),
                Reference::None => (t!("à refaire"), pal.bad, Color32::WHITE),
                Reference::TableZero => ("valable", pal.ok, Color32::BLACK),
                Reference::Homed => (t!("référencé"), pal.ok, Color32::BLACK),
            };
            let hover = detail.map(|d| tf!("{d} À refaire à chaque séance."));
            return CalBadge { text: text.to_owned(), bg, fg, hover };
        }
        match last {
            Some(r) => CalBadge { text: tf!("fait le {}", r.date_fr()), bg: pal.ok, fg: Color32::BLACK, hover: detail },
            None => CalBadge { text: t!("à faire").to_owned(), bg: pal.line2, fg: pal.text, hover: None },
        }
    }

    /// Procédures montrées (la vérification de la sonde seulement si une sonde est déclarée).
    pub(super) fn shown_procedures(&self) -> Vec<Procedure> {
        Procedure::ALL.into_iter().filter(|p| *p != Procedure::ProbeHeight || self.equipment.probe).collect()
    }

    /// Onglet Calibrage : chaque procédure, son dernier résultat et le bouton qui l'ouvre.
    pub(super) fn calibrage_ui(&mut self, ui: &mut Ui, pal: &Palette) {
        let can = self.run != Run::Running && !self.occupe() && self.rights().edit_fiche;
        ScrollArea::vertical().id_salt("mach-calib").auto_shrink([false, false]).show(ui, |ui| {
            let mut ouvrir = None;
            // une, deux ou trois colonnes selon la largeur ; chaque carte va dans la plus courte
            let n = (ui.available_width() / 420.0).floor().clamp(1.0, 3.0) as usize;
            ui.columns(n, |cols| for p in self.shown_procedures() {
                let b = self.cal_badge(p, pal);
                let Some(ui) = cols.iter_mut().min_by(|a, b| a.min_rect().bottom().total_cmp(&b.min_rect().bottom())) else { return };
                widgets::card(ui, pal, None, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        let geste = if self.equipment.result(p).is_some() { t!("Refaire") } else { t!("Commencer") };
                        if bouton_procedure(ui, pal, p, geste, can).clicked() {
                            ouvrir = Some(p);
                        }
                        ui.vertical(|ui| {
                            widgets::section_title(ui, pal, p.label());
                            badge(ui, &b.text, b.bg, b.fg, false);
                            let line = match self.equipment.result(p) {
                                Some(r) => {
                                    let fix = r.correction.as_ref().map(|c| tf!(". Correction : {c}")).unwrap_or_default();
                                    format!("{} : {}{fix}", r.date_fr(), r.measure)
                                }
                                None => p.purpose().to_owned(),
                            };
                            ui.add(egui::Label::new(RichText::new(line).size(12.5).color(pal.weak)).wrap());
                        });
                    });
                });
                ui.add_space(8.0);
            });
            if let Some(p) = ouvrir {
                self.ouvrir_procedure(p);
            }
        });
    }

    /// Choix de la cale : feuille de papier ou lame du jeu de cales (épaisseur déduite du Z).
    pub(super) fn shim_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(t!("Cale utilisée :"));
            egui::ComboBox::from_id_salt("cale-zero-table").selected_text(unites::texte(format!("{} mm", step_label(self.shim_mm)))).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.shim_mm, 0.10, t!("Papier 80-90 g/m² (0,10 mm)"));
                ui.selectable_value(&mut self.shim_mm, 0.08, t!("Papier fin (0,08 mm)"));
            });
            ui.add(egui::DragValue::new(&mut self.shim_mm).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.04..=0.88).speed(0.01).custom_formatter(|v, _| step_label(v)).unite(" mm")).on_hover_text(t!("Feuille de 0,08 à 0,11 mm, ou lame du jeu de cales (0,04 à 0,88 mm)"));
        });
    }

    /// Déplacements manuels de l'assistant : choix du pas, puis X / Y (si `xy`) et Z.
    pub(super) fn wizard_jog(&mut self, ui: &mut Ui, pal: &Palette, steps: &[f64], xy: bool) {
        let steps: Vec<f64> = steps.iter().map(|s| pas_rond(*s)).collect();
        if !steps.iter().any(|s| (s - self.zero_jog).abs() < 1e-9) {
            self.zero_jog = steps[0];
        }
        let on = self.connected() && self.run != Run::Running && !self.occupe();
        ui.horizontal(|ui| {
            ui.label(t!("Pas :"));
            for s in steps {
                let k = if (self.zero_jog - s).abs() < 1e-9 { Kind::Primary } else { Kind::Plain };
                if widgets::button(ui, pal, None, &unites::texte(format!("{} mm", step_label(s))), k, true).clicked() {
                    self.zero_jog = s;
                }
            }
        });
        let s = self.zero_jog;
        let mut moves: Vec<(Icon, &str, [f64; 3])> = Vec::new();
        if xy {
            moves.extend([(Icon::Left, "X-", [-s, 0.0, 0.0]), (Icon::Right, "X+", [s, 0.0, 0.0]), (Icon::Down, "Y-", [0.0, -s, 0.0]), (Icon::Up, "Y+", [0.0, s, 0.0])]);
        }
        moves.extend([(Icon::Up, "Z+", [0.0, 0.0, s]), (Icon::Down, "Z-", [0.0, 0.0, -s])]);
        ui.horizontal_wrapped(|ui| {
            for (icon, label, d) in moves {
                if widgets::button(ui, pal, Some(icon), label, Kind::Plain, on).clicked() {
                    self.jog(d, false);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_procedure_but_the_probe_has_its_drawing() {
        let rangs: Vec<usize> = Procedure::ALL.into_iter().filter_map(dessin).collect();
        assert_eq!(rangs, (0..8).collect::<Vec<_>>());
        let Ok(img) = image::load_from_memory(DESSINS) else { panic!("dessins illisibles") };
        assert_eq!((img.width(), img.height()), (8 * img.height(), img.height()));
    }
}
