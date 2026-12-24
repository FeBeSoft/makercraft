//! Fiche d'un outil du magasin, en deux variantes arrêtées avec Manu (06/12/2026) :
//! A, par défaut : en-tête, cinq tuiles, onglets Généralités / Paramètres d'usinage /
//! Historique, image à droite dans Généralités (photo de l'outil, sinon son dessin coté) ;
//! B, compacte : vignette dans le bandeau du titre, puis les cartes.
//! Dans les deux, les commandes de l'outil (Accessible, Modifier, Casse, Fiche PDF, Étiquette) sont à
//! droite de la ligne du numéro (demande de Manu, 06/12).
//! La coche « Affichage compact », en bas à gauche de l'atelier, choisit la variante ; le choix
//! est gardé dans les préférences.

use makercraft_langue::unites;
use std::collections::BTreeMap;
use std::path::PathBuf;

use eframe::egui::{self, Align2, CornerRadius, RichText, Sense, Stroke, Ui, vec2};
use makercraft_langue::{n, t, tc, tf};
use makercraft_assistant_reception::dessin;
use makercraft_assistant_reception::formes::Formes;
use makercraft_assistant_reception::magasin::longueur_totale;
use makercraft_assistant_ui::Style;
use makercraft_tooldb::{CutParams, Move, State, StockItem, Tool};

use super::documents::Voulu;
use super::images;
use super::{Outils, PUPILS_TIP, Request, hours, mm, move_line, wear_bar};
use crate::icons::Icon;
use crate::prefs::Prefs;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Onglets de la fiche A.
const ONGLETS: [&str; 3] = [n!("Généralités"), n!("Paramètres d'usinage"), n!("Historique")];

/// Paramètres de coupe calculés pour un outil et une machine, par matière.
pub(super) struct Params {
    numero: u32,
    machine: String,
    lignes: Vec<(String, Option<CutParams>)>,
}

/// Cotes de l'outil pour son dessin (codes de la table des formes).
fn valeurs(t: &Tool, it: &StockItem) -> BTreeMap<String, f64> {
    let d1 = t.diameter_mm.max(0.1);
    let mut v = BTreeMap::new();
    v.insert("D1".to_owned(), d1);
    v.insert("D2".to_owned(), t.shank_mm.unwrap_or(d1));
    v.insert("L2".to_owned(), t.flute_length_mm.unwrap_or(d1 * 3.0));
    v.insert("L1".to_owned(), longueur_totale(it).unwrap_or(38.0));
    v.insert("A".to_owned(), t.angle_deg.unwrap_or(60.0));
    v.insert("D3".to_owned(), t.tip_diameter_mm.unwrap_or(0.1));
    v.insert("R1".to_owned(), if t.kind == "ballnose" { d1 / 2.0 } else { 0.5 });
    v.insert("Z".to_owned(), f64::from(t.flutes));
    v
}

/// Photo de l'outil : celle de la fiche, sinon `photos/T<n>.*` du dossier des outils.
pub(super) fn photo(it: &StockItem) -> PathBuf {
    if !it.photo.is_empty() {
        return PathBuf::from(&it.photo);
    }
    let dir = Prefs::dir().join("outils").join("photos");
    ["png", "jpg", "jpeg", "webp"].iter().map(|e| dir.join(format!("T{}.{e}", it.number))).find(|p| p.is_file()).unwrap_or_default()
}

fn tuile(ui: &mut Ui, pal: &Palette, titre: &str, valeur: &str, sous: &str, alerte: bool, w: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 74.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(8), pal.card);
    p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, if alerte { pal.warn } else { pal.card_line }), egui::StrokeKind::Inside);
    p.text(r.left_top() + vec2(12.0, 9.0), Align2::LEFT_TOP, titre, theme::regular(11.5), pal.weak);
    p.text(r.left_top() + vec2(12.0, 26.0), Align2::LEFT_TOP, valeur, theme::bold(20.0), if alerte { pal.warn } else { pal.text });
    p.text(r.left_bottom() + vec2(12.0, -8.0), Align2::LEFT_BOTTOM, sous, theme::regular(11.0), pal.weak);
}

