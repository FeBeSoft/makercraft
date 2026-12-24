//! Bande latérale de l'étape : onglets verticaux qui mènent à chaque carte de réglages.
//!
//! Chaque carte posée par [`carte`] s'inscrit dans la liste de l'image en cours ; la bande des
//! onglets se dessine ensuite d'après cette liste, une carte absente n'a donc pas d'onglet.

use makercraft_langue::tf;
use std::f32::consts::FRAC_PI_2;

use eframe::egui::{self, CornerRadius, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, epaint::TextShape, pos2, vec2};

use crate::theme::{self, Palette};
use crate::widgets;

/// Largeur de la bande des onglets.
const LARGEUR: f32 = 26.0;
/// Écart entre les onglets et les cartes.
const ECART: f32 = 6.0;

/// Carte inscrite : nom court de l'onglet, titre complet, haut de la carte à l'écran.
#[derive(Debug, Clone, PartialEq)]
struct Zone {
    nom: String,
    titre: String,
    haut: f32,
}

/// Ce que la bande garde d'une image à l'autre.
#[derive(Debug, Default)]
pub(super) struct Onglets {
    /// Cartes de la dernière image, `haut` compté depuis le début du contenu.
    zones: Vec<Zone>,
    /// Défilement demandé par un clic, appliqué à l'image suivante.
    cible: Option<(usize, f32)>,
    /// Onglet cliqué, et défilement obtenu : il reste allumé tant que rien ne bouge, même quand
    /// la fin du contenu empêche sa carte de monter tout en haut.
    choisi: Option<(usize, f32)>,
    etape: usize,
    allume: Option<usize>,
}

fn id_liste() -> egui::Id {
    egui::Id::unique("cnc-onglets-zones")
}

/// Carte de réglages qui a son onglet.
pub(super) fn carte<R>(ui: &mut Ui, pal: &Palette, nom: &str, titre: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let zone = Zone { nom: nom.to_owned(), titre: titre.to_owned(), haut: ui.cursor().top() };
    ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<Zone>>(id_liste()).push(zone));
    widgets::card(ui, pal, Some(titre), add)
}

/// Onglet de la carte qui se lit en haut du panneau.
fn lu(hauts: &[f32], defilement: f32, fin: f32) -> usize {
    if defilement > 0.0 && defilement >= fin - 1.0 {
        return hauts.len().saturating_sub(1);
    }
    hauts.iter().rposition(|h| *h <= defilement + 24.0).unwrap_or(0)
}

impl Onglets {
    /// Contenu qui défile dans `r`, avec ses onglets à gauche dès qu'il a deux cartes.
    pub(super) fn show(&mut self, ui: &mut Ui, r: Rect, pal: &Palette, etape: usize, add: impl FnOnce(&mut Ui)) {
        if self.etape != etape {
            *self = Self { etape, ..Self::default() };
            ui.ctx().request_repaint();
        }
        let avec = self.zones.len() > 1;
        let gauche = if avec { r.left() + LARGEUR + ECART } else { r.left() };
        let corps = Rect::from_min_max(pos2(gauche, r.top()), r.max);

        ui.ctx().data_mut(|d| d.insert_temp(id_liste(), Vec::<Zone>::new()));
        let mut zone = ScrollArea::vertical().id_salt(("cnc-panneau", etape)).auto_shrink([false, false]);
        let cible = self.cible.take();
        if let Some((_, y)) = cible {
            zone = zone.vertical_scroll_offset(y);
        }
        let mut cui = ui.new_child(UiBuilder::new().max_rect(corps));
        let mut debut = 0.0;
        let out = zone.show(&mut cui, |ui| {
            ui.set_max_width(corps.width() - 12.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            debut = ui.cursor().top();
            add(ui);
        });
        let mut zones = ui.ctx().data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Vec<Zone>>(id_liste())));
        for z in &mut zones {
            z.haut -= debut;
        }
        if (zones.len() > 1) != avec {
            ui.ctx().request_repaint();
        }
        self.zones = zones;

