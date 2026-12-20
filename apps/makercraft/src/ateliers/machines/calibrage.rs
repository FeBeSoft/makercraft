//! Onglet Calibrage : zéro table guidé (t026j) et résultats enregistrés de chaque procédure
//! (t179), en attendant les autres assistants (t026g).
//!
//! Le zéro table se prend au coin avant gauche du martyr : X et Y au laser croix (son décalage
//! par rapport à la broche est déduit) ou à la pointe de l'outil, puis Z à la cale (feuille ou
//! lame, épaisseur déduite). On peut ensuite aller vérifier les trois autres coins.

use eframe::egui::{self, Color32, RichText, ScrollArea, Ui};
use makercraft_ext_machine::Pilote;

use super::equip::{self, Procedure, Reference};
use super::fiche::badge;
use super::pilotage::step_label;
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
        self.log(format!("Zéro table guidé : coin avant gauche retenu en X {:.3}, Y {:.3} (machine)", xy[0], xy[1]));
        self.zero_step = Some(ZeroStep::Z { xy });
    }

    /// Étape Z validée : la cale est déduite et le zéro table est pris, puis enregistré.
    pub(super) fn zero_validate_z(&mut self, req: &mut Vec<Request>) {
        let Some(ZeroStep::Z { xy }) = self.zero_step else { return };
        let z = self.status.mpos.z - self.shim_mm;
        let how = if self.equipment.laser_cross { "XY au laser croix (décalage déduit)" } else { "XY à la pointe de l'outil" };
        let measure = format!("{how}, Z à la cale de {} mm (déduite)", step_label(self.shim_mm));
        self.set_table_zero([xy[0], xy[1], z], measure, req);
        self.zero_step = Some(ZeroStep::Corners);
    }

    /// Va au-dessus d'un coin de la table (`at` en coordonnées table) : remontée à 5 mm au-dessus
    /// du martyr, puis déplacement X Y en coordonnées machine (G53). Avec le laser croix, c'est
    /// le laser qui vient sur le coin.
    pub(super) fn zero_goto_corner(&mut self, name: &str, at: [f64; 2]) {
        if self.reference != Reference::TableZero || self.run == Run::Running {
            return;
        }
        let o = self.table_origin;
        let off = self.laser_offset();
        let (x, y, z) = (o[0] + at[0] - off[0], o[1] + at[1] - off[1], o[2] + SAFE_Z_MM);
        let feed = self.feed.min(self.rights().max_jog_feed);
        let Some(c) = &self.ctrl else { return };
        // Z d'abord (dégagement), puis X et Y, en coordonnées machine
        c.jog_to_machine(Some(x), Some(y), Some(z), feed);
        self.log(format!("Vérification du coin {} : X {:.1}, Y {:.1} sur la table", name.to_lowercase(), at[0], at[1]));
    }

    /// Badge d'une procédure dans la carte Calibrage de la Fiche et dans l'onglet Calibrage.
    /// Le zéro table montre l'état de la séance ; les autres, leur dernier résultat.
    pub(super) fn cal_badge(&self, p: Procedure, pal: &Palette) -> CalBadge {
        let last = self.equipment.result(p);
        let detail = last.map(|r| {
            let fix = r.correction.as_ref().map(|c| format!(" Correction : {c}.")).unwrap_or_default();
            format!("Le {} : {}.{fix}", r.date_fr(), r.measure)
        });
        if p == Procedure::TableZero {
            let (text, bg, fg) = match self.reference {
                // jamais pris sur cette machine, ou perdu depuis (alarme, arrêt, liaison coupée)
                Reference::None if last.is_none() => ("jamais fait", pal.bad, Color32::WHITE),
                Reference::None => ("à refaire", pal.bad, Color32::WHITE),
                Reference::TableZero => ("valable", pal.ok, Color32::BLACK),
                Reference::Homed => ("référencé", pal.ok, Color32::BLACK),
            };
            let hover = detail.map(|d| format!("{d} À refaire à chaque séance."));
            return CalBadge { text: text.to_owned(), bg, fg, hover };
        }
        match last {
            Some(r) => CalBadge { text: format!("fait le {}", r.date_fr()), bg: pal.ok, fg: Color32::BLACK, hover: detail },
            None => CalBadge { text: "à faire".to_owned(), bg: pal.line2, fg: pal.text, hover: None },
        }
    }

    /// Procédures montrées (la vérification de la sonde seulement si une sonde est déclarée).
    pub(super) fn shown_procedures(&self) -> Vec<Procedure> {
        Procedure::ALL.into_iter().filter(|p| *p != Procedure::ProbeHeight || self.equipment.probe).collect()
    }

    /// Onglet Calibrage.
    pub(super) fn calibrage_ui(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        ScrollArea::vertical().id_salt("mach-calib").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(820.0);
            widgets::card(ui, pal, Some("Zéro table guidé (en attendant les fins de course)"), |ui| self.zero_wizard_ui(ui, pal, req));
            ui.add_space(12.0);
            widgets::card(ui, pal, Some("Jeu à l'inversion (comparateur)"), |ui| self.backlash_ui(ui, pal, req));
            ui.add_space(12.0);
            widgets::card(ui, pal, Some("Résultats enregistrés"), |ui| self.results_ui(ui, pal));
            ui.add_space(12.0);
            super::soon(ui, pal, "Procédures avec assistant (à venir)", &[
                "Test des entrées : arrêt d'urgence, fins de course, sonde",
                "Décalage laser / outil",
                "Pas par mm",
                "Équerrage X / Y (correction appliquée d'office)",
                "Planéité et surfaçage du martyr",
                "Perpendicularité de la broche (mesure notée)",
                "Vérification de l'épaisseur de la sonde",
            ]);
        });
    }

    /// Jeu à l'inversion (t257) : mesure au comparateur, saisie à la main et notée dans la fiche.
    /// MakerCraft ne bouge pas la machine ici : les déplacements se font depuis le pilotage.
    fn backlash_ui(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        ui.add(egui::Label::new(RichText::new("Comparateur sur la table, touche contre le porte-outil. Avancer de 5 mm sur l'axe, remettre le comparateur à zéro, avancer encore de 1 mm puis revenir de 1 mm : l'écart lu au retour est le jeu. Grbl ne le compense pas ; pour une cote précise, abordez-la toujours du même côté.").size(13.0).color(pal.text)).wrap());
        let id = ui.make_persistent_id("mach-jeu-inversion");
        let mut jeu: [f64; 3] = ui.data(|d| d.get_temp(id)).unwrap_or([0.0; 3]);
        ui.horizontal(|ui| {
            for (axe, v) in ["X", "Y", "Z"].iter().zip(jeu.iter_mut()) {
                ui.label(format!("{axe} :"));
                ui.add(egui::DragValue::new(v).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.0..=2.0).speed(0.005).suffix(" mm").custom_formatter(|v, _| step_label(v)));
            }
        });
        ui.data_mut(|d| d.insert_temp(id, jeu));
        let can = self.rights().edit_fiche;
        if widgets::button(ui, pal, None, "Enregistrer la mesure", Kind::Plain, can).clicked() {
            let measure = backlash_measure(jeu);
            self.noter(super::journal::Genre::Calibrage, format!("Jeu à l'inversion : {measure}"));
            self.equipment.record(Procedure::Backlash, equip::CalResult::today(measure));
            self.save_equipment(req);
        }
    }

    fn zero_wizard_ui(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let can = self.connected() && self.run != Run::Running && self.rights().edit_fiche;
        let text = |ui: &mut Ui, t: &str| {
            ui.add(egui::Label::new(RichText::new(t).size(13.0).color(pal.text)).wrap());
        };
        match self.zero_step {
            None => {
                text(ui, "Le zéro table se prend au coin avant gauche du martyr, en deux étapes : X et Y, puis Z à la cale. Il vaut pour la séance et se perd après une alarme, un arrêt, une réinitialisation ou une coupure de liaison.");
                ui.add_space(6.0);
                self.shim_row(ui);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, pal, Some(Icon::Zero), "Commencer", Kind::Component, can).clicked() {
                        self.zero_step = Some(ZeroStep::Xy);
                    }
                    if widgets::button(ui, pal, None, "Zéro table ici", Kind::Plain, can).on_hover_text("Sans assistant : la position actuelle devient le zéro table, cale déduite").clicked() {
                        self.command("machine.zero_table", req);
                    }
                    ui.label(RichText::new(format!("État : {}", self.reference.label())).color(pal.weak));
                });
            }
            Some(ZeroStep::Xy) => {
                if self.equipment.laser_cross {
                    text(ui, "Étape 1 sur 2 - Amener le laser croix sur la croix gravée du coin avant gauche. L'outil n'a pas à y aller : le décalage du laser, réglé dans la fiche, est déduit.");
                } else {
                    text(ui, "Étape 1 sur 2 - Amener la pointe de l'outil juste au-dessus du coin avant gauche du martyr (aucun laser croix déclaré dans la fiche).");
                }
                ui.add_space(6.0);
                self.wizard_jog(ui, pal, &[0.1, 1.0, 5.0], true);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, pal, Some(Icon::Ok), "Valider X et Y", Kind::Component, can).clicked() {
                        self.zero_validate_xy();
                    }
                    if widgets::button(ui, pal, None, "Annuler", Kind::Plain, true).clicked() {
                        self.zero_step = None;
                    }
                });
            }
            Some(ZeroStep::Z { .. }) => {
                text(ui, "Étape 2 sur 2 - Glisser la cale sous l'outil (X et Y ne bougent plus), descendre par pas de 0,1 puis 0,01 mm et s'arrêter quand elle frotte légèrement.");
                ui.add_space(6.0);
                self.shim_row(ui);
                self.wizard_jog(ui, pal, &[0.1, 0.01], false);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, pal, Some(Icon::Ok), "Valider le Z", Kind::Component, can).clicked() {
                        self.zero_validate_z(req);
                    }
                    if widgets::button(ui, pal, None, "Revenir à X et Y", Kind::Plain, true).clicked() {
                        self.zero_step = Some(ZeroStep::Xy);
                    }
                    if widgets::button(ui, pal, None, "Annuler", Kind::Plain, true).clicked() {
                        self.zero_step = None;
                    }
                });
            }
            Some(ZeroStep::Corners) => {
                let who = if self.equipment.laser_cross { "le laser croix" } else { "l'outil" };
                text(ui, &format!("Zéro table pris. Pour vérifier les trois autres coins, l'outil remonte à 5 mm au-dessus du martyr puis {who} va au coin choisi (course moins 5 mm de chaque côté). Un coin décalé signale un martyr de travers ou un défaut d'équerrage."));
                ui.add_space(6.0);
                let on = can && self.reference == Reference::TableZero;
                ui.horizontal_wrapped(|ui| {
                    for (name, at) in equip::check_corners(self.travel()) {
                        if widgets::button(ui, pal, None, name, Kind::Plain, on).clicked() {
                            self.zero_goto_corner(name, at);
                        }
                    }
                    if widgets::button(ui, pal, Some(Icon::Home), "Coin de départ", Kind::Plain, on).clicked() {
                        self.zero_goto_corner("de départ", [0.0, 0.0]);
                    }
                    if widgets::button(ui, pal, Some(Icon::Ok), "Terminer", Kind::Component, true).clicked() {
                        self.zero_step = None;
                    }
                });
            }
        }
    }

    /// Choix de la cale : feuille de papier ou lame du jeu de cales (épaisseur déduite du Z).
    fn shim_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Cale utilisée :");
            egui::ComboBox::from_id_salt("cale-zero-table").selected_text(format!("{} mm", step_label(self.shim_mm))).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.shim_mm, 0.10, "Papier 80-90 g/m² (0,10 mm)");
                ui.selectable_value(&mut self.shim_mm, 0.08, "Papier fin (0,08 mm)");
            });
            ui.add(egui::DragValue::new(&mut self.shim_mm).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.04..=0.88).speed(0.01).suffix(" mm").custom_formatter(|v, _| step_label(v))).on_hover_text("Feuille de 0,08 à 0,11 mm, ou lame du jeu de cales (0,04 à 0,88 mm)");
        });
    }

    /// Déplacements manuels de l'assistant : choix du pas, puis X / Y (si `xy`) et Z.
    fn wizard_jog(&mut self, ui: &mut Ui, pal: &Palette, steps: &[f64], xy: bool) {
        if !steps.iter().any(|s| (s - self.zero_jog).abs() < 1e-9) {
            self.zero_jog = steps[0];
        }
        let on = self.connected() && self.run != Run::Running;
        ui.horizontal(|ui| {
            ui.label("Pas :");
            for &s in steps {
                let k = if (self.zero_jog - s).abs() < 1e-9 { Kind::Primary } else { Kind::Plain };
                if widgets::button(ui, pal, None, &format!("{} mm", step_label(s)), k, true).clicked() {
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
        ui.horizontal(|ui| {
            for (icon, label, d) in moves {
                if widgets::button(ui, pal, Some(icon), label, Kind::Plain, on).clicked() {
                    self.jog(d, false);
                }
            }
        });
    }

    /// Dernier résultat de chaque procédure : date, mesure, correction appliquée.
    fn results_ui(&self, ui: &mut Ui, pal: &Palette) {
        for p in self.shown_procedures() {
            let b = self.cal_badge(p, pal);
            ui.horizontal(|ui| {
                ui.label(RichText::new(p.label()).size(13.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, &b.text, b.bg, b.fg, false);
                });
            });
            let line = match self.equipment.result(p) {
                Some(r) => {
                    let fix = r.correction.as_ref().map(|c| format!(" - correction : {c}")).unwrap_or_default();
                    format!("{} : {}{fix}", r.date_fr(), r.measure)
                }
                None => "jamais fait".to_owned(),
            };
            ui.label(RichText::new(line).size(12.0).color(pal.weak));
            ui.add_space(4.0);
        }
    }
}

/// Mesure du jeu à l'inversion en clair, pour la fiche et le journal.
fn backlash_measure(jeu: [f64; 3]) -> String {
    format!("X {} mm, Y {} mm, Z {} mm au comparateur", step_label(jeu[0]), step_label(jeu[1]), step_label(jeu[2]))
}

#[cfg(test)]
mod tests_jeu {
    use super::*;

    #[test]
    fn jeu_en_clair() {
        assert_eq!(backlash_measure([0.05, 0.1, 0.0]), "X 0,05 mm, Y 0,1 mm, Z 0 mm au comparateur");
        assert_eq!(Procedure::ALL.last(), Some(&Procedure::Backlash));
    }
}
