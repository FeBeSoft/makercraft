//! Fenêtres de l'atelier Outils : assistant de réception (t172) avec préremplissage par l'IA
//! de l'utilisateur (t175), casse ou remplacement, modification d'une fiche, accessoire,
//! inventaire.

use eframe::egui::{self, Align2, DragValue, RichText, vec2};
use makercraft_tooldb::{ACCESSORY_FAMILIES, Accessory, BREAK_CAUSES, MoveKind, Reception, StockItem, Tool, ai_prompt, parse_ai_answer};

use super::{Outils, Request, mm};
use crate::ateliers::machines::equip::today;
use crate::icons::Icon;
use crate::theme::Palette;
use crate::widgets::{self, Kind};

/// Fenêtre ouverte.
pub(super) enum Dialog {
    Wizard(Box<Wizard>),
    Casse(Casse),
    Edit(Box<StockItem>),
    Accessory(Accessory),
    Inventory(Inventory),
}

/// Types d'outils (identifiants de la banque) et leur nom.
const KINDS: [(&str, &str); 8] = [
    ("flat", "Plate"),
    ("ballnose", "Boule"),
    ("bullnose", "Torique"),
    ("vbit", "V / chanfrein"),
    ("engraver", "Pointe à graver"),
    ("drill", "Foret"),
    ("form", "De forme"),
    ("counterbore", "Foret à lamer"),
];

const STEPS: [&str; 5] = ["Type d'outil", "Cotes mesurées", "Référence et achat", "Montage et stock", "Vérification"];

/// Assistant de réception d'un outil acheté.
pub(super) struct Wizard {
    step: usize,
    /// Outil déjà dans la banque (sinon une fiche perso est créée).
    from_bank: bool,
    tool_id: String,
    kind: String,
    d: f64,
    l2: f64,
    l1: f64,
    shank: f64,
    flutes: u32,
    angle: f64,
    name: String,
    maker_ref: String,
    supplier: String,
    price: f64,
    qty: u32,
    threshold: u32,
    collet: f64,
    /// Texte de la page produit, à joindre à la consigne pour l'IA.
    product: String,
    /// Réponse de l'IA collée par l'utilisateur.
    answer: String,
    ai_note: String,
}

impl Default for Wizard {
    fn default() -> Self {
        Self {
            step: 0,
            from_bank: true,
            tool_id: String::new(),
            kind: "flat".into(),
            d: 3.175,
            l2: 0.0,
            l1: 0.0,
            shank: 3.175,
            flutes: 2,
            angle: 60.0,
            name: String::new(),
            maker_ref: String::new(),
            supplier: String::new(),
            price: 0.0,
            qty: 1,
            threshold: 1,
            collet: 3.175,
            product: String::new(),
            answer: String::new(),
            ai_note: String::new(),
        }
    }
}

impl Wizard {
    /// Reprend les cotes d'un outil de la banque.
    fn take_tool(&mut self, t: &Tool) {
        self.tool_id = t.id.clone();
        self.kind = t.kind.clone();
        self.d = t.diameter_mm;
        self.flutes = t.flutes;
        self.l2 = t.flute_length_mm.unwrap_or(0.0);
        self.shank = t.shank_mm.unwrap_or(self.d);
        self.angle = t.angle_deg.unwrap_or(self.angle);
        self.collet = self.shank;
        if self.name.is_empty() {
            self.name = t.name.clone();
        }
    }

    /// Applique la réponse de l'IA : seuls les champs sûrs sont repris, le reste se mesure.
    fn apply_answer(&mut self) {
        let a = parse_ai_answer(&self.answer);
        let mut got = Vec::new();
        if let Some(k) = a.kind {
            self.kind = k;
            got.push("type");
        }
        for (v, slot, what) in [(a.diameter_mm, &mut self.d, "Ø"), (a.flute_length_mm, &mut self.l2, "longueur de coupe"), (a.total_length_mm, &mut self.l1, "longueur totale"), (a.shank_mm, &mut self.shank, "queue"), (a.angle_deg, &mut self.angle, "angle")] {
            if let Some(v) = v {
                *slot = v;
                got.push(what);
            }
        }
        if let Some(z) = a.flutes {
            self.flutes = z;
            got.push("dents");
        }
        if let Some(n) = a.name {
            self.name = n;
            got.push("nom");
        }
        self.ai_note = if got.is_empty() { "Rien de lisible dans la réponse : saisis les cotes à la main.".to_owned() } else { format!("Repris : {}. Vérifie chaque cote outil en main.", got.join(", ")) };
    }

    fn kind_label(&self) -> &'static str {
        KINDS.iter().find(|(k, _)| *k == self.kind).map_or("Autre", |(_, l)| l)
    }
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

fn mm_field(ui: &mut egui::Ui, label: &str, v: &mut f64, max: f64) {
    ui.label(label);
    ui.add(DragValue::new(v).range(0.0..=max).speed(0.05).suffix(" mm"));
    ui.end_row();
}

