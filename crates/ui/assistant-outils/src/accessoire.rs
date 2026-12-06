//! Fiche d'un accessoire (création ou modification) : pince, écrou, clé, réduction...

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Painter, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_tooldb::{ACCESSORY_FAMILIES, Accessory};

/// Libellé de la première ligne de la liste des fournisseurs.
const AJOUTER: &str = "Ajouter un fournisseur...";

pub struct FicheAccessoire {
    pub a: Accessory,
    /// Fournisseurs de la base des achats.
    fournisseurs: Vec<String>,
    /// Modèles de la bibliothèque (.sc).
    modeles: Vec<PathBuf>,
    /// Outils du magasin et Ø de pince requis, pour « Utilisé par ».
    outils: Vec<(u32, Option<f64>)>,
    /// Nom du fournisseur en cours de création.
    nouveau: Option<String>,
    /// Demandes à traiter par l'appli à l'image suivante : fournisseur à créer, image changée,
    /// suppression de l'accessoire.
    pub ajout_fournisseur: Option<String>,
    pub image_changee: Option<PathBuf>,
    pub supprimer: bool,
    page_aide: Option<String>,
}

impl FicheAccessoire {
    pub fn new(a: Accessory, fournisseurs: Vec<String>, modeles: Vec<PathBuf>, outils: Vec<(u32, Option<f64>)>, page_aide: Option<String>) -> Self {
        Self { a, fournisseurs, modeles, outils, nouveau: None, ajout_fournisseur: None, image_changee: None, supprimer: false, page_aide }
    }

    /// Le fournisseur demandé a été créé dans la base : il devient celui de l'accessoire.
    pub fn fournisseur_ajoute(&mut self, nom: &str) {
        if !self.fournisseurs.iter().any(|f| f == nom) {
            self.fournisseurs.push(nom.to_owned());
        }
        self.a.supplier = nom.to_owned();
        self.nouveau = None;
    }

    /// Accessoire à enregistrer.
    pub fn resultat(&self) -> Accessory {
        Accessory { name: self.a.name.trim().to_owned(), ..self.a.clone() }
    }

    fn utilise_par(&self) -> String {
        let Some(d) = self.a.diameter_mm else { return "aucun outil (calculé d'après les pinces requises)".to_owned() };
        let t: Vec<String> = self.outils.iter().filter(|(_, c)| c.is_some_and(|c| (c - d).abs() < 0.01)).map(|(n, _)| format!("T{n}")).collect();
        if t.is_empty() { "aucun outil du magasin".to_owned() } else { t.join(", ") }
    }
}

impl Assistant for FicheAccessoire {
    fn titre(&self) -> String {
        if self.a.id == 0 { "Nouvel accessoire" } else { "Modifier l'accessoire" }.to_owned()
    }

    fn icone(&self, p: &Painter, r: Rect, c: Color32) {
        // pince vue de profil : cône tronqué fendu
        let s = Stroke::new(1.6, c);
        let (hg, hd) = (pos2(r.left() + 3.0, r.top() + 2.0), pos2(r.right() - 3.0, r.top() + 2.0));
        let (bg, bd) = (pos2(r.center().x - 3.0, r.bottom() - 2.0), pos2(r.center().x + 3.0, r.bottom() - 2.0));
        p.line_segment([hg, hd], s);
        p.line_segment([hd, bd], s);
        p.line_segment([bd, bg], s);
        p.line_segment([bg, hg], s);
        p.line_segment([pos2(r.center().x, r.top() + 2.0), pos2(r.center().x, r.bottom() - 6.0)], s);
    }

