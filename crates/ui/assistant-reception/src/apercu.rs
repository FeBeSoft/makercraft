//! Aperçu plein écran d'un document PDF (fiche outil, étiquette, fiche accessoire) avec
//! Enregistrer, Imprimer et Fermer. Sert à l'assistant de réception et à l'atelier Outils.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, ColorImage, CornerRadius, Frame, Margin, Rect, RichText, Sense, TextureHandle, TextureOptions, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Style, champs};
use makercraft_fiches as fiches;

pub struct Apercu {
    titre: String,
    /// Nom de fichier proposé, sans extension.
    nom: String,
    pages: Vec<TextureHandle>,
    pdf: Vec<u8>,
    temp: PathBuf,
    /// Enregistré ou imprimé : le PDF temporaire est gardé.
    garde: bool,
    effacer: bool,
    message: String,
}

impl Apercu {
    /// Prépare l'aperçu ; `effacer` : le PDF temporaire disparaît s'il n'a pas servi.
    pub fn new(ctx: &egui::Context, titre: &str, nom: &str, doc: fiches::Document, effacer: bool) -> Self {
        let pages = doc
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| ctx.load_texture(format!("apercu-pdf-{i}"), ColorImage::from_rgba_premultiplied([p.largeur as usize, p.hauteur as usize], &p.rgba), TextureOptions::LINEAR))
            .collect();
        let temp = std::env::temp_dir().join(format!("{nom}.pdf"));
        let message = match std::fs::write(&temp, &doc.pdf) {
            Ok(()) => String::new(),
            Err(e) => tf!("PDF temporaire non écrit : {e}"),
        };
        Self { titre: titre.to_owned(), nom: nom.to_owned(), pages, pdf: doc.pdf, temp, garde: false, effacer, message }
    }

    /// Dessine l'aperçu ; renvoie faux quand on le ferme.
    pub fn show(&mut self, ctx: &egui::Context, st: &Style) -> bool {
        let ecran = ctx.content_rect();
        let mut ouvert = true;
        egui::Modal::new(egui::Id::unique("apercu-pdf")).backdrop_color(Color32::from_black_alpha(200)).frame(Frame::new().fill(st.panneau).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(14))).show(ctx, |ui| {
            ui.set_min_size(ecran.size() - vec2(60.0, 60.0));
            ui.set_max_size(ecran.size() - vec2(60.0, 60.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} · {}.pdf", self.titre, self.nom)).strong().size(15.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if champs::bouton(ui, st, t!("Fermer"), false, true).clicked() {
                        ouvert = false;
                    }
                    if champs::bouton(ui, st, t!("Imprimer"), false, true).clicked() {
                        self.garde = true;
                        self.message = imprimer(&self.temp);
                    }
                    if champs::bouton(ui, st, t!("Enregistrer..."), true, true).clicked()
                        && let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{}.pdf", self.nom)).save_file()
                    {
                        self.message = match std::fs::write(&p, &self.pdf) {
                            Ok(()) => {
                                self.garde = true;
                                tf!("PDF enregistré : {}", p.display())
                            }
                            Err(e) => tf!("PDF non enregistré : {e}"),
                        };
                    }
                    if !self.message.is_empty() {
                        ui.label(RichText::new(&self.message).size(12.5).color(st.faible));
                    }
                });
            });
            ui.add_space(6.0);
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let larg = ui.available_width();
                ui.vertical_centered(|ui| {
                    for t in &self.pages {
                        let s = t.size_vec2();
                        let k = ((larg - 20.0) / s.x).min((ecran.height() - 150.0) / s.y).min(1.5);
                        let (r, _) = ui.allocate_exact_size(s * k, Sense::hover());
                        ui.painter().rect_filled(r.translate(vec2(4.0, 6.0)), CornerRadius::same(2), Color32::from_black_alpha(90));
                        ui.painter().rect_filled(r, CornerRadius::same(2), Color32::WHITE);
                        ui.painter().image(t.id(), r, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
                        ui.add_space(12.0);
                    }
                });
            });
        });
        ouvert
    }
}

impl Drop for Apercu {
    fn drop(&mut self) {
        if self.effacer && !self.garde {
            let _ = std::fs::remove_file(&self.temp);
        }
    }
}

/// Envoie le PDF à l'imprimante par défaut (verbe « imprimer » de Windows) ; ailleurs, l'ouvre.
fn imprimer(pdf: &Path) -> String {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &format!("Start-Process -FilePath '{}' -Verb Print", pdf.display().to_string().replace('\'', "''"))])
        .spawn();
    #[cfg(not(target_os = "windows"))]
    let r = std::process::Command::new("xdg-open").arg(pdf).spawn();
    match r {
        Ok(_) => t!("Envoyé à l'imprimante (le PDF est gardé).").to_owned(),
        Err(e) => tf!("Impression impossible : {e}"),
    }
}