        let y = out.state.clamped_offset().y;
        if let Some((i, _)) = cible {
            self.choisi = Some((i, y));
        }
        if self.choisi.is_some_and(|(i, d)| (d - y).abs() > 1.0 || i >= self.zones.len()) {
            self.choisi = None;
        }
        if avec {
            let hauts: Vec<f32> = self.zones.iter().map(|z| z.haut).collect();
            let actif = self.choisi.map_or_else(|| lu(&hauts, y, out.content_size.y - out.inner_rect.height()), |c| c.0);
            self.bande(ui, Rect::from_min_size(r.min, vec2(LARGEUR, r.height())), pal, actif);
        }
    }

    /// Les onglets, nom écrit de bas en haut ; ils défilent si la hauteur manque.
    fn bande(&mut self, ui: &mut Ui, r: Rect, pal: &Palette, actif: usize) {
        let suivre = self.allume.replace(actif) != Some(actif);
        let mut bui = ui.new_child(UiBuilder::new().max_rect(r));
        let barre = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
        ScrollArea::vertical().id_salt(("cnc-onglets", self.etape)).auto_shrink([false, false]).scroll_bar_visibility(barre).show(&mut bui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, z) in self.zones.iter().enumerate() {
                let texte = ui.painter().layout_no_wrap(z.nom.clone(), theme::bold(12.5), egui::Color32::PLACEHOLDER);
                let (t, resp) = ui.allocate_exact_size(vec2(LARGEUR, texte.size().x + 20.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, i == actif, tf!("Aller à : {}", z.titre)));
                let resp = resp.on_hover_text(&z.titre).on_hover_cursor(egui::CursorIcon::PointingHand);
                let couleur = if i == actif {
                    pal.blue
                } else if resp.hovered() {
                    pal.text
                } else {
                    pal.weak
                };
                let p = ui.painter();
                p.rect_filled(t, CornerRadius::same(6), if i == actif { pal.blue_soft } else { pal.card });
                p.rect_stroke(t, CornerRadius::same(6), Stroke::new(1.0, if i == actif || resp.has_focus() { pal.blue } else { pal.card_line }), StrokeKind::Inside);
                // quart de tour vers la gauche : le coin haut gauche du texte arrive en bas à gauche
                let coin = pos2(t.center().x - texte.size().y / 2.0, t.center().y + texte.size().x / 2.0);
                p.add(TextShape::new(coin, texte, couleur).with_override_text_color(couleur).with_angle(-FRAC_PI_2));
                if resp.clicked() {
                    self.cible = Some((i, z.haut.max(0.0)));
                    ui.ctx().request_repaint();
                }
                if suivre && i == actif {
                    resp.scroll_to_me(None);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une image de 600 x 300 avec quatre cartes, et un clic éventuel.
    fn image(ctx: &egui::Context, o: &mut Onglets, etape: usize, cartes: usize, clic: Option<egui::Pos2>) {
        let mut events = Vec::new();
        if let Some(pos) = clic {
            events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            }
        }
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 300.0));
        let entree = egui::RawInput { screen_rect: Some(Rect::from_min_size(r.min, vec2(600.0, 300.0))), events, ..Default::default() };
        let mut full = ctx.run_ui(entree, |ui| {
            o.show(ui, r, &theme::DARK, etape, |ui| {
                for i in 0..cartes {
                    carte(ui, &theme::DARK, &format!("Z{i}"), &format!("Zone {i}"), |ui| ui.allocate_space(vec2(100.0, 150.0)));
                }
            });
        });
        full.textures_delta.clear();
    }

    #[test]
    fn a_tab_scrolls_to_its_card_and_stays_lit() {
        let ctx = egui::Context::default();
        theme::setup_fonts(&ctx);
        let mut o = Onglets::default();
        for _ in 0..3 {
            image(&ctx, &mut o, 0, 4, None);
        }
        assert_eq!((o.zones.len(), o.allume), (4, Some(0)));
        // les onglets se suivent de haut en bas : on descend jusqu'à toucher le dernier
        let mut vus = Vec::new();
        for y in (5..290).step_by(12) {
            image(&ctx, &mut o, 0, 4, Some(pos2(13.0, y as f32)));
            image(&ctx, &mut o, 0, 4, None);
            image(&ctx, &mut o, 0, 4, None);
            if let Some((i, d)) = o.choisi {
                if i == 1 {
                    assert!((d - o.zones[1].haut).abs() < 1.0, "{d} {:?}", o.zones);
                }
                assert_eq!(o.allume, Some(i));
                vus.push(i);
            }
        }
        vus.dedup();
        assert_eq!(vus, [0, 1, 2, 3]);
        // autre étape, une seule carte : pas d'onglet
        for _ in 0..3 {
            image(&ctx, &mut o, 3, 1, None);
        }
        assert!(o.zones.len() == 1 && o.allume.is_none());
    }

    #[test]
    fn the_lit_tab_follows_the_scroll() {
        let h = [100.0, 300.0, 500.0, 600.0];
        assert_eq!([0.0, 90.0, 290.0, 480.0].map(|d| lu(&h, d, 550.0)), [0, 0, 1, 2]);
        assert_eq!(lu(&h, 550.0, 550.0), 3, "en bas : la dernière");
        assert_eq!(lu(&[], 0.0, 0.0), 0);
    }

    /// Tout déplié : aucune carte ne dépasse de la largeur laissée par les onglets.
    #[test]
    fn every_step_fits_beside_the_tabs() {
        use makercraft_mkc::{Clamp, ClampKind, Martyr, Placed, Toolpath};
        let ctx = egui::Context::default();
        theme::setup_fonts(&ctx);
        let mut c = super::super::Cnc::default();
        let p = &mut c.project;
        p.machine.martyr = Some(Martyr::full([300.0, 180.0, 45.0]));
        p.machine.zones.push(Clamp { name: "Zone 1".into(), kind: ClampKind::Zone, ..Clamp::default() });
        p.machine.sabot = Some(20.0);
        p.clamps.push(Clamp { name: "Bride 1".into(), ..Clamp::default() });
        p.toolpaths.push(Toolpath { name: "Découpe du contour".into(), ..Toolpath::default() });
        p.grid.placed.push(Placed { x: 90.0, y: 0.0, angle: 0.0 });
        p.add_setup();
        c.copie = Some(0);
        c.selected_path = Some(0);
        c.selected_clamp = Some(0);
        (c.nid.ouvert, c.planeite.ouvert) = (true, true);
        let place = 312.0 - LARGEUR - ECART - 12.0;
        let mut trop = Vec::new();
        for step in super::super::Step::ALL {
            c.step = step;
            let mut large = 0.0;
            for _ in 0..3 {
                let entree = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1360.0, 4000.0))), ..Default::default() };
                let mut full = ctx.run_ui(entree, |ui| {
                    let mut cui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(place, 4000.0))));
                    super::super::panels::show(&mut c, &mut cui, &theme::DARK, crate::prefs::Units::default(), &mut Vec::new());
                    large = cui.min_rect().width();
                });
                full.textures_delta.clear();
            }
            if large > place + 0.5 {
                trop.push(format!("{} : {large} pour {place}", step.label()));
            }
        }
        assert!(trop.is_empty(), "{trop:?}");
    }
}