    fn etapes(&self) -> Vec<Etape> {
        let nom = if self.a.name.trim().is_empty() { self.a.family.clone() } else { self.a.name.trim().to_owned() };
        vec![Etape::new("accessoire", &nom, true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        "Famille, stock et achat. Une pince ER11 se relie toute seule aux outils dont la queue a son Ø.".to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let largeur = 300.0;
        champs::groupe(ui, st, "Accessoire", |ui| {
            champs::ligne(ui, st, "Famille", |ui| {
                egui::ComboBox::from_id_salt("acc-famille").width(largeur).selected_text(self.a.family.clone()).show_ui(ui, |ui| {
                    for f in ACCESSORY_FAMILIES {
                        ui.selectable_value(&mut self.a.family, f.to_owned(), f);
                    }
                });
            });
            champs::ligne(ui, st, "Nom", |ui| champs::texte(ui, &mut self.a.name, "ex. Pince ER11 Ø 3,175", largeur));
            if self.a.family == "Pinces ER11" {
                let mut d = self.a.diameter_mm.unwrap_or(3.175);
                let r = champs::ligne(ui, st, "Ø de la pince", |ui| champs::nombre(ui, &mut d, 0.5, 7.0, "mm"));
                if r.changed() || self.a.diameter_mm.is_none() {
                    self.a.diameter_mm = Some(d);
                }
            }
            champs::ligne(ui, st, "Remarque", |ui| champs::texte(ui, &mut self.a.note, "", largeur));
            let utilise = self.utilise_par();
            champs::ligne(ui, st, "Utilisé par", |ui| ui.label(RichText::new(utilise).color(st.faible)));
        });
        champs::groupe(ui, st, "Stock", |ui| {
            champs::ligne(ui, st, "Quantité en stock", |ui| champs::entier(ui, &mut self.a.qty, 0, 500, ""));
            champs::ligne(ui, st, "Seuil de réappro", |ui| champs::entier(ui, &mut self.a.threshold, 0, 100, "")).on_hover_text("0 : pas de suivi");
        });
        champs::groupe(ui, st, "Achat", |ui| {
            champs::ligne(ui, st, "Référence", |ui| champs::texte(ui, &mut self.a.maker_ref, "", largeur));
            champs::ligne(ui, st, "Fournisseur", |ui| {
                let texte = if self.a.supplier.is_empty() { "choisir...".to_owned() } else { self.a.supplier.clone() };
                egui::ComboBox::from_id_salt("acc-fournisseur").width(largeur).selected_text(texte).show_ui(ui, |ui| {
                    if ui.selectable_label(self.nouveau.is_some(), RichText::new(AJOUTER).color(st.accent)).clicked() {
                        self.nouveau = Some(String::new());
                    }
                    ui.separator();
                    if ui.selectable_label(self.a.supplier.is_empty(), "aucun").clicked() {
                        self.a.supplier.clear();
                    }
                    for f in &self.fournisseurs {
                        if ui.selectable_label(self.a.supplier == *f, f).clicked() {
                            self.a.supplier = f.clone();
                            self.nouveau = None;
                        }
                    }
                });
            });
            if let Some(n) = &mut self.nouveau {
                let mut ajouter = false;
                champs::ligne(ui, st, "Nouveau fournisseur", |ui| {
                    champs::texte(ui, n, "Nom du fournisseur", 200.0);
                    ajouter = champs::bouton(ui, st, "Ajouter", false, !n.trim().is_empty()).clicked();
                });
                if ajouter {
                    self.ajout_fournisseur = Some(n.trim().to_owned());
                }
            }
            champs::ligne(ui, st, "Prix unitaire TTC", |ui| champs::nombre(ui, &mut self.a.price_eur, 0.0, 1000.0, "€"));
        });
        champs::groupe(ui, st, "Image ou modèle", |ui| {
            champs::ligne(ui, st, "Modèle de la bibliothèque", |ui| {
                let courant = self.modeles.iter().find(|p| p.to_string_lossy() == self.a.image.as_str()).and_then(|p| p.file_name()).map_or("aucun".to_owned(), |n| n.to_string_lossy().into_owned());
                egui::ComboBox::from_id_salt("acc-biblio").width(largeur).selected_text(courant).show_ui(ui, |ui| {
                    for p in &self.modeles {
                        let nom = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if ui.selectable_label(p.to_string_lossy() == self.a.image.as_str(), nom).clicked() {
                            self.a.image = p.to_string_lossy().into_owned();
                        }
                    }
                });
            });
            champs::ligne(ui, st, "Fichier", |ui| {
                let nom = Path::new(&self.a.image).file_name().map_or("aucun".to_owned(), |n| n.to_string_lossy().into_owned());
                ui.label(RichText::new(nom).color(st.faible));
                if champs::bouton(ui, st, "Choisir...", false, true).clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter("Image ou modèle SolidCraft", &["png", "jpg", "jpeg", "webp", "sc"]).pick_file()
                {
                    self.a.image = p.to_string_lossy().into_owned();
                    self.image_changee = Some(p);
                }
                if !self.a.image.is_empty() && champs::bouton(ui, st, "Retirer", false, true).clicked() {
                    self.a.image.clear();
                }
            });
        });
        if self.a.id != 0 {
            ui.add_space(6.0);
            if champs::bouton(ui, st, "Supprimer cet accessoire", false, true).on_hover_text("Supprime la fiche ; les outils ne sont pas touchés").clicked() {
                self.supprimer = true;
            }
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.a.name.trim().is_empty().then(|| "Donne un nom à l'accessoire.".to_owned())
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide("« Ajouter un fournisseur... » en tête de liste crée le fournisseur dans la base des achats. L'image peut être un modèle SolidCraft (.sc) : MakerCraft en montre l'aperçu enregistré par SolidCraft.", &self.page_aide)
    }

    fn libelle_fin(&self) -> String {
        "Enregistrer".to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(780.0, 640.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pince_reliee_aux_outils() {
        let a = Accessory { family: "Pinces ER11".into(), name: "Pince 3,175".into(), diameter_mm: Some(3.175), ..Accessory::default() };
        let f = FicheAccessoire::new(a, vec![], vec![], vec![(1, Some(3.175)), (2, Some(6.0)), (3, Some(3.175))], None);
        assert_eq!(f.utilise_par(), "T1, T3");
        assert_eq!(f.etapes().len(), 1);
    }
}
