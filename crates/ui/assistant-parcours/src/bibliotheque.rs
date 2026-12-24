//! Bibliothèque d'outils dans sa fenêtre : choisir ceux qui serviront à la pièce.

use std::collections::BTreeSet;

use eframe::egui::{Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_mkc::PathTool;

use crate::outils::{Contexte, genre, ligne_outil};

pub struct Bibliotheque {
    ctx: Contexte,
    coches: BTreeSet<usize>,
    cherche: String,
    /// Toute la banque, et pas seulement l'atelier.
    tout: bool,
}

impl Bibliotheque {
    pub fn new(ctx: Contexte) -> Self {
        let coches = ctx.outils.iter().enumerate().filter(|(_, o)| o.retenu).map(|(i, _)| i).collect();
        let tout = !ctx.outils.iter().any(|o| o.atelier);
        Self { ctx, coches, cherche: String::new(), tout }
    }

    /// Outils cochés, dans l'ordre de la liste.
    pub fn choisis(&self) -> Vec<PathTool> {
        self.coches.iter().filter_map(|i| self.ctx.outils.get(*i)).map(|o| o.outil.clone()).collect()
    }
}

/// Vrai si tous les mots cherchés se trouvent dans la fiche de l'outil.
pub(crate) fn correspond(t: &PathTool, cherche: &str) -> bool {
    let fiche = format!("{} {} {} {} t{}", t.name, makercraft_langue::banque(&t.name), genre(&t.kind), crate::outils::cote(t.diameter), t.number.unwrap_or(0)).to_lowercase();
    cherche.to_lowercase().replace('.', ",").split_whitespace().all(|m| fiche.replace('.', ",").contains(m))
}

impl Assistant for Bibliotheque {
    fn titre(&self) -> String {
        t!("Bibliothèque d'outils").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("outils", t!("Outils retenus pour la pièce"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        tf!("Clique sur les outils qui serviront : les parcours les proposeront en premier. {} choisi(s).", self.coches.len())
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        ui.horizontal(|ui| {
            champs::texte(ui, &mut self.cherche, t!("nom, diamètre, T12..."), 260.0);
            champs::coche(ui, st, &mut self.tout, t!("Toute la banque"), t!("Outils de l'atelier seulement"));
        });
        ui.add_space(6.0);
        let mut n = 0;
        for (i, o) in self.ctx.outils.iter().enumerate() {
            let choisi = self.coches.contains(&i);
            if !(choisi || self.tout || o.atelier) || !correspond(&o.outil, &self.cherche) {
                continue;
            }
            n += 1;
            if ligne_outil(ui, st, o, choisi).clicked() && !self.coches.remove(&i) {
                self.coches.insert(i);
            }
        }
        if n == 0 {
            champs::note(ui, st, t!("Aucun outil ne correspond."));
        }
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide(t!("Les outils retenus sont copiés dans le projet : il reste lisible sur un autre poste. Les fiches se modifient dans l'atelier Outils."), &self.ctx.aide)
    }

    fn libelle_fin(&self) -> String {
        t!("Retenir ces outils").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(720.0, 600.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_reads_name_size_and_number() {
        let t = PathTool { name: "Fraise 2 dents carbure".into(), diameter: 3.175, number: Some(12), ..PathTool::default() };
        for q in ["", "carbure", "3.175", "3,175 droite", "t12"] {
            assert!(correspond(&t, q), "{q}");
        }
        assert!(!correspond(&t, "foret"));
    }
}