impl Outils {
    pub(super) fn dialog_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>) {
        let Some(d) = self.dialog.take() else { return };
        self.dialog = match d {
            Dialog::Wizard(w) => self.wizard_ui(ctx, pal, req, w).map(Dialog::Wizard),
            Dialog::Casse(c) => self.casse_ui(ctx, pal, req, c).map(Dialog::Casse),
            Dialog::Edit(e) => self.edit_ui(ctx, pal, req, e).map(Dialog::Edit),
            Dialog::Accessory(a) => self.accessory_ui(ctx, pal, req, a).map(Dialog::Accessory),
            Dialog::Inventory(i) => self.inventory_ui(ctx, pal, req, i).map(Dialog::Inventory),
        };
    }

    fn wizard_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>, mut w: Box<Wizard>) -> Option<Box<Wizard>> {
        let mut close = false;
        let mut finish = false;
        window("Assistant de réception d'un outil").show(ctx, |ui| {
            ui.label(RichText::new(format!("{}. {}", w.step + 1, STEPS[w.step])).strong().color(pal.orange));
            ui.add_space(6.0);
            match w.step {
                0 => {
                    ui.label(RichText::new("Regarde l'outil, pas seulement la page produit : à l'inventaire, des fraises boule avaient été prises pour des plates.").size(12.5).color(pal.weak));
                    ui.radio_value(&mut w.from_bank, true, "Outil déjà dans la banque");
                    ui.radio_value(&mut w.from_bank, false, "Nouvel outil (fiche personnelle)");
                    if w.from_bank {
                        let current = self.tools.iter().find(|t| t.id == w.tool_id).map_or("choisir...".to_owned(), |t| t.name.clone());
                        let mut pick = None;
                        egui::ComboBox::from_id_salt("recep-banque").width(420.0).selected_text(current).show_ui(ui, |ui| {
                            for t in &self.tools {
                                if ui.selectable_label(t.id == w.tool_id, &t.name).clicked() {
                                    pick = Some(t.clone());
                                }
                            }
                        });
                        if let Some(t) = pick {
                            w.take_tool(&t);
                        }
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (k, l) in KINDS {
                                ui.selectable_value(&mut w.kind, k.to_owned(), l);
                            }
                        });
                    }
                }
                1 => {
                    ui.label(RichText::new("Mesure au pied à coulisse, outil en main.").size(12.5).color(pal.weak));
                    egui::Grid::new("recep-cotes").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                        mm_field(ui, "Ø de coupe (d1)", &mut w.d, 40.0);
                        mm_field(ui, "Longueur de coupe (l2)", &mut w.l2, 100.0);
                        mm_field(ui, "Longueur totale (l1)", &mut w.l1, 200.0);
                        mm_field(ui, "Ø de queue (d2)", &mut w.shank, 20.0);
                        ui.label("Nombre de dents");
                        ui.add(DragValue::new(&mut w.flutes).range(1..=8));
                        ui.end_row();
                        if w.kind == "vbit" || w.kind == "engraver" {
                            ui.label("Angle");
                            ui.add(DragValue::new(&mut w.angle).range(1.0..=179.0).suffix(" °"));
                            ui.end_row();
                        }
                    });
                }
                2 => {
                    egui::Grid::new("recep-achat").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                        ui.label("Référence fabricant");
                        ui.text_edit_singleline(&mut w.maker_ref);
                        ui.end_row();
                        ui.label("Fournisseur");
                        ui.text_edit_singleline(&mut w.supplier);
                        ui.end_row();
                        ui.label("Prix unitaire");
                        ui.add(DragValue::new(&mut w.price).range(0.0..=1000.0).speed(0.1).suffix(" €"));
                        ui.end_row();
                        ui.label("Quantité reçue");
                        ui.add(DragValue::new(&mut w.qty).range(1..=100));
                        ui.end_row();
                    });
                    ui.add_space(8.0);
                    ui.collapsing("Préremplir avec ton IA (copier la consigne, coller la réponse)", |ui| {
                        ui.label(RichText::new("Colle ici le texte de la page produit (facultatif), copie la consigne, donne-la à ton IA, puis colle sa réponse dessous. MakerCraft n'envoie rien lui-même.").size(12.0).color(pal.weak));
                        ui.add(egui::TextEdit::multiline(&mut w.product).hint_text("Texte de la page produit").desired_rows(3).desired_width(f32::INFINITY));
                        if widgets::button(ui, pal, Some(Icon::Copy), "Copier la consigne", Kind::Plain, true).clicked() {
                            ui.ctx().copy_text(ai_prompt(&w.maker_ref, &w.product));
                            w.ai_note = "Consigne copiée : colle-la dans ton IA.".to_owned();
                        }
                        ui.add(egui::TextEdit::multiline(&mut w.answer).hint_text("Réponse de l'IA").desired_rows(5).desired_width(f32::INFINITY));
                        if widgets::button(ui, pal, Some(Icon::Ok), "Appliquer la réponse", Kind::Primary, !w.answer.trim().is_empty()).clicked() {
                            w.apply_answer();
                        }
                        if !w.ai_note.is_empty() {
                            ui.label(RichText::new(&w.ai_note).size(12.0).color(pal.weak));
                        }
                    });
                }
                3 => {
                    egui::Grid::new("recep-montage").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                        ui.label("Nom de la fiche");
                        ui.text_edit_singleline(&mut w.name);
                        ui.end_row();
                        ui.label("Pince ER11 requise");
                        egui::ComboBox::from_id_salt("recep-pince").selected_text(format!("{} mm", mm(w.collet))).show_ui(ui, |ui| {
                            for c in [3.175, 4.0, 5.0, 6.0] {
                                ui.selectable_value(&mut w.collet, c, format!("{} mm", mm(c)));
                            }
                        });
                        ui.end_row();
                        ui.label("Seuil de réappro");
                        ui.add(DragValue::new(&mut w.threshold).range(0..=50).suffix(" neuf(s)"));
                        ui.end_row();
                    });
                }
                _ => {
                    let number = self.db.as_ref().and_then(|db| {
                        let id = if w.from_bank { w.tool_id.clone() } else { String::new() };
                        db.number_for(&id, &w.maker_ref).ok().flatten().map(|n| (n, true)).or_else(|| db.next_number().ok().map(|n| (n, false)))
                    });
                    let lines = [
                        format!("{} : {}", w.kind_label(), if w.name.is_empty() { "(sans nom)" } else { w.name.as_str() }),
                        format!("Ø {} · coupe {} · totale {} · queue {} · {} dent(s)", mm(w.d), mm(w.l2), mm(w.l1), mm(w.shank), w.flutes),
                        format!("Réf. {} · {} · {} € · {} reçu(s)", if w.maker_ref.is_empty() { "-" } else { w.maker_ref.as_str() }, if w.supplier.is_empty() { "-" } else { w.supplier.as_str() }, mm(w.price), w.qty),
                        format!("Pince ER11 {} mm · seuil {}", mm(w.collet), w.threshold),
                    ];
                    for l in lines {
                        ui.label(l);
                    }
                    ui.add_space(6.0);
                    let t = match number {
                        Some((n, true)) => format!("Même référence déjà au magasin : réappro de T{n}."),
                        Some((n, false)) => format!("Nouvel outil : il prendra le numéro T{n} (T du G-code et étiquette)."),
                        None => "Banque d'outils indisponible.".to_owned(),
                    };
                    ui.label(RichText::new(t).strong());
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Étape {} sur {}", w.step + 1, STEPS.len())).size(12.0).color(pal.weak));
                let ok = match w.step {
                    0 => !w.from_bank || !w.tool_id.is_empty(),
                    1 => w.d > 0.0,
                    3 => !w.name.trim().is_empty(),
                    _ => true,
                };
                if w.step + 1 < STEPS.len() {
                    if widgets::button(ui, pal, None, "Suivant", Kind::Component, ok).clicked() {
                        w.step += 1;
                    }
                } else if widgets::button(ui, pal, Some(Icon::Ok), "Créer la fiche", Kind::Component, ok).clicked() {
                    finish = true;
                }
                let back = if w.step == 0 { "Annuler" } else { "Précédent" };
                if widgets::button(ui, pal, None, back, Kind::Plain, true).clicked() {
                    if w.step == 0 {
                        close = true;
                    } else {
                        w.step -= 1;
                    }
                }
            });
        });
        if finish {
            let w2 = &*w;
            let mut tool_id = w2.tool_id.clone();
            let mut number = 0;
            let ok = self.apply(req, String::new(), |db| {
                if !w2.from_bank {
                    tool_id = format!("perso-{}-{}-{}", w2.kind, mm(w2.d), db.next_number()?);
                    let t = Tool {
                        id: tool_id.clone(),
                        name: w2.name.trim().to_owned(),
                        kind: w2.kind.clone(),
                        diameter_mm: w2.d,
                        flutes: w2.flutes,
                        angle_deg: (w2.kind == "vbit" || w2.kind == "engraver").then_some(w2.angle),
                        tip_diameter_mm: None,
                        flute_length_mm: (w2.l2 > 0.0).then_some(w2.l2),
                        shank_mm: (w2.shank > 0.0).then_some(w2.shank),
                    };
                    db.save_user_tool(&t)?;
                }
                let r = Reception {
                    tool_id: tool_id.clone(),
                    name: w2.name.trim().to_owned(),
                    maker_ref: w2.maker_ref.trim().to_owned(),
                    supplier: w2.supplier.trim().to_owned(),
                    price_eur: w2.price,
                    qty: w2.qty,
                    threshold: w2.threshold,
                    collet_mm: Some(w2.collet),
                };
                number = db.receive(&r, &today())?;
                if w2.l1 > 0.0 {
                    let mut it = db.stock_item(number)?;
                    if it.note.is_empty() {
                        it.note = format!("longueur totale {} mm", mm(w2.l1));
                        db.update_stock_item(&it)?;
                    }
                }
                Ok(())
            });
            if ok {
                self.sel = Some(number);
                self.page = super::Page::Accueil;
                req.push(Request::Status(format!("T{number} réceptionné : {} x {}. L'étiquette s'imprime depuis la fiche.", w.qty, w.name.trim())));
                return None;
            }
            return Some(w);
        }
        (!close).then_some(w)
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
