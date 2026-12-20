//! Panneau de gauche de l'atelier CNC : les réglages de l'étape en cours.

use eframe::egui::{self, DragValue, RichText, Sense, Ui, vec2};
use makercraft_dao::LayerInfo;
use makercraft_mkc::{XyOrigin, ZOrigin};

use super::{Cnc, Request, Step, arbre, cout, gamme, outillage, toolpaths, verif};
use crate::icons::Icon;
use crate::prefs::Units;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

pub fn show(c: &mut Cnc, ui: &mut Ui, pal: &Palette, units: Units, req: &mut Vec<Request>) {
    // où l'on en est dans la chronologie, avec l'étape précédente et la suivante
    let i = c.step.index();
    // rubrique d'aide de l'étape (comme App::help_topic) : ampoule après le titre, zone dessous
    let topic = format!("cnc.{}", c.step.label().to_lowercase());
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("ÉTAPE {} / {}", i + 1, Step::ALL.len())).font(theme::bold(11.0)).color(pal.dim));
        ui.label(RichText::new(c.step.label()).font(theme::bold(15.0)).color(pal.blue));
        crate::aide_contexte::icone(ui, &topic);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(i + 1 < Step::ALL.len(), egui::Button::new(">").small()).on_hover_text("Étape suivante").clicked() {
                c.step = Step::from_index(i + 1);
            }
            if ui.add_enabled(i > 0, egui::Button::new("<").small()).on_hover_text("Étape précédente").clicked() {
                c.step = Step::from_index(i - 1);
            }
        });
    });
    crate::aide_contexte::zone(ui, &topic);
    let _ = units;
    match c.step {
        Step::Machine => machine(c, ui, pal, req),
        Step::Brut => stock(c, ui, pal),
        Step::Dessin => drawing(c, ui, pal, req),
        Step::Outils => arbre::outils(c, ui, pal, req),
        Step::Parcours => arbre::parcours(c, ui, pal, req),
        Step::Imbrication => c.panneau_imbrication(ui, pal, req),
        Step::Cout => cout_etape(c, ui, pal),
        Step::Simulation => simulation(c, ui, pal),
        Step::Usinage => machining(c, ui, pal, req),
    }
}

fn num(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(110.0, 20.0), Sense::hover());
        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, theme::regular(13.0), ui.visuals().weak_text_color());
        ui.add(DragValue::new(v).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(range).speed(0.5).max_decimals(3).suffix(suffix));
    });
}

// ---------------------------------------------------------------------- 1 Machine

fn machine(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let machines = c.tooldb().and_then(|db| db.machines().map_err(|e| e.to_string()));
    let profils = c.tooldb().and_then(|db| db.profiles().map_err(|e| e.to_string())).unwrap_or_default();
    let mut choisir = false;
    widgets::card(ui, pal, Some("Machine"), |ui| {
        match &machines {
            Ok(list) => {
                if widgets::button(ui, pal, Some(Icon::Machines), "Choisir la machine...", widgets::Kind::Plain, true).clicked() {
                    choisir = true;
                }
                ui.add_space(4.0);
                let id = c.project.machine.tooldb_id.as_str();
                let classe = profils.iter().find(|p| p.id == id).map_or(id, |p| p.class.as_str());
                if let Some(m) = list.iter().find(|m| m.id == classe) {
                    widgets::caption(ui, pal, "Broche");
                    ui.label(format!("{:.0} à {:.0} tr/min, outils jusqu'à {:.1} mm", m.rpm_min, m.rpm_max, m.max_diameter_mm));
                }
            }
            Err(e) => widgets::status_line(ui, pal, Icon::Warn, pal.warn, &format!("Banque d'outils : {e}")),
        }
        ui.horizontal(|ui| {
            widgets::caption(ui, pal, "Nom");
            ui.text_edit_singleline(&mut c.project.machine.name);
        });
    });
    if choisir {
        c.ouvrir_machines(req);
    }
    let materials = c.tooldb().and_then(|db| db.materials().map_err(|e| e.to_string())).unwrap_or_default();
    widgets::card(ui, pal, Some("Matière"), |ui| {
        let machine = c.project.machine.tooldb_id.clone();
        choix_matiere(ui, pal, &materials, &mut c.project.stock.material, &machine, "cnc-matiere-machine");
        ui.label(RichText::new("La même que celle du brut. Le tableau des outils donne les vitesses proposées pour elle.").size(12.5).color(pal.weak));
    });
    widgets::card(ui, pal, Some("Courses"), |ui| {
        let t = &mut c.project.machine.travel;
        num(ui, "X", &mut t[0], 10.0..=5000.0, " mm");
        num(ui, "Y", &mut t[1], 10.0..=5000.0, " mm");
        num(ui, "Z", &mut t[2], 5.0..=1000.0, " mm");
        let s = c.project.stock.size;
        let fits = s[0] <= t[0] && s[1] <= t[1];
        if fits {
            widgets::status_line(ui, pal, Icon::Ok, pal.ok, "Le brut tient dans la course");
        } else {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, "Le brut dépasse la course de la machine");
        }
        ui.checkbox(&mut c.cube_courses, "Voir le cube des courses en 3D");
        if c.cube_courses {
            let scene = c.scene3d(pal);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
            c.view3d.show(ui, r, pal, &scene, "courses");
        }
    });
    widgets::card(ui, pal, Some("Contrôleur"), |ui| {
        ui.label(&c.project.machine.controller);
        ui.label(RichText::new("Le pilotage (connexion, envoi du programme) se fait dans l'atelier Machines.").size(12.5).color(pal.weak));
    });
}

