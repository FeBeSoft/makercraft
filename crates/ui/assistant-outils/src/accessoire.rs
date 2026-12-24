//! Fiche d'un accessoire : pince, écrou, clé, réduction... Un nouvel accessoire se saisit en
//! trois étapes (fiche avec son image, stock, achat) ; une modification tient sur une page.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, ColorImage, CornerRadius, Painter, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2};
use makercraft_langue::{n, t};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_tooldb::{ACCESSORY_FAMILIES, Accessory, bibliotheque};

/// Libellé de la première ligne de la liste des fournisseurs.
const AJOUTER: &str = n!("Ajouter un fournisseur...");

pub struct FicheAccessoire {
    pub a: Accessory,
    /// Fournisseurs de la base des achats.
    fournisseurs: Vec<String>,
    /// Modèles de la bibliothèque (.sc).
    modeles: Vec<PathBuf>,
    /// Dossier de la bibliothèque : modèle par défaut de la famille, pour l'aperçu.
    dossier: Option<PathBuf>,
    /// Outils du magasin et Ø de pince requis, pour « Utilisé par ».
    outils: Vec<(u32, Option<f64>)>,
    /// Nom du fournisseur en cours de création.
    nouveau: Option<String>,
    /// Aperçu affiché : fichier et texture (aucune si illisible).
    apercu: Option<(PathBuf, Option<TextureHandle>)>,
    /// Demandes à traiter par l'appli à l'image suivante : fournisseur à créer, image changée,
    /// suppression de l'accessoire.
    pub ajout_fournisseur: Option<String>,
    pub image_changee: Option<PathBuf>,
    pub supprimer: bool,
    page_aide: Option<String>,
}

impl FicheAccessoire {
    pub fn new(a: Accessory, fournisseurs: Vec<String>, modeles: Vec<PathBuf>, outils: Vec<(u32, Option<f64>)>, page_aide: Option<String>) -> Self {
        Self { a, fournisseurs, modeles, dossier: None, outils, nouveau: None, apercu: None, ajout_fournisseur: None, image_changee: None, supprimer: false, page_aide }
    }