fn onglet(ui: &mut Ui, pal: &Palette, t: &str, on: bool) -> bool {
    let font = if on { theme::bold(13.5) } else { theme::regular(13.5) };
    let g = ui.painter().layout_no_wrap(t.to_owned(), font, if on { pal.text } else { pal.weak });
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 32.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, t));
    let p = ui.painter();
    if resp.hovered() && !on {
        p.rect_filled(r.shrink2(vec2(0.0, 3.0)), CornerRadius::same(6), pal.hover);
    }
    p.galley(egui::pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, pal.text);
    if on {
        p.rect_filled(
            egui::Rect::from_min_max(egui::pos2(r.left() + 4.0, r.bottom() - 2.0), egui::pos2(r.right() - 4.0, r.bottom())),
            CornerRadius::same(1),
            pal.orange,
        );
    }
    resp.clicked()
}

impl Outils {
    /// Fiche de l'outil choisi, variante A ou B.
    pub(super) fn fiche_ui(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>, compacte: bool) {
        let Some(it) = self.selected().cloned() else {
            ui.label(RichText::new(t!("Aucun outil choisi.")).color(pal.weak));
            return;
        };
        let tool = self.tool_of(&it).cloned();
        if compacte {
            self.fiche_b(ui, pal, req, &it, tool.as_ref());
        } else {
            self.fiche_a(ui, pal, req, &it, tool.as_ref());
        }
    }

    fn geometrie(t: Option<&Tool>) -> String {
        let Some(t) = t else { return String::new() };
        let mut g = tf!("Ø {} · {} dent(s)", unites::nombre(t.diameter_mm), t.flutes);
        if let Some(q) = t.shank_mm {
            g.push_str(&tf!(" · queue {}", unites::nombre(q)));
        }
        g
    }