/// Liste des matières : la même valeur sert aux étapes Machine et Brut.
fn choix_matiere(ui: &mut Ui, pal: &Palette, materials: &[(String, String)], material: &mut String, machine: &str, id: &str) {
    super::matieres::choix(ui, pal, materials, material, machine, id);
}

/// Grille 3 x 3 de points d'un rectangle vu de dessus (arrière en haut), t132.
fn grille9(ui: &mut Ui, pal: &Palette, choix: &mut XyOrigin, id: &str) {
    let cote = 22.0;
    let (r, _) = ui.allocate_exact_size(vec2(cote * 3.0 + 16.0, cote * 3.0 + 16.0), Sense::hover());
    let cadre = r.shrink(8.0 + cote / 2.0);
    ui.painter().rect_stroke(cadre, 2.0, egui::Stroke::new(1.5, pal.weak), egui::StrokeKind::Middle);
    for (i, o) in XyOrigin::ALL.into_iter().enumerate() {
        let (fx, fy) = o.fraction();
        let c = egui::pos2(cadre.left() + cadre.width() * fx as f32, cadre.bottom() - cadre.height() * fy as f32);
        let zone = egui::Rect::from_center_size(c, vec2(cote, cote));
        let resp = ui.interact(zone, ui.scope_id().with((id, i)), Sense::click()).on_hover_text(o.label());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::RadioButton, true, o.label()));
        let on = *choix == o;
        let couleur = if on { pal.orange } else if resp.hovered() { pal.text } else { pal.weak };
        ui.painter().circle_filled(c, if on { 7.0 } else { 4.5 }, couleur);
        if resp.clicked() {
            *choix = o;
        }
    }
}

// ---------------------------------------------------------------------- 2 Brut

fn stock(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let materials = c.tooldb().and_then(|db| db.materials().map_err(|e| e.to_string())).unwrap_or_default();
    let machine = c.project.machine.tooldb_id.clone();
    widgets::card(ui, pal, Some("Brut"), |ui| {
        let s = &mut c.project.stock;
        num(ui, "Largeur (X)", &mut s.size[0], 1.0..=5000.0, " mm");
        num(ui, "Profondeur (Y)", &mut s.size[1], 1.0..=5000.0, " mm");
        num(ui, "Épaisseur (Z)", &mut s.size[2], 0.1..=500.0, " mm");
        choix_matiere(ui, pal, &materials, &mut s.material, &machine, "cnc-matiere");
        // t266 : sens du fil, dessiné en flèche sur le brut
        egui::ComboBox::from_id_salt("cnc-fil").selected_text(s.grain.label()).show_ui(ui, |ui| {
            for g in makercraft_mkc::Grain::ALL {
                ui.selectable_value(&mut s.grain, g, g.label());
            }
        });
        if s.grain != makercraft_mkc::Grain::Aucun {
            ui.label(RichText::new("Les détails fins (dents, languettes, lettres) tiennent mieux s'ils suivent le fil : tourner la pièce de 90° sinon.").size(12.5).color(pal.weak));
        }
    });
    let travel = c.project.machine.travel;
    widgets::card(ui, pal, Some("Brut sur la table"), |ui| {
        let s = &mut c.project.stock;
        ui.horizontal(|ui| {
            grille9(ui, pal, &mut s.table_anchor, "cnc-table");
            ui.vertical(|ui| {
                ui.label(RichText::new(s.table_anchor.label()).strong());
                num(ui, "Décalage X", &mut s.table_offset[0], -5000.0..=5000.0, " mm");
                num(ui, "Décalage Y", &mut s.table_offset[1], -5000.0..=5000.0, " mm");
            });
        });
        let [x, y] = s.on_table(travel);
        ui.label(RichText::new(format!("Coin avant gauche du brut à X {} Y {} mm du coin avant gauche de la table (vue 3D de l'étape Machine).", makercraft_cam::gcode::num(x), makercraft_cam::gcode::num(y))).size(12.5).color(pal.weak));
        if x < -0.01 || y < -0.01 || x + s.size[0] > travel[0] + 0.01 || y + s.size[1] > travel[1] + 0.01 {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, "Le brut sort de la course de la machine à cette position");
        }
    });
    widgets::card(ui, pal, Some("Zéro pièce"), |ui| {
        let s = &mut c.project.stock;
        ui.horizontal(|ui| {
            grille9(ui, pal, &mut s.xy_origin, "cnc-zero9");
            ui.label(RichText::new(format!("X0 Y0 : {}", s.xy_origin.label())).strong());
        });
        ui.radio_value(&mut s.z_origin, ZOrigin::Dessus, format!("Z0 : {}", ZOrigin::Dessus.label()));
        ui.radio_value(&mut s.z_origin, ZOrigin::Dessous, format!("Z0 : {}", ZOrigin::Dessous.label()));
        if s.z_origin == ZOrigin::Dessous {
            // t036 : le zéro se prend sur le martyr, le fichier remonte de l'épaisseur du brut
            ui.label(RichText::new(format!("Zéro Z pris sur le martyr : chaque Z du G-code est relevé de {} mm. L'épaisseur saisie doit être la vraie.", makercraft_cam::gcode::num(s.size[2]))).size(12.5).color(pal.weak));
        }
        num(ui, "Hauteur de sécurité", &mut c.project.safe_z, 1.0..=100.0, " mm");
        let cl = c.project.clearance();
        if cl > c.project.safe_z {
            ui.label(RichText::new(format!("Relevée à {cl:.1} mm pour passer au-dessus des brides.")).size(12.5).color(pal.weak));
        }
    });
    let mut remove = None;
    widgets::card(ui, pal, Some("Zones de bridage"), |ui| {
        if c.project.clamps.is_empty() {
            ui.label(RichText::new("Aucune bride. Ruban > Ajouter une bride : l'outil ne descendra pas dans ces zones.").size(13.0).color(pal.weak));
        }
        for (i, cl) in c.project.clamps.iter_mut().enumerate() {
            let sel = c.selected_clamp == Some(i);
            ui.horizontal(|ui| {
                if ui.selectable_label(sel, RichText::new(&cl.name).strong()).clicked() {
                    c.selected_clamp = if sel { None } else { Some(i) };
                }
                if ui.small_button("x").on_hover_text("Supprimer cette bride").clicked() {
                    remove = Some(i);
                }
            });
            if sel {
                ui.text_edit_singleline(&mut cl.name);
                num(ui, "X", &mut cl.x, -2000.0..=5000.0, " mm");
                num(ui, "Y", &mut cl.y, -2000.0..=5000.0, " mm");
                num(ui, "Largeur", &mut cl.w, 1.0..=1000.0, " mm");
                num(ui, "Profondeur", &mut cl.h, 1.0..=1000.0, " mm");
                num(ui, "Hauteur", &mut cl.height, 0.0..=200.0, " mm");
            }
        }
    });
    if let Some(i) = remove {
        c.project.clamps.remove(i);
        c.selected_clamp = None;
    }
}

