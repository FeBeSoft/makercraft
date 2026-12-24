//! Ordre des parcours conseillé selon la gamme d'usinage : chaque ligne dit pourquoi.

use eframe::egui::{self, CornerRadius, Margin, RichText, Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};

/// Un parcours à sa nouvelle place.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LigneOrdre {
    pub nom: String,
    pub outil: String,
    /// Place actuelle (à partir de 1).
    pub avant: usize,
    pub raison: String,
}

pub struct Ordre {
    lignes: Vec<LigneOrdre>,
    /// Changements d'outil avant et après.
    changements: (usize, usize),
    page_aide: Option<String>,
}

impl Ordre {
    pub fn new(lignes: Vec<LigneOrdre>, changements: (usize, usize), page_aide: Option<String>) -> Self {
        Self { lignes, changements, page_aide }
    }

    fn inchange(&self) -> bool {
        self.lignes.iter().enumerate().all(|(i, l)| l.avant == i + 1)
    }
}

impl Assistant for Ordre {
    fn titre(&self) -> String {
        t!("Ordre conseillé des parcours").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("ordre", if self.inchange() { t!("L'ordre actuel convient") } else { t!("Nouvel ordre proposé") }, true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        let (a, b) = self.changements;
        let outils = if a == b { tf!("{b} changement(s) d'outil.") } else { tf!("{b} changement(s) d'outil au lieu de {a}.") };
        tf!("{outils} L'ordre reste modifiable ensuite, en glissant les parcours dans l'arbre.")
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        for (i, l) in self.lignes.iter().enumerate() {
            egui::Frame::new().fill(st.carte).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(12, 7)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}", i + 1)).strong().color(st.accent));
                    ui.label(RichText::new(&l.nom).strong().color(st.texte));
                    ui.label(RichText::new(&l.outil).size(12.5).color(st.faible));
                    if l.avant != i + 1 {
                        ui.label(RichText::new(tf!("(était en {})", l.avant)).size(12.5).color(st.bleu));
                    }
                });
                ui.add(egui::Label::new(RichText::new(&l.raison).size(12.5).color(st.faible)).wrap());
            });
            ui.add_space(2.0);
        }
        if self.inchange() {
            champs::note(ui, st, t!("Rien à changer : les parcours sont déjà dans cet ordre."));
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.inchange().then(|| t!("Rien à changer").to_owned())
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide(
            t!("La gamme d'usinage donne l'ordre des opérations : ce qui demande une pièce bien tenue d'abord (perçages, poches), la grosse fraise avant la petite, le détourage en dernier. À contraintes égales, les parcours d'un même outil se suivent."),
            &self.page_aide,
        )
    }

    fn libelle_fin(&self) -> String {
        t!("Appliquer cet ordre").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(680.0, 540.0)
    }
}
