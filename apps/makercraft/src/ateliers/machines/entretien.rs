//! Onglet Entretien et journal (t026i, t009, t273) et bilan demandé après un usinage (t272).

use makercraft_langue::{n, t, tf};
use eframe::egui::{self, RichText, ScrollArea, TextEdit, Ui};

use super::journal::{Genre, SOINS};
use super::{Machines, Request, equip};
use crate::icons::Icon;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Résultats proposés en un clic après un usinage.
pub(super) const RESULTATS: [&str; 7] = [n!("Réussi"), n!("Brûlé"), n!("Effiloché"), n!("Fondu"), n!("Outil cassé"), n!("Cote fausse"), n!("Autre problème")];

/// Bilan en cours de saisie après un programme terminé.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Bilan {
    pub programme: String,
    pub minutes: f64,
    pub resultat: Option<usize>,
    pub note: String,
}

impl Machines {
    /// Ajoute une ligne au journal de la machine choisie et l'enregistre.
    pub(super) fn noter(&mut self, genre: Genre, texte: impl Into<String>) {
        self.journal.ajouter(genre, texte);
        self.journal_enregistrer();
    }

    pub(super) fn journal_enregistrer(&mut self) {
        let Some(id) = self.profile().map(|p| p.id.clone()) else { return };
        if let Err(e) = self.journal.enregistrer(&id) {
            self.log(tf!("Journal non enregistré : {e}"));
        }
    }

    pub(super) fn journal_exporter(&mut self, req: &mut Vec<Request>) {
        let machine = self.profile().map_or_else(|| "machine".to_owned(), |p| p.name.clone());
        if let Some(f) = rfd::FileDialog::new().add_filter(t!("Texte"), &["txt"]).set_file_name(format!("{machine} - journal.txt")).save_file() {
            let msg = match std::fs::write(&f, self.journal.texte(&machine)) {
                Ok(()) => tf!("Journal enregistré dans {}", f.display()),
                Err(e) => tf!("Enregistrement impossible : {e}"),
            };
            req.push(Request::Status(msg));
        }
    }

    pub(super) fn entretien_ui(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let today = equip::today();
        let edit = self.rights().edit_fiche;
        ScrollArea::vertical().id_salt("mach-entretien").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            widgets::card(ui, pal, Some(t!("Broche")), |ui| {
                let h = self.journal.heures();
                ui.label(RichText::new(tf!("{h:.1} h de broche cumulées")).font(theme::bold(18.0)).color(pal.orange));
                ui.label(RichText::new(t!("Temps des programmes envoyés depuis MakerCraft, pauses déduites.")).size(12.5).color(pal.weak));
            });
            let mut fait = None;
            widgets::card(ui, pal, Some(t!("Entretien")), |ui| {
                // la 1re colonne (nom + conseil) reçoit une largeur fixe : sans elle, la grille lui
                // laisse quelques pixels et le conseil se coupe lettre par lettre
                let large = (ui.available_width() - 480.0).clamp(220.0, 460.0);
                egui::Grid::new("mach-soins").num_columns(4).striped(true).spacing([14.0, 8.0]).min_col_width(90.0).show(ui, |ui| {
                    for h in [t!("Entretien"), t!("Dernière fois"), t!("Prochaine fois"), ""] {
                        ui.label(RichText::new(h).font(theme::bold(13.0)).color(pal.weak));
                    }
                    ui.end_row();
                    for (i, s) in SOINS.iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.set_width(large);
                            ui.label(RichText::new(t!(s.nom)).strong());
                            ui.add(egui::Label::new(RichText::new(t!(s.conseil)).size(12.0).color(pal.weak)).wrap());
                        });
                        let dernier = self.journal.soins.get(s.id).map_or_else(|| t!("jamais noté").to_owned(), |f| tf!("{} (à {:.1} h)", f.date, f.heures));
                        ui.label(dernier);
                        let e = self.journal.echeance(s, &today);
                        let jours = e.jours.map_or_else(String::new, |j| if j >= 0 { tf!(" ou {j} j") } else { tf!(", {} j de retard", -j) });
                        let (txt, c) = if e.due() { (tf!("à faire ({:.1} h{jours})", e.heures), pal.bad) } else { (tf!("dans {:.1} h{jours}", e.heures), pal.ok) };
                        ui.label(RichText::new(txt).color(c));
                        if widgets::button(ui, pal, Some(Icon::Ok), t!("Fait"), Kind::Plain, edit).on_hover_text(t!("Noter cet entretien fait aujourd'hui")).clicked() {
                            fait = Some(i);
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(s) = fait.and_then(|i| SOINS.get(i)) {
                self.journal.soin_fait(s);
                self.journal_enregistrer();
            }
            widgets::card(ui, pal, Some(t!("Journal")), |ui| {
                ui.horizontal(|ui| {
                    let mut f = self.journal_filtre;
                    egui::ComboBox::from_id_salt("mach-journal-filtre").selected_text(f.map_or(t!("Tout"), Genre::label)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut f, None, t!("Tout"));
                        for g in Genre::TOUS {
                            ui.selectable_value(&mut f, Some(g), g.label());
                        }
                    });
                    self.journal_filtre = f;
                    if widgets::button(ui, pal, Some(Icon::Save), t!("Exporter..."), Kind::Plain, !self.journal.entrees.is_empty()).clicked() {
                        self.journal_exporter(req);
                    }
                });
                let filtre = self.journal_filtre;
                let lignes: Vec<_> = self.journal.entrees.iter().rev().filter(|e| filtre.is_none_or(|g| g == e.genre)).take(300).collect();
                if lignes.is_empty() {
                    ui.label(RichText::new(t!("Rien de noté pour l'instant.")).color(pal.weak));
                }
                for e in lignes {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&e.date).font(theme::mono(12.5)).color(pal.weak));
                        ui.label(RichText::new(e.genre.label()).strong());
                        ui.label(e.texte.as_str());
                    });
                }
            });
        });
    }

    /// Fenêtre « Comment s'est passé l'usinage ? » après un programme terminé.
    pub(super) fn bilan_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(b) = &mut self.bilan else { return };
        let (mut ok, mut passer) = (false, false);
        egui::Window::new(t!("Comment s'est passé l'usinage ?")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.label(format!("{} : {:.0} min", b.programme, b.minutes));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (i, r) in RESULTATS.iter().enumerate() {
                    ui.selectable_value(&mut b.resultat, Some(i), t!(*r));
                }
            });
            ui.add(TextEdit::multiline(&mut b.note).hint_text(t!("Remarque (matière, avance, ce qui a marché ou non)")).desired_rows(2).desired_width(380.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ok = widgets::button(ui, pal, Some(Icon::Ok), t!("Noter au journal"), Kind::Component, b.resultat.is_some()).clicked();
                passer = widgets::button(ui, pal, None, t!("Passer"), Kind::Plain, true).clicked();
            });
        });
        if passer {
            self.bilan = None;
        } else if ok && let Some(b) = self.bilan.take() {
            let r = b.resultat.and_then(|i| RESULTATS.get(i)).map_or("?", |r| t!(r));
            let note = if b.note.trim().is_empty() { String::new() } else { format!(" - {}", b.note.trim()) };
            self.noter(Genre::Bilan, format!("{} : {r}{note}", b.programme));
        }
    }
}