// ---------------------------------------------------------------------- 3 Dessin

fn drawing(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let layers: Vec<LayerInfo> = c.sketch.layers().into_iter().filter(|l| l.name != "Defpoints" && (l.name != "0" || l.objects > 0)).collect();
    let current = c.sketch.current_layer();
    let mut msg = None;

    // barre d'outils de l'arbre
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let solo = c.solo.is_some();
        if tool(ui, pal, Icon::Solo, "Contour courant seul (cliquer de nouveau pour rétablir)", solo) {
            match c.solo.take() {
                Some(saved) => {
                    for (name, on) in saved {
                        keep(&mut msg, set_layer(c, &name, "on", on));
                    }
                }
                None => {
                    c.solo = Some(layers.iter().map(|l| (l.name.clone(), l.visible)).collect());
                    for l in &layers {
                        keep(&mut msg, set_layer(c, &l.name, "on", l.name == current));
                    }
                }
            }
        }
        if tool(ui, pal, Icon::EyeOff, "Masquer les autres contours", false) {
            c.solo = None;
            for l in layers.iter().filter(|l| l.name != current) {
                keep(&mut msg, set_layer(c, &l.name, "on", false));
            }
        }
        if tool(ui, pal, Icon::Eye, "Tout afficher", false) {
            c.solo = None;
            for l in &layers {
                keep(&mut msg, set_layer(c, &l.name, "on", true));
            }
        }
        if tool(ui, pal, Icon::Unlock, "Tout déverrouiller", false) {
            for l in layers.iter().filter(|l| l.locked) {
                keep(&mut msg, set_layer(c, &l.name, "locked", false));
            }
        }
        let all_open = !layers.is_empty() && layers.iter().all(|l| c.expanded.contains(&l.name));
        if tool(ui, pal, if all_open { Icon::Collapse } else { Icon::Expand }, if all_open { "Tout replier" } else { "Tout déplier" }, false) {
            if all_open {
                c.expanded.clear();
            } else {
                c.expanded.extend(layers.iter().map(|l| l.name.clone()));
            }
        }
        if tool(ui, pal, Icon::New, "Nouveau contour", false) {
            c.command("cnc.contour_nouveau", req);
        }
    });

    // arbre des contours : un calque = un contour
    widgets::card(ui, pal, Some("Contours"), |ui| {
        if layers.is_empty() {
            ui.label(RichText::new("Aucun contour.").color(pal.weak));
        }
        for l in &layers {
            let paths = c.sketch.contours(&l.name, 0.05);
            let open = c.expanded.contains(&l.name);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if tool(ui, pal, if open { Icon::Collapse } else { Icon::Expand }, if open { "Replier" } else { "Déplier" }, false) {
                    if open {
                        c.expanded.remove(&l.name);
                    } else {
                        c.expanded.insert(l.name.clone());
                    }
                }
                let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().rect_filled(r, egui::CornerRadius::same(3), egui::Color32::from_rgb(l.rgb[0], l.rgb[1], l.rgb[2]));
                let cur = l.name == current;
                let editing = c.renaming.as_ref().is_some_and(|(old, _)| *old == l.name);
                if editing {
                    // renommage sur place : Entrée ou un clic ailleurs valide, Échap annule
                    match c.renaming.as_mut().and_then(|(_, buf)| name_field(ui, buf)) {
                        Some(true) => {
                            if let Some((old, new)) = c.renaming.take() {
                                keep(&mut msg, rename_contour(c, &old, new.trim()));
                            }
                        }
                        Some(false) => c.renaming = None,
                        None => {}
                    }
                } else {
                    let name = RichText::new(&l.name).strong().color(if l.visible { ui.visuals().text_color() } else { pal.dim });
                    let r = ui.radio(cur, name).on_hover_text("Contour courant : ce qu'on dessine va dessus ; double-clic ou F2 : renommer ; clic droit : menu");
                    if r.clicked() {
                        c.sketch.set_current_layer(&l.name);
                    }
                    if r.double_clicked() || (cur && ui.input(|i| i.key_pressed(egui::Key::F2)) && !ui.ctx().egui_wants_keyboard_input()) {
                        c.renaming = Some((l.name.clone(), l.name.clone()));
                    }
                    r.context_menu(|ui| {
                        if ui.button("Renommer (F2)").clicked() {
                            c.renaming = Some((l.name.clone(), l.name.clone()));
                        }
                        if ui.button("Sélectionner ses objets").clicked() {
                            let hs = c.sketch.objects_on(&l.name);
                            c.sketch.session.set_selection(hs);
                        }
                        ui.separator();
                        if ui.button("Supprimer le contour...").clicked() {
                            c.delete_contour = Some(l.name.clone());
                        }
                    });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tool(ui, pal, if l.locked { Icon::Lock } else { Icon::Unlock }, if l.locked { "Verrouillé : cliquer pour déverrouiller" } else { "Verrouiller (plus de modification possible)" }, l.locked) {
                        keep(&mut msg, set_layer(c, &l.name, "locked", !l.locked));
                    }
                    if tool(ui, pal, if l.visible { Icon::Eye } else { Icon::EyeOff }, if l.visible { "Visible : cliquer pour masquer" } else { "Masqué : cliquer pour afficher" }, !l.visible) {
                        c.solo = None;
                        keep(&mut msg, set_layer(c, &l.name, "on", !l.visible));
                    }
                    let used: Vec<&str> = c.project.toolpaths.iter().filter(|t| t.layers.contains(&l.name)).map(|t| t.name.as_str()).collect();
                    if !used.is_empty() {
                        let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        crate::icons::paint(ui.painter(), r, Icon::Link, pal.orange);
                        resp.on_hover_text(format!("Utilisé par : {}", used.join(", ")));
                    }
                    if c.project.comments.contains_key(&l.name) {
                        let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        crate::icons::paint(ui.painter(), r, Icon::Comment, pal.weak);
                        resp.on_hover_text("Ce contour a un commentaire (panneau de droite, onglet Commentaires)");
                    }
                });
            });
            if open {
                ui.indent(("contour", &l.name), |ui| {
                    if paths.is_empty() {
                        ui.label(RichText::new("vide").size(12.0).color(pal.weak));
                    }
                    for (i, p) in paths.iter().enumerate() {
                        let kind = if p.closed { "fermé" } else { "ouvert" };
                        ui.label(RichText::new(format!("Tracé {} : {kind}, {} points", i + 1, p.points.len())).size(12.0).color(if p.closed { pal.weak } else { pal.warn }));
                    }
                    ui.label(RichText::new(format!("{} objet(s)", l.objects)).size(12.0).color(pal.dim));
                });
            }
        }
    });
    delete_window(c, ui, &mut msg);
    if let Some(m) = msg {
        req.push(Request::Status(m));
    }
    widgets::card(ui, pal, Some("Dessiner"), |ui| {
        ui.label(RichText::new("Les commandes du ruban (ou tapées : ligne, cercle, rect...) demandent leurs points : clic dans la vue, ou valeurs dans la ligne de commande (x,y ; @dx,dy ; longueur). Clic droit : menu de la commande ou de la sélection ; clic molette : menu des vues.").size(12.5).color(pal.weak));
        ui.label(RichText::new("Sélection : clic, ou rectangle glissé. Le cadre orange déplace, met à l'échelle et tourne (Maj : depuis le centre, pas de 15°) ; Entrée ouvre les cotes.").size(12.5).color(pal.weak));
    });
    verif_traces(c, ui, pal);
    image_fond(c, ui, pal, req);
}

