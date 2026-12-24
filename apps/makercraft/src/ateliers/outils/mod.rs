//! Atelier Outils : le magasin de l'atelier, géré par le prof ou le maker (t168 à t175).
//!
//! Ruban à six onglets, d'après la maquette du 02/12 : Accueil (liste et fiche, réception,
//! casse), Outils (fiche, étiquette), Accessoires, Magasin (stock par état, mouvements,
//! inventaire), Achats (liste d'achat, commandes) et Statistiques. Fermé en mode élève : les
//! outils d'un projet tutoré se choisissent dans l'atelier Tutorat (t165).
//!
//! Les données sont dans la base personnelle de la banque d'outils (`makercraft_tooldb`).

mod accessoires;
mod documents;
mod dialogs;
mod fiche;
mod images;
mod reception;
mod stats;

use eframe::egui::{self, Align2, Color32, CornerRadius, RichText, ScrollArea, Sense, Ui, vec2};
use makercraft_langue::{n, t, tc, tf};
use makercraft_tooldb::{Accessory, AccessoryLine, Move, Order, PurchaseLine, State, StockItem, Supplier, Tool, ToolDb, ACCESSORY_FAMILIES};

use self::dialogs::Dialog;
use self::stats::{Period, StatsView};
use super::machines::equip::today;
use crate::icons::Icon;
use crate::prefs::{Mode, Prefs};
use crate::ribbon::{Group, Item, Tab, Tone};
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Ce que l'atelier demande à l'application.
pub enum Request {
    Status(String),
    /// Valeurs à retenir pour la prochaine réception d'outil (préférences).
    Memoire(makercraft_assistant_reception::Memoire),
    /// Coche « Affichage compact » de la fiche outil (préférences).
    FicheCompacte(bool),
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
            Self::Accueil => t!("Accueil"),
            Self::Outils => t!("Outils"),
            Self::Accessoires => t!("Accessoires"),
            Self::Magasin => t!("Magasin"),
            Self::Achats => t!("Achats"),
            Self::Statistiques => t!("Statistiques"),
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
    stats: StatsView,
    /// Page à ouvrir dans le navigateur (bilan enregistré).
    open_url: Option<String>,
    /// Assistant de réception demandé par le ruban (ouvert à l'affichage suivant).
    reception_wanted: bool,
    /// Assistant de réception ouvert, dans la fenêtre standard des assistants.
    reception: Option<Box<(makercraft_assistant_reception::Reception, makercraft_assistant_ui::Fenetre)>>,
    /// Photos et images des accessoires, en cache.
    images: images::Images,
    /// Onglet de la fiche outil A (Généralités, Paramètres d'usinage, Historique).
    fiche_tab: usize,
    /// Classe de machine des paramètres d'usinage, et leur calcul pour l'outil affiché.
    fiche_machine: String,
    params: Option<fiche::Params>,
    /// Accessoire choisi, accessoires à acheter, fournisseurs de la base.
    acc_sel: Option<i64>,
    /// Détail de l'accessoire : mise en plan au lieu de la vue 3D.
    acc_plan: bool,
    acc_purchase: Vec<AccessoryLine>,
    suppliers: Vec<Supplier>,
    /// Outils de l'atelier 3018 pas encore au magasin : « Importer l'atelier » ne se montre que
    /// s'il en reste.
    import_restant: u32,
    /// Part du volet Stock (en hauteur) dans la page Stock de l'atelier (le reste : derniers
    /// mouvements).
    stock_split: f32,
    /// Document PDF demandé, puis son aperçu.
    doc_voulu: Option<documents::Voulu>,
    apercu: Option<makercraft_assistant_reception::apercu::Apercu>,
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
            stats: StatsView::default(),
            open_url: None,
            reception_wanted: false,
            reception: None,
            images: images::Images::default(),
            fiche_tab: 0,
            fiche_machine: String::new(),
            params: None,
            acc_sel: None,
            acc_plan: false,
            acc_purchase: Vec::new(),
            suppliers: Vec::new(),
            import_restant: 0,
            stock_split: 0.75,
            doc_voulu: None,
            apercu: None,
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
    makercraft_langue::decimale(t.trim_end_matches('0').trim_end_matches('.'))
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
            Ok((db.stock_items()?, db.tools()?, db.accessories()?, db.purchase_list()?, db.orders()?, db.moves(None, 40)?, db.accessory_purchase_list()?, db.suppliers()?))
        })();
        self.params = None;
        match res {
            Ok((items, tools, acc, purchase, orders, moves, acc_purchase, suppliers)) => {
                self.acc_purchase = acc_purchase;
                self.suppliers = suppliers;
                self.items = items;
                self.tools = tools;
                self.accessories = acc;
                self.purchase = purchase;
                self.orders = orders;
                self.moves = moves;
                self.import_restant = db.profile_missing(WORKSHOP_PROFILE).unwrap_or(0);
                self.stats.machines = db.cut_machines().unwrap_or_default();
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
                req.push(Request::Status(tf!("Magasin : {e}")));
                false
            }
        }
    }

    /// Opération sur la base, puis relecture du magasin ; l'erreur revient en texte, pour le
    /// pied de l'assistant ouvert.
    fn essayer(&mut self, f: impl FnOnce(&ToolDb) -> makercraft_tooldb::Result<()>) -> Result<(), String> {
        let Some(db) = &self.db else { return Err(t!("banque d'outils fermée").to_owned()) };
        let res = f(db);
        self.reload();
        res.map_err(|e| tf!("Non enregistré : {e}"))
    }

    fn eleve(&self) -> bool {
        self.mode == Mode::Eleve
    }

    /// Case « Accessible aux élèves » (t169) : l'outil pourra être proposé aux élèves dans
    /// l'atelier Tutorat. Réglable par le prof ou le maker, l'atelier étant fermé aux élèves.
    fn set_pupils(&mut self, req: &mut Vec<Request>, number: u32, on: bool) {
        let Some(mut it) = self.items.iter().find(|i| i.number == number).cloned() else { return };
        it.pupils = on;
        let msg = format!("T{number} : {}", if on { t!("accessible aux élèves") } else { t!("réservé au prof") });
        self.apply(req, msg, |db| db.update_stock_item(&it));
    }

    pub fn ribbon(&self) -> Vec<Tab> {
        let on = self.db.is_some() && !self.eleve();
        let sel = on && self.sel.is_some();
        let acc = on && self.acc_sel.is_some();
        Page::ALL
            .into_iter()
            .map(|p| {
                let groups = match p {
                    Page::Accueil => vec![
                        Group {
                            label: t!("Réception"),
                            items: {
                                let mut v = vec![
                                    Item::large("outils.reception", t!("Nouvel outil"), Icon::New).tone(Tone::Component).enabled(on).tip(t!("Assistant de réception d'un outil acheté")),
                                    Item::large("outils.accessoire", t!("Nouvel accessoire"), Icon::Stock).tone(Tone::Component).enabled(on),
                                    Item::large("outils.import_biblio", t!("Importer une bibliothèque"), Icon::Open)
                                        .enabled(on)
                                        .tip(t!("Outils d'une bibliothèque Fusion (.tools, .json) ou Vectric (.vtdb), avec leurs groupes et leurs valeurs de coupe")),
                                ];
                                if self.import_restant > 0 {
                                    v.push(
                                        Item::large("outils.import_atelier", t!("Importer l'atelier 3018"), Icon::Open)
                                            .enabled(on)
                                            .tip(t!("Les 11 fraises de l'atelier 3018, avec leurs numéros 1 à 11 (T du G-code)")),
                                    );
                                }
                                v
                            },
                        },
                        Group { label: t!("Incident"), items: vec![Item::large("outils.casse", t!("Casse ou remplacement"), Icon::Warn).tone(Tone::Danger).enabled(sel).tip(t!("Saisie en direct par le prof"))] },
                    ],
                    Page::Outils => vec![
                        Group {
                            label: t!("Fiche"),
                            items: vec![
                                Item::large("outils.modifier", t!("Modifier"), Icon::IdCard).enabled(sel),
                                Item::small("outils.fiche_pdf", t!("Fiche PDF"), Icon::Export).enabled(sel).tip(t!("Aperçu de la fiche, à imprimer ou enregistrer")),
                                Item::small("outils.etiquette", t!("Étiquette"), Icon::Export).enabled(sel).tip(t!("Étiquette de 50 x 25 mm, à imprimer ou enregistrer en PDF")),
                                Item::small("outils.service", t!("Monter un neuf"), Icon::Play).enabled(sel),
                            ],
                        },
                    ],
                    Page::Accessoires => vec![
                        Group {
                            label: t!("Familles"),
                            items: ACCESSORY_FAMILIES.iter().enumerate().map(|(i, f)| Item::small(FAMILY_IDS[i], t!(f), Icon::Stock).checked(self.family == i)).collect(),
                        },
                        Group {
                            label: t!("Accessoire"),
                            items: vec![
                                Item::large("outils.accessoire", t!("Nouvel accessoire"), Icon::New).tone(Tone::Component).enabled(on),
                                Item::large("outils.acc.modifier", t!("Modifier"), Icon::IdCard).enabled(acc),
                                Item::large("outils.acc.pdf", t!("Fiche PDF"), Icon::Export).enabled(acc).tip(t!("Aperçu de la fiche, à imprimer ou enregistrer")),
                            ],
                        },
                        Group {
                            label: t!("Stock"),
                            items: vec![
                                Item::small("outils.acc.plus", t!("Entrée (+1)"), Icon::New).enabled(acc),
                                Item::small("outils.acc.moins", t!("Sortie (-1)"), Icon::Warn).enabled(acc && self.acc_choisi().is_some_and(|a| a.qty > 0)),
                                Item::small("outils.acc.achat", t!("À la liste d'achat"), Icon::Cart).enabled(acc).tip(t!("Ajoute un exemplaire à la liste d'achat")),
                            ],
                        },
                    ],
                    Page::Magasin => vec![Group { label: t!("Inventaire"), items: vec![Item::large("outils.inventaire", t!("Lancer un inventaire"), Icon::Journal).enabled(on && !self.items.is_empty())] }],
                    Page::Achats => vec![Group { label: t!("Liste d'achat"), items: vec![Item::large("outils.commander", t!("Commander"), Icon::Cart).tone(Tone::Component).enabled(on && !self.purchase.is_empty()).tip(t!("Une commande par fournisseur, d'après la liste"))] }],
                    Page::Statistiques => self.stats_ribbon(on),
                };
                // boutons en relief dans tout le ruban de l'atelier (demande de Manu, 06/12)
                let groups = groups.into_iter().map(|g| Group { items: g.items.into_iter().map(|it| if it.field.is_some() { it } else { it.raised() }).collect(), ..g }).collect();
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
            "outils.reception" => self.reception_wanted = true,
            "outils.accessoire" => {
                self.page = Page::Accessoires;
                let family = ACCESSORY_FAMILIES.get(self.family).copied().unwrap_or("Pinces ER11").to_owned();
                self.ouvrir_accessoire(Accessory { family, qty: 1, ..Accessory::default() });
            }
            "outils.casse" => {
                if let Some(n) = self.sel {
                    self.ouvrir_casse(n);
                }
            }
            "outils.modifier" => {
                if let Some(it) = self.selected().cloned() {
                    self.ouvrir_fiche(it);
                }
            }
            "outils.service" => {
                if let Some(n) = self.sel {
                    self.apply(req, tf!("T{n} : un neuf est monté"), |db| db.record_move(n, makercraft_tooldb::MoveKind::MiseEnService, 1, "", &today()));
                }
            }
            "outils.import_atelier" => self.import_workshop(req),
            "outils.import_biblio" => self.ouvrir_import(req),
            "outils.bilan" => self.export_report(req),
            p if PERIOD_IDS.contains(&p) => {
                let i = PERIOD_IDS.iter().position(|x| *x == p).unwrap_or(0);
                self.stats.set_period(Period::ALL[i]);
                self.page = Page::Statistiques;
            }
            "outils.fiche_pdf" => self.doc_voulu = self.sel.map(documents::Voulu::Fiche),
            "outils.etiquette" => self.doc_voulu = self.sel.map(documents::Voulu::Etiquette),
            "outils.acc.pdf" => self.doc_voulu = self.acc_choisi().map(|a| documents::Voulu::Accessoire(a.id)),
            "outils.acc.modifier" => {
                if let Some(a) = self.acc_choisi() {
                    self.ouvrir_accessoire(a);
                }
            }
            "outils.acc.plus" | "outils.acc.moins" => {
                if let Some(a) = self.acc_choisi() {
                    let qty = if id == "outils.acc.plus" { a.qty + 1 } else { a.qty.saturating_sub(1) };
                    let b = Accessory { qty, ..a };
                    self.apply(req, tf!("{} : {} en stock", b.name, b.qty), |db| db.save_accessory(&b).map(|_| ()));
                }
            }
            "outils.acc.achat" => {
                if let Some(a) = self.acc_choisi() {
                    self.apply(req, tf!("{} ajouté à la liste d'achat", a.name), |db| db.want_accessory(a.id, 1));
                }
            }
            "outils.inventaire" => self.ouvrir_inventaire(),
            "outils.commander" => {
                let mut by: Vec<(String, Vec<(u32, u32)>)> = Vec::new();
                for l in &self.purchase {
                    let s = if l.supplier.is_empty() { t!("Fournisseur à choisir").to_owned() } else { l.supplier.clone() };
                    match by.iter_mut().find(|(k, _)| *k == s) {
                        Some((_, v)) => v.push((l.number, l.qty)),
                        None => by.push((s, vec![(l.number, l.qty)])),
                    }
                }
                let n = by.len();
                self.apply(req, tf!("{n} commande(s) préparée(s) d'après la liste d'achat"), |db| {
                    for (s, lines) in &by {
                        db.place_order(s, lines, &today())?;
                    }
                    Ok(())
                });
            }
            f if FAMILY_IDS.contains(&f) => {
                self.family = FAMILY_IDS.iter().position(|x| *x == f).unwrap_or(0);
                self.acc_sel = None;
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
                0 => t!("Atelier 3018 : ses outils sont déjà au magasin").to_owned(),
                n => tf!("Atelier 3018 : {n} outil(s) ajouté(s), un exemplaire en service chacun ; prix et seuils à compléter"),
            }));
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette, prefs: &Prefs, req: &mut Vec<Request>) {
        self.mode = prefs.mode;
        if self.eleve() {
            closed(ui, pal);
            return;
        }
        if let Some(e) = &self.error {
            widgets::status_line(ui, pal, Icon::Error, pal.bad, &tf!("Banque d'outils illisible : {e}"));
            return;
        }
        widgets::titre_page(ui, pal, Icon::Library, self.page.label(), &format!("outils.{}", self.page.label().to_lowercase()), |_| {});
        match self.page {
            Page::Accueil | Page::Outils => self.tools_page(ui, pal, req, prefs.fiche_compacte),
            Page::Accessoires => self.accessories_page(ui, pal, req),
            Page::Magasin => self.stock_page(ui, pal, req),
            Page::Achats => self.purchase_page(ui, pal, req),
            Page::Statistiques => self.stats_page(ui, pal, req),
        }
        self.dialog_ui(ui.ctx(), pal, &prefs.assistants, req);
        self.reception_ui(ui.ctx(), pal, prefs, req);
        self.documents_ui(ui.ctx(), pal, prefs, req);
        if let Some(u) = self.open_url.take() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(u));
        }
    }

    /// Liste à gauche, fiche à droite.
    fn tools_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>, compacte: bool) {
        let full = ui.available_rect_before_wrap();
        let left = egui::Rect::from_min_size(full.min, vec2(330.0_f32.min(full.width() * 0.4), full.height()));
        let right = egui::Rect::from_min_max(egui::pos2(left.right() + 14.0, full.top()), full.max);
        ui.allocate_rect(full, Sense::hover());
        // coche « Affichage compact » en bas à gauche, sous la liste
        let coche = egui::Rect::from_min_max(egui::pos2(left.left(), left.bottom() - 30.0), left.max);
        let left = egui::Rect::from_min_max(left.min, egui::pos2(left.right(), coche.top() - 6.0));
        let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(coche.shrink2(vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let mut c = compacte;
        if cu.checkbox(&mut c, t!("Affichage compact")).on_hover_text(t!("Fiche outil réduite : vignette, case Élèves dans le titre")).changed() {
            req.push(Request::FicheCompacte(c));
        }
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(left));
        l.painter().rect_filled(left, CornerRadius::same(10), pal.panel);
        l.add_space(8.0);
        l.horizontal(|ui| {
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(t!("Rechercher un outil, une référence...")).desired_width(left.width() - 24.0));
        });
        l.add_space(6.0);
        let f = self.filter.to_lowercase();
        let mut import = false;
        ScrollArea::vertical().id_salt("outils-liste").auto_shrink([false, false]).show(&mut l, |ui| {
            if self.items.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new(t!("  Magasin vide : « Nouvel outil » pour réceptionner le premier,")).color(pal.weak));
                if self.import_restant > 0 {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        if ui.button(t!("ou importer l'atelier 3018")).on_hover_text(t!("Les 11 fraises de l'atelier, numéros 1 à 11")).clicked() {
                            import = true;
                        }
                    });
                }
            }
            let mut clicked = None;
            for it in &self.items {
                let text = format!("t{} {} {} {} {}", it.number, it.name, makercraft_langue::banque(&it.name), it.maker_ref, it.supplier).to_lowercase();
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
                let mut job = egui::text::LayoutJob::simple_singleline(makercraft_langue::banque(&it.name).to_owned(), theme::regular(13.0), c);
                job.wrap.max_width = (r.width() - 52.0 - 66.0).max(20.0);
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                p.galley(r.left_top() + vec2(52.0, 6.0), p.layout_job(job), c);
                let sub = if dim { t!("fin de stock").to_owned() } else { tf!("{} neuf(s) / {}", it.count(State::Neuf), it.usable()) };
                p.text(r.left_top() + vec2(52.0, 23.0), Align2::LEFT_TOP, sub, theme::regular(11.5), if it.below_threshold() { pal.warn } else { pal.weak });
                let bar = egui::Rect::from_min_size(egui::pos2(r.right() - 56.0, r.center().y - 3.0), vec2(44.0, 6.0));
                p.rect_filled(bar, CornerRadius::same(3), pal.line2);
                let mut b = bar;
                b.set_width(bar.width() * it.wear() as f32);
                p.rect_filled(b, CornerRadius::same(3), wear_color(pal, it.wear()));
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("T{} {}", it.number, makercraft_langue::banque(&it.name))));
                let resp = resp.on_hover_text(makercraft_langue::banque(&it.name));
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
        // la fiche gère elle-même ses parties fixes et sa zone qui défile
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(right));
        self.fiche_ui(&mut r, pal, req, compacte);
    }

    /// Stock de l'atelier : le stock en haut (trois quarts de la hauteur), les derniers
    /// mouvements dessous, séparation réglable ; chaque volet remplit sa part et défile seul.
    fn stock_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        ui.label(RichText::new(t!("Stock de l'atelier")).font(theme::bold(20.0)).color(pal.orange));
        ui.add_space(8.0);
        let zone = ui.available_rect_before_wrap();
        ui.allocate_rect(zone, Sense::hover());
        let (gauche, droite) = widgets::vsplit(ui, pal, zone, &mut self.stock_split, "outils-stock");
        let mut pupils = None;
        widgets::panel(ui, pal, gauche, Some(t!("Stock")), "outils-stock", |ui| {
            egui::Grid::new("outils-stock-g").num_columns(10).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
                for h in ["T", t!("Outil"), t!("Neufs"), t!("En service"), t!("Usés"), t!("Rebut"), t!("Seuil"), tc!("durée", "Coupe"), t!("Usure")] {
                    ui.label(RichText::new(h).size(12.0).color(pal.weak));
                }
                ui.label(RichText::new(t!("Élèves")).size(12.0).color(pal.weak)).on_hover_text(t!(PUPILS_TIP));
                ui.end_row();
                for it in self.items.iter().filter(|i| !i.end_of_stock) {
                    ui.label(format!("T{}", it.number));
                    ui.label(makercraft_langue::banque(&it.name));
                    let n = RichText::new(it.count(State::Neuf).to_string());
                    ui.label(if it.below_threshold() { n.color(pal.warn).strong() } else { n });
                    ui.label(it.count(State::Service).to_string());
                    ui.label(it.count(State::Use).to_string());
                    ui.label(it.count(State::Rebut).to_string());
                    ui.label(it.threshold.to_string());
                    ui.label(hours(it.total_min));
                    wear_bar(ui, pal, it.wear(), 120.0, 8.0);
                    let mut on = it.pupils;
                    let r = ui.checkbox(&mut on, "").on_hover_text(t!(PUPILS_TIP));
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, tf!("T{} accessible aux élèves", it.number)));
                    if r.changed() {
                        pupils = Some((it.number, on));
                    }
                    ui.end_row();
                }
            });
        });
        widgets::panel(ui, pal, droite, Some(t!("Derniers mouvements")), "outils-mouvements", |ui| {
            if self.moves.is_empty() {
                ui.label(RichText::new(t!("Aucun mouvement.")).color(pal.weak));
            }
            for m in &self.moves {
                ui.label(move_line(m));
            }
        });
        if let Some((n, on)) = pupils {
            self.set_pupils(req, n, on);
        }
    }

    fn purchase_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        ScrollArea::vertical().id_salt("outils-achats").auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new(t!("Liste d'achat")).font(theme::bold(20.0)).color(pal.orange));
            ui.label(RichText::new(t!("Calculée d'après les seuils et l'usure ; les outils en fin de stock n'y sont pas.")).size(12.0).color(pal.weak));
            ui.add_space(8.0);
            widgets::card(ui, pal, None, |ui| {
                if self.purchase.is_empty() {
                    ui.label(RichText::new(t!("Rien à commander : tout est au-dessus des seuils.")).color(pal.weak));
                }
                egui::Grid::new("outils-achat-g").num_columns(5).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
                    for l in &self.purchase {
                        ui.label(format!("T{} {}", l.number, makercraft_langue::banque(&l.name)));
                        ui.label(format!("x {}", l.qty));
                        ui.label(RichText::new(&l.reason).color(pal.weak));
                        ui.label(if l.supplier.is_empty() { t!("fournisseur à choisir").to_owned() } else { l.supplier.clone() });
                        ui.label(if l.price_eur > 0.0 { makercraft_langue::monnaie::prix_court(l.price_eur * f64::from(l.qty)) } else { t!("prix à renseigner").to_owned() });
                        ui.end_row();
                    }
                });
            });
            ui.add_space(10.0);
            widgets::card(ui, pal, Some(t!("Accessoires")), |ui| {
                if self.acc_purchase.is_empty() {
                    ui.label(RichText::new(t!("Aucun accessoire à acheter.")).color(pal.weak));
                }
                self.lignes_achat_acc(ui, pal, req);
            });
            ui.add_space(10.0);
            widgets::card(ui, pal, Some(tc!("achats", "Commandes")), |ui| {
                if self.orders.is_empty() {
                    ui.label(RichText::new(t!("Aucune commande.")).color(pal.weak));
                }
                let mut receive = None;
                for o in &self.orders {
                    ui.horizontal(|ui| {
                        let lines: Vec<String> = o.lines.iter().map(|(n, q)| format!("T{n} x {q}")).collect();
                        ui.label(format!("{} · {} · {}", fr_date(&o.date), o.supplier, lines.join(", ")));
                        match &o.received {
                            Some(d) => {
                                ui.label(RichText::new(tf!("reçue le {}", fr_date(d))).color(pal.ok));
                            }
                            None => {
                                if widgets::button(ui, pal, Some(Icon::Ok), t!("Réceptionner"), Kind::Component, true).clicked() {
                                    receive = Some(o.id);
                                }
                            }
                        }
                    });
                }
                if let Some(id) = receive {
                    self.apply(req, tf!("Commande {id} reçue : stock mis à jour"), |db| db.receive_order(id, &today()));
                }
            });
        });
    }
}

/// Identifiants des familles d'accessoires dans le ruban.
/// Profil de la banque dont l'inventaire peut être importé (outils numérotés 1 à 11).
const WORKSHOP_PROFILE: &str = "genmitsu-3018-pro";

const PERIOD_IDS: [&str; 5] = ["outils.periode.0", "outils.periode.1", "outils.periode.2", "outils.periode.3", "outils.periode.4"];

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

const PUPILS_TIP: &str = n!("L'outil pourra être proposé aux élèves dans l'atelier Tutorat (t169)");

/// Écran du mode élève : l'atelier est réservé au prof.
fn closed(ui: &mut Ui, pal: &Palette) {
    ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.label(RichText::new(t!("Atelier réservé au prof")).font(theme::bold(22.0)).color(pal.orange));
        ui.add_space(6.0);
        ui.label(t!("En mode élève, l'atelier Outils n'est pas accessible."));
        ui.label(RichText::new(t!("Les outils d'un projet tutoré sont choisis par le prof dans l'atelier Tutorat.")).color(pal.weak));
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
