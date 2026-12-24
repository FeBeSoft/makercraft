//! Assistant de réception d'un outil (t172, t175) dans la fenêtre standard des assistants.
//! Le contenu vit dans la crate `makercraft-assistant-reception` ; l'atelier lui passe les
//! réglages des Options et relit le magasin quand l'outil est créé.

use eframe::egui;
use makercraft_langue::tf;
use makercraft_assistant_reception::{Contexte, Reception};
use makercraft_assistant_ui::{Fenetre, Issue, Style};

use super::{Outils, Page, Request};
use crate::about;
use crate::aide;
use crate::ateliers::machines::equip::today;
use crate::prefs::Prefs;
use crate::theme::Palette;

/// Contexte de l'assistant d'après les préférences.
fn contexte(prefs: &Prefs) -> Contexte {
    let outils = Prefs::dir().join("outils");
    Contexte {
        dossier_photos: outils.join("photos"),
        dossier_bibliotheque: super::accessoires::dossier_bibliotheque(),
        dossier_outils: outils,
        assistants: prefs.assistants.clone(),
        ia: prefs.ia.clone(),
        fiches: prefs.fiches.clone(),
        logiciel: tf!("MakerCraft {}", about::version_label()),
        aide: aide::url("outils.reception"),
        memoire: prefs.memoire_reception.clone(),
        date: today(),
    }
}

impl Outils {
    pub(super) fn reception_ui(&mut self, ctx: &egui::Context, pal: &Palette, prefs: &Prefs, req: &mut Vec<Request>) {
        if std::mem::take(&mut self.reception_wanted) && self.reception.is_none() {
            self.reception = Some(Box::new((Reception::new(contexte(prefs)), Fenetre::new("reception-outil"))));
        }
        let Some(b) = self.reception.as_mut() else { return };
        let (assistant, fenetre) = &mut **b;
        let style = if pal.dark { Style::SOMBRE } else { Style::CLAIR };
        match fenetre.show(ctx, assistant, &style, &prefs.assistants) {
            Issue::EnCours => {}
            Issue::Annule => {
                req.push(Request::Memoire(assistant.memoire()));
                self.reception = None;
            }
            Issue::Termine => {
                req.push(Request::Memoire(assistant.memoire()));
                let numero = assistant.numero();
                let bilan = assistant.bilan();
                self.reception = None;
                self.reload();
                if let Some(n) = numero {
                    self.sel = Some(n);
                    self.page = Page::Accueil;
                }
                req.push(Request::Status(bilan));
            }
        }
    }
}