/// Carte « Vérifier les tracés » (t278) : défauts qui gêneraient un parcours.
fn verif_traces(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    widgets::card(ui, pal, Some("Vérifier les tracés"), |ui| {
        if ui.button("Vérifier").on_hover_text("Segments nuls, tracés en double, contours qui se recoupent, contours ouverts là où un parcours veut une forme fermée").clicked() {
            let d = toolpaths::Drawing::read(&c.sketch);
            c.verif = Some(verif::verifier(d.calques(), &c.project.toolpaths));
        }
        match &c.verif {
            None => {
                ui.label(RichText::new("À faire après un import, ou si un parcours refuse un contour.").size(12.0).color(pal.weak));
            }
            Some(v) if v.is_empty() => widgets::status_line(ui, pal, Icon::Ok, pal.ok, "Aucun défaut trouvé"),
            Some(v) => {
                for d in v.iter().take(30) {
                    widgets::status_line(ui, pal, Icon::Warn, pal.warn, &format!("{} : {} (près de {:.1} ; {:.1})", d.calque, d.genre.texte(), d.ou.x, d.ou.y));
                }
                if v.len() > 30 {
                    ui.label(RichText::new(format!("... et {} autres", v.len() - 30)).size(12.0).color(pal.weak));
                }
            }
        }
    });
}

