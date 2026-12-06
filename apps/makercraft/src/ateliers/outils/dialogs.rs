//! Fenêtres de l'atelier Outils : casse ou remplacement, modification d'une fiche, accessoire,
//! inventaire. La réception d'un outil passe par l'assistant standard (`reception.rs`).

use eframe::egui::{self, Align2, DragValue, RichText, vec2};
use makercraft_tooldb::{ACCESSORY_FAMILIES, Accessory, BREAK_CAUSES, MoveKind, StockItem};

use super::{Outils, Request};
use crate::ateliers::machines::equip::today;
use crate::icons::Icon;
use crate::theme::Palette;
use crate::widgets::{self, Kind};

/// Fenêtre ouverte.
pub(super) enum Dialog {
    Casse(Casse),
    Edit(Box<StockItem>),
    Accessory(Accessory),
    Inventory(Inventory),
}

/// Casse, usure ou remise en service d'un outil.
pub(super) struct Casse {
    number: u32,
    kind: MoveKind,
    note: String,
    /// Cause d'une casse : index dans `BREAK_CAUSES`.
    cause: Option<usize>,
}

impl Casse {
    pub(super) fn new(number: u32) -> Self {
        Self { number, kind: MoveKind::Casse, note: String::new(), cause: None }
    }
}

/// Inventaire : quantités comptées par outil (neufs, en service, usés, rebut).
pub(super) struct Inventory {
    rows: Vec<(u32, String, [u32; 4], [u32; 4])>,
}

impl Inventory {
    pub(super) fn new(items: &[StockItem]) -> Self {
        Self { rows: items.iter().filter(|i| !i.end_of_stock).map(|i| (i.number, i.name.clone(), i.counts, i.counts)).collect() }
    }
}

fn window(title: &str) -> egui::Window<'_> {
    egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).default_width(560.0)
}

