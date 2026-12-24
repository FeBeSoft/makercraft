//! Étape Machine : tableau des outils que la machine choisie peut prendre, à la place de la
//! vue 3D. Magasin (numéro T et pince), puis profil de la machine, puis reste de la banque,
//! sans ceux trop gros pour la broche ; vitesses proposées pour la matière du brut.

use eframe::egui::{self, CornerRadius, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use makercraft_langue::{t, tf, unites};
use makercraft_assistant_parcours::OutilDispo;
use makercraft_cam::gcode::num;
use makercraft_tooldb::ToolDb;

use super::Cnc;
use super::outillage::{self, Rang};
use crate::icons::Icon;
use crate::theme::{self, Palette};
use crate::widgets;

/// Ce que montre le tableau.
#[derive(Debug, Clone, Default)]
pub struct Table {
    pub lignes: Vec<(Rang, OutilDispo)>,
    /// Outils écartés : trop gros pour la broche.
    pub trop_gros: usize,
    /// Outils écartés : sans vitesses pour la matière choisie.
    pub hors_matiere: usize,
    /// Aucune vitesse pour cette matière : l'atelier est montré sans vitesses.
    pub aucune_vitesse: bool,
    /// Machine pas choisie : nom de la machine de la banque prise à sa place.
    pub machine_prise: Option<String>,
    pub erreur: Option<String>,
}

pub static VIDE: Table = Table { lignes: Vec::new(), trop_gros: 0, hors_matiere: 0, aucune_vitesse: false, machine_prise: None, erreur: None };

impl Table {
    /// `matiere` : la matière est choisie, les outils sans vitesses pour elle sont écartés.
    pub fn lire(db: &ToolDb, dispo: &[OutilDispo], matiere: bool, projet: &makercraft_mkc::Project) -> Result<Self, String> {
        let err = |e: makercraft_tooldb::Error| e.to_string();
        let magasin: Vec<String> = db.stock_items().map_err(err)?.into_iter().map(|f| f.tool_id).collect();
        let banque: Vec<String> = db.tools().map_err(err)?.into_iter().map(|t| t.id).collect();
        let e = outillage::pour_la_machine(dispo, &magasin, &banque, matiere);
        let machine_prise = projet.machine.tooldb_id.is_empty().then(|| {
            let id = outillage::machine(db, projet);
            db.profile(&id).map(|p| p.name).or_else(|_| db.machine(&id).map(|m| m.name)).map_or(id, |n| makercraft_langue::banque(&n).to_owned())
        });
        Ok(Self { lignes: e.lignes, trop_gros: e.trop_gros, hors_matiere: e.hors_matiere, aucune_vitesse: e.aucune_vitesse, machine_prise, erreur: None })
    }

    pub fn erreur(e: String) -> Self {
        Self { erreur: Some(e), ..Self::default() }
    }
}

pub fn show(c: &mut Cnc, ui: &mut Ui, r: Rect, pal: &Palette) {
    let machine = makercraft_langue::banque(&c.project.machine.name).to_owned();
    let matiere = c.project.stock.material.clone();
    let materials = c.tooldb().and_then(|db| db.materials().map_err(|e| e.to_string())).unwrap_or_default();
    let matiere = materials.iter().find(|(k, _)| *k == matiere).map_or(matiere, |(_, l)| l.clone());
    let t = c.table_outils().clone();

    ui.painter().rect_filled(r, CornerRadius::same(10), pal.card);
    ui.painter().rect_stroke(r, CornerRadius::same(10), Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
    let mut cui = ui.new_child(UiBuilder::new().max_rect(r.shrink(12.0)));
    let ui = &mut cui;
    ui.label(RichText::new(t!("Outils disponibles")).font(theme::bold(14.0)).color(pal.text));
    widgets::caption(ui, pal, &tf!("pour {}", if machine.is_empty() { t!("la machine du projet") } else { &machine }));
    if let Some(m) = &t.machine_prise {
        widgets::status_line(ui, pal, Icon::Warn, pal.warn, &tf!("Machine pas choisie (Choisir la machine...) : valeurs de « {m} »."));
    }
    if let Some(e) = &t.erreur {
        widgets::status_line(ui, pal, Icon::Warn, pal.warn, &tf!("Banque d'outils : {e}"));
        return;
    }
    let vitesses = !matiere.is_empty();
    if vitesses {
        widgets::caption(ui, pal, &tf!("Vitesses proposées pour : {matiere}"));
    } else {
        widgets::status_line(ui, pal, Icon::Warn, pal.warn, t!("Matière pas choisie : choisis-la dans la carte Matière, à gauche, pour voir les vitesses."));
    }
    if vitesses && t.aucune_vitesse {
        widgets::status_line(ui, pal, Icon::Warn, pal.warn, t!("La banque n'a de vitesses pour aucun de ces outils dans cette matière."));
    }
    if t.hors_matiere > 0 {
        widgets::status_line(ui, pal, Icon::Info, pal.blue, &tf!("{} outil(s) écarté(s) : pas de vitesses pour cette matière (ou ce type d'outil) dans la banque.", t.hors_matiere));
    }
    if t.trop_gros > 0 {
        widgets::status_line(ui, pal, Icon::Info, pal.blue, &tf!("{} outil(s) écarté(s) : trop gros pour la broche, et aucune pince de l'atelier pour leur queue.", t.trop_gros));
    }
    ui.add_space(6.0);
    if t.lignes.is_empty() {
        ui.label(RichText::new(if vitesses { t!("Aucun outil de cette machine pour cette matière.") } else { t!("Aucun outil pour cette machine.") }).color(pal.weak));
        return;
    }
    if vitesses {
        widgets::caption(ui, pal, &tf!("Avance et plongée en {}, passe en {}.", unites::unite("mm/min"), unites::unite("mm")));
    }
    let banque = t.lignes.iter().filter(|(r, _)| *r == Rang::Banque).count();
    let mut deplier = false;
    ScrollArea::both().id_salt("cnc-table-outils").auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("cnc-table-outils-grille").striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
            let diametre = format!("Ø ({})", unites::unite("mm"));
            let titres: &[&str] = if vitesses { &["T", t!("Outil"), &diametre, t!("Pince"), t!("tr/min"), t!("Avance"), t!("Plongée"), t!("Passe")] } else { &["T", t!("Outil"), &diametre, t!("Pince")] };
            for titre in titres {
                ui.label(RichText::new(*titre).font(theme::bold(12.0)).color(pal.weak));
            }
            ui.end_row();
            let mut rang = None;
            for (r, o) in &t.lignes {
                if rang != Some(*r) {
                    rang = Some(*r);
                    ui.label("");
                    if *r == Rang::Banque {
                        // repliée au départ : l'atelier d'abord, la banque sur demande
                        let texte = format!("{} ({banque}) : {}", r.label(), if c.banque_depliee { t!("masquer") } else { t!("afficher") });
                        let lien = ui.add(egui::Label::new(RichText::new(texte).font(theme::bold(12.5)).color(pal.blue)).sense(Sense::click()));
                        deplier = lien.on_hover_text(t!("Outils de la banque qui ne sont ni au magasin ni dans le profil de la machine")).clicked();
                    } else {
                        ui.label(RichText::new(r.label()).font(theme::bold(12.5)).color(pal.blue));
                    }
                    ui.end_row();
                }
                if *r == Rang::Banque && !c.banque_depliee {
                    continue;
                }
                ligne(ui, pal, o, vitesses);
                ui.end_row();
            }
        });
    });
    if deplier {
        c.banque_depliee = !c.banque_depliee;
    }
}

