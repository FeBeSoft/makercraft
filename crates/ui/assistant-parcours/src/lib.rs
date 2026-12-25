//! Assistants des parcours d'usinage, dans la fenêtre standard (`makercraft-assistant-ui`) :
//! création d'un parcours pas à pas et réglages sur une page, bibliothèque d'outils, ordre
//! conseillé, copies sur la plaque, confirmations.
//!
//! Ils ne connaissent ni le dessin ni la banque d'outils : l'application leur donne un
//! [`Contexte`] (calques, outils avec leurs valeurs de coupe) et relit le parcours à la fin.

mod bibliotheque;
mod confirmation;
mod copies;
mod coupe;
mod machine;
mod ordre;
mod outils;
mod parcours;
mod relief;

pub use bibliotheque::Bibliotheque;
pub use confirmation::Confirmation;
pub use copies::Copies;
pub use machine::{ChoixMachine, MachineDispo};
pub use ordre::{LigneOrdre, Ordre};
pub use outils::{Calque, Contexte, Coupe, OutilDispo, Trace, outil_relief, proposer};
pub use parcours::{Parcours, ProfilPercage, cartes_types, poser_ponts_conseilles, profondeur_usuelle};

use makercraft_assistant_ui::Aide;

/// Aide d'une étape : texte de la bulle et page d'aide éventuelle.
fn aide(texte: &str, page: &Option<String>) -> Aide {
    Aide { texte: texte.to_owned(), page: page.clone() }
}
