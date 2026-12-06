//! Atelier Outils : le magasin de l'atelier, géré par le prof ou le maker (t168 à t175).
//!
//! Ruban à six onglets, d'après la maquette du 02/12 : Accueil (liste et fiche, réception,
//! casse), Outils (fiche, étiquette), Accessoires, Magasin (stock par état, mouvements,
//! inventaire), Achats (liste d'achat, commandes) et Statistiques. Fermé en mode élève : les
//! outils d'un projet tutoré se choisissent dans l'atelier Tutorat (t165).
//!
//! Les données sont dans la base personnelle de la banque d'outils (`makercraft_tooldb`).

mod dialogs;

use eframe::egui::{self, Align2, Color32, CornerRadius, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use makercraft_tooldb::{Accessory, Move, Order, PurchaseLine, State, StockItem, Tool, ToolDb, ACCESSORY_FAMILIES};

use self::dialogs::{Casse, Dialog, Inventory};
use super::machines::equip::today;
use crate::icons::Icon;
use crate::prefs::{Mode, Prefs};
use crate::ribbon::{Group, Item, Tab, Tone};
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Ce que l'atelier demande à l'application.
pub enum Request {
    Status(String),
}

/// Onglets du ruban, dans l'ordre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Accueil,
    Outils,
    Accessoires,
    Magasin,
    Achats,
    Statistiques,
}

impl Page {
    pub const ALL: [Self; 6] = [Self::Accueil, Self::Outils, Self::Accessoires, Self::Magasin, Self::Achats, Self::Statistiques];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Accueil => "Accueil",
            Self::Outils => "Outils",
            Self::Accessoires => "Accessoires",
            Self::Magasin => "Magasin",
            Self::Achats => "Achats",
            Self::Statistiques => "Statistiques",
        }
    }
}

pub struct Outils {
    db: Option<ToolDb>,
    error: Option<String>,
    /// Outils du magasin et outils de la banque (pour la réception).
    items: Vec<StockItem>,
    tools: Vec<Tool>,
    accessories: Vec<Accessory>,
    purchase: Vec<PurchaseLine>,
    orders: Vec<Order>,
    moves: Vec<Move>,
    pub page: Page,
    sel: Option<u32>,
    filter: String,
    family: usize,
    mode: Mode,
    dialog: Option<Dialog>,
}

impl Default for Outils {
    fn default() -> Self {
        Self {
            db: None,
            error: None,
            items: Vec::new(),
            tools: Vec::new(),
            accessories: Vec::new(),
            purchase: Vec::new(),
            orders: Vec::new(),
            moves: Vec::new(),
            page: Page::Accueil,
            sel: None,
            filter: String::new(),
            family: 0,
            mode: Mode::Maker,
            dialog: None,
        }
    }
}

/// Année scolaire qui contient la date (AAAA-MM-JJ) : du 1er septembre au 31 août.
pub fn school_year(date: &str) -> (String, String) {
    let y: i32 = date.get(0..4).and_then(|s| s.parse().ok()).unwrap_or(2026);
    let m: u32 = date.get(5..7).and_then(|s| s.parse().ok()).unwrap_or(9);
    let start = if m >= 9 { y } else { y - 1 };
    (format!("{start}-09-01"), format!("{}-08-31", start + 1))
}

/// Minutes en « 6 h 40 ».
fn hours(min: f64) -> String {
    let m = min.max(0.0).round() as u64;
    format!("{} h {:02}", m / 60, m % 60)
}

/// Nombre avec virgule, sans zéros inutiles.
pub(super) fn mm(v: f64) -> String {
    let t = format!("{v:.3}");
    t.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

fn wear_color(pal: &Palette, w: f64) -> Color32 {
    if w >= 0.8 {
        pal.bad
    } else if w >= 0.6 {
        pal.warn
    } else {
        pal.ok
    }
}

/// Barre d'usure.
fn wear_bar(ui: &mut Ui, pal: &Palette, w: f64, width: f32, height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(3), pal.line2);
    let mut f = r;
    f.set_width(r.width() * w as f32);
    p.rect_filled(f, CornerRadius::same(3), wear_color(pal, w));
}

