//! Modifier la fiche d'un outil du magasin (pas les quantités, qui passent par les mouvements).

use eframe::egui::{self, Color32, CornerRadius, Painter, Rect, Stroke, Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_tooldb::StockItem;

pub struct FicheOutil {
    pub it: StockItem,
    /// Autres outils du magasin, pour « Remplacé par ».
    autres: Vec<(u32, String)>,
    page_aide: Option<String>,
}

impl FicheOutil {
    pub fn new(it: StockItem, autres: Vec<(u32, String)>, page_aide: Option<String>) -> Self {
        Self { it, autres, page_aide }
    }

    /// Fiche à enregistrer : sans remplaçant si l'outil reste réapprovisionné.
    pub fn resultat(&self) -> StockItem {
        let mut it = self.it.clone();
        it.name = it.name.trim().to_owned();
        if !it.end_of_stock {
            it.replaced_by = None;
        }
        it
    }
}

impl Assistant for FicheOutil {
    fn titre(&self) -> String {
        t!("Modifier l'outil").to_owned()
    }

    fn icone(&self, p: &Painter, r: Rect, c: Color32) {
        // carte d'identité
        let s = Stroke::new(1.6, c);
        let carte = r.shrink2(vec2(0.0, 3.0));
        p.rect_stroke(carte, CornerRadius::same(2), s, egui::StrokeKind::Inside);
        p.circle_stroke(carte.left_center() + vec2(5.0, -1.0), 2.5, s);
        p.line_segment([carte.center() + vec2(0.0, -2.0), carte.right_center() + vec2(-3.0, -2.0)], s);
        p.line_segment([carte.center() + vec2(0.0, 2.5), carte.right_center() + vec2(-3.0, 2.5)], s);
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("fiche", &tf!("Fiche T{}", self.it.number), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Nom, achat, réappro et fin de stock. Les quantités se changent par Casse ou remplacement et par l'inventaire.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let e = &mut self.it;
        champs::groupe(ui, st, t!("Outil"), |ui| {
            champs::ligne(ui, st, t!("Nom"), |ui| champs::texte(ui, &mut e.name, "", 320.0));
            champs::ligne(ui, st, t!("Numéro personnel"), |ui| champs::texte(ui, &mut e.perso_no, "facultatif, ex. B-12", 160.0));
            champs::ligne(ui, st, t!("Remarque"), |ui| champs::texte(ui, &mut e.note, "", 320.0));
        });
        champs::groupe(ui, st, t!("Achat et réappro"), |ui| {
            champs::ligne(ui, st, t!("Référence fabricant"), |ui| champs::texte(ui, &mut e.maker_ref, "", 240.0));
            champs::ligne(ui, st, t!("Fournisseur"), |ui| champs::texte(ui, &mut e.supplier, "", 240.0));
            champs::ligne(ui, st, t!("Prix unitaire TTC"), |ui| champs::prix(ui, &mut e.price_eur));
            champs::ligne(ui, st, t!("Seuil de réappro"), |ui| champs::entier(ui, &mut e.threshold, 0, 50, t!("neuf(s)")));
            champs::ligne(ui, st, t!("Durée de vie estimée"), |ui| champs::nombre(ui, &mut e.life_min, 10.0, 100_000.0, "min"));
        });
        champs::groupe(ui, st, t!("Fin de stock"), |ui| {
            champs::coche(ui, st, &mut e.end_of_stock, t!("Plus réapprovisionné (le numéro n'est jamais redonné)"), t!("Toujours réapprovisionné"));
            if e.end_of_stock {
                champs::ligne(ui, st, t!("Remplacé par"), |ui| {
                    let cur = e.replaced_by.map_or(t!("aucun").to_owned(), |n| format!("T{n}"));
                    egui::ComboBox::from_id_salt("fiche-remplacant").width(280.0).selected_text(cur).show_ui(ui, |ui| {
                        ui.selectable_value(&mut e.replaced_by, None, t!("aucun"));
                        for (n, nom) in &self.autres {
                            ui.selectable_value(&mut e.replaced_by, Some(*n), format!("T{n} {nom}"));
                        }
                    });
                });
            }
        });
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.it.name.trim().is_empty().then(|| t!("Donne un nom à l'outil.").to_owned())
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide(t!("Le numéro T ne change jamais. La durée de vie estimée sert au calcul d'usure ; les statistiques peuvent te proposer une valeur mesurée."), &self.page_aide)
    }

    fn libelle_fin(&self) -> String {
        t!("Enregistrer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(760.0, 620.0)
    }
}
