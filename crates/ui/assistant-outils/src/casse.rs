//! Casse, usure ou remise en service d'un outil du magasin.

use eframe::egui::{self, Color32, Painter, Rect, Stroke, Ui, Vec2, pos2, vec2};
use makercraft_langue::{n, t};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_tooldb::{BREAK_CAUSES, MoveKind};

/// Ce qui peut arriver à un outil, dans l'ordre affiché.
const CHOIX: [(MoveKind, &str); 5] = [
    (MoveKind::Casse, n!("Cassé : en service vers rebut, un neuf est monté")),
    (MoveKind::Usure, n!("Usé : en service vers usés, un neuf est monté")),
    (MoveKind::RemiseEnService, n!("Remis en service : un usé reprend du service")),
    (MoveKind::MiseEnService, n!("Mise en service : un neuf est monté")),
    (MoveKind::Rebut, n!("Mise au rebut d'un usé")),
];

pub struct Casse {
    pub numero: u32,
    nom: String,
    pub kind: MoveKind,
    pub note: String,
    /// Cause d'une casse : index dans `BREAK_CAUSES`.
    pub cause: Option<usize>,
    page_aide: Option<String>,
}

impl Casse {
    pub fn new(numero: u32, nom: &str, page_aide: Option<String>) -> Self {
        Self { numero, nom: nom.to_owned(), kind: MoveKind::Casse, note: String::new(), cause: None, page_aide }
    }

    /// Cause retenue pour les statistiques (vide hors casse ou si rien n'est choisi).
    pub fn cause_txt(&self) -> &'static str {
        if self.kind == MoveKind::Casse { self.cause.and_then(|i| BREAK_CAUSES.get(i)).copied().unwrap_or("") } else { "" }
    }
}

impl Assistant for Casse {
    fn titre(&self) -> String {
        t!("Casse ou remplacement").to_owned()
    }

    fn icone(&self, p: &Painter, r: Rect, c: Color32) {
        let s = Stroke::new(1.8, c);
        let (h, g, d) = (pos2(r.center().x, r.top() + 1.0), pos2(r.left() + 1.0, r.bottom() - 2.0), pos2(r.right() - 1.0, r.bottom() - 2.0));
        p.line_segment([h, g], s);
        p.line_segment([g, d], s);
        p.line_segment([d, h], s);
        p.line_segment([pos2(r.center().x, r.top() + 7.0), pos2(r.center().x, r.bottom() - 7.0)], s);
        p.circle_filled(pos2(r.center().x, r.bottom() - 4.5), 1.2, c);
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("casse", &format!("T{} {}", self.numero, self.nom), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Dis ce qui arrive à l'outil : les quantités du magasin et la liste d'achat suivent.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        champs::groupe(ui, st, t!("Ce qui arrive"), |ui| {
            for (k, t) in CHOIX {
                ui.radio_value(&mut self.kind, k, t!(t));
            }
        });
        if self.kind == MoveKind::Casse {
            champs::groupe(ui, st, t!("Cause de la casse"), |ui| {
                let texte = self.cause.and_then(|i| BREAK_CAUSES.get(i)).map_or(t!("choisir (pour les statistiques)"), |k| t!(k));
                egui::ComboBox::from_id_salt("casse-cause").width(320.0).selected_text(texte).show_ui(ui, |ui| {
                    for (i, k) in BREAK_CAUSES.iter().enumerate() {
                        ui.selectable_value(&mut self.cause, Some(i), t!(*k));
                    }
                });
            });
        }
        champs::groupe(ui, st, t!("Remarque"), |ui| {
            champs::texte(ui, &mut self.note, t!("facultatif, ex. séance 4e B, fraise neuve"), ui.available_width().min(460.0));
        });
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide(t!("La cause d'une casse sert aux statistiques de l'atelier (onglet Casses). Sous le seuil de réappro, l'outil passe dans la liste d'achat."), &self.page_aide)
    }

    fn libelle_fin(&self) -> String {
        t!("Enregistrer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(660.0, 500.0)
    }
}
