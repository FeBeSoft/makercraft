//! Copies du projet sur la plaque : colonnes, rangées, écart.

use eframe::egui::{Ui, Vec2, vec2};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_mkc::Grid;

/// Copies au plus par direction.
const MAX: u32 = 100;

pub struct Copies {
    pub grille: Grid,
    /// Taille d'une pièce (mm), écart calculé d'après l'outil et plus petit écart permis.
    piece: [f64; 2],
    ecart_auto: f64,
    ecart_min: f64,
    /// « Remplir la plaque » vient d'être demandé : l'application calcule colonnes et rangées.
    pub remplir: bool,
    page_aide: Option<String>,
}

impl Copies {
    pub fn new(grille: Grid, piece: [f64; 2], (ecart_auto, ecart_min): (f64, f64), page_aide: Option<String>) -> Self {
        Self { grille, piece, ecart_auto, ecart_min, remplir: false, page_aide }
    }
}

impl Assistant for Copies {
    fn titre(&self) -> String {
        "Copies sur la plaque".to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        let n = self.grille.count();
        vec![Etape::new("copies", &if n > 1 { format!("{n} pièces") } else { "Une seule pièce".to_owned() }, true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        format!("Le dessin ({:.1} x {:.1} mm) est la pièce en bas à gauche ; les copies vont vers la droite et vers le fond.", self.piece[0], self.piece[1])
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let g = &mut self.grille;
        champs::ligne(ui, st, "Colonnes", |ui| champs::entier(ui, &mut g.columns, 1, MAX, ""));
        champs::ligne(ui, st, "Rangées", |ui| champs::entier(ui, &mut g.rows, 1, MAX, ""));
        let mut auto = g.gap.is_none();
        champs::ligne(ui, st, "Écart entre pièces", |ui| {
            if champs::coche(ui, st, &mut auto, "Selon l'outil", "Choisi").changed() {
                g.gap = if auto { None } else { Some((self.ecart_auto * 1000.0).round() / 1000.0) };
            }
            if let Some(v) = &mut g.gap {
                champs::nombre(ui, v, self.ecart_min, 500.0, "mm");
            }
        });
        if auto {
            let pourquoi = if self.ecart_auto <= self.ecart_min + 1e-6 { "Diamètre de la fraise du contour : deux pièces voisines partagent le même trait de coupe" } else { "Diamètre du plus gros outil + 2 mm" };
            champs::note(ui, st, &format!("{pourquoi}, soit {} mm.", (self.ecart_auto * 1000.0).round() / 1000.0));
        }
        ui.add_space(6.0);
        if champs::bouton(ui, st, "Remplir la plaque", false, true).clicked() {
            self.remplir = true;
        }
        ui.add_space(6.0);
        if g.count() > 1 {
            champs::coche(ui, st, &mut g.piece_by_piece, "Finir chaque pièce avant la suivante", "Chaque parcours sur toutes les pièces");
            champs::note(ui, st, "Dans les deux cas, les outils ne sont changés qu'une fois.");
        }
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide("Remplir la plaque compte les pièces qui tiennent sur le brut à partir de la place du dessin. Les ponts d'une copie sont épargnés par sa voisine.", &self.page_aide)
    }

    fn libelle_fin(&self) -> String {
        "Enregistrer".to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(600.0, 420.0)
    }
}
