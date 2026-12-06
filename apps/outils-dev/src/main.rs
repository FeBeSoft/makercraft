//! Bac à sable des assistants de MakerCraft : un seul exe de développement, jamais distribué
//! (absent du zip de release). L'argument choisit l'assistant :
//!
//! ```text
//! cargo run -p outils-dev --bin bac-a-sable -- reception
//! ```
//!
//! Les données sont fausses et rangées dans un dossier temporaire (base d'outils neuve à chaque
//! lancement, avec deux fournisseurs et quelques pinces). Le fond imite l'appli avec un faux
//! émulateur de machine, pour juger le flou ; un bouton bascule le thème clair / sombre.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, RichText, Stroke, pos2, vec2};
use makercraft_assistant_reception::{Contexte, Reception};
use makercraft_assistant_ui::{Assistant, Fenetre, Issue, ModeFond, Reglages, Style};
use makercraft_assistant_outils::{Casse, FicheAccessoire, FicheOutil, Inventaire};
use makercraft_tooldb::{Accessory, StockItem, Supplier, ToolDb};

/// Assistants connus du bac à sable.
const ASSISTANTS: [&str; 5] = ["reception", "casse", "fiche", "accessoire", "inventaire"];

fn main() -> eframe::Result {
    let nom = std::env::args().nth(1).unwrap_or_else(|| ASSISTANTS[0].to_owned());
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_title(format!("Bac à sable MakerCraft - {nom}")), ..Default::default() };
    eframe::run_native("bac-a-sable", options, Box::new(move |cc| Ok(Box::new(Bac::new(&cc.egui_ctx, nom)))))
}

/// Polices de MakerCraft (Segoe UI, famille « bold » utilisée par les assistants).
fn polices(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let dossier = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("Fonts");
    let mut ajouter = |cle: &str, fichier: &str| match std::fs::read(dossier.join(fichier)) {
        Ok(o) => {
            defs.font_data.insert(cle.to_owned(), Arc::new(FontData::from_owned(o)));
            true
        }
        Err(_) => false,
    };
    let ui = ajouter("ui", "segoeui.ttf");
    let gras = ajouter("ui-gras", "seguisb.ttf");
    if ui {
        defs.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
    }
    let mut liste = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if gras {
        liste.insert(0, "ui-gras".into());
    }
    defs.families.insert(FontFamily::Name("bold".into()), liste);
    ctx.set_fonts(defs);
}

/// Dossier temporaire neuf, garni de fausses données.
fn fausses_donnees() -> Result<PathBuf, String> {
    let dossier = std::env::temp_dir().join("makercraft-bac-a-sable");
    let _ = std::fs::remove_dir_all(&dossier);
    std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
    let db = ToolDb::open(&dossier).map_err(|e| e.to_string())?;
    for (nom, site) in [("Fraises Express", "https://exemple.fr/fraises"), ("Atelier Pièces CNC", "https://exemple.fr/pieces")] {
        db.save_supplier(&Supplier { id: 0, name: nom.to_owned(), site: site.to_owned(), note: "fausse donnée".to_owned() }).map_err(|e| e.to_string())?;
    }
    for (d, q) in [(3.175, 2), (6.0, 1)] {
        let a = Accessory { family: "Pinces ER11".to_owned(), name: format!("Pince ER11 {d} mm"), qty: q, diameter_mm: Some(d), supplier: "Atelier Pièces CNC".to_owned(), price_eur: 4.9, ..Accessory::default() };
        db.save_accessory(&a).map_err(|e| e.to_string())?;
    }
    Ok(dossier)
}

/// Faux outil du magasin.
fn faux_outil(n: u32) -> StockItem {
    StockItem { number: n, name: format!("Fraise d'essai {n} (fausse donnée)"), counts: [1, 1, 0, 0], threshold: 1, life_min: 600.0, ..StockItem::default() }
}

struct Bac {
    nom: String,
    sombre: bool,
    reglages: Reglages,
    assistant: Option<(Box<dyn Assistant>, Fenetre)>,
    dossier: Result<PathBuf, String>,
    message: String,
    t0: std::time::Instant,
}

impl Bac {
    fn new(ctx: &egui::Context, nom: String) -> Self {
        polices(ctx);
        let mut b = Self { nom, sombre: true, reglages: Reglages::default(), assistant: None, dossier: fausses_donnees(), message: String::new(), t0: std::time::Instant::now() };
        b.ouvrir();
        b
    }