/// Carte « Image de fond » (t282, t108) : image à décalquer, posée sous le dessin, et sa
/// vectorisation en contour.
fn image_fond(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    widgets::card(ui, pal, Some("Image de fond"), |ui| {
        let Some(mut f) = c.project.fond.clone().filter(|_| c.fond.presente()) else {
            ui.label(RichText::new("Une photo, un scan ou un croquis d'élève à décalquer, ou à vectoriser. Elle n'est jamais usinée.").size(12.5).color(pal.weak));
            if ui.button("Charger une image (PNG, JPEG)...").clicked() {
                c.charger_fond(req);
            }
            return;
        };
        num(ui, "Largeur réelle", &mut f.width, 1.0..=5000.0, " mm");
        ui.label(RichText::new(format!("Hauteur : {} mm", makercraft_cam::gcode::num(c.fond.hauteur(f.width)))).size(12.0).color(pal.weak));
        num(ui, "Coin bas gauche X", &mut f.x, -5000.0..=5000.0, " mm");
        num(ui, "Coin bas gauche Y", &mut f.y, -5000.0..=5000.0, " mm");
        ui.horizontal(|ui| {
            ui.label("Opacité");
            ui.add(egui::Slider::new(&mut f.opacity, 0.05..=1.0).show_value(false));
            ui.checkbox(&mut f.visible, "Visible");
        });
        if Some(&f) != c.project.fond.as_ref() {
            c.project.fond = Some(f);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Caler sur le brut").on_hover_text("Coin bas gauche et largeur du brut").clicked() {
                c.caler_fond();
            }
            if ui.button("Changer...").clicked() {
                c.charger_fond(req);
            }
            if ui.button("Retirer").clicked() {
                c.retirer_fond();
            }
        });
        ui.separator();
        let id = egui::Id::unique("cnc-vectoriser");
        let (mut seuil, mut inverse) = ui.data(|d| d.get_temp::<(u8, bool)>(id)).unwrap_or((128, false));
        ui.horizontal(|ui| {
            ui.label("Seuil");
            ui.add(egui::Slider::new(&mut seuil, 10..=245)).on_hover_text("Les pixels plus sombres que ce seuil forment les zones vectorisées");
        });
        ui.checkbox(&mut inverse, "Inverser (zones claires sur fond sombre)");
        ui.data_mut(|d| d.insert_temp(id, (seuil, inverse)));
        if ui.button("Vectoriser").on_hover_text("Les contours des zones sombres vont sur un nouveau contour du dessin").clicked() {
            let m = c.vectoriser_fond(seuil, inverse).unwrap_or_else(|e| format!("Vectorisation impossible : {e}"));
            req.push(Request::Status(m));
        }
    });
}

/// Champ du nouveau nom : `Some(true)` quand il est validé, `Some(false)` quand il est abandonné.
fn name_field(ui: &mut Ui, buf: &mut String) -> Option<bool> {
    let r = ui.add(egui::TextEdit::singleline(buf).desired_width(150.0));
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(false);
    }
    if r.lost_focus() {
        return Some(true);
    }
    // à l'ouverture seulement : reprendre la main ensuite empêcherait de valider
    if !r.has_focus() {
        r.request_focus();
    }
    None
}

/// Renomme un contour (calque) ; les parcours et commentaires qui le visent suivent.
fn rename_contour(c: &mut Cnc, old: &str, new: &str) -> Option<String> {
    if new.is_empty() || new == old {
        return None;
    }
    if c.sketch.layers().iter().any(|l| l.name == new) {
        return Some(format!("Un contour s'appelle déjà « {new} »"));
    }
    if let Err(e) = c.sketch.session.execute("layer.set", &serde_json::json!({ "name": old, "newName": new })) {
        return Some(e.to_string());
    }
    for tp in &mut c.project.toolpaths {
        for l in &mut tp.layers {
            if l == old {
                *l = new.to_owned();
            }
        }
    }
    if let Some(t) = c.project.comments.remove(old) {
        c.project.comments.insert(new.to_owned(), t);
    }
    c.expanded.remove(old);
    None
}