impl Outils {
    pub fn from_prefs(prefs: &Prefs) -> Self {
        let mut o = Self { mode: prefs.mode, ..Self::default() };
        match ToolDb::open(&Prefs::dir().join("outils")) {
            Ok(db) => o.db = Some(db),
            Err(e) => o.error = Some(e.to_string()),
        }
        o.reload();
        o
    }

    /// Relit le magasin après une modification.
    fn reload(&mut self) {
        let Some(db) = &self.db else { return };
        let res = (|| -> makercraft_tooldb::Result<_> {
            Ok((db.stock_items()?, db.tools()?, db.accessories()?, db.purchase_list()?, db.orders()?, db.moves(None, 40)?))
        })();
        match res {
            Ok((items, tools, acc, purchase, orders, moves)) => {
                self.items = items;
                self.tools = tools;
                self.accessories = acc;
                self.purchase = purchase;
                self.orders = orders;
                self.moves = moves;
                self.error = None;
                if self.sel.is_none_or(|n| !self.items.iter().any(|i| i.number == n)) {
                    self.sel = self.items.first().map(|i| i.number);
                }
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn selected(&self) -> Option<&StockItem> {
        self.sel.and_then(|n| self.items.iter().find(|i| i.number == n))
    }

    fn tool_of(&self, it: &StockItem) -> Option<&Tool> {
        self.tools.iter().find(|t| t.id == it.tool_id)
    }

    /// Fait une opération sur la base, relit le magasin et renvoie le message d'état.
    fn apply(&mut self, req: &mut Vec<Request>, ok: String, f: impl FnOnce(&ToolDb) -> makercraft_tooldb::Result<()>) -> bool {
        let Some(db) = &self.db else { return false };
        let res = f(db);
        self.reload();
        match res {
            Ok(()) => {
                req.push(Request::Status(ok));
                true
            }
            Err(e) => {
                req.push(Request::Status(format!("Magasin : {e}")));
                false
            }
        }
    }

    fn eleve(&self) -> bool {
        self.mode == Mode::Eleve
    }

    /// Case « Accessible aux élèves » (t169) : l'outil pourra être proposé aux élèves dans
    /// l'atelier Tutorat. Réglable par le prof ou le maker, l'atelier étant fermé aux élèves.
    fn set_pupils(&mut self, req: &mut Vec<Request>, number: u32, on: bool) {
        let Some(mut it) = self.items.iter().find(|i| i.number == number).cloned() else { return };
        it.pupils = on;
        let msg = format!("T{number} : {}", if on { "accessible aux élèves" } else { "réservé au prof" });
        self.apply(req, msg, |db| db.update_stock_item(&it));
    }

    pub fn ribbon(&self) -> Vec<Tab> {
        let on = self.db.is_some() && !self.eleve();
        let sel = on && self.sel.is_some();
        Page::ALL
            .into_iter()
            .map(|p| {
                let groups = match p {
                    Page::Accueil => vec![
                        Group {
                            label: "Réception",
                            items: vec![
                                Item::large("outils.reception", "Nouvel outil", Icon::New).tone(Tone::Component).enabled(on).tip("Assistant de réception d'un outil acheté"),
                                Item::large("outils.accessoire", "Nouvel accessoire", Icon::Stock).enabled(on),
                                Item::large("outils.import_atelier", "Importer l'atelier 3018", Icon::Open)
                                    .enabled(on)
                                    .tip("Les 11 fraises de l'atelier 3018, avec leurs numéros 1 à 11 (T du G-code)"),
                            ],
                        },
                        Group { label: "Incident", items: vec![Item::large("outils.casse", "Casse ou remplacement", Icon::Warn).tone(Tone::Danger).enabled(sel).tip("Saisie en direct par le prof")] },
                    ],
                    Page::Outils => vec![
                        Group {
                            label: "Fiche",
                            items: vec![
                                Item::large("outils.modifier", "Modifier", Icon::IdCard).enabled(sel),
                                Item::small("outils.etiquette", "Étiquette", Icon::Export).enabled(sel).tip("Étiquette imprimable (SVG 50 x 25 mm)"),
                                Item::small("outils.service", "Monter un neuf", Icon::Play).enabled(sel),
                            ],
                        },
                    ],
                    Page::Accessoires => vec![
                        Group {
                            label: "Familles",
                            items: ACCESSORY_FAMILIES.iter().enumerate().map(|(i, f)| Item::small(FAMILY_IDS[i], f, Icon::Stock).checked(self.family == i)).collect(),
                        },
                        Group { label: "Ajouter", items: vec![Item::large("outils.accessoire", "Nouvel accessoire", Icon::New).enabled(on)] },
                    ],
                    Page::Magasin => vec![Group { label: "Inventaire", items: vec![Item::large("outils.inventaire", "Lancer un inventaire", Icon::Journal).enabled(on && !self.items.is_empty())] }],
                    Page::Achats => vec![Group { label: "Liste d'achat", items: vec![Item::large("outils.commander", "Commander", Icon::Cart).tone(Tone::Component).enabled(on && !self.purchase.is_empty()).tip("Une commande par fournisseur, d'après la liste")] }],
                    Page::Statistiques => vec![Group { label: "Période", items: vec![Item::large("outils.periode", "Année scolaire", Icon::Journal).enabled(false).tip("Du 1er septembre au 31 août")] }],
                };
                Tab::new(p.label(), groups)
            })
            .collect()
    }

    pub fn tab_index(&self) -> usize {
        Page::ALL.iter().position(|p| *p == self.page).unwrap_or(0)
    }

    pub fn set_tab(&mut self, i: usize) {
        if let Some(p) = Page::ALL.get(i) {
            self.page = *p;
        }
    }

    pub fn command(&mut self, id: &str, req: &mut Vec<Request>) {
        if self.eleve() || self.db.is_none() {
            return;
        }
        match id {
            "outils.reception" => self.dialog = Some(Dialog::Wizard(Box::default())),
            "outils.accessoire" => {
                self.page = Page::Accessoires;
                let family = ACCESSORY_FAMILIES.get(self.family).copied().unwrap_or("Pinces ER11").to_owned();
                self.dialog = Some(Dialog::Accessory(Accessory { family, qty: 1, ..Accessory::default() }));
            }
            "outils.casse" => {
                if let Some(n) = self.sel {
                    self.dialog = Some(Dialog::Casse(Casse::new(n)));
                }
            }
            "outils.modifier" => {
                if let Some(it) = self.selected().cloned() {
                    self.dialog = Some(Dialog::Edit(Box::new(it)));
                }
            }
            "outils.service" => {
                if let Some(n) = self.sel {
                    self.apply(req, format!("T{n} : un neuf est monté"), |db| db.record_move(n, makercraft_tooldb::MoveKind::MiseEnService, 1, "", &today()));
                }
            }
            "outils.import_atelier" => self.import_workshop(req),
            "outils.etiquette" => self.save_label(req),
            "outils.inventaire" => self.dialog = Some(Dialog::Inventory(Inventory::new(&self.items))),
            "outils.commander" => {
                let mut by: Vec<(String, Vec<(u32, u32)>)> = Vec::new();
                for l in &self.purchase {
                    let s = if l.supplier.is_empty() { "Fournisseur à choisir".to_owned() } else { l.supplier.clone() };
                    match by.iter_mut().find(|(k, _)| *k == s) {
                        Some((_, v)) => v.push((l.number, l.qty)),
                        None => by.push((s, vec![(l.number, l.qty)])),
                    }
                }
                let n = by.len();
                self.apply(req, format!("{n} commande(s) préparée(s) d'après la liste d'achat"), |db| {
                    for (s, lines) in &by {
                        db.place_order(s, lines, &today())?;
                    }
                    Ok(())
                });
            }
            f if FAMILY_IDS.contains(&f) => {
                self.family = FAMILY_IDS.iter().position(|x| *x == f).unwrap_or(0);
                self.page = Page::Accessoires;
            }
            _ => {}
        }
    }

    /// Importe l'inventaire de l'atelier 3018 (profil de la banque) dans le magasin.
    fn import_workshop(&mut self, req: &mut Vec<Request>) {
        let mut added = 0;
        let ok = self.apply(req, String::new(), |db| {
            added = db.import_profile(WORKSHOP_PROFILE, &today())?;
            Ok(())
        });
        if ok {
            req.pop();
            req.push(Request::Status(match added {
                0 => "Atelier 3018 : ses outils sont déjà au magasin".to_owned(),
                n => format!("Atelier 3018 : {n} outil(s) ajouté(s), un exemplaire en service chacun ; prix et seuils à compléter"),
            }));
        }
    }

    /// Enregistre l'étiquette de l'outil choisi (t174) dans un fichier SVG à imprimer.
    fn save_label(&mut self, req: &mut Vec<Request>) {
        let Some(it) = self.selected().cloned() else { return };
        let (d, q) = self.tool_of(&it).map_or((0.0, None), |t| (t.diameter_mm, t.shank_mm));
        let svg = makercraft_tooldb::label_svg(&it, d, q);
        let Some(path) = rfd::FileDialog::new().add_filter("Étiquette SVG", &["svg"]).set_file_name(format!("T{}.svg", it.number)).save_file() else { return };
        let msg = match std::fs::write(&path, svg) {
            Ok(()) => format!("Étiquette de T{} enregistrée : {} (à imprimer à 100 %)", it.number, path.display()),
            Err(e) => format!("Étiquette non enregistrée : {e}"),
        };
        req.push(Request::Status(msg));
    }

    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette, prefs: &Prefs, req: &mut Vec<Request>) {
        self.mode = prefs.mode;
        if self.eleve() {
            closed(ui, pal);
            return;
        }
        if let Some(e) = &self.error {
            widgets::status_line(ui, pal, Icon::Error, pal.bad, &format!("Banque d'outils illisible : {e}"));
            return;
        }
        match self.page {
            Page::Accueil | Page::Outils => self.tools_page(ui, pal, req),
            Page::Accessoires => self.accessories_page(ui, pal, req),
            Page::Magasin => self.stock_page(ui, pal, req),
            Page::Achats => self.purchase_page(ui, pal, req),
            Page::Statistiques => self.stats_page(ui, pal),
        }
        self.dialog_ui(ui.ctx(), pal, req);
    }

    /// Liste à gauche, fiche à droite.
    fn tools_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let full = ui.available_rect_before_wrap();
        let left = egui::Rect::from_min_size(full.min, vec2(330.0_f32.min(full.width() * 0.4), full.height()));
        let right = egui::Rect::from_min_max(egui::pos2(left.right() + 14.0, full.top()), full.max);
        ui.allocate_rect(full, Sense::hover());
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(left));
        l.painter().rect_filled(left, CornerRadius::same(10), pal.panel);
        l.add_space(8.0);
        l.horizontal(|ui| {
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Rechercher un outil, une référence...").desired_width(left.width() - 24.0));
        });
        l.add_space(6.0);
        let f = self.filter.to_lowercase();
        let mut import = false;
        ScrollArea::vertical().id_salt("outils-liste").auto_shrink([false, false]).show(&mut l, |ui| {
            if self.items.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new("  Magasin vide : « Nouvel outil » pour réceptionner le premier,").color(pal.weak));
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    if ui.button("ou importer l'atelier 3018").on_hover_text("Les 11 fraises de l'atelier, numéros 1 à 11").clicked() {
                        import = true;
                    }
                });
            }
            let mut clicked = None;
            for it in &self.items {
                let text = format!("t{} {} {} {}", it.number, it.name, it.maker_ref, it.supplier).to_lowercase();
                if !f.is_empty() && !text.contains(&f) {
                    continue;
                }
                let sel = self.sel == Some(it.number);
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                let p = ui.painter();
                if sel {
                    p.rect_filled(r, CornerRadius::same(6), theme::alpha(pal.blue, 0.18));
                } else if resp.hovered() {
                    p.rect_filled(r, CornerRadius::same(6), pal.hover);
                }
                let dim = it.end_of_stock;
                let c = if dim { pal.dim } else { pal.text };
                p.text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, format!("T{}", it.number), theme::bold(13.0), pal.weak);
                // nom coupé avant la barre d'usure (il débordait sur elle et sur la ligne du dessous)
                let mut job = egui::text::LayoutJob::simple_singleline(it.name.clone(), theme::regular(13.0), c);
                job.wrap.max_width = (r.width() - 52.0 - 66.0).max(20.0);
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                p.galley(r.left_top() + vec2(52.0, 6.0), p.layout_job(job), c);
                let sub = if dim { "fin de stock".to_owned() } else { format!("{} neuf(s) / {}", it.count(State::Neuf), it.usable()) };
                p.text(r.left_top() + vec2(52.0, 23.0), Align2::LEFT_TOP, sub, theme::regular(11.5), if it.below_threshold() { pal.warn } else { pal.weak });
                let bar = egui::Rect::from_min_size(egui::pos2(r.right() - 56.0, r.center().y - 3.0), vec2(44.0, 6.0));
                p.rect_filled(bar, CornerRadius::same(3), pal.line2);
                let mut b = bar;
                b.set_width(bar.width() * it.wear() as f32);
                p.rect_filled(b, CornerRadius::same(3), wear_color(pal, it.wear()));
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("T{} {}", it.number, it.name)));
                let resp = resp.on_hover_text(&it.name);
                if resp.clicked() {
                    clicked = Some(it.number);
                }
            }
            if clicked.is_some() {
                self.sel = clicked;
            }
        });
        if import {
            self.import_workshop(req);
        }
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(right));
        ScrollArea::vertical().id_salt("outils-fiche").auto_shrink([false, false]).show(&mut r, |ui| self.fiche_ui(ui, pal, req));
    }

    fn fiche_ui(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let Some(it) = self.selected().cloned() else {
            ui.label(RichText::new("Aucun outil choisi.").color(pal.weak));
            return;
        };
        let tool = self.tool_of(&it).cloned();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("T{}", it.number)).font(theme::bold(24.0)).color(pal.orange));
            ui.label(RichText::new(&it.name).font(theme::bold(17.0)));
            if let Some(t) = &tool {
                let mut g = format!("Ø {} · {} dent(s)", mm(t.diameter_mm), t.flutes);
                if let Some(q) = t.shank_mm {
                    g.push_str(&format!(" · queue {}", mm(q)));
                }
                ui.label(RichText::new(g).color(pal.weak));
            }
        });
        let r = ui.available_rect_before_wrap();
        ui.painter().hline(r.x_range(), r.top() + 2.0, Stroke::new(2.0, pal.orange));
        ui.add_space(10.0);
        if it.end_of_stock {
            let rep = it.replaced_by.map(|n| format!(" Remplacé par T{n}.")).unwrap_or_default();
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, &format!("Fin de stock : plus réapprovisionné, numéro jamais redonné.{rep}"));
            ui.add_space(6.0);
        }
        widgets::card(ui, pal, Some("Magasin"), |ui| {
            ui.horizontal(|ui| {
                for s in State::ALL {
                    ui.vertical(|ui| {
                        ui.set_width(90.0);
                        ui.label(RichText::new(it.count(s).to_string()).font(theme::bold(22.0)));
                        ui.label(RichText::new(s.label()).size(12.0).color(pal.weak));
                    });
                }
            });
            ui.add_space(6.0);
            wear_bar(ui, pal, it.wear(), ui.available_width(), 9.0);
            ui.label(RichText::new(format!("Usure probable de l'exemplaire en service : {:.0} % ({} sur {} estimées) · {} de coupe en tout", it.wear() * 100.0, hours(it.service_min), hours(it.life_min), hours(it.total_min))).size(12.0).color(pal.weak));
            ui.add_space(6.0);
            egui::Grid::new("outils-kv").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                let rows = [
                    ("Seuil de réappro", format!("{} neuf(s) minimum{}", it.threshold, if it.below_threshold() { " · à commander" } else { "" })),
                    ("Référence", if it.maker_ref.is_empty() { "-".to_owned() } else { it.maker_ref.clone() }),
                    ("Fournisseur", if it.supplier.is_empty() { "-".to_owned() } else { it.supplier.clone() }),
                    ("Prix", format!("{} €", mm(it.price_eur))),
                    ("Pince requise", it.collet_mm.map_or("-".to_owned(), |c| format!("ER11 {} mm", mm(c)))),
                    ("Remarque", if it.note.is_empty() { "-".to_owned() } else { it.note.clone() }),
                ];
                for (k, v) in rows {
                    ui.label(RichText::new(k).color(pal.weak));
                    ui.label(v);
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            if let Some(on) = pupils_box(ui, it.pupils) {
                self.set_pupils(req, it.number, on);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if widgets::button(ui, pal, Some(Icon::IdCard), "Modifier", Kind::Plain, true).clicked() {
                    self.dialog = Some(Dialog::Edit(Box::new(it.clone())));
                }
                if widgets::button(ui, pal, Some(Icon::Warn), "Casse / remplacement", Kind::Danger, it.count(State::Service) + it.count(State::Use) + it.count(State::Neuf) > 0).clicked() {
                    self.dialog = Some(Dialog::Casse(Casse::new(it.number)));
                }
                if widgets::button(ui, pal, Some(Icon::Export), "Étiquette", Kind::Plain, true).clicked() {
                    self.save_label(req);
                }
            });
        });
        ui.add_space(10.0);
        widgets::card(ui, pal, Some("Historique"), |ui| {
            let moves: Vec<&Move> = self.moves.iter().filter(|m| m.number == it.number).collect();
            if moves.is_empty() {
                ui.label(RichText::new("Aucun mouvement récent.").color(pal.weak));
            }
            for m in moves {
                ui.label(move_line(m));
            }
        });
    }

    fn accessories_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let family = ACCESSORY_FAMILIES.get(self.family).copied().unwrap_or("");
        ui.label(RichText::new(family).font(theme::bold(20.0)).color(pal.orange));
        ui.add_space(8.0);
        let list: Vec<Accessory> = self.accessories.iter().filter(|a| a.family == family).cloned().collect();
        widgets::card(ui, pal, None, |ui| {
            if list.is_empty() {
                ui.label(RichText::new("Rien dans cette famille pour l'instant.").color(pal.weak));
            }
            egui::Grid::new("outils-acc").num_columns(4).spacing([16.0, 6.0]).show(ui, |ui| {
                for a in &list {
                    ui.label(&a.name);
                    ui.label(format!("{} en stock", a.qty));
                    ui.label(RichText::new(&a.note).color(pal.weak));
                    ui.horizontal(|ui| {
                        if widgets::button(ui, pal, None, "-1", Kind::Plain, a.qty > 0).clicked() {
                            let b = Accessory { qty: a.qty - 1, ..a.clone() };
                            self.apply(req, format!("{} : {} en stock", b.name, b.qty), |db| db.save_accessory(&b).map(|_| ()));
                        }
                        if widgets::button(ui, pal, None, "+1", Kind::Plain, true).clicked() {
                            let b = Accessory { qty: a.qty + 1, ..a.clone() };
                            self.apply(req, format!("{} : {} en stock", b.name, b.qty), |db| db.save_accessory(&b).map(|_| ()));
                        }
                        if widgets::button(ui, pal, None, "Modifier", Kind::Plain, true).clicked() {
                            self.dialog = Some(Dialog::Accessory(a.clone()));
                        }
                    });
                    ui.end_row();
                }
            });
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Bibliothèque en ligne des pièces à imprimer (makercraft.fe-be.fr) : à venir.").size(12.0).color(pal.weak));
    }

    fn stock_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let mut pupils = None;
        ScrollArea::vertical().id_salt("outils-stock").auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("Stock de l'atelier").font(theme::bold(20.0)).color(pal.orange));
            ui.add_space(8.0);
            widgets::card(ui, pal, None, |ui| {
                egui::Grid::new("outils-stock-g").num_columns(10).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
                    for h in ["T", "Outil", "Neufs", "En service", "Usés", "Rebut", "Seuil", "Coupe", "Usure"] {
                        ui.label(RichText::new(h).size(12.0).color(pal.weak));
                    }
                    ui.label(RichText::new("Élèves").size(12.0).color(pal.weak)).on_hover_text(PUPILS_TIP);
                    ui.end_row();
                    for it in self.items.iter().filter(|i| !i.end_of_stock) {
                        ui.label(format!("T{}", it.number));
                        ui.label(&it.name);
                        let n = RichText::new(it.count(State::Neuf).to_string());
                        ui.label(if it.below_threshold() { n.color(pal.warn).strong() } else { n });
                        ui.label(it.count(State::Service).to_string());
                        ui.label(it.count(State::Use).to_string());
                        ui.label(it.count(State::Rebut).to_string());
                        ui.label(it.threshold.to_string());
                        ui.label(hours(it.total_min));
                        wear_bar(ui, pal, it.wear(), 120.0, 8.0);
                        let mut on = it.pupils;
                        let r = ui.checkbox(&mut on, "").on_hover_text(PUPILS_TIP);
                        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("T{} accessible aux élèves", it.number)));
                        if r.changed() {
                            pupils = Some((it.number, on));
                        }
                        ui.end_row();
                    }
                });
            });
            ui.add_space(10.0);
            widgets::card(ui, pal, Some("Derniers mouvements"), |ui| {
                if self.moves.is_empty() {
                    ui.label(RichText::new("Aucun mouvement.").color(pal.weak));
                }
                for m in &self.moves {
                    ui.label(move_line(m));
                }
            });
        });
        if let Some((n, on)) = pupils {
            self.set_pupils(req, n, on);
        }
    }

    fn purchase_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        ScrollArea::vertical().id_salt("outils-achats").auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("Liste d'achat").font(theme::bold(20.0)).color(pal.orange));
            ui.label(RichText::new("Calculée d'après les seuils et l'usure ; les outils en fin de stock n'y sont pas.").size(12.0).color(pal.weak));
            ui.add_space(8.0);
            widgets::card(ui, pal, None, |ui| {
                if self.purchase.is_empty() {
                    ui.label(RichText::new("Rien à commander : tout est au-dessus des seuils.").color(pal.weak));
                }
                egui::Grid::new("outils-achat-g").num_columns(5).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
                    for l in &self.purchase {
                        ui.label(format!("T{} {}", l.number, l.name));
                        ui.label(format!("x {}", l.qty));
                        ui.label(RichText::new(&l.reason).color(pal.weak));
                        ui.label(if l.supplier.is_empty() { "fournisseur à choisir".to_owned() } else { l.supplier.clone() });
                        ui.label(if l.price_eur > 0.0 { format!("{} €", mm(l.price_eur * f64::from(l.qty))) } else { "prix à renseigner".to_owned() });
                        ui.end_row();
                    }
                });
            });
            ui.add_space(10.0);
            widgets::card(ui, pal, Some("Commandes"), |ui| {
                if self.orders.is_empty() {
                    ui.label(RichText::new("Aucune commande.").color(pal.weak));
                }
                let mut receive = None;
                for o in &self.orders {
                    ui.horizontal(|ui| {
                        let lines: Vec<String> = o.lines.iter().map(|(n, q)| format!("T{n} x {q}")).collect();
                        ui.label(format!("{} · {} · {}", fr_date(&o.date), o.supplier, lines.join(", ")));
                        match &o.received {
                            Some(d) => {
                                ui.label(RichText::new(format!("reçue le {}", fr_date(d))).color(pal.ok));
                            }
                            None => {
                                if widgets::button(ui, pal, Some(Icon::Ok), "Réceptionner", Kind::Component, true).clicked() {
                                    receive = Some(o.id);
                                }
                            }
                        }
                    });
                }
                if let Some(id) = receive {
                    self.apply(req, format!("Commande {id} reçue : stock mis à jour"), |db| db.receive_order(id, &today()));
                }
            });
        });
    }

    fn stats_page(&mut self, ui: &mut Ui, pal: &Palette) {
        let (from, to) = school_year(&today());
        let Some(db) = &self.db else { return };
        let breakages = db.breakages(&from, &to).unwrap_or_default();
        let spending = db.spending(&from, &to).unwrap_or(0.0);
        let total: f64 = self.items.iter().map(|i| i.total_min).sum();
        ScrollArea::vertical().id_salt("outils-stats").auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new(format!("Statistiques · année scolaire {}-{}", &from[0..4], &to[0..4])).font(theme::bold(20.0)).color(pal.orange));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let n: u32 = breakages.iter().map(|b| b.1).sum();
                for (t, v) in [("Temps de coupe (cumulé)", hours(total)), ("Casses de l'année", n.to_string()), ("Dépense en outils", format!("{} €", mm(spending)))] {
                    // carte posée dans une rangée : son contenu hérite du sens horizontal, d'où le
                    // titre et la valeur qui se chevauchaient ; on remet une colonne
                    ui.vertical(|ui| {
                        ui.set_width(232.0);
                        widgets::card(ui, pal, Some(t), |ui| {
                            ui.vertical(|ui| ui.label(RichText::new(v).font(theme::bold(22.0))));
                        });
                    });
                }
            });
            ui.add_space(10.0);
            widgets::card(ui, pal, Some("Temps de coupe par outil"), |ui| {
                let max = self.items.iter().map(|i| i.total_min).fold(0.0_f64, f64::max).max(1.0);
                let mut sorted: Vec<&StockItem> = self.items.iter().collect();
                sorted.sort_by(|a, b| b.total_min.total_cmp(&a.total_min));
                for it in sorted {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(220.0, 18.0), egui::Label::new(format!("T{} {}", it.number, it.name)).truncate());
                        let w = (ui.available_width() - 80.0).max(40.0) * (it.total_min / max) as f32;
                        let (r, _) = ui.allocate_exact_size(vec2(w.max(1.0), 14.0), Sense::hover());
                        ui.painter().rect_filled(r, CornerRadius::same(3), pal.blue);
                        ui.label(RichText::new(hours(it.total_min)).size(12.0).color(pal.weak));
                    });
                }
            });
        });
    }
}

