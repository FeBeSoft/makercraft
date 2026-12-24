//! Copies du projet sur la plaque : colonnes, rangées, écart.

use eframe::egui::{Rect, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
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
        t!("Copies sur la plaque").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        let n = self.grille.count();
        vec![Etape::new("copies", &if n > 1 { tf!("{n} pièces") } else { t!("Une seule pièce").to_owned() }, true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        tf!("Le dessin ({:.1} x {:.1} mm) est la pièce en bas à gauche ; les copies vont vers la droite et vers le fond.", self.piece[0], self.piece[1])
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let g = &mut self.grille;
        champs::ligne(ui, st, t!("Colonnes"), |ui| champs::entier(ui, &mut g.columns, 1, MAX, ""));
        champs::ligne(ui, st, t!("Rangées"), |ui| champs::entier(ui, &mut g.rows, 1, MAX, ""));
        let mut auto = g.gap.is_none();
        champs::ligne(ui, st, t!("Écart entre pièces"), |ui| {
            if champs::coche(ui, st, &mut auto, t!("Selon l'outil"), t!("Choisi")).changed() {
                g.gap = if auto { None } else { Some((self.ecart_auto * 1000.0).round() / 1000.0) };
            }
            if let Some(v) = &mut g.gap {
                champs::nombre(ui, v, self.ecart_min, 500.0, "mm");
            }
        });
        if auto {
            let pourquoi = if self.ecart_auto <= self.ecart_min + 1e-6 { t!("Diamètre de la fraise du contour : deux pièces voisines partagent le même trait de coupe") } else { t!("Diamètre du plus gros outil + 2 mm") };
            champs::note(ui, st, &tf!("{pourquoi}, soit {} mm.", (self.ecart_auto * 1000.0).round() / 1000.0));
        }
        ui.add_space(6.0);
        if champs::bouton(ui, st, t!("Remplir la plaque"), false, true).clicked() {
            self.remplir = true;
            g.removed.clear();
        }
        if g.columns.max(1).saturating_mul(g.rows.max(1)) > 1 {
            ui.add_space(6.0);
            champs::note(ui, st, t!("Clic sur une case pour retirer cette copie, ou la remettre. La case pleine en bas à gauche est le dessin."));
            cases(ui, st, g);
        }
        ui.add_space(6.0);
        if g.count() > 1 {
            champs::coche(ui, st, &mut g.piece_by_piece, t!("Finir chaque pièce avant la suivante"), t!("Chaque parcours sur toutes les pièces"));
            champs::note(ui, st, t!("Dans les deux cas, les outils ne sont changés qu'une fois."));
        }
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide(t!("Remplir la plaque compte les pièces qui tiennent sur le brut à partir de la place du dessin. Les ponts d'une copie sont épargnés par sa voisine."), &self.page_aide)
    }

    fn libelle_fin(&self) -> String {
        t!("Enregistrer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.grille.prune();
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(600.0, 560.0)
    }
}

/// Plan des cases : la rangée 0 en bas, comme sur la plaque. Un clic retire ou remet une copie.
fn cases(ui: &mut Ui, st: &Style, g: &mut Grid) {
    let (c, r) = (g.columns.max(1), g.rows.max(1));
    let cote = (520.0 / c as f32).min(150.0 / r as f32).clamp(4.0, 24.0);
    let (rect, rep) = ui.allocate_exact_size(vec2(cote * c as f32, cote * r as f32), Sense::click());
    let case = |i: u32, j: u32| Rect::from_min_size(rect.left_bottom() + vec2(i as f32 * cote, -((j + 1) as f32) * cote), vec2(cote, cote)).shrink(1.0);
    if rep.clicked()
        && let Some(p) = rep.interact_pointer_pos()
    {
        let i = ((p.x - rect.left()) / cote).floor() as u32;
        let j = ((rect.bottom() - p.y) / cote).floor() as u32;
        if i < c && j < r {
            g.toggle(i, j);
        }
    }
    let peintre = ui.painter_at(rect);
    for i in 0..c {
        for j in 0..r {
            let q = case(i, j);
            match ((i, j) == (0, 0), g.has(i, j)) {
                (true, _) => peintre.rect_filled(q, 2.0, st.accent),
                (false, true) => peintre.rect_filled(q, 2.0, st.accent_doux),
                (false, false) => peintre.rect_stroke(q, 2.0, Stroke::new(1.0, st.faible), StrokeKind::Inside),
            };
        }
    }
}
