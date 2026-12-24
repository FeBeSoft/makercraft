//! Matière du brut en tuiles (t080l) : les 14 matières courantes, chacune avec son icône
//! dessinée au pinceau, grisées quand la machine du projet ne doit pas les couper. Les autres
//! matières de la banque restent dans une liste en dessous.

use makercraft_langue::{n, t, tf};
use eframe::egui::{self, Color32, CornerRadius, Painter, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::theme::Palette;
use crate::widgets;

/// Matière courante : clé de la banque, nom court, couleur de fond de l'icône.
struct Matiere {
    cle: &'static str,
    nom: &'static str,
    fond: Color32,
}

const COMMUNES: [Matiere; 14] = [
    Matiere { cle: "bois_tendre", nom: n!("Bois tendre"), fond: Color32::from_rgb(0xE8, 0xC9, 0x8E) },
    Matiere { cle: "bois_dur", nom: n!("Bois dur"), fond: Color32::from_rgb(0x9C, 0x62, 0x34) },
    Matiere { cle: "contreplaque", nom: n!("Contreplaqué"), fond: Color32::from_rgb(0xD9, 0xB0, 0x72) },
    Matiere { cle: "mdf", nom: "MDF", fond: Color32::from_rgb(0xA8, 0x7B, 0x50) },
    Matiere { cle: "osb", nom: "OSB", fond: Color32::from_rgb(0xD4, 0xA9, 0x5E) },
    Matiere { cle: "pmma", nom: "PMMA", fond: Color32::from_rgb(0xBF, 0xE3, 0xF2) },
    Matiere { cle: "plastique_dur", nom: "PVC", fond: Color32::from_rgb(0xB9, 0xBE, 0xC6) },
    Matiere { cle: "bicouche", nom: n!("Bicouche"), fond: Color32::from_rgb(0xC6, 0x3A, 0x3A) },
    Matiere { cle: "mousse", nom: n!("Mousse"), fond: Color32::from_rgb(0xF2, 0xDC, 0x6B) },
    Matiere { cle: "alu", nom: n!("Aluminium"), fond: Color32::from_rgb(0xC8, 0xCE, 0xD6) },
    Matiere { cle: "dibond", nom: n!("Dibond"), fond: Color32::from_rgb(0x3A, 0x3F, 0x46) },
    Matiere { cle: "laiton", nom: n!("Cuivre, laiton"), fond: Color32::from_rgb(0xD8, 0xA8, 0x3C) },
    Matiere { cle: "pcb", nom: "PCB", fond: Color32::from_rgb(0x2E, 0x7D, 0x4F) },
    Matiere { cle: "acier", nom: n!("Acier doux"), fond: Color32::from_rgb(0x6E, 0x74, 0x7C) },
];

/// Ce que la machine dit d'une matière : interdite (raison) ou permise avec une réserve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Avis {
    Oui,
    Reserve(&'static str),
    Non(&'static str),
}

/// Matières autorisées par classe de machine (banque, machines.toml).
pub(super) fn avis(machine: &str, cle: &str) -> Avis {
    match (machine, cle) {
        ("cnc3018", "acier") => Avis::Non(t!("Trop dur pour une 3018 : le bâti plie et la fraise casse.")),
        ("cnc3018", "laiton") => Avis::Non(t!("Cuivre et laiton collent à la fraise : pas sur une 3018.")),
        ("cnc3018", "alu") => Avis::Reserve(t!("Aluminium sur une 3018 : passes très légères, fraise 1 dent, lubrifier.")),
        ("defonceuse", "acier") => Avis::Reserve(t!("Acier doux : à réserver aux broches lentes et rigides, à confirmer sur la machine.")),
        _ => Avis::Oui,
    }
}

/// Icône d'une matière, dans `r`.
fn icone(p: &Painter, r: Rect, m: &Matiere) {
    let c = CornerRadius::same(4);
    p.rect_filled(r, c, m.fond);
    let fonce = Color32::from_black_alpha(70);
    let clair = Color32::from_white_alpha(110);
    let (x0, y0, w, h) = (r.left(), r.top(), r.width(), r.height());
    let at = |u: f32, v: f32| pos2(x0 + u * w, y0 + v * h);
    match m.cle {
        "bois_tendre" | "bois_dur" => {
            // fil du bois : lignes ondulées
            for k in 0..4 {
                let v = 0.2 + 0.2 * k as f32;
                let pts: Vec<_> = (0..=8).map(|i| at(0.08 + 0.105 * i as f32, v + 0.04 * ((i + k) as f32 * 1.3).sin())).collect();
                p.line(pts, Stroke::new(1.2, fonce));
            }
        }
        "contreplaque" => {
            for k in 0..5 {
                let y = y0 + h * (0.1 + 0.18 * k as f32);
                let band = Rect::from_min_size(pos2(x0 + 2.0, y), vec2(w - 4.0, h * 0.09));
                p.rect_filled(band, CornerRadius::ZERO, if k % 2 == 0 { fonce } else { clair });
            }
        }
        "mdf" => {
            for i in 0..5 {
                for j in 0..5 {
                    p.circle_filled(at(0.15 + 0.17 * i as f32, 0.15 + 0.17 * j as f32), 1.0, fonce);
                }
            }
        }
        "osb" => {
            let copeaux: [(f32, f32, f32); 6] = [(0.2, 0.25, 0.3), (0.55, 0.2, -0.4), (0.35, 0.55, 0.6), (0.7, 0.6, 0.1), (0.25, 0.8, -0.2), (0.72, 0.85, 0.5)];
            for (u, v, a) in copeaux {
                let d = vec2(a.cos(), a.sin()) * w * 0.14;
                p.line_segment([at(u, v) - d, at(u, v) + d], Stroke::new(3.0, fonce));
            }
        }
        "pmma" => {
            p.line_segment([at(0.2, 0.75), at(0.75, 0.2)], Stroke::new(3.0, clair));
            p.line_segment([at(0.4, 0.8), at(0.8, 0.4)], Stroke::new(1.5, clair));
        }
        "plastique_dur" => {
            p.rect_stroke(r.shrink(w * 0.22), CornerRadius::same(3), Stroke::new(1.5, fonce), StrokeKind::Inside);
        }
        "bicouche" => {
            // couche de couleur gravée, l'âme claire apparaît
            for (v, l) in [(0.35, 0.6), (0.65, 0.4)] {
                p.line_segment([at(0.2, v), at(0.2 + l, v)], Stroke::new(3.0, Color32::from_rgb(0xF4, 0xF1, 0xEA)));
            }
        }
        "dibond" => {
            // deux peaux d'aluminium, âme en polyéthylène
            let peau = Color32::from_rgb(0xC8, 0xCE, 0xD6);
            for v in [0.12, 0.7] {
                p.rect_filled(Rect::from_min_size(at(0.0, v), vec2(w, h * 0.18)), CornerRadius::ZERO, peau);
            }
        }
        "mousse" => {
            let bulles = [(0.25, 0.3, 0.09), (0.6, 0.25, 0.06), (0.45, 0.6, 0.11), (0.78, 0.7, 0.07), (0.2, 0.75, 0.05)];
            for (u, v, rr) in bulles {
                p.circle_stroke(at(u, v), rr * w, Stroke::new(1.2, fonce));
            }
        }
        "alu" | "laiton" | "acier" => {
            // reflet métallique, hachures pour l'acier
            p.line_segment([at(0.1, 0.35), at(0.9, 0.35)], Stroke::new(4.0, clair));
            p.line_segment([at(0.1, 0.5), at(0.9, 0.5)], Stroke::new(1.5, clair));
            if m.cle == "acier" {
                for k in 0..4 {
                    let u = 0.15 + 0.2 * k as f32;
                    p.line_segment([at(u, 0.95), at(u + 0.15, 0.65)], Stroke::new(1.0, fonce));
                }
            }
        }
        "pcb" => {
            let cuivre = Color32::from_rgb(0xE0, 0x9A, 0x4A);
            p.line(vec![at(0.15, 0.3), at(0.5, 0.3), at(0.7, 0.5), at(0.85, 0.5)], Stroke::new(2.0, cuivre));
            p.line(vec![at(0.15, 0.7), at(0.45, 0.7), at(0.6, 0.85)], Stroke::new(2.0, cuivre));
            for q in [at(0.15, 0.3), at(0.85, 0.5), at(0.15, 0.7)] {
                p.circle_filled(q, 2.5, cuivre);
            }
        }
        _ => {}
    }
}

/// Tuiles des matières courantes, puis la liste complète. Renvoie vrai si le choix a changé.
pub(super) fn choix(ui: &mut Ui, pal: &Palette, toutes: &[(String, String)], matiere: &mut String, machine: &str, id: &str) -> bool {
    let avant = matiere.clone();
    let (cote, gap) = (34.0, 4.0);
    let tuile = vec2(66.0, cote + 18.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for m in COMMUNES.iter().filter(|m| toutes.is_empty() || toutes.iter().any(|(k, _)| k == m.cle)) {
            let a = avis(machine, m.cle);
            let (r, resp) = ui.allocate_exact_size(tuile, Sense::click());
            let choisie = *matiere == m.cle;
            if ui.is_rect_visible(r) {
                let p = ui.painter();
                if resp.hovered() || choisie {
                    p.rect_filled(r, CornerRadius::same(5), pal.hover);
                }
                let ic = Rect::from_center_size(pos2(r.center().x, r.top() + 2.0 + cote / 2.0), vec2(cote, cote));
                icone(p, ic, m);
                if choisie {
                    p.rect_stroke(ic.expand(2.0), CornerRadius::same(6), Stroke::new(2.0, pal.blue), StrokeKind::Outside);
                }
                if matches!(a, Avis::Non(_)) {
                    // calque « indisponible »
                    p.rect_filled(ic, CornerRadius::same(4), Color32::from_black_alpha(120));
                    p.line_segment([ic.left_bottom(), ic.right_top()], Stroke::new(2.0, pal.weak));
                }
                let couleur = if matches!(a, Avis::Non(_)) { pal.weak } else { pal.text };
                // un nom trop long pour la tuile est coupé, la bulle le donne en entier
                let mut nom = egui::text::LayoutJob::simple_singleline(t!(m.nom).to_owned(), egui::FontId::proportional(11.0), couleur);
                nom.wrap = egui::text::TextWrapping::truncate_at_width(tuile.x);
                let nom = ui.fonts_mut(|f| f.layout_job(nom));
                p.galley(pos2(r.center().x, r.bottom() - 8.0) - nom.size() / 2.0, nom, couleur);
            }
            let bulle = match a {
                Avis::Oui => t!(m.nom).to_owned(),
                Avis::Reserve(t) | Avis::Non(t) => format!("{} : {t}", t!(m.nom)),
            };
            let resp = resp.on_hover_text(bulle);
            if resp.clicked() && !matches!(a, Avis::Non(_)) {
                *matiere = m.cle.to_owned();
            }
        }
    });
    // les autres matières de la banque
    let autre = !COMMUNES.iter().any(|m| m.cle == matiere.as_str());
    let libelle = if autre && !matiere.is_empty() { toutes.iter().find(|(k, _)| k == matiere).map_or_else(|| matiere.clone(), |(_, l)| l.clone()) } else { t!("Autre matière...").to_owned() };
    ui.horizontal(|ui| {
        widgets::caption(ui, pal, t!("Ou"));
        egui::ComboBox::from_id_salt(id).width(200.0).truncate().selected_text(libelle).show_ui(ui, |ui| {
            for (k, l) in toutes {
                if !COMMUNES.iter().any(|m| m.cle == k) {
                    ui.selectable_value(matiere, k.clone(), l);
                }
            }
        });
    });
    match avis(machine, matiere) {
        Avis::Reserve(t) => {
            ui.label(RichText::new(t).size(12.5).color(pal.warn));
        }
        Avis::Non(t) => {
            ui.label(RichText::new(tf!("Attention : {t}")).size(12.5).color(pal.bad));
        }
        Avis::Oui => {}
    }
    if let Some(p) = super::securite::poussieres(matiere) {
        ui.label(RichText::new(tf!("{} Aspirateur de classe {} au moins.", p.danger, p.classe)).size(12.0).color(pal.weak));
    }
    *matiere != avant
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_3018_refuses_steel_and_brass_only() {
        let non: Vec<&str> = COMMUNES.iter().filter(|m| matches!(avis("cnc3018", m.cle), Avis::Non(_))).map(|m| m.cle).collect();
        assert_eq!(non, ["laiton", "acier"]);
        assert!(matches!(avis("cnc3018", "alu"), Avis::Reserve(_)));
        assert!(COMMUNES.iter().all(|m| !matches!(avis("broche_pro", m.cle), Avis::Non(_))));
    }
}