    fn fin_de_stock(ui: &mut Ui, pal: &Palette, it: &StockItem) {
        if it.end_of_stock {
            let rep = it.replaced_by.map(|n| tf!(" Remplacé par T{n}.")).unwrap_or_default();
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, &tf!("Fin de stock : plus réapprovisionné, numéro jamais redonné.{rep}"));
            ui.add_space(6.0);
        }
    }

    /// Image de l'outil dans `r` : photo, sinon dessin coté de sa forme.
    fn image_outil(&mut self, ui: &mut Ui, pal: &Palette, r: egui::Rect, it: &StockItem, tool: Option<&Tool>, cotes: bool) {
        let p = ui.painter_at(r);
        p.rect_filled(r, CornerRadius::same(10), pal.panel);
        if let Some(tex) = self.images.get(ui.ctx(), &photo(it)) {
            images::peindre(&p, r.shrink(10.0), &tex);
            return;
        }
        let Some(t) = tool else { return };
        let formes = Formes::integrees();
        let Some(f) = formes.par_type(&t.kind).and_then(|i| formes.forme.get(i)) else { return };
        let st = if pal.dark { Style::SOMBRE } else { Style::CLAIR };
        let codes: Vec<String> = if cotes { f.cotes.clone() } else { Vec::new() };
        dessin::outil(&p, r.shrink(12.0), f.profil, &valeurs(t, it), &codes, None, &st);
    }

    fn infos(ui: &mut Ui, pal: &Palette, it: &StockItem) {
        egui::Grid::new(("outils-kv", it.number)).num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
            let tiret = |s: &str| if s.is_empty() { "-".to_owned() } else { s.to_owned() };
            let rows = [
                (t!("Numéro personnel"), tiret(&it.perso_no)),
                (t!("Seuil de réappro"), tf!("{} neuf(s) minimum{}", it.threshold, if it.below_threshold() { t!(" · à commander") } else { "" })),
                (t!("Référence"), tiret(&it.maker_ref)),
                (t!("Fournisseur"), tiret(&it.supplier)),
                (t!("Prix"), makercraft_langue::monnaie::prix_court(it.price_eur)),
                (t!("Pince requise"), it.collet_mm.map_or("-".to_owned(), |c| unites::texte(format!("ER11 {} mm", mm(c))))),
                (t!("Remarque"), tiret(&it.note)),
            ];
            for (k, v) in rows {
                ui.label(RichText::new(k).color(pal.weak));
                ui.label(v);
                ui.end_row();
            }
        });
    }

    fn compteurs(ui: &mut Ui, pal: &Palette, it: &StockItem) {
        ui.horizontal(|ui| {
            for s in State::ALL {
                ui.vertical(|ui| {
                    ui.set_width(90.0);
                    ui.label(RichText::new(it.count(s).to_string()).font(theme::bold(22.0)));
                    ui.label(RichText::new(s.label()).size(12.0).color(pal.weak));
                });
            }
        });
        ui.add_space(6.0);
        wear_bar(ui, pal, it.wear(), ui.available_width(), 9.0);
        ui.label(
            RichText::new(tf!(
                "Usure probable de l'exemplaire en service : {:.0} % ({} sur {} estimées) · {} de coupe en tout",
                it.wear() * 100.0,
                hours(it.service_min),
                hours(it.life()),
                hours(it.total_min)
            ))
            .size(12.0)
            .color(pal.weak),
        );
        ui.label(
            RichText::new(tf!("Reste environ {} à la vitesse conseillée ; couper 20 % plus vite use deux fois plus.", hours(it.left())))
                .size(12.0)
                .color(pal.weak),
        );
    }

    fn historique(&self, ui: &mut Ui, pal: &Palette, n: u32) {
        let moves: Vec<&Move> = self.moves.iter().filter(|m| m.number == n).collect();
        if moves.is_empty() {
            ui.label(RichText::new(t!("Aucun mouvement récent.")).color(pal.weak));
        }
        for m in moves {
            ui.label(move_line(m));
        }
    }

    /// En-tête de la fiche : (vignette), numéro, nom, géométrie ; à droite de la ligne, les
    /// commandes de l'outil (Accessible, Modifier, Casse, Fiche PDF, Étiquette) ; filet orange, fin de stock.
    fn entete(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>, it: &StockItem, tool: Option<&Tool>, vignette: bool) {
        ui.horizontal(|ui| {
            if vignette {
                let (vr, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                self.image_outil(ui, pal, vr, it, tool, false);
            }
            ui.label(RichText::new(format!("T{}", it.number)).font(theme::bold(26.0)).color(pal.orange));
            ui.vertical(|ui| {
                let mut job = egui::text::LayoutJob::simple_singleline(makercraft_langue::banque(&it.name).to_owned(), theme::bold(18.0), pal.text);
                job.wrap.max_width = (ui.available_width() - 580.0).max(120.0);
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                ui.label(job).on_hover_text(makercraft_langue::banque(&it.name));
                let mut g = Self::geometrie(tool);
                if !it.perso_no.is_empty() {
                    g.push_str(&tf!(" · n° perso {}", it.perso_no));
                }
                ui.label(RichText::new(g).color(pal.weak));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::button(ui, pal, Some(Icon::Export), t!("Étiquette"), Kind::Plain, true)
                    .on_hover_text(t!("Étiquette de 50 x 25 mm, à imprimer ou enregistrer en PDF"))
                    .clicked()
                {
                    self.doc_voulu = Some(Voulu::Etiquette(it.number));
                }
                if widgets::button(ui, pal, Some(Icon::Export), t!("Fiche PDF"), Kind::Plain, true)
                    .on_hover_text(t!("Aperçu de la fiche, à imprimer ou enregistrer"))
                    .clicked()
                {
                    self.doc_voulu = Some(Voulu::Fiche(it.number));
                }
                let vivants = it.count(State::Service) + it.count(State::Use) + it.count(State::Neuf);
                if widgets::button(ui, pal, Some(Icon::Warn), t!("Casse..."), Kind::Danger, vivants > 0).on_hover_text(t!("Casse ou remplacement")).clicked()
                {
                    self.ouvrir_casse(it.number);
                }
                if widgets::button(ui, pal, Some(Icon::IdCard), t!("Modifier"), Kind::Plain, true).clicked() {
                    self.ouvrir_fiche(it.clone());
                }
                ui.add_space(4.0);
                let mut on = it.pupils;
                if widgets::switch(ui, pal, &mut on, t!("Accessible aux élèves")).on_hover_text(t!(PUPILS_TIP)).changed() {
                    self.set_pupils(req, it.number, on);
                }
                ui.label(RichText::new(if it.pupils { t!("Accessible") } else { t!("Réservé") }).color(if it.pupils { pal.text } else { pal.weak }))
                    .on_hover_text(t!(PUPILS_TIP));
            });
        });
        let r = ui.available_rect_before_wrap();
        ui.painter().hline(r.x_range(), r.top() + 2.0, Stroke::new(2.0, pal.orange));
        ui.add_space(10.0);
        Self::fin_de_stock(ui, pal, it);
    }

    /// Zone restante de `ui`, réservée, avec un Ui enfant qui la remplit.
    fn reste(ui: &mut Ui) -> (egui::Rect, Ui) {
        let zone = ui.available_rect_before_wrap();
        ui.allocate_rect(zone, Sense::hover());
        let enfant = ui.new_child(egui::UiBuilder::new().max_rect(zone));
        (zone, enfant)
    }

    /// Fiche A. En-tête, tuiles et onglets restent en place ; seule la zone sous les onglets
    /// défile (et seulement si son contenu ne tient pas). L'aperçu de l'outil n'est que dans
    /// l'onglet Généralités, ancré à droite.
    fn fiche_a(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>, it: &StockItem, tool: Option<&Tool>) {
        self.entete(ui, pal, req, it, tool, false);
        let tw = ((ui.available_width() - 4.0 * 8.0) / 5.0).max(60.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            tuile(ui, pal, t!("Stock"), &format!("{} / {}", it.count(State::Neuf), it.usable()), t!("neufs / utilisables"), it.below_threshold(), tw);
            tuile(ui, pal, t!("Usure"), &format!("{:.0} %", it.wear() * 100.0), t!("exemplaire en service"), it.wear() > 0.85, tw);
            tuile(ui, pal, tc!("durée", "Coupe"), &hours(it.total_min), t!("en tout"), false, tw);
            tuile(
                ui,
                pal,
                t!("Seuil"),
                &it.threshold.to_string(),
                if it.below_threshold() { t!("à commander") } else { t!("neufs minimum") },
                it.below_threshold(),
                tw,
            );
            tuile(ui, pal, t!("Prix"), &makercraft_langue::monnaie::prix_court(it.price_eur), t!("unitaire TTC"), false, tw);
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (k, t) in ONGLETS.iter().enumerate() {
                if onglet(ui, pal, t!(t), self.fiche_tab == k) {
                    self.fiche_tab = k;
                }
            }
        });
        let lr = ui.available_rect_before_wrap();
        ui.painter().hline(lr.x_range(), lr.top(), Stroke::new(1.0, pal.card_line));
        ui.add_space(8.0);
        let (zone, mut z) = Self::reste(ui);
        match self.fiche_tab {
            0 => {
                // aperçu : deux tiers de l'ancienne largeur, ancré en haut à droite
                let img_w = if zone.width() > 640.0 { (zone.width() * 0.23).min(240.0) } else { 0.0 };
                let marge = if img_w > 0.0 { 14.0 } else { 0.0 };
                let gauche = egui::Rect::from_min_max(zone.min, egui::pos2(zone.right() - img_w - marge, zone.bottom()));
                let mut g = z.new_child(egui::UiBuilder::new().max_rect(gauche));
                egui::ScrollArea::both().id_salt("fiche-generalites").auto_shrink([false, false]).show(&mut g, |ui| {
                    widgets::card(ui, pal, Some(t!("Magasin")), |ui| {
                        Self::compteurs(ui, pal, it);
                        ui.add_space(6.0);
                        Self::infos(ui, pal, it);
                    });
                });
                if img_w > 0.0 {
                    let ir = egui::Rect::from_min_size(egui::pos2(zone.right() - img_w, zone.top()), vec2(img_w, (img_w * 1.9).min(zone.height())));
                    self.image_outil(&mut z, pal, ir, it, tool, true);
                }
            }
            1 => {
                egui::ScrollArea::both().id_salt("fiche-params-defil").auto_shrink([false, false]).show(&mut z, |ui| self.params_ui(ui, pal, it));
            }
            _ => {
                egui::ScrollArea::both().id_salt("fiche-historique").auto_shrink([false, false]).show(&mut z, |ui| {
                    widgets::card(ui, pal, Some(t!("Historique")), |ui| self.historique(ui, pal, it.number));
                });
            }
        }
    }

    /// Fiche B, compacte : le bandeau du titre reste en place, les cartes défilent dessous.
    fn fiche_b(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>, it: &StockItem, tool: Option<&Tool>) {
        self.entete(ui, pal, req, it, tool, true);
        let (_, mut z) = Self::reste(ui);
        egui::ScrollArea::both().id_salt("fiche-compacte").auto_shrink([false, false]).show(&mut z, |ui| {
            widgets::card(ui, pal, Some(t!("Magasin")), |ui| {
                Self::compteurs(ui, pal, it);
                ui.add_space(6.0);
                Self::infos(ui, pal, it);
            });
            ui.add_space(10.0);
            widgets::card(ui, pal, Some(t!("Historique")), |ui| self.historique(ui, pal, it.number));
        });
    }

    /// Paramètres de coupe proposés par matière, pour une machine de la banque.
    fn params_ui(&mut self, ui: &mut Ui, pal: &Palette, it: &StockItem) {
        let Some(db) = &self.db else { return };
        let machines = db.machines().unwrap_or_default();
        if self.fiche_machine.is_empty() || !machines.iter().any(|m| m.id == self.fiche_machine) {
            self.fiche_machine = machines.first().map(|m| m.id.clone()).unwrap_or_default();
        }
        let a_jour = self.params.as_ref().is_some_and(|p| p.numero == it.number && p.machine == self.fiche_machine);
        if !a_jour {
            let lignes = db
                .materials()
                .unwrap_or_default()
                .into_iter()
                .map(|(cle, nom)| (nom, db.suggest(&it.tool_id, &cle, &self.fiche_machine).ok().flatten()))
                .collect();
            self.params = Some(Params { numero: it.number, machine: self.fiche_machine.clone(), lignes });
        }
        widgets::card(ui, pal, Some(t!("Paramètres d'usinage")), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("Classe de machine")).color(pal.weak));
                let nom = machines.iter().find(|m| m.id == self.fiche_machine).map_or("-", |m| makercraft_langue::banque(&m.name));
                egui::ComboBox::from_id_salt("fiche-machine").width(260.0).selected_text(nom).show_ui(ui, |ui| {
                    for m in &machines {
                        ui.selectable_value(&mut self.fiche_machine, m.id.clone(), makercraft_langue::banque(&m.name));
                    }
                });
            });
            ui.add_space(6.0);
            let Some(p) = &self.params else { return };
            if p.lignes.iter().all(|(_, c)| c.is_none()) {
                ui.label(RichText::new(t!("Pas de calcul pour ce type d'outil : les valeurs se règlent dans la bibliothèque d'outils.")).color(pal.weak));
                return;
            }
            egui::Grid::new("fiche-params").num_columns(6).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
                for h in [t!("Matière"), tc!("broche", "Rotation"), t!("Avance"), t!("Plongée"), t!("Passe"), t!("Recouvrement")] {
                    ui.label(RichText::new(h).size(12.0).color(pal.weak));
                }
                ui.end_row();
                for (nom, c) in &p.lignes {
                    let Some(c) = c else { continue };
                    ui.label(nom);
                    ui.label(tf!("{:.0} tr/min", c.rpm));
                    ui.label(unites::texte(format!("{:.0} mm/min", c.feed_mm_min)));
                    ui.label(unites::texte(format!("{:.0} mm/min", c.plunge_mm_min)));
                    ui.label(unites::texte(format!("{} mm", mm(c.stepdown_mm))));
                    ui.label(c.stepover_mm.map_or("-".to_owned(), |s| unites::texte(format!("{} mm", mm(s)))));
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(t!("Valeurs proposées par la banque (vos valeurs éprouvées d'abord, sinon le calcul). À ajuster au premier essai."))
                    .size(12.0)
                    .color(pal.weak),
            );
        });
    }
}
