//! Choix de la machine du projet : celles de l'atelier d'abord, puis les modèles courants.

use eframe::egui::{self, CornerRadius, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};
use makercraft_langue::t;
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};

/// Une machine proposée.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MachineDispo {
    pub id: String,
    pub nom: String,
    /// Courses, broche, contrôleur : ce qui aide à la reconnaître.
    pub detail: String,
    /// Machine de l'atelier, avec sa fiche ; sinon un modèle courant.
    pub atelier: bool,
}

pub struct ChoixMachine {
    machines: Vec<MachineDispo>,
    pub choisie: Option<String>,
    page_aide: Option<String>,
}

impl ChoixMachine {
    pub fn new(machines: Vec<MachineDispo>, actuelle: &str, page_aide: Option<String>) -> Self {
        let choisie = machines.iter().find(|m| m.id == actuelle).map(|m| m.id.clone());
        Self { machines, choisie, page_aide }
    }
}

/// Ligne d'une machine. Vrai au clic.
fn ligne(ui: &mut Ui, st: &Style, m: &MachineDispo, choisie: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, choisie, &m.nom));
    if ui.is_rect_visible(r) {
        let p = ui.painter();
        let r = r.shrink2(vec2(0.0, 2.0));
        let fond = if choisie {
            st.accent_doux
        } else if resp.hovered() {
            st.survol
        } else {
            st.carte
        };
        p.rect_filled(r, CornerRadius::same(8), fond);
        if choisie {
            p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.5, st.accent), StrokeKind::Inside);
        }
        p.text(r.left_top() + vec2(14.0, 7.0), egui::Align2::LEFT_TOP, &m.nom, egui::FontId::proportional(15.0), st.texte);
        p.text(r.left_bottom() + vec2(14.0, -7.0), egui::Align2::LEFT_BOTTOM, &m.detail, egui::FontId::proportional(12.5), st.faible);
    }
    resp.clicked()
}

impl Assistant for ChoixMachine {
    fn titre(&self) -> String {
        t!("Choisir la machine").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("machine", t!("Machine du projet"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Elle fixe les courses, les limites de la broche et les vitesses proposées.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        if self.machines.is_empty() {
            champs::alerte(ui, st, t!("La banque ne contient aucune machine."));
        }
        let mut prise = None;
        for (titre, atelier) in [(t!("Machines de l'atelier"), true), (t!("Modèles courants"), false)] {
            let mut v = self.machines.iter().filter(|m| m.atelier == atelier).peekable();
            if v.peek().is_none() {
                continue;
            }
            ui.label(RichText::new(titre).strong().color(st.accent));
            if !atelier {
                champs::note(ui, st, t!("Un modèle donne les vitesses. Les courses du projet ne changent pas : vérifie-les ensuite."));
            }
            for m in v {
                if ligne(ui, st, m, self.choisie.as_deref() == Some(m.id.as_str())) {
                    prise = Some(m.id.clone());
                }
            }
            ui.add_space(8.0);
        }
        if prise.is_some() {
            self.choisie = prise;
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.choisie.is_none().then(|| t!("Choisir une machine").to_owned())
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide(t!("Les machines de l'atelier ont une fiche dans l'atelier Machines : courses, pinces, équipements, outils numérotés."), &self.page_aide)
    }

    fn libelle_fin(&self) -> String {
        t!("Choisir").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(680.0, 560.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_machine_is_selected_or_one_is_asked() {
        let m = |id: &str| MachineDispo { id: id.into(), nom: id.into(), ..MachineDispo::default() };
        let c = ChoixMachine::new(vec![m("a"), m("b")], "b", None);
        assert_eq!((c.choisie.as_deref(), c.bloque("machine")), (Some("b"), None));
        assert!(ChoixMachine::new(vec![m("a")], "", None).bloque("machine").is_some());
    }
}
