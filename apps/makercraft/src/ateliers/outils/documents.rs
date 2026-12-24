//! Documents imprimables de l'atelier Outils : fiche d'un outil du magasin, étiquette 50 x 25 mm
//! et fiche d'un accessoire. Le PDF s'affiche d'abord en aperçu (Enregistrer, Imprimer, Fermer).

use std::path::Path;

use eframe::egui;
use makercraft_langue::{t, tf};
use makercraft_assistant_reception::{apercu::Apercu, magasin};
use makercraft_assistant_ui::Style;
use makercraft_fiches as fiches;

use super::accessoires::{modele, utilise_par};
use super::images::est_sc;
use super::{Outils, Request};
use crate::about;
use crate::ateliers::machines::equip::today;
use crate::prefs::Prefs;
use crate::theme::Palette;

/// Document demandé par le ruban ou la fiche, compilé à l'affichage suivant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Voulu {
    Fiche(u32),
    Etiquette(u32),
    Accessoire(i64),
}

/// Photo à joindre : image PNG ou JPEG, ou aperçu d'un modèle SolidCraft ; rien si illisible.
fn photo(p: &Path) -> Option<fiches::Image> {
    let octets = if est_sc(p) { makercraft_tooldb::bibliotheque::apercu_3d(p)? } else { std::fs::read(p).ok()? };
    // le format se lit dans le fichier : une extension trompeuse ferait échouer la fiche
    let ext = match image::guess_format(&octets).ok()? {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        _ => return None,
    };
    Some(fiches::Image { octets, ext: ext.to_owned() })
}

impl Outils {
    /// Compile le document demandé : titre, nom de fichier proposé, document.
    fn compiler_document(&self, v: Voulu, prefs: &Prefs) -> Result<(&'static str, String, fiches::Document), String> {
        let r = &prefs.fiches;
        let logiciel = tf!("MakerCraft {}", about::version_label());
        let outil = |n: u32| self.items.iter().find(|i| i.number == n).ok_or_else(|| tf!("T{n} introuvable"));
        let err = |e: fiches::Error| e.to_string();
        match v {
            Voulu::Fiche(n) => {
                let it = outil(n)?;
                let f = magasin::fiche_outil(it, self.tool_of(it), &today());
                let doc = fiches::fiche_outil(&f, photo(&super::fiche::photo(it)), r, &logiciel).map_err(err)?;
                Ok((t!("Fiche outil"), fiches::nom_fichier(&r.motif, &f), doc))
            }
            Voulu::Etiquette(n) => {
                let it = outil(n)?;
                let doc = fiches::etiquette(&magasin::etiquette(it, self.tool_of(it)), r, &logiciel).map_err(err)?;
                Ok((t!("Étiquette 50 x 25 mm, à imprimer à 100 %"), tf!("Etiquette T{n}"), doc))
            }
            Voulu::Accessoire(id) => {
                let a = self.accessories.iter().find(|a| a.id == id).ok_or(t!("accessoire introuvable"))?;
                let f = magasin::fiche_accessoire(a, &utilise_par(a, &self.items), &today());
                let doc = fiches::fiche_accessoire(&f, photo(&modele(a)), r, &logiciel).map_err(err)?;
                let nom = fiches::nom_propre(&a.name);
                Ok((t!("Fiche accessoire"), if nom.is_empty() { tf!("Accessoire {id}") } else { nom }, doc))
            }
        }
    }

    pub(super) fn documents_ui(&mut self, ctx: &egui::Context, pal: &Palette, prefs: &Prefs, req: &mut Vec<Request>) {
        if let Some(v) = self.doc_voulu.take() {
            match self.compiler_document(v, prefs) {
                Ok((titre, nom, doc)) => self.apercu = Some(Apercu::new(ctx, titre, &nom, doc, prefs.fiches.effacer_apercu)),
                Err(e) => req.push(Request::Status(tf!("Document non produit : {e}"))),
            }
        }
        let style = if pal.dark { Style::SOMBRE } else { Style::CLAIR };
        if self.apercu.as_mut().is_some_and(|a| !a.show(ctx, &style)) {
            self.apercu = None;
        }
    }
}
