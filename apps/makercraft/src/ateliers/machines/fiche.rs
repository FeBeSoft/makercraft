//! Onglet Fiche, sur le modèle de l'image de référence du 16/11 : Identité (photo, contrôleur,
//! liaison) | Caractéristiques et Équipements (présent, état) | Calibrage et Outils de la machine.

use makercraft_langue::unites;
use makercraft_assistant_ui::champs::Unite as _;
use makercraft_langue::{t, tf};
use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, DragValue, Rect, Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2,
};

use super::equip::{Item, Plan};
use super::{Machines, Page, Request};
use crate::icons::{self, Icon};
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Nombre en mm sans zéros inutiles, virgule décimale.
pub(super) fn mm(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    makercraft_langue::decimale(s)
}

/// Titre de carte orange souligné (images de référence).
pub(super) fn heading(ui: &mut Ui, pal: &Palette, t: &str) {
    ui.label(RichText::new(t).font(theme::bold(19.0)).color(pal.orange));
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top() + 1.0, Stroke::new(2.0, theme::alpha(pal.orange, 0.8)));
    ui.add_space(8.0);
}

/// Pastille d'état, cliquable si `click`.
pub(super) fn badge(ui: &mut Ui, text: &str, bg: Color32, fg: Color32, click: bool) -> Response {
    let font = theme::bold(12.0);
    let g = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let (rect, resp) = ui.allocate_exact_size(g.size() + vec2(18.0, 8.0), if click { Sense::click() } else { Sense::hover() });
    let bg = if click && resp.hovered() { bg.gamma_multiply(1.25) } else { bg };
    ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
    ui.painter().galley(rect.min + vec2(9.0, 4.0), g, fg);
    resp
}

/// Ligne « icône, titre en gras, valeur ».
fn feature(ui: &mut Ui, pal: &Palette, icon: Icon, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(pal.panel).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            icons::paint(ui.painter(), r, icon, pal.weak);
            ui.add_space(6.0);
            ui.allocate_ui_with_layout(vec2(110.0, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(110.0);
                ui.label(RichText::new(title).font(theme::bold(15.0)).color(pal.text));
            });
            ui.vertical(add);
        });
    });
}

/// Image de l'utilisateur : fichier et texture (aucune s'il est illisible).
pub(super) type Picture = Option<(PathBuf, Option<TextureHandle>)>;