/// Confirmation avant de supprimer un contour et tous ses objets (annulable par Ctrl+Z).
fn delete_window(c: &mut Cnc, ui: &mut Ui, msg: &mut Option<String>) {
    let Some(name) = c.delete_contour.clone() else { return };
    let n = c.sketch.objects_on(&name).len();
    let used: Vec<String> = c.project.toolpaths.iter().filter(|t| t.layers.contains(&name)).map(|t| t.name.clone()).collect();
    let mut choice = None;
    egui::Modal::new(egui::Id::unique("supprimer-contour")).show(ui.ctx(), |ui| {
        ui.set_width(380.0);
        ui.label(RichText::new(format!("Supprimer le contour « {name} » ?")).strong().size(15.0));
        ui.label(format!("{n} objet(s) seront effacés (Ctrl+Z pour revenir en arrière)."));
        if !used.is_empty() {
            ui.label(RichText::new(format!("Parcours qui l'utilisent : {}", used.join(", "))).color(pal_warn(ui)));
        }
        ui.horizontal(|ui| {
            if ui.button("Supprimer").clicked() {
                choice = Some(true);
            }
            if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                choice = Some(false);
            }
        });
    });
    match choice {
        Some(true) => {
            c.delete_contour = None;
            keep(msg, delete_contour(c, &name));
        }
        Some(false) => c.delete_contour = None,
        None => {}
    }
}

fn pal_warn(ui: &Ui) -> egui::Color32 {
    ui.visuals().warn_fg_color
}

fn delete_contour(c: &mut Cnc, name: &str) -> Option<String> {
    let hs: Vec<String> = c.sketch.objects_on(name).iter().map(|h| h.hex()).collect();
    if !hs.is_empty()
        && let Err(e) = c.sketch.session.execute("erase", &serde_json::json!({ "handles": hs }))
    {
        return Some(e.to_string());
    }
    if c.sketch.current_layer() == name
        && let Some(other) = c.sketch.layers().into_iter().map(|l| l.name).find(|l| l != name && l != "Defpoints")
    {
        c.sketch.set_current_layer(&other);
    }
    if name != "0"
        && let Err(e) = c.sketch.session.execute("layer.delete", &serde_json::json!({ "name": name }))
    {
        return Some(e.to_string());
    }
    c.project.comments.remove(name);
    None
}

/// Garde le premier message d'erreur.
fn keep(msg: &mut Option<String>, e: Option<String>) {
    if msg.is_none() {
        *msg = e;
    }
}

/// Change une propriété (`on`, `locked`) du calque `name` ; renvoie l'erreur éventuelle.
fn set_layer(c: &mut Cnc, name: &str, key: &str, value: bool) -> Option<String> {
    let mut m = serde_json::Map::new();
    m.insert("name".into(), name.into());
    m.insert(key.into(), value.into());
    let r = c.sketch.session.execute("layer.set", &serde_json::Value::Object(m));
    // les objets cachés ou verrouillés quittent la sélection
    let sel = c.sketch.editable(&c.sketch.session.selection());
    c.sketch.session.set_selection(sel);
    r.err().map(|e| e.to_string())
}

/// Petit bouton icône de l'arbre des contours ; `on` : état actif (surligné).
fn tool(ui: &mut Ui, pal: &Palette, icon: Icon, tip: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, egui::CornerRadius::same(5), pal.hover);
    }
    crate::icons::paint(ui.painter(), r.shrink(4.0), icon, if on { pal.blue } else { ui.visuals().text_color() });
    resp.on_hover_text(tip).clicked()
}

// ---------------------------------------------------------------------- 5 Parcours (voir arbre.rs)

/// Avance, plongée, rotation et passes proposées par la banque d'outils pour le parcours `i`.
pub fn suggest_speeds(c: &mut Cnc, i: usize) -> String {
    let Some(tp) = c.project.toolpaths.get(i).cloned() else { return String::new() };
    if tp.tool.id.is_empty() {
        return "Choisir d'abord un outil de la banque".into();
    }
    if c.project.stock.material.is_empty() {
        return "Choisir d'abord la matière du brut (étape Brut)".into();
    }
    let (mat, projet) = (c.project.stock.material.clone(), c.project.clone());
    let r = c.tooldb().and_then(|db| outillage::coupe(db, &tp.tool.id, &mat, &outillage::machine(db, &projet)));
    match r {
        Ok(Some(p)) => {
            c.retenir(&format!("vitesses de « {} »", tp.name));
            if let Some(t) = c.project.toolpaths.get_mut(i) {
                t.feed = p.feed_mm_min.round();
                t.plunge = p.plunge_mm_min.round();
                t.rpm = p.rpm.round();
                t.stepdown = (p.stepdown_mm * 100.0).round() / 100.0;
                if let Some(so) = p.stepover_mm {
                    t.stepover = (so * 100.0).round() / 100.0;
                }
            }
            format!("Vitesses proposées : {:.0} mm/min, {:.0} tr/min, passe {:.2} mm", p.feed_mm_min, p.rpm, p.stepdown_mm)
        }
        Ok(None) => "Pas de référence de coupe pour cet outil et cette matière".into(),
        Err(e) => format!("Banque d'outils : {e}"),
    }
}

