//! Assistants à une page de l'atelier Outils, dans la fenêtre standard des assistants
//! (`makercraft-assistant-ui`) : même cadre, même pied, sans colonne d'étapes.
//!
//! Chaque assistant ne fait que la saisie : quand il se termine, l'appli relit ses champs et
//! enregistre dans la base ; si l'enregistrement échoue, elle le signale dans le pied de la
//! fenêtre, qui reste ouverte.

mod accessoire;
mod casse;
mod fiche;
mod importer;
mod inventaire;

pub use accessoire::FicheAccessoire;
pub use casse::Casse;
pub use fiche::FicheOutil;
pub use importer::ImporterOutils;
pub use inventaire::Inventaire;

use makercraft_assistant_ui::Aide;

/// Aide d'une page : texte de la bulle et page d'aide éventuelle.
fn aide(texte: &str, page: &Option<String>) -> Aide {
    Aide { texte: texte.to_owned(), page: page.clone() }
}