/// Image en texture, chargée une fois et réduite à `max` pixels.
fn picture(cache: &mut Picture, path: Option<&PathBuf>, max: u32, ctx: &egui::Context) -> Option<TextureHandle> {
    let path = path?;
    if let Some((p, t)) = cache
        && p == path
    {
        return t.clone();
    }
    let tex = image::open(path).ok().map(|img| {
        let img = img.thumbnail(max, max).to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        ctx.load_texture("machine-image", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
    });
    *cache = Some((path.clone(), tex.clone()));
    tex
}

impl Machines {
    pub(super) fn fiche_ui(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let Some(p) = self.profile().cloned() else {
            widgets::card(ui, pal, Some(t!("Fiche machine")), |ui| {
                let why = self.db_error.clone().unwrap_or_else(|| t!("aucun profil de machine dans la banque").to_owned());
                widgets::status_line(ui, pal, Icon::Warn, pal.warn, &tf!("Banque d'outils et de machines illisible : {why}"));
            });
            return;
        };
        let edit = self.rights().edit_fiche;
        let outils = self.mode != crate::prefs::Mode::Eleve;
        let before = self.equipment.clone();
        let photo = picture(&mut self.photo_tex, self.equipment.photo.as_ref(), 800, ui.ctx());
        let logo = picture(&mut self.logo_tex, self.equipment.logo.as_ref(), 400, ui.ctx());
        ScrollArea::vertical().id_salt("mach-fiche").auto_shrink([false, false]).show(ui, |ui| {
            let total = ui.available_width();
            let left_w = (total * 0.24).clamp(240.0, 320.0);
            let right_w = (total * 0.27).clamp(260.0, 360.0);
            let mid_w = (total - left_w - right_w - 32.0).max(380.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(16.0, 12.0);
                // Identité
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    widgets::card(ui, pal, None, |ui| {
                        heading(ui, pal, t!("Identité"));
                        let w = ui.available_width();
                        let (r, _) = ui.allocate_exact_size(vec2(w, w * 0.82), Sense::hover());
                        match &photo {
                            Some(t) => {
                                let s = t.size_vec2();
                                let k = (r.width() / s.x).min(r.height() / s.y);
                                ui.painter().rect_filled(r, CornerRadius::same(8), Color32::WHITE);
                                ui.painter().image(t.id(), Rect::from_center_size(r.center(), s * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            None => {
                                ui.painter().rect_filled(r, CornerRadius::same(8), pal.panel);
                                icons::paint(ui.painter(), Rect::from_center_size(r.center() - vec2(0.0, 12.0), vec2(64.0, 64.0)), Icon::Machines, pal.dim);
                                ui.painter().text(r.center() + vec2(0.0, 36.0), Align2::CENTER_CENTER, t!("pas de photo"), theme::regular(12.0), pal.weak);
                            }
                        }
                        ui.add_space(4.0);
                        if widgets::button(ui, pal, Some(Icon::Open), t!("Changer la photo"), Kind::Plain, edit).clicked() {
                            self.choose_photo();
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(makercraft_langue::banque(&p.name)).font(theme::bold(17.0)).color(pal.text));
                        ui.label(RichText::new(tf!("Contrôleur : {} par {}", p.controller, p.connection)).size(13.5));
                        let link = if !self.connected() {
                            t!("Liaison : déconnectée").to_owned()
                        } else if self.emulator {
                            t!("Liaison : émulateur").to_owned()
                        } else {
                            tf!("Port {} · {} bauds", self.port, self.baud)
                        };
                        ui.label(RichText::new(link).size(13.5));
                        if let Some(f) = &self.firmware {
                            ui.label(RichText::new(f).size(12.5).color(pal.weak));
                        }
                        ui.add_space(8.0);
                        if let Some(t) = &logo {
                            let s = t.size_vec2();
                            let k = (160.0 / s.x).min(44.0 / s.y).min(1.0);
                            ui.add(egui::Image::new((t.id(), s * k)));
                        }
                        if !p.maker.is_empty() {
                            ui.label(RichText::new(tf!("Constructeur : {}", p.maker)).size(13.5));
                        }
                        for (page, texte) in [(false, t!("Site du constructeur")), (true, t!("Page de la machine"))] {
                            if let Some(u) = self.link(page) {
                                ui.hyperlink_to(RichText::new(texte).size(13.5), &u).on_hover_text(&u);
                            }
                        }
                        if self.edit_links && edit {
                            for (texte, v, banque) in [(t!("Site du constructeur"), &mut self.equipment.maker_url, &p.maker_url), (t!("Page de la machine"), &mut self.equipment.page_url, &p.page_url)] {
                                ui.label(RichText::new(texte).size(12.0).color(pal.weak));
                                ui.add(egui::TextEdit::singleline(v).hint_text(banque.as_str()).desired_width(f32::INFINITY));
                            }
                        }
                    });
                });
                // Caractéristiques et équipements
                ui.vertical(|ui| {
                    ui.set_width(mid_w);
                    widgets::card(ui, pal, None, |ui| {
                        heading(ui, pal, t!("Caractéristiques"));
                        ui.spacing_mut().item_spacing.y = 8.0;
                        feature(ui, pal, Icon::Stock, t!("Mécanique"), |ui| {
                            ui.label(RichText::new(tf!("Courses X {} / Y {} / Z {} mm", mm(p.travel_mm[0]), mm(p.travel_mm[1]), mm(p.travel_mm[2]))).size(13.5));
                            ui.label(RichText::new(makercraft_langue::banque(&p.table)).size(13.5));
                            ui.add_enabled_ui(edit, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(t!("Planche martyr")).size(13.5));
                                    ui.add(DragValue::new(&mut self.equipment.spoilboard_mm).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.0..=40.0).speed(0.1).unite(" mm"));
                                });
                            });
                        });
                        feature(ui, pal, Icon::Drill, t!("Broche"), |ui| {
                            ui.label(RichText::new(tf!("{} - jusqu'à {} tr/min ({} W)", makercraft_langue::banque(&p.spindle), super::thousands(p.spindle_rpm_max), mm(p.spindle_power_w))).size(13.5));
                        });
                        feature(ui, pal, Icon::Clamp, t!("Pinces ER11"), |ui| {
                            ui.horizontal(|ui| {
                                for c in &p.collets_mm {
                                    badge(ui, &unites::texte(format!("{} mm", mm(*c))), pal.line2, pal.text, false);
                                }
                            });
                        });
                        ui.add_space(10.0);
                        heading(ui, pal, t!("Équipements"));
                        ui.add_enabled_ui(edit, |ui| self.equipment_table(ui, pal));
                        ui.add(egui::Label::new(RichText::new(t!("Les fonctions de l'onglet Pilotage s'activent selon les équipements cochés ; un clic sur l'état d'un équipement absent change ce qui est prévu.")).size(12.0).color(pal.weak)).wrap());
                    });
                });
                // Calibrage et outils
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    self.calibration_card(ui, pal, edit);
                    widgets::card(ui, pal, None, |ui| {
                        heading(ui, pal, t!("Outils de cette machine"));
                        let mut collets: Vec<f64> = self.tools.iter().map(|t| t.collet_mm).collect();
                        collets.sort_by(f64::total_cmp);
                        collets.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                        let list: Vec<String> = collets.iter().map(|c| mm(*c)).collect();
                        ui.label(RichText::new(tf!("{} outils de l'atelier", self.tools.len())).size(14.0));
                        if !list.is_empty() {
                            ui.label(RichText::new(tf!("Pinces ER11 {} mm", list.join(t!(" et ")))).size(14.0));
                        }
                        ui.add_space(4.0);
                        if ui.add_enabled(outils, egui::Link::new(t!("Ouvrir l'atelier Outils"))).clicked() {
                            req.push(Request::Outils);
                        }
                    });
                });
            });
        });
        if self.equipment != before {
            req.push(Request::Equipment(p.id.clone(), Box::new(self.equipment.clone())));
        }
    }

    fn equipment_table(&mut self, ui: &mut Ui, pal: &Palette) {
        let names = [t!("Arrêt d'urgence (STOP)"), t!("Fins de course X / Y / Z"), t!("Sonde Z"), t!("Laser croix"), t!("Caméra"), t!("Module laser 12V PWM")];
        let icon = [Icon::Stop, Icon::Home, Icon::Down, Icon::Zero, Icon::Info, Icon::Laser];
        egui::Frame::new()
            .stroke(Stroke::new(1.0, pal.card_line))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let w = ui.available_width();
                egui::Grid::new("mach-equip").num_columns(3).min_col_width(70.0).spacing(vec2(12.0, 8.0)).striped(true).show(ui, |ui| {
                    ui.label(RichText::new(t!("Équipement")).strong());
                    ui.label(RichText::new(t!("Présent")).strong());
                    ui.label(RichText::new(t!("État")).strong());
                    ui.end_row();
                    for item in Item::ALL {
                        let i = item.index();
                        let name = if item == Item::Probe {
                            tf!("Sonde Z (Ø {} mm, h {} mm)", mm(self.equipment.probe_diameter_mm), mm(self.equipment.probe_height_mm))
                        } else {
                            names[i].to_owned()
                        };
                        ui.horizontal(|ui| {
                            ui.set_min_width((w * 0.55).max(200.0));
                            let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            icons::paint(ui.painter(), r, icon[i], pal.weak);
                            ui.label(RichText::new(name).size(13.5));
                        });
                        let mut on = self.equipment.present(item);
                        if ui.checkbox(&mut on, "").changed() {
                            self.equipment.set_present(item, on);
                        }
                        if on {
                            let t = match item {
                                Item::Camera if self.equipment.camera_url.starts_with(super::camera_usb::PREFIXE) => t!("caméra USB"),
                                Item::Camera if !self.equipment.camera_url.trim().is_empty() => t!("caméra réseau"),
                                Item::Camera => t!("à choisir"),
                                _ => t!("installé"),
                            };
                            badge(ui, t, pal.ok, Color32::BLACK, false);
                        } else {
                            let plan = self.equipment.plans[i];
                            let (bg, fg) = match plan {
                                Plan::ATester | Plan::AImprimer => (pal.orange, pal.on_orange),
                                Plan::Non | Plan::AVenir => (pal.line2, pal.text),
                            };
                            if badge(ui, plan.label(), bg, fg, true).on_hover_text(t!("Cliquer pour changer ce qui est prévu")).clicked() {
                                self.equipment.plans[i] = plan.next();
                            }
                        }
                        ui.end_row();
                    }
                });
            });
        let e = &mut self.equipment;
        if e.probe {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("Sonde : hauteur")).size(13.0));
                ui.add(
                    DragValue::new(&mut e.probe_height_mm)
                        .custom_parser(makercraft_assistant_ui::champs::lire_nombre)
                        .range(0.0..=60.0)
                        .speed(0.05)
                        .unite(" mm"),
                );
                ui.label(RichText::new(t!("diamètre")).size(13.0));
                ui.add(
                    DragValue::new(&mut e.probe_diameter_mm)
                        .custom_parser(makercraft_assistant_ui::champs::lire_nombre)
                        .range(0.0..=100.0)
                        .speed(0.1)
                        .unite(" mm"),
                );
            });
        }
        if e.camera {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("Caméra : adresse")).size(13.0));
                ui.add(egui::TextEdit::singleline(&mut e.camera_url).hint_text("http://192.168.1.20:8080/video").desired_width(260.0)).on_hover_text(
                    t!("Flux MJPEG ou image JPEG d'une caméra du réseau : ESP32-CAM, vieux téléphone avec une application de caméra IP, OctoPrint..."),
                );
                ui.menu_button(t!("Caméra USB"), |ui| {
                    // la liste se lit à l'ouverture du menu, pas à chaque image
                    let id = ui.scope_id().with("usb");
                    let v = ui.data_mut(|d| d.get_temp::<Result<Vec<String>, String>>(id)).unwrap_or_else(super::camera_usb::noms);
                    match &v {
                        Ok(v) if v.is_empty() => drop(ui.label(t!("Aucune caméra branchée"))),
                        Ok(v) => {
                            for n in v {
                                if ui.button(n).clicked() {
                                    e.camera_url = format!("{}{n}", super::camera_usb::PREFIXE);
                                    ui.close();
                                }
                            }
                        }
                        Err(m) => drop(ui.label(m)),
                    }
                    let relire = ui.button(t!("Relire la liste")).on_hover_text(t!("Après avoir branché une caméra")).clicked();
                    let v = if relire { super::camera_usb::noms() } else { v };
                    ui.data_mut(|d| {
                        d.insert_temp(id, v);
                    });
                });
            });
        }
        if e.laser_cross {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("Laser croix : décalage X")).size(13.0));
                ui.add(
                    DragValue::new(&mut e.laser_offset_mm[0])
                        .custom_parser(makercraft_assistant_ui::champs::lire_nombre)
                        .range(-100.0..=100.0)
                        .speed(0.05)
                        .unite(" mm"),
                );
                ui.label(RichText::new("Y").size(13.0));
                ui.add(
                    DragValue::new(&mut e.laser_offset_mm[1])
                        .custom_parser(makercraft_assistant_ui::champs::lire_nombre)
                        .range(-100.0..=100.0)
                        .speed(0.05)
                        .unite(" mm"),
                );
            });
        }
    }

    fn calibration_card(&mut self, ui: &mut Ui, pal: &Palette, edit: bool) {
        let expert = self.rights().expert_tabs;
        widgets::card(ui, pal, None, |ui| {
            heading(ui, pal, t!("Calibrage"));
            for p in self.shown_procedures() {
                let b = self.cal_badge(p, pal);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(p.label()).size(13.5));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = badge(ui, &b.text, b.bg, b.fg, false);
                        if let Some(h) = &b.hover {
                            r.on_hover_text(h.as_str());
                        }
                    });
                });
            }
            ui.add_space(6.0);
            // sans mesure, l'interrupteur reste grisé et éteint ; le choix enregistré est gardé
            let available = self.equipment.corrections_available();
            ui.add_enabled_ui(edit && available, |ui| {
                ui.horizontal(|ui| {
                    let mut shown = self.equipment.corrections && available;
                    let r = widgets::switch(ui, pal, &mut shown, t!("Corrections appliquées d'office"));
                    if available && r.changed() {
                        self.equipment.corrections = shown;
                    }
                    let c = if available { pal.text } else { pal.dim };
                    ui.label(RichText::new(t!("Corrections appliquées d'office")).size(13.5).color(c));
                })
                .response
                .on_disabled_hover_text(
                    t!("Rien à corriger pour l'instant : l'équerrage X / Y et la planéité du martyr n'ont pas encore été mesurés, voir l'onglet Calibrage."),
                );
            });
            ui.add_space(6.0);
            let w = ui.available_width();
            let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0), if expert { Sense::click() } else { Sense::hover() });
            let c = if expert { pal.blue } else { theme::alpha(pal.blue, 0.35) };
            ui.painter().rect_filled(r, CornerRadius::same(8), if expert && resp.hovered() { c.gamma_multiply(0.9) } else { c });
            ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, c), StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, t!("Ouvrir le calibrage"), theme::bold(14.0), pal.on_blue);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, expert, t!("Ouvrir le calibrage")));
            if resp.clicked() {
                self.page = Page::Calibrage;
            }
        });
    }
}