    /// Dossier de la bibliothèque, pour montrer le modèle de la famille quand l'accessoire
    /// n'a pas d'image à lui.
    pub fn bibliotheque(mut self, dir: PathBuf) -> Self {
        self.dossier = Some(dir);
        self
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

    fn nouveau_acc(&self) -> bool {
        self.a.id == 0
    }

    fn utilise_par(&self) -> String {
        let Some(d) = self.a.diameter_mm else { return t!("aucun outil (calculé d'après les pinces requises)").to_owned() };
        let t: Vec<String> = self.outils.iter().filter(|(_, c)| c.is_some_and(|c| (c - d).abs() < 0.01)).map(|(n, _)| format!("T{n}")).collect();
        if t.is_empty() { t!("aucun outil du magasin").to_owned() } else { t.join(", ") }
    }

    /// Fichier montré en aperçu : l'image de l'accessoire, sinon le modèle de sa famille.
    fn fichier_apercu(&self) -> PathBuf {
        if !self.a.image.is_empty() {
            return PathBuf::from(&self.a.image);
        }
        self.dossier.as_ref().and_then(|d| bibliotheque::modele_famille(d, &self.a.family)).unwrap_or_default()
    }

    fn texture(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        let f = self.fichier_apercu();
        if self.apercu.as_ref().is_none_or(|(p, _)| *p != f) {
            let sc = f.extension().is_some_and(|e| e.eq_ignore_ascii_case("sc"));
            let octets = if f.as_os_str().is_empty() {
                None
            } else if sc {
                bibliotheque::apercu_3d(&f)
            } else {
                std::fs::read(&f).ok()
            };
            let tex = octets.and_then(|o| image::load_from_memory(&o).ok()).map(|img| {
                let img = img.thumbnail(640, 640).to_rgba8();
                let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                ctx.load_texture(format!("acc-apercu-{}", f.to_string_lossy()), ci, TextureOptions::LINEAR)
            });
            self.apercu = Some((f, tex));
        }
        self.apercu.as_ref().and_then(|(_, t)| t.clone())
    }

    fn groupe_accessoire(&mut self, ui: &mut Ui, st: &Style) {
        let largeur = 210.0;
        champs::groupe(ui, st, t!("Accessoire"), |ui| {
            champs::ligne(ui, st, t!("Famille"), |ui| {
                egui::ComboBox::from_id_salt("acc-famille").width(largeur).selected_text(t!(&self.a.family)).show_ui(ui, |ui| {
                    for f in ACCESSORY_FAMILIES {
                        ui.selectable_value(&mut self.a.family, f.to_owned(), t!(f));
                    }
                });
            });
            champs::ligne(ui, st, t!("Nom"), |ui| champs::texte(ui, &mut self.a.name, t!("ex. Pince ER11 Ø 3,175"), largeur));
            if self.a.family == "Pinces ER11" {
                let mut d = self.a.diameter_mm.unwrap_or(3.175);
                let r = champs::ligne(ui, st, t!("Ø de la pince"), |ui| champs::nombre(ui, &mut d, 0.5, 7.0, "mm"));
                if r.changed() || self.a.diameter_mm.is_none() {
                    self.a.diameter_mm = Some(d);
                }
            }
            champs::ligne(ui, st, t!("Remarque"), |ui| champs::texte(ui, &mut self.a.note, "", largeur));
            let utilise = self.utilise_par();
            champs::ligne(ui, st, t!("Utilisé par"), |ui| ui.label(RichText::new(utilise).color(st.faible)));
        });
    }

    fn groupe_image(&mut self, ui: &mut Ui, st: &Style) {
        let largeur = 210.0;
        champs::groupe(ui, st, t!("Image ou modèle"), |ui| {
            champs::ligne(ui, st, t!("Modèle de la bibliothèque"), |ui| {
                let courant = self.modeles.iter().find(|p| p.to_string_lossy() == self.a.image.as_str()).and_then(|p| p.file_name()).map_or(t!("aucun").to_owned(), |n| n.to_string_lossy().into_owned());
                egui::ComboBox::from_id_salt("acc-biblio").width(largeur).selected_text(courant).show_ui(ui, |ui| {
                    for p in &self.modeles {
                        let nom = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if ui.selectable_label(p.to_string_lossy() == self.a.image.as_str(), nom).clicked() {
                            self.a.image = p.to_string_lossy().into_owned();
                        }
                    }
                });
            });
            champs::ligne(ui, st, t!("Fichier"), |ui| {
                let nom = Path::new(&self.a.image).file_name().map_or(t!("aucun").to_owned(), |n| n.to_string_lossy().into_owned());
                ui.label(RichText::new(nom).color(st.faible));
                if champs::bouton(ui, st, t!("Choisir..."), false, true).clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter(t!("Image ou modèle SolidCraft"), &["png", "jpg", "jpeg", "webp", "sc"]).pick_file()
                {
                    self.a.image = p.to_string_lossy().into_owned();
                    self.image_changee = Some(p);
                }
                if !self.a.image.is_empty() && champs::bouton(ui, st, t!("Retirer"), false, true).clicked() {
                    self.a.image.clear();
                }
            });
        });
    }

    fn groupe_stock(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, t!("Stock"), |ui| {
            champs::ligne(ui, st, t!("Quantité en stock"), |ui| champs::entier(ui, &mut self.a.qty, 0, 500, ""));
            champs::ligne(ui, st, t!("Seuil de réappro"), |ui| champs::entier(ui, &mut self.a.threshold, 0, 100, "")).on_hover_text(t!("0 : pas de suivi"));
        });
    }