/// Une avance sans son unité, donnée une fois au-dessus du tableau.
fn vitesse(v: f64) -> String {
    if unites::pouces() { unites::net(v / unites::POUCE, 1) } else { num(v) }
}

fn ligne(ui: &mut Ui, pal: &Palette, o: &OutilDispo, vitesses: bool) {
    let t = &o.outil;
    match t.number {
        Some(n) => widgets::pill(ui, &format!("T{n}"), pal.orange_soft, pal.orange).on_hover_text(t!("Numéro du magasin, repris dans le G-code")),
        None => ui.label(RichText::new("-").color(pal.dim)),
    };
    // un souci (Ø au-dessus du conseillé, pince à prévoir...) : nom en orange, détail en bulle
    let nom = ui.label(RichText::new(makercraft_langue::banque(&t.name)).size(13.0).color(if o.souci.is_some() { pal.warn } else { pal.text }));
    if let Some(s) = &o.souci {
        nom.on_hover_text(tf!("Attention : {s}"));
    }
    ui.label(unites::nombre(t.diameter));
    ui.label(t.collet.map_or_else(|| "-".to_owned(), unites::nombre));
    if !vitesses {
        return;
    }
    match &o.coupe {
        Some(c) => {
            ui.label(num(c.rpm)).on_hover_text(tf!("Valeurs {}", c.source));
            ui.label(vitesse(c.feed)).on_hover_text(tf!("Avance en {}", unites::unite("mm/min")));
            ui.label(vitesse(c.plunge)).on_hover_text(tf!("Plongée en {}", unites::unite("mm/min")));
            ui.label(unites::nombre(c.stepdown)).on_hover_text(tf!("Profondeur de passe en {}", unites::unite("mm")));
        }
        None => {
            for _ in 0..4 {
                ui.label(RichText::new("-").color(pal.dim)).on_hover_text(t!("Pas de données dans la banque pour cette matière ou ce type d'outil"));
            }
        }
    }
}
