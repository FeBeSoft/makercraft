//! Inventaire : les exemplaires comptés, outil par outil.

use eframe::egui::{self, Color32, DragValue, Painter, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_tooldb::StockItem;

/// Une ligne : numéro, nom, quantités comptées et quantités de départ (neufs, en service,
/// usés, rebut).
type Ligne = (u32, String, [u32; 4], [u32; 4]);

pub struct Inventaire {
    lignes: Vec<Ligne>,
    page_aide: Option<String>,
}

impl Inventaire {
    pub fn new(items: &[StockItem], page_aide: Option<String>) -> Self {
        Self { lignes: items.iter().filter(|i| !i.end_of_stock).map(|i| (i.number, makercraft_langue::banque(&i.name).to_owned(), i.counts, i.counts)).collect(), page_aide }
    }

    /// Lignes modifiées : numéro et quantités comptées.
    pub fn changements(&self) -> Vec<(u32, [u32; 4])> {
        self.lignes.iter().filter(|l| l.2 != l.3).map(|l| (l.0, l.2)).collect()
    }
}

impl Assistant for Inventaire {
    fn titre(&self) -> String {
        t!("Inventaire").to_owned()
    }

    fn icone(&self, p: &Painter, r: Rect, c: Color32) {
        // liste cochée
        let s = Stroke::new(1.6, c);
        for i in 0..3 {
            let y = r.top() + 4.0 + i as f32 * 5.0;
            p.line_segment([pos2(r.left() + 1.0, y), pos2(r.left() + 3.0, y + 2.0)], s);
            p.line_segment([pos2(r.left() + 3.0, y + 2.0), pos2(r.left() + 6.0, y - 2.0)], s);
            p.line_segment([pos2(r.left() + 9.0, y), pos2(r.right() - 1.0, y)], s);
        }
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("inventaire", t!("Compter le magasin"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Compte les exemplaires, outil en main. Seules les lignes modifiées sont enregistrées.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let modifiees = self.lignes.iter().filter(|l| l.2 != l.3).count();
        champs::note(ui, st, &tf!("{} outil(s), {modifiees} ligne(s) modifiée(s).", self.lignes.len()));
        ui.add_space(4.0);
        egui::Grid::new("inventaire").num_columns(5).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
            for h in [t!("Outil"), t!("Neufs"), t!("En service"), t!("Usés"), t!("Rebut")] {
                ui.label(RichText::new(h).size(12.0).color(st.faible));
            }
            ui.end_row();
            for (n, nom, comptes, depart) in &mut self.lignes {
                let t = RichText::new(format!("T{n} {nom}"));
                ui.label(if comptes != depart { t.color(st.accent) } else { t });
                for c in comptes.iter_mut() {
                    ui.add_sized(vec2(70.0, 22.0), DragValue::new(c).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0..=500));
                }
                ui.end_row();
            }
        });
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide(t!("Une ligne corrigée enregistre un mouvement « inventaire » daté d'aujourd'hui ; l'historique de l'outil le garde."), &self.page_aide)
    }

    fn libelle_fin(&self) -> String {
        t!("Enregistrer l'inventaire").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(820.0, 640.0)
    }
}