/// Identifiants des familles d'accessoires dans le ruban.
/// Profil de la banque dont l'inventaire peut être importé (outils numérotés 1 à 11).
const WORKSHOP_PROFILE: &str = "genmitsu-3018-pro";

const FAMILY_IDS: [&str; 6] = ["outils.famille.0", "outils.famille.1", "outils.famille.2", "outils.famille.3", "outils.famille.4", "outils.famille.5"];

/// AAAA-MM-JJ en JJ/MM/AAAA.
fn fr_date(d: &str) -> String {
    match d.split('-').collect::<Vec<_>>()[..] {
        [y, m, j] => format!("{j}/{m}/{y}"),
        _ => d.to_owned(),
    }
}

fn move_line(m: &Move) -> String {
    let qty = if m.qty > 1 { format!(" ({})", m.qty) } else { String::new() };
    let note = if m.note.is_empty() { String::new() } else { format!(" - {}", m.note) };
    format!("{} · T{} : {}{qty}{note}", fr_date(&m.date), m.number, m.kind.label())
}

const PUPILS_TIP: &str = "L'outil pourra être proposé aux élèves dans l'atelier Tutorat (t169)";

/// Case « Accessible aux élèves » de la fiche ; renvoie le nouvel état quand on la coche.
fn pupils_box(ui: &mut Ui, pupils: bool) -> Option<bool> {
    let mut on = pupils;
    ui.checkbox(&mut on, "Accessible aux élèves").on_hover_text(PUPILS_TIP).changed().then_some(on)
}

/// Écran du mode élève : l'atelier est réservé au prof.
fn closed(ui: &mut Ui, pal: &Palette) {
    ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.label(RichText::new("Atelier réservé au prof").font(theme::bold(22.0)).color(pal.orange));
        ui.add_space(6.0);
        ui.label("En mode élève, l'atelier Outils n'est pas accessible.");
        ui.label(RichText::new("Les outils d'un projet tutoré sont choisis par le prof dans l'atelier Tutorat.").color(pal.weak));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn school_years() {
        assert_eq!(school_year("2026-12-05"), ("2026-09-01".to_owned(), "2027-08-31".to_owned()));
        assert_eq!(school_year("2027-03-10"), ("2026-09-01".to_owned(), "2027-08-31".to_owned()));
        assert_eq!(school_year("2027-09-01").0, "2027-09-01");
    }

    #[test]
    fn small_formats() {
        assert_eq!(hours(400.0), "6 h 40");
        assert_eq!(mm(3.175), "3,175");
        assert_eq!(mm(12.0), "12");
        assert_eq!(fr_date("2026-12-05"), "05/12/2026");
    }
}