    fn groupe_achat(&mut self, ui: &mut Ui, st: &Style) {
        let largeur = 210.0;
        champs::groupe(ui, st, t!("Achat"), |ui| {
            champs::ligne(ui, st, t!("Référence"), |ui| champs::texte(ui, &mut self.a.maker_ref, "", largeur));
            champs::ligne(ui, st, t!("Fournisseur"), |ui| {
                let texte = if self.a.supplier.is_empty() { t!("choisir...").to_owned() } else { self.a.supplier.clone() };
                egui::ComboBox::from_id_salt("acc-fournisseur").width(largeur).selected_text(texte).show_ui(ui, |ui| {
                    if ui.selectable_label(self.nouveau.is_some(), RichText::new(t!(AJOUTER)).color(st.accent)).clicked() {
                        self.nouveau = Some(String::new());
                    }
                    ui.separator();
                    if ui.selectable_label(self.a.supplier.is_empty(), t!("aucun")).clicked() {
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
                champs::ligne(ui, st, t!("Nouveau fournisseur"), |ui| {
                    champs::texte(ui, n, t!("Nom du fournisseur"), 200.0);
                    ajouter = champs::bouton(ui, st, t!("Ajouter"), false, !n.trim().is_empty()).clicked();
                });
                if ajouter {
                    self.ajout_fournisseur = Some(n.trim().to_owned());
                }
            }
            champs::ligne(ui, st, t!("Prix unitaire TTC"), |ui| champs::prix(ui, &mut self.a.price_eur));
        });
    }
}

impl Assistant for FicheAccessoire {
    fn titre(&self) -> String {
        if self.nouveau_acc() { t!("Nouvel accessoire") } else { t!("Modifier l'accessoire") }.to_owned()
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
        if self.nouveau_acc() {
            return vec![Etape::new("fiche", t!("Fiche"), true), Etape::new("stock", t!("Stock"), true), Etape::new("achat", t!("Achat"), true)];
        }
        let nom = if self.a.name.trim().is_empty() { self.a.family.clone() } else { self.a.name.trim().to_owned() };
        vec![Etape::new("accessoire", &nom, true)]
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "fiche" => t!("Famille, nom et image. Une pince ER11 se relie toute seule aux outils dont la queue a son Ø."),
            "stock" => t!("Combien en as-tu, et à partir de combien faut-il en racheter ?"),
            "achat" => t!("Où l'acheter et à quel prix : ces valeurs servent à la liste d'achat."),
            _ => t!("Fiche, stock et achat. Une pince ER11 se relie toute seule aux outils dont la queue a son Ø."),
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        match etape {
            "fiche" => {
                self.groupe_accessoire(ui, st);
                self.groupe_image(ui, st);
            }
            "stock" => self.groupe_stock(ui, st),
            "achat" => self.groupe_achat(ui, st),
            _ => {
                self.groupe_accessoire(ui, st);
                self.groupe_stock(ui, st);
                self.groupe_achat(ui, st);
                self.groupe_image(ui, st);
                ui.add_space(6.0);
                if champs::bouton(ui, st, t!("Supprimer cet accessoire"), false, true).on_hover_text(t!("Supprime la fiche ; les outils ne sont pas touchés")).clicked() {
                    self.supprimer = true;
                }
            }
        }
    }

    fn a_illustration(&self, etape: &str) -> bool {
        matches!(etape, "fiche" | "accessoire")
    }

    fn illustration(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let r = ui.available_rect_before_wrap();
        ui.allocate_rect(r, Sense::hover());
        let cadre = Rect::from_min_size(r.min, vec2(r.width(), r.width().min(r.height())));
        let p = ui.painter_at(r);
        p.rect_filled(cadre, CornerRadius::same(10), st.champ);
        match self.texture(ui.ctx()) {
            Some(t) => {
                let s = t.size_vec2();
                let zone = cadre.shrink(10.0);
                let k = (zone.width() / s.x).min(zone.height() / s.y);
                p.image(t.id(), Rect::from_center_size(zone.center(), s * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                p.text(cadre.center(), egui::Align2::CENTER_CENTER, t!("Pas d'image"), egui::FontId::proportional(13.0), st.faible);
            }
        }
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        (matches!(etape, "fiche" | "accessoire") && self.a.name.trim().is_empty()).then(|| t!("Donne un nom à l'accessoire.").to_owned())
    }

    fn aide(&self, etape: &str) -> Aide {
        let t = match etape {
            "stock" => t!("Le seuil déclenche l'ajout à la liste d'achat quand le stock passe dessous ; 0 pour ne pas suivre cet accessoire."),
            "achat" => t!("« Ajouter un fournisseur... » en tête de liste crée le fournisseur dans la base des achats."),
            _ => t!("L'image peut être une photo ou un modèle SolidCraft (.sc) : MakerCraft en montre l'aperçu enregistré par SolidCraft. Sans image, c'est le modèle de la famille qui s'affiche."),
        };
        crate::aide(t, &self.page_aide)
    }

    fn libelle_fin(&self) -> String {
        t!("Enregistrer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        if self.nouveau_acc() { vec2(940.0, 620.0) } else { vec2(940.0, 660.0) }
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
        assert_eq!(f.etapes().len(), 3);
        let m = FicheAccessoire::new(Accessory { id: 4, ..Accessory::default() }, vec![], vec![], vec![], None);
        assert_eq!(m.etapes().len(), 1);
    }
}