impl Outils {
    pub(super) fn dialog_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>) {
        let Some(d) = self.dialog.take() else { return };
        self.dialog = match d {
            Dialog::Casse(c) => self.casse_ui(ctx, pal, req, c).map(Dialog::Casse),
            Dialog::Edit(e) => self.edit_ui(ctx, pal, req, e).map(Dialog::Edit),
            Dialog::Accessory(a) => self.accessory_ui(ctx, pal, req, a).map(Dialog::Accessory),
            Dialog::Inventory(i) => self.inventory_ui(ctx, pal, req, i).map(Dialog::Inventory),
        };
    }

    fn casse_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>, mut c: Casse) -> Option<Casse> {
        let mut close = false;
        let mut go = false;
        let name = self.items.iter().find(|i| i.number == c.number).map_or(String::new(), |i| i.name.clone());
        window("Casse ou remplacement").show(ctx, |ui| {
            ui.label(RichText::new(format!("T{} {name}", c.number)).strong());
            ui.add_space(4.0);
            for (k, t) in [
                (MoveKind::Casse, "Cassé : en service vers rebut, un neuf est monté"),
                (MoveKind::Usure, "Usé : en service vers usés, un neuf est monté"),
                (MoveKind::RemiseEnService, "Remis en service : un usé reprend du service"),
                (MoveKind::MiseEnService, "Mise en service : un neuf est monté"),
                (MoveKind::Rebut, "Mise au rebut d'un usé"),
            ] {
                ui.radio_value(&mut c.kind, k, t);
            }
            if c.kind == MoveKind::Casse {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Cause");
                    let text = c.cause.and_then(|i| BREAK_CAUSES.get(i)).copied().unwrap_or("choisir (pour les statistiques)");
                    egui::ComboBox::from_id_salt("casse-cause").width(300.0).selected_text(text).show_ui(ui, |ui| {
                        for (i, k) in BREAK_CAUSES.iter().enumerate() {
                            ui.selectable_value(&mut c.cause, Some(i), *k);
                        }
                    });
                });
            }
            ui.add(egui::TextEdit::singleline(&mut c.note).hint_text("Remarque (facultatif), ex. séance 4e B, fraise neuve").desired_width(f32::INFINITY));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                go = widgets::button(ui, pal, Some(Icon::Ok), "Valider", Kind::Component, true).clicked();
                close = widgets::button(ui, pal, None, "Annuler", Kind::Plain, true).clicked();
            });
        });
        if go {
            let (n, kind, note) = (c.number, c.kind, c.note.trim().to_owned());
            let cause = if kind == MoveKind::Casse { c.cause.and_then(|i| BREAK_CAUSES.get(i)).copied().unwrap_or("") } else { "" };
            let ok = self.apply(req, format!("T{n} : {} enregistrée", kind.label()), |db| db.record_move_cause(n, kind, 1, &note, cause, &today()));
            if ok {
                if self.items.iter().any(|i| i.number == n && i.below_threshold()) {
                    req.push(Request::Status(format!("T{n} : {} enregistrée, sous le seuil : ajouté à la liste d'achat", kind.label())));
                }
                return None;
            }
        }
        (!close).then_some(c)
    }

    fn edit_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>, mut e: Box<StockItem>) -> Option<Box<StockItem>> {
        let mut close = false;
        let mut save = false;
        let others: Vec<(u32, String)> = self.items.iter().filter(|i| i.number != e.number).map(|i| (i.number, i.name.clone())).collect();
        window(&format!("Fiche T{}", e.number)).show(ctx, |ui| {
            egui::Grid::new("outils-edit").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Nom");
                ui.text_edit_singleline(&mut e.name);
                ui.end_row();
                ui.label("Référence fabricant");
                ui.text_edit_singleline(&mut e.maker_ref);
                ui.end_row();
                ui.label("Fournisseur");
                ui.text_edit_singleline(&mut e.supplier);
                ui.end_row();
                ui.label("Prix unitaire");
                ui.add(DragValue::new(&mut e.price_eur).range(0.0..=1000.0).speed(0.1).suffix(" €"));
                ui.end_row();
                ui.label("Seuil de réappro");
                ui.add(DragValue::new(&mut e.threshold).range(0..=50));
                ui.end_row();
                ui.label("Durée de vie estimée");
                ui.add(DragValue::new(&mut e.life_min).range(10.0..=100_000.0).speed(10.0).suffix(" min"));
                ui.end_row();
                ui.label("Remarque");
                ui.text_edit_singleline(&mut e.note);
                ui.end_row();
                ui.label("Fin de stock");
                ui.checkbox(&mut e.end_of_stock, "plus réapprovisionné (le numéro n'est jamais redonné)");
                ui.end_row();
                if e.end_of_stock {
                    ui.label("Remplacé par");
                    let cur = e.replaced_by.map_or("aucun".to_owned(), |n| format!("T{n}"));
                    egui::ComboBox::from_id_salt("outils-remplacant").selected_text(cur).show_ui(ui, |ui| {
                        ui.selectable_value(&mut e.replaced_by, None, "aucun");
                        for (n, name) in &others {
                            ui.selectable_value(&mut e.replaced_by, Some(*n), format!("T{n} {name}"));
                        }
                    });
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                save = widgets::button(ui, pal, Some(Icon::Save), "Enregistrer", Kind::Component, !e.name.trim().is_empty()).clicked();
                close = widgets::button(ui, pal, None, "Annuler", Kind::Plain, true).clicked();
            });
        });
        if save {
            if !e.end_of_stock {
                e.replaced_by = None;
            }
            let it = (*e).clone();
            if self.apply(req, format!("Fiche T{} enregistrée", it.number), |db| db.update_stock_item(&it)) {
                return None;
            }
        }
        (!close).then_some(e)
    }

    fn accessory_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>, mut a: Accessory) -> Option<Accessory> {
        let mut close = false;
        let mut save = false;
        let mut delete = false;
        window(if a.id == 0 { "Nouvel accessoire" } else { "Accessoire" }).show(ctx, |ui| {
            egui::Grid::new("outils-accessoire").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Famille");
                egui::ComboBox::from_id_salt("acc-famille").selected_text(a.family.clone()).show_ui(ui, |ui| {
                    for f in ACCESSORY_FAMILIES {
                        ui.selectable_value(&mut a.family, f.to_owned(), f);
                    }
                });
                ui.end_row();
                ui.label("Nom");
                ui.text_edit_singleline(&mut a.name);
                ui.end_row();
                ui.label("Quantité");
                ui.add(DragValue::new(&mut a.qty).range(0..=500));
                ui.end_row();
                ui.label("Remarque");
                ui.text_edit_singleline(&mut a.note);
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                save = widgets::button(ui, pal, Some(Icon::Save), "Enregistrer", Kind::Component, !a.name.trim().is_empty()).clicked();
                close = widgets::button(ui, pal, None, "Annuler", Kind::Plain, true).clicked();
                if a.id != 0 {
                    delete = widgets::button(ui, pal, Some(Icon::Trash), "Supprimer", Kind::Danger, true).clicked();
                }
            });
        });
        if save || delete {
            let b = Accessory { name: a.name.trim().to_owned(), ..a.clone() };
            let ok = if delete {
                self.apply(req, format!("{} supprimé", b.name), |db| db.delete_accessory(b.id))
            } else {
                self.apply(req, format!("{} enregistré", b.name), |db| db.save_accessory(&b).map(|_| ()))
            };
            if ok {
                return None;
            }
        }
        (!close).then_some(a)
    }

    fn inventory_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>, mut inv: Inventory) -> Option<Inventory> {
        let mut close = false;
        let mut go = false;
        window("Inventaire").show(ctx, |ui| {
            ui.label(RichText::new("Compte les exemplaires outil en main ; seules les lignes modifiées sont enregistrées.").size(12.5).color(pal.weak));
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                egui::Grid::new("outils-inv").num_columns(5).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                    for h in ["Outil", "Neufs", "En service", "Usés", "Rebut"] {
                        ui.label(RichText::new(h).size(12.0).color(pal.weak));
                    }
                    ui.end_row();
                    for (n, name, counts, _) in &mut inv.rows {
                        ui.label(format!("T{n} {name}"));
                        for c in counts.iter_mut() {
                            ui.add(DragValue::new(c).range(0..=500));
                        }
                        ui.end_row();
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                go = widgets::button(ui, pal, Some(Icon::Ok), "Enregistrer l'inventaire", Kind::Component, true).clicked();
                close = widgets::button(ui, pal, None, "Annuler", Kind::Plain, true).clicked();
            });
        });
        if go {
            let changed: Vec<(u32, [u32; 4])> = inv.rows.iter().filter(|r| r.2 != r.3).map(|r| (r.0, r.2)).collect();
            let n = changed.len();
            let ok = self.apply(req, format!("Inventaire enregistré : {n} outil(s) corrigé(s)"), |db| {
                let date = today();
                for (num, counts) in &changed {
                    db.inventory(*num, *counts, &date)?;
                }
                Ok(())
            });
            if ok {
                return None;
            }
        }
        (!close).then_some(inv)
    }
}