// ---------------------------------------------------------------------- 6 Simulation

fn simulation(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let project = c.project.clone();
    let job = c.apercu().job.clone();
    let a_jour = c.parcours_a_jour();
    let hits = toolpaths::clamp_hits(&project, &job);
    widgets::card(ui, pal, Some("Vérifications"), |ui| {
        if !a_jour {
            widgets::status_line(ui, pal, Icon::Info, pal.blue, "Calcul des parcours en cours : ces vérifications portent sur la version d'avant");
        }
        if job.groups.is_empty() {
            widgets::status_line(ui, pal, Icon::Info, pal.blue, "Aucun parcours actif");
        }
        for (op, clamp) in &hits {
            widgets::status_line(ui, pal, Icon::Error, pal.bad, &format!("{op} passe dans la zone de {clamp}"));
        }
        let s = project.stock.size;
        let t = project.machine.travel;
        if s[0] > t[0] || s[1] > t[1] {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, "Le brut dépasse la course de la machine");
        }
        for w in gamme::alertes(&project).iter().chain(&job.warnings) {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, w);
        }
        let deepest = job.groups.iter().flat_map(|g| g.ops.iter()).flat_map(|o| o.moves()).map(|m| m.target().z).fold(0.0, f64::min);
        if -deepest > s[2] + 1e-6 {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, &format!("Usinage à {:.2} mm sous le dessus : plus que l'épaisseur du brut", -deepest));
        }
        for g in &job.groups {
            for o in &g.ops {
                for w in &o.warnings {
                    widgets::status_line(ui, pal, Icon::Warn, pal.warn, &format!("{} : {w}", o.name));
                }
            }
        }
        if a_jour && hits.is_empty() && !job.groups.is_empty() {
            widgets::status_line(ui, pal, Icon::Ok, pal.ok, "Aucun passage dans les brides");
        }
    });
    super::simulation::cartes(c, ui, pal);
}

// ---------------------------------------------------------------------- 6 bis Coût

/// Étape « Coût » (avant la simulation) : durée estimée par outil et par parcours, puis coût de
/// revient (matière, machine, usure des outils).
fn cout_etape(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let project = c.project.clone();
    let job = c.apercu().job.clone();
    if !c.parcours_a_jour() {
        widgets::status_line(ui, pal, Icon::Info, pal.blue, "Calcul des parcours en cours : chiffres de la version d'avant");
    }
    widgets::card(ui, pal, Some("Durée estimée"), |ui| {
        let mut total = 0.0;
        for g in &job.groups {
            let st = g.stats(job.heights);
            total += st.seconds;
            ui.label(RichText::new(format!("{}  -  {:.0} mm usinés, {}", makercraft_cam::job::tool_label(&g.tool), st.cut_length, duration(st.seconds))).size(13.0));
            // durée de chaque parcours du groupe (t140)
            let mut pos = makercraft_geom::Vec3::new(0.0, 0.0, job.heights.safe_z);
            for o in &g.ops {
                let s = makercraft_cam::stats(o.moves(), pos);
                if let Some(m) = o.moves().last() {
                    pos = m.target();
                }
                ui.label(RichText::new(format!("      {}  :  {}", o.name, duration(s.seconds))).size(12.0).color(pal.weak));
            }
        }
        ui.label(RichText::new(format!("Total : {}", duration(total))).font(theme::bold(14.0)));
    });
    // coût de revient (t262) : prix et durée de vie des outils lus dans le magasin
    let mut secondes = 0.0;
    let mut usures = Vec::new();
    for g in &job.groups {
        let s = g.stats(job.heights).seconds;
        secondes += s;
        let item = u32::try_from(g.tool.number).ok().and_then(|n| c.tooldb().ok().and_then(|db| db.stock_item(n).ok()));
        let (prix, vie_min) = item.map_or((0.0, 0.0), |i| (i.price_eur, i.life_min));
        usures.push(cout::Usure { nom: format!("T{}", g.tool.number), prix, vie_min, minutes: s / 60.0 });
    }
    cout::carte(ui, pal, &mut c.cout, &project.stock.material, project.stock.size, secondes, usures);
}

/// Durée lisible : secondes sous la minute (un perçage de quelques trous ne fait pas « 0 min »),
/// minutes et secondes sous 10 min, puis minutes, puis heures.
pub(super) fn duration(s: f64) -> String {
    let s = s.max(0.0).round() as i64;
    if s < 60 {
        format!("{s} s")
    } else if s < 600 {
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        let m = (s as f64 / 60.0).round() as i64;
        if m >= 60 { format!("{} h {:02} min", m / 60, m % 60) } else { format!("{m} min") }
    }
}