    fn ouvrir(&mut self) {
        let dossier = match &self.dossier {
            Ok(d) => d.clone(),
            Err(e) => {
                self.message = format!("Fausses données impossibles : {e}");
                return;
            }
        };
        let a: Box<dyn Assistant> = match self.nom.as_str() {
            "reception" => Box::new(Reception::new(Contexte {
                dossier_photos: dossier.join("photos"),
                dossier_bibliotheque: dossier.join("bibliotheque"),
                dossier_outils: dossier.clone(),
                assistants: self.reglages.clone(),
                ia: Default::default(),
                fiches: makercraft_fiches::Reglages { dossier_pdf: dossier.join("fiches"), ..Default::default() },
                logiciel: "MakerCraft (bac à sable)".to_owned(),
                aide: "https://makercraft.fe-be.fr/aide/outils-reception.html".to_owned(),
                memoire: Default::default(),
                date: "2026-12-06".to_owned(),
            })),
            "casse" => Box::new(Casse::new(3, "Fraise plate 3,175 (fausse donnée)", None)),
            "fiche" => Box::new(FicheOutil::new(faux_outil(3), vec![(1, "V 60° pointe 0,2".to_owned()), (2, "Plate 2 dents Ø1".to_owned())], None)),
            "accessoire" => Box::new(FicheAccessoire::new(
                Accessory { family: "Pinces ER11".to_owned(), name: "Pince ER11 3,175 mm".to_owned(), qty: 2, diameter_mm: Some(3.175), ..Accessory::default() },
                vec!["Fraises Express".to_owned(), "Atelier Pièces CNC".to_owned()],
                Vec::new(),
                vec![(1, Some(3.175)), (2, Some(6.0)), (3, Some(3.175))],
                None,
            )),
            "inventaire" => Box::new(Inventaire::new(&(1..=11).map(faux_outil).collect::<Vec<_>>(), None)),
            autre => {
                self.message = format!("Assistant inconnu : « {autre} ». Connus : {}", ASSISTANTS.join(", "));
                return;
            }
        };
        self.assistant = Some((a, Fenetre::new(&format!("bac-{}", self.nom))));
        self.message.clear();
    }
}

impl eframe::App for Bac {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.set_visuals(if self.sombre { egui::Visuals::dark() } else { egui::Visuals::light() });
        let st = if self.sombre { Style::SOMBRE } else { Style::CLAIR };
        egui::Panel::top("barre").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Bac à sable").strong());
                ui.separator();
                if ui.button(if self.sombre { "Thème clair" } else { "Thème sombre" }).clicked() {
                    self.sombre = !self.sombre;
                }
                egui::ComboBox::from_id_salt("fond").selected_text(self.reglages.fond.libelle()).show_ui(ui, |ui| {
                    for m in ModeFond::TOUS {
                        ui.selectable_value(&mut self.reglages.fond, m, m.libelle());
                    }
                });
                ui.checkbox(&mut self.reglages.aide, "Ampoule");
                ui.checkbox(&mut self.reglages.prix_ht, "Prix HT");
                if ui.add_enabled(self.assistant.is_none(), egui::Button::new(format!("Ouvrir « {} »", self.nom))).clicked() {
                    self.ouvrir();
                }
                if !self.message.is_empty() {
                    ui.label(RichText::new(&self.message).color(st.alerte));
                }
            });
        });
        egui::CentralPanel::default().show(ui, |ui| emulateur(ui, &st, self.t0.elapsed().as_secs_f32()));
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if let Some((a, f)) = self.assistant.as_mut() {
            match f.show(&ctx, a.as_mut(), &st, &self.reglages) {
                Issue::EnCours => {}
                Issue::Annule => {
                    self.message = "Assistant annulé.".to_owned();
                    self.assistant = None;
                }
                Issue::Termine => {
                    self.message = format!("Assistant terminé. Données dans {}", self.dossier.as_ref().map(|d| d.display().to_string()).unwrap_or_default());
                    self.assistant = None;
                }
            }
        }
    }
}

/// Faux émulateur : une table de machine avec un outil qui suit un parcours, et ses cotes.
fn emulateur(ui: &mut egui::Ui, st: &Style, t: f32) {
    let r = ui.available_rect_before_wrap();
    let p = ui.painter();
    p.rect_filled(r, 0.0, st.panneau);
    let table = egui::Rect::from_center_size(r.center(), vec2(r.width() * 0.6, r.height() * 0.7));
    p.rect_filled(table, 8.0, st.carte);
    let pas = 40.0;
    let mut x = table.left();
    while x < table.right() {
        p.vline(x, table.y_range(), Stroke::new(1.0, st.filet));
        x += pas;
    }
    let mut y = table.top();
    while y < table.bottom() {
        p.hline(table.x_range(), y, Stroke::new(1.0, st.filet));
        y += pas;
    }
    let parcours: Vec<egui::Pos2> = (0..=200).map(|i| {
        let a = i as f32 / 200.0 * std::f32::consts::TAU;
        table.center() + vec2(a.cos() * table.width() * 0.3, (2.0 * a).sin() * table.height() * 0.3)
    }).collect();
    p.add(egui::Shape::line(parcours, Stroke::new(2.0, st.accent)));
    let a = t * 0.4;
    let outil = table.center() + vec2(a.cos() * table.width() * 0.3, (2.0 * a).sin() * table.height() * 0.3);
    p.circle_filled(outil, 7.0, st.bleu);
    let cotes = format!("X {:8.3}\nY {:8.3}\nZ {:8.3}\nÉmulateur - Grbl 1.1h", a.cos() * 120.0, (2.0 * a).sin() * 80.0, -1.5);
    p.text(pos2(r.left() + 24.0, r.top() + 24.0), egui::Align2::LEFT_TOP, cotes, egui::FontId::monospace(16.0), st.texte);
    p.text(pos2(r.right() - 24.0, r.bottom() - 24.0), egui::Align2::RIGHT_BOTTOM, "Fausses données : rien n'est envoyé à une machine", egui::FontId::proportional(13.0), Color32::from_gray(140));
}
