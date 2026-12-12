//! Question oui / non dans la fenêtre standard.

use eframe::egui::{Ui, Vec2, vec2};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};

pub struct Confirmation {
    titre: String,
    question: String,
    /// Ce qui se passe ensuite (par exemple comment revenir en arrière).
    suite: String,
    bouton: String,
}

impl Confirmation {
    pub fn new(titre: &str, question: &str, suite: &str, bouton: &str) -> Self {
        Self { titre: titre.to_owned(), question: question.to_owned(), suite: suite.to_owned(), bouton: bouton.to_owned() }
    }
}

impl Assistant for Confirmation {
    fn titre(&self) -> String {
        self.titre.clone()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("question", &self.question, true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        String::new()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        champs::note(ui, st, &self.suite);
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: self.suite.clone(), page: None }
    }

    fn libelle_fin(&self) -> String {
        self.bouton.clone()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(520.0, 240.0)
    }
}