// ---------------------------------------------------------------------- 7 Usinage

fn machining(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let job = c.apercu().job.clone();
    let a_jour = c.parcours_a_jour();
    widgets::card(ui, pal, Some("Programme"), |ui| {
        ui.label(format!("{} outil(s), {} parcours", job.groups.len(), job.groups.iter().map(|g| g.ops.len()).sum::<usize>()));
        for g in &job.groups {
            ui.horizontal(|ui| {
                widgets::pill(ui, &format!("T{}", g.tool.number), pal.orange_soft, pal.orange);
                ui.add(egui::Label::new(RichText::new(format!("{}  -  Ø{} mm", g.tool.name, makercraft_cam::gcode::num(g.tool.diameter))).size(13.0)).truncate());
            });
        }
        ui.label(RichText::new("Un seul fichier Grbl : pause M0 à chaque changement d'outil.").size(12.5).color(pal.weak));
        ui.horizontal(|ui| {
            let on = a_jour && !job.groups.is_empty();
            if widgets::button(ui, pal, Some(Icon::Export), "Écrire le .nc...", Kind::Component, on).clicked() {
                write_gcode(c, req, false);
            }
            if widgets::button(ui, pal, Some(Icon::Play), "Vers Machines", Kind::Plain, on).clicked() {
                write_gcode(c, req, true);
            }
        });
        match &c.written {
            Some(Ok(p)) => widgets::status_line(ui, pal, Icon::Ok, pal.ok, &format!("Écrit : {}", p.display())),
            Some(Err(e)) => widgets::status_line(ui, pal, Icon::Error, pal.bad, e),
            None => {}
        }
    });
    widgets::card(ui, pal, Some("Sûreté"), |ui| {
        ui.label(RichText::new("Avant d'usiner : brut bridé comme prévu, zéro pièce pris, passage à vide conseillé. L'envoi à une vraie machine demande une confirmation dans l'atelier Machines.").size(12.5).color(pal.weak));
    });
}

/// Écrit le G-code ; `send` : dans un fichier temporaire, puis l'ouvre dans l'atelier Machines.
pub fn write_gcode(c: &mut Cnc, req: &mut Vec<Request>, send: bool) {
    let project = c.project.clone();
    let job = c.job().clone();
    let hits = toolpaths::clamp_hits(&project, &job);
    if !hits.is_empty() {
        req.push(Request::Status(format!("G-code non écrit : {} passe dans une zone de bridage (voir Simulation)", hits[0].0)));
        c.step = Step::Simulation;
        return;
    }
    let code = makercraft_cam::gcode::write_all(&job);
    let stem = c.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "projet".to_owned(), |s| s.to_string_lossy().into_owned());
    let path = if send {
        Some(std::env::temp_dir().join(format!("{}.nc", makercraft_cam::ext::file_stem_safe(&stem))))
    } else {
        let mut d = rfd::FileDialog::new().set_title("Écrire le G-code").add_filter("G-code", &["nc"]).set_file_name(format!("{stem}.nc"));
        if let Some(dir) = c.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        d.save_file()
    };
    let Some(path) = path else { return };
    let r = std::fs::write(&path, code).map(|()| path.clone()).map_err(|e| format!("{} : {e}", path.display()));
    match &r {
        Ok(p) if send => req.push(Request::SendProgram(p.clone())),
        Ok(p) => req.push(Request::Status(format!("G-code écrit : {}", p.display()))),
        Err(e) => req.push(Request::Status(format!("Échec : {e}"))),
    }
    c.written = Some(r);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une image avec ces touches, et ce que le champ du nom en dit.
    fn frame(ctx: &egui::Context, buf: &mut String, keys: &[egui::Key]) -> Option<bool> {
        let events = keys.iter().map(|k| egui::Event::Key { key: *k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }).collect();
        let mut out = None;
        let mut full = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| out = name_field(ui, buf));
        // aucune carte graphique ici : les textures ne servent pas
        full.textures_delta.clear();
        out
    }

    #[test]
    fn enter_confirms_a_new_contour_name_and_escape_drops_it() {
        for (key, want) in [(egui::Key::Enter, true), (egui::Key::Escape, false)] {
            let ctx = egui::Context::default();
            let mut buf = "Plaquette".to_owned();
            for _ in 0..3 {
                assert_eq!(frame(&ctx, &mut buf, &[]), None);
            }
            assert_eq!(frame(&ctx, &mut buf, &[key]), Some(want), "{key:?}");
        }
    }

    #[test]
    fn a_renamed_contour_keeps_its_paths() {
        let mut c = Cnc::default();
        c.project.toolpaths.push(makercraft_mkc::Toolpath { layers: vec!["Contour 1".into()], ..Default::default() });
        assert_eq!(rename_contour(&mut c, "Contour 1", "Plaquette"), None);
        assert!(c.sketch.layers().iter().any(|l| l.name == "Plaquette"));
        assert_eq!(c.project.toolpaths[0].layers, ["Plaquette"]);
        assert_eq!(c.sketch.current_layer(), "Plaquette");
    }
}
