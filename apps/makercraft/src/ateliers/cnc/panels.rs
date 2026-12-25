//! Panneau de gauche de l'atelier CNC : les réglages de l'étape en cours.

use makercraft_assistant_ui::champs::Unite as _;
use eframe::egui::{self, DragValue, RichText, Sense, Ui, vec2};
use makercraft_langue::{t, tf, unites};
use makercraft_cam::gcode::Dialect;
use makercraft_dao::LayerInfo;
use makercraft_mkc::{XyOrigin, ZOrigin};

use super::securite::Niveau;
use super::{Cnc, Request, Step, arbre, bridage, cout, outillage, sketch_view, verif};
use crate::icons::Icon;
use crate::prefs::Units;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Ligne « Étape n / 9 », toujours visible en haut du panneau.
pub fn entete(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    // où l'on en est dans la chronologie, avec l'étape précédente et la suivante
    let i = c.step.index();
    // rubrique d'aide de l'étape (comme App::help_topic) : ampoule après le titre, zone dessous
    let topic = c.help_topic();
    ui.horizontal(|ui| {
        ui.label(RichText::new(tf!("ÉTAPE {} / {}", i + 1, Step::ALL.len())).font(theme::bold(11.0)).color(pal.dim));
        ui.label(RichText::new(c.step.label()).font(theme::bold(15.0)).color(pal.blue));
        crate::aide_contexte::icone(ui, &topic);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(i + 1 < Step::ALL.len(), egui::Button::new(">").small()).on_hover_text(t!("Étape suivante")).clicked() {
                c.step = Step::from_index(i + 1);
            }
            if ui.add_enabled(i > 0, egui::Button::new("<").small()).on_hover_text(t!("Étape précédente")).clicked() {
                c.step = Step::from_index(i - 1);
            }
        });
    });
}

/// Aide et cartes de réglages de l'étape : ce qui défile sous l'en-tête.
pub fn show(c: &mut Cnc, ui: &mut Ui, pal: &Palette, units: Units, req: &mut Vec<Request>) {
    let topic = c.help_topic();
    let commande = topic.starts_with(crate::aide::COMMANDE);
    if commande {
        ui.label(RichText::new(crate::aide_contexte::titre(&topic)).font(theme::bold(13.0)));
    }
    crate::aide_contexte::zone(ui, &topic);
    // ce que la commande attend maintenant (t007) : suit chaque clic
    if commande && let Some(p) = c.sketch.session.current_prompt() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t!("Maintenant :")).color(pal.dim));
            ui.label(RichText::new(sketch_view::translate(&p.message)).font(theme::bold(13.0)).color(pal.orange));
        });
    }
    let _ = units;
    match c.step {
        Step::Machine => machine(c, ui, pal, req),
        Step::Brut => stock(c, ui, pal, req),
        Step::Dessin => drawing(c, ui, pal, req),
        Step::Outils => arbre::outils(c, ui, pal, req),
        Step::Parcours => {
            arbre::parcours(c, ui, pal, req);
            bridage::carte_arret(c, ui, pal);
        }
        Step::Imbrication => c.panneau_imbrication(ui, pal, req),
        Step::Cout => cout::panneau(c, ui, pal),
        Step::Simulation => simulation(c, ui, pal),
        Step::Usinage => machining(c, ui, pal, req),
    }
}

fn num(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(110.0, 20.0), Sense::hover());
        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, theme::regular(13.0), ui.visuals().weak_text_color());
        ui.add(DragValue::new(v).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(range).speed(0.5).max_decimals(3).unite(suffix));
    });
}

// ---------------------------------------------------------------------- 1 Machine

fn machine(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let machines = c.tooldb().and_then(|db| db.machines().map_err(|e| e.to_string()));
    let profils = c.tooldb().and_then(|db| db.profiles().map_err(|e| e.to_string())).unwrap_or_default();
    let mut choisir = false;
    super::onglets::carte(ui, pal, t!("Machine"), t!("Machine"), |ui| {
        match &machines {
            Ok(list) => {
                if widgets::button(ui, pal, Some(Icon::Machines), t!("Choisir la machine..."), widgets::Kind::Plain, true).clicked() {
                    choisir = true;
                }
                ui.add_space(4.0);
                let id = c.project.machine.tooldb_id.as_str();
                let classe = profils.iter().find(|p| p.id == id).map_or(id, |p| p.class.as_str());
                if let Some(m) = list.iter().find(|m| m.id == classe) {
                    widgets::caption(ui, pal, t!("Broche"));
                    ui.label(tf!("{:.0} à {:.0} tr/min, outils jusqu'à {:.1} mm", m.rpm_min, m.rpm_max, m.max_diameter_mm));
                }
            }
            Err(e) => widgets::status_line(ui, pal, Icon::Warn, pal.warn, &tf!("Banque d'outils : {e}")),
        }
        ui.horizontal(|ui| {
            widgets::caption(ui, pal, t!("Nom"));
            ui.text_edit_singleline(&mut c.project.machine.name);
        });
    });
    if choisir {
        c.ouvrir_machines(req);
    }
    let materials = c.tooldb().and_then(|db| db.materials().map_err(|e| e.to_string())).unwrap_or_default();
    super::onglets::carte(ui, pal, t!("Matière"), t!("Matière"), |ui| {
        let machine = c.project.machine.tooldb_id.clone();
        choix_matiere(ui, pal, &materials, &mut c.project.stock.material, &machine, "cnc-matiere-machine");
        ui.label(
            RichText::new(t!("La même que celle du brut. Le tableau des outils donne les vitesses proposées pour elle.")).size(12.5).color(pal.weak),
        );
    });
    super::onglets::carte(ui, pal, t!("Courses"), t!("Courses"), |ui| {
        let t = &mut c.project.machine.travel;
        num(ui, "X", &mut t[0], 10.0..=5000.0, " mm");
        num(ui, "Y", &mut t[1], 10.0..=5000.0, " mm");
        num(ui, "Z", &mut t[2], 5.0..=1000.0, " mm");
        let s = c.project.stock.size;
        let fits = s[0] <= t[0] && s[1] <= t[1];
        if fits {
            widgets::status_line(ui, pal, Icon::Ok, pal.ok, t!("Le brut tient dans la course"));
        } else {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, t!("Le brut dépasse la course de la machine"));
        }
        ui.checkbox(&mut c.cube_courses, t!("Voir le cube des courses en 3D"));
        if c.cube_courses {
            let scene = c.scene3d(pal);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
            c.view3d.show(ui, r, pal, &scene, "courses");
        }
    });
    bridage::carte_table(c, ui, pal, req);
    super::onglets::carte(ui, pal, t!("Contrôleur"), t!("Contrôleur"), |ui| {
        ui.label(&c.project.machine.controller);
        ui.label(RichText::new(t!("Le pilotage (connexion, envoi du programme) se fait dans l'atelier Machines.")).size(12.5).color(pal.weak));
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
        let couleur = if on {
            pal.orange
        } else if resp.hovered() {
            pal.text
        } else {
            pal.weak
        };
        ui.painter().circle_filled(c, if on { 7.0 } else { 4.5 }, couleur);
        if resp.clicked() {
            *choix = o;
        }
    }
}

// ---------------------------------------------------------------------- 2 Brut

fn stock(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let materials = c.tooldb().and_then(|db| db.materials().map_err(|e| e.to_string())).unwrap_or_default();
    let machine = c.project.machine.tooldb_id.clone();
    super::onglets::carte(ui, pal, t!("Brut"), t!("Brut"), |ui| {
        let s = &mut c.project.stock;
        let t = c.project.machine.travel;
        for (nom, v, min, max, course) in
            [(t!("Largeur (X)"), 0, 1.0, 5000.0, t[0]), (t!("Profondeur (Y)"), 1, 1.0, 5000.0, t[1]), (t!("Épaisseur (Z)"), 2, 0.1, 500.0, t[2])]
        {
            num(ui, nom, &mut s.size[v], min..=max, " mm");
            // t030 : curseur jusqu'à la course de la machine ; la saisie reste libre au-delà
            let haut = course.max(s.size[v]).max(min + 1.0);
            ui.spacing_mut().slider_width = (ui.available_width() - 12.0).max(80.0);
            ui.add(egui::Slider::new(&mut s.size[v], min..=haut).step_by(if v == 2 { 0.1 } else { 1.0 }).show_value(false));
        }
        choix_matiere(ui, pal, &materials, &mut s.material, &machine, "cnc-matiere");
        // t266 : sens du fil, dessiné en flèche sur le brut
        egui::ComboBox::from_id_salt("cnc-fil").selected_text(s.grain.label()).show_ui(ui, |ui| {
            for g in makercraft_mkc::Grain::ALL {
                ui.selectable_value(&mut s.grain, g, g.label());
            }
        });
        if s.grain != makercraft_mkc::Grain::Aucun {
            ui.label(
                RichText::new(t!("Les détails fins (dents, languettes, lettres) tiennent mieux s'ils suivent le fil : tourner la pièce de 90° sinon."))
                    .size(12.5)
                    .color(pal.weak),
            );
        }
    });
    let travel = c.project.machine.travel;
    super::onglets::carte(ui, pal, t!("Position"), t!("Brut sur la table"), |ui| {
        let s = &mut c.project.stock;
        ui.horizontal(|ui| {
            grille9(ui, pal, &mut s.table_anchor, "cnc-table");
            ui.label(RichText::new(s.table_anchor.label()).strong());
        });
        num(ui, t!("Décalage X"), &mut s.table_offset[0], -5000.0..=5000.0, " mm");
        num(ui, t!("Décalage Y"), &mut s.table_offset[1], -5000.0..=5000.0, " mm");
        let [x, y] = s.on_table(travel);
        ui.label(
            RichText::new(tf!(
                "Coin avant gauche du brut à X {} Y {} mm du coin avant gauche de la table (vue 3D de l'étape Machine).",
                makercraft_cam::gcode::num(x),
                makercraft_cam::gcode::num(y)
            ))
            .size(12.5)
            .color(pal.weak),
        );
        if x < -0.01 || y < -0.01 || x + s.size[0] > travel[0] + 0.01 || y + s.size[1] > travel[1] + 0.01 {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, t!("Le brut sort de la course de la machine à cette position"));
        }
    });
    super::onglets::carte(ui, pal, t!("Zéro"), t!("Zéro pièce"), |ui| {
        let s = &mut c.project.stock;
        ui.horizontal(|ui| {
            grille9(ui, pal, &mut s.xy_origin, "cnc-zero9");
            ui.vertical(|ui| {
                ui.label(RichText::new("X0 Y0").strong());
                ui.label(RichText::new(s.xy_origin.label()).strong());
            });
        });
        ui.radio_value(&mut s.z_origin, ZOrigin::Dessus, format!("Z0 : {}", ZOrigin::Dessus.label()));
        ui.radio_value(&mut s.z_origin, ZOrigin::Dessous, format!("Z0 : {}", ZOrigin::Dessous.label()));
        if s.z_origin == ZOrigin::Dessous {
            // t036 : le zéro se prend sur le martyr, le fichier remonte de l'épaisseur du brut
            ui.label(
                RichText::new(tf!(
                    "Zéro Z pris sur le martyr : chaque Z du G-code est relevé de {} mm. L'épaisseur saisie doit être la vraie.",
                    makercraft_cam::gcode::num(s.size[2])
                ))
                .size(12.5)
                .color(pal.weak),
            );
        }
        num(ui, t!("Hauteur de sécurité"), &mut c.project.safe_z, 1.0..=100.0, " mm");
        let cl = c.project.clearance();
        if cl > c.project.safe_z {
            ui.label(RichText::new(tf!("Relevée à {cl:.1} mm pour passer au-dessus des brides.")).size(12.5).color(pal.weak));
        }
    });
    bridage::carte_martyr_absent(c, ui, pal);
    bridage::carte_brides(c, ui, pal);
    bridage::carte_montages(c, ui, pal);
    bridage::carte_planeite(c, ui, pal);
    bridage::carte_nid(c, ui, pal, req);
}

// ---------------------------------------------------------------------- 3 Dessin

fn drawing(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let mut layers: Vec<LayerInfo> = c.sketch.layers().into_iter().filter(|l| l.name != "Defpoints" && (l.name != "0" || l.objects > 0)).collect();
    ranger(&mut layers, |l| &l.name, &c.project.order);
    let mut deplacer = None;
    let current = c.sketch.current_layer();
    let mut msg = None;

    // barre d'outils de l'arbre
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let solo = c.solo.is_some();
        if tool(ui, pal, Icon::Solo, t!("Contour courant seul (cliquer de nouveau pour rétablir)"), solo) {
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
        if tool(ui, pal, Icon::EyeOff, t!("Masquer les autres contours"), false) {
            c.solo = None;
            for l in layers.iter().filter(|l| l.name != current) {
                keep(&mut msg, set_layer(c, &l.name, "on", false));
            }
        }
        if tool(ui, pal, Icon::Eye, t!("Tout afficher"), false) {
            c.solo = None;
            for l in &layers {
                keep(&mut msg, set_layer(c, &l.name, "on", true));
            }
        }
        if tool(ui, pal, Icon::Unlock, t!("Tout déverrouiller"), false) {
            for l in layers.iter().filter(|l| l.locked) {
                keep(&mut msg, set_layer(c, &l.name, "locked", false));
            }
        }
        let all_open = !layers.is_empty() && layers.iter().all(|l| c.expanded.contains(&l.name));
        if tool(ui, pal, if all_open { Icon::Collapse } else { Icon::Expand }, if all_open { t!("Tout replier") } else { t!("Tout déplier") }, false) {
            if all_open {
                c.expanded.clear();
            } else {
                c.expanded.extend(layers.iter().map(|l| l.name.clone()));
            }
        }
        if tool(ui, pal, Icon::New, t!("Nouveau contour"), false) {
            c.command("cnc.contour_nouveau", req);
        }
    });

    // arbre des contours : un calque = un contour
    super::onglets::carte(ui, pal, t!("Contours"), t!("Contours"), |ui| {
        if layers.is_empty() {
            ui.label(RichText::new(t!("Aucun contour.")).color(pal.weak));
        }
        for l in &layers {
            let paths = c.sketch.contours(&l.name, 0.05);
            let open = c.expanded.contains(&l.name);
            let ligne = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if tool(ui, pal, if open { Icon::Collapse } else { Icon::Expand }, if open { t!("Replier") } else { t!("Déplier") }, false) {
                    if open {
                        c.expanded.remove(&l.name);
                    } else {
                        c.expanded.insert(l.name.clone());
                    }
                }
                // la pastille de couleur sert de poignée (t285)
                let (r, poignee) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::drag());
                poignee.dnd_set_drag_payload(ContourGlisse(l.name.clone()));
                let pastille = egui::Rect::from_center_size(r.center(), vec2(12.0, 12.0));
                ui.painter().rect_filled(pastille, egui::CornerRadius::same(3), egui::Color32::from_rgb(l.rgb[0], l.rgb[1], l.rgb[2]));
                poignee.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(t!("Glisser pour changer l'ordre des contours"));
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
                    let r = ui
                        .radio(cur, name)
                        .interact(Sense::click_and_drag())
                        .on_hover_text(t!("Contour courant : ce qu'on dessine va dessus ; double-clic ou F2 : renommer ; clic droit : menu"));
                    r.dnd_set_drag_payload(ContourGlisse(l.name.clone()));
                    if r.clicked() {
                        c.sketch.set_current_layer(&l.name);
                    }
                    if r.double_clicked() || (cur && ui.input(|i| i.key_pressed(egui::Key::F2)) && !ui.ctx().egui_wants_keyboard_input()) {
                        c.renaming = Some((l.name.clone(), l.name.clone()));
                    }
                    r.context_menu(|ui| {
                        if ui.button(t!("Renommer (F2)")).clicked() {
                            c.renaming = Some((l.name.clone(), l.name.clone()));
                        }
                        if ui.button(t!("Sélectionner ses objets")).clicked() {
                            let hs = c.sketch.objects_on(&l.name);
                            c.sketch.session.set_selection(hs);
                        }
                        ui.separator();
                        if ui.button(t!("Supprimer le contour...")).clicked() {
                            c.delete_contour = Some(l.name.clone());
                        }
                    });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tool(
                        ui,
                        pal,
                        if l.locked { Icon::Lock } else { Icon::Unlock },
                        if l.locked { t!("Verrouillé : cliquer pour déverrouiller") } else { t!("Verrouiller (plus de modification possible)") },
                        l.locked,
                    ) {
                        keep(&mut msg, set_layer(c, &l.name, "locked", !l.locked));
                    }
                    if tool(
                        ui,
                        pal,
                        if l.visible { Icon::Eye } else { Icon::EyeOff },
                        if l.visible { t!("Visible : cliquer pour masquer") } else { t!("Masqué : cliquer pour afficher") },
                        !l.visible,
                    ) {
                        c.solo = None;
                        keep(&mut msg, set_layer(c, &l.name, "on", !l.visible));
                    }
                    let used: Vec<&str> = c.project.toolpaths.iter().filter(|t| t.layers.contains(&l.name)).map(|t| t.name.as_str()).collect();
                    if !used.is_empty() {
                        let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        crate::icons::paint(ui.painter(), r, Icon::Link, pal.orange);
                        resp.on_hover_text(tf!("Utilisé par : {}", used.join(", ")));
                    }
                    if c.project.comments.contains_key(&l.name) {
                        let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        crate::icons::paint(ui.painter(), r, Icon::Comment, pal.weak);
                        resp.on_hover_text(t!("Ce contour a un commentaire (panneau de droite, onglet Commentaires)"));
                    }
                });
            });
            if let Some(d) = depose(ui, pal, ligne.response.rect, &l.name) {
                deplacer = Some(d);
            }
            if open {
                ui.indent(("contour", &l.name), |ui| {
                    if paths.is_empty() {
                        ui.label(RichText::new(t!("vide")).size(12.0).color(pal.weak));
                    }
                    for (i, p) in paths.iter().enumerate() {
                        let kind = if p.closed { t!("fermé") } else { t!("ouvert") };
                        ui.label(RichText::new(tf!("Tracé {} : {kind}, {} points", i + 1, p.points.len())).size(12.0).color(if p.closed {
                            pal.weak
                        } else {
                            pal.warn
                        }));
                    }
                    ui.label(RichText::new(tf!("{} objet(s)", l.objects)).size(12.0).color(pal.dim));
                });
            }
        }
    });
    if let Some((nom, cible, avant)) = deplacer {
        c.project.order = deplace(layers.iter().map(|l| l.name.clone()).collect(), &nom, &cible, avant);
    }
    delete_window(c, ui, &mut msg);
    if let Some(m) = msg {
        req.push(Request::Status(m));
    }
    super::onglets::carte(ui, pal, t!("Dessiner"), t!("Dessiner"), |ui| {
        ui.label(RichText::new(t!("Les commandes du ruban (ou tapées : ligne, cercle, rect...) demandent leurs points : clic dans la vue, ou valeurs dans la ligne de commande (x,y ; @dx,dy ; longueur). Clic droit : menu de la commande ou de la sélection ; clic molette : menu des vues.")).size(12.5).color(pal.weak));
        ui.label(RichText::new(t!("Sélection : clic, ou rectangle glissé. Le cadre orange déplace, met à l'échelle et tourne (Maj : depuis le centre, pas de 15°) ; Entrée ouvre les cotes.")).size(12.5).color(pal.weak));
    });
    verif_traces(c, ui, pal, req);
    image_fond(c, ui, pal, req);
}

/// Carte « Vérifier les tracés » (t278) : défauts qui gêneraient un parcours.
fn verif_traces(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    super::onglets::carte(ui, pal, t!("Vérifier"), t!("Vérifier les tracés"), |ui| {
        if ui
            .button(t!("Vérifier"))
            .on_hover_text(t!("Segments nuls, tracés en double, contours qui se recoupent, contours ouverts là où un parcours veut une forme fermée"))
            .clicked()
        {
            c.verifier_traces();
        }
        // le dessin a changé depuis : les défauts affichés ne sont plus à leur place
        if c.verif.is_some() && c.verif_revision != c.sketch.revision() {
            c.verifier_traces();
        }
        let mut montrer = None;
        let mut reparer = false;
        match &c.verif {
            None => {
                ui.label(RichText::new(t!("À faire après un import, ou si un parcours refuse un contour.")).size(12.0).color(pal.weak));
            }
            Some(v) if v.is_empty() => widgets::status_line(ui, pal, Icon::Ok, pal.ok, t!("Aucun défaut trouvé")),
            Some(v) => {
                for d in v.iter().take(30) {
                    ui.horizontal(|ui| {
                        if ui.small_button(t!("Voir")).on_hover_text(t!("Sélectionner le tracé en cause")).clicked() {
                            montrer = Some((d.calque.clone(), d.ou));
                        }
                        widgets::status_line(ui, pal, Icon::Warn, pal.warn, &tf!("{} : {} (près de {} ; {})", d.calque, d.genre.texte(), unites::pres(d.ou.x, 1), unites::pres(d.ou.y, 1)));
                    });
                }
                if v.len() > 30 {
                    ui.label(RichText::new(tf!("... et {} autres", v.len() - 30)).size(12.0).color(pal.weak));
                }
                if v.iter().any(|d| d.genre.reparable()) {
                    reparer = ui.button(t!("Réparer")).on_hover_text(t!("Retire les doublons et les points en trop, referme les contours ouverts de moins de 0,2 mm (Ctrl+Z annule)")).clicked();
                }
            }
        }
        if let Some((calque, ou)) = montrer {
            let h = c.sketch.objet_pres(&calque, ou, 0.5);
            c.sketch.session.set_selection(h.into_iter().collect());
        }
        if reparer && let Some(v) = c.verif.take() {
            let msg = verif::reparer(&mut c.sketch, &v).unwrap_or_else(|e| tf!("Réparation incomplète : {e}"));
            req.push(Request::Status(msg));
            c.verifier_traces();
        }
    });
}

/// Carte « Image de fond » (t282, t108) : image à décalquer, posée sous le dessin, et sa
/// vectorisation en contour.
fn image_fond(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    super::onglets::carte(ui, pal, t!("Image"), t!("Image de fond"), |ui| {
        let Some(mut f) = c.project.fond.clone().filter(|_| c.fond.presente()) else {
            ui.label(
                RichText::new(t!("Une photo, un scan ou un croquis d'élève à décalquer, ou à vectoriser. Elle n'est jamais usinée."))
                    .size(12.5)
                    .color(pal.weak),
            );
            if ui.button(t!("Charger une image (PNG, JPEG)...")).clicked() {
                c.charger_fond(req);
            }
            return;
        };
        num(ui, t!("Largeur réelle"), &mut f.width, 1.0..=5000.0, " mm");
        ui.label(RichText::new(tf!("Hauteur : {} mm", makercraft_cam::gcode::num(c.fond.hauteur(f.width)))).size(12.0).color(pal.weak));
        num(ui, t!("Coin bas gauche X"), &mut f.x, -5000.0..=5000.0, " mm");
        num(ui, t!("Coin bas gauche Y"), &mut f.y, -5000.0..=5000.0, " mm");
        ui.horizontal(|ui| {
            ui.label(t!("Opacité"));
            ui.add(egui::Slider::new(&mut f.opacity, 0.05..=1.0).show_value(false));
            ui.checkbox(&mut f.visible, t!("Visible"));
        });
        if Some(&f) != c.project.fond.as_ref() {
            c.project.fond = Some(f);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(t!("Caler sur le brut")).on_hover_text(t!("Coin bas gauche et largeur du brut")).clicked() {
                c.caler_fond();
            }
            if ui.button(t!("Changer...")).clicked() {
                c.charger_fond(req);
            }
            if ui.button(t!("Retirer")).clicked() {
                c.retirer_fond();
            }
        });
        ui.separator();
        let id = egui::Id::unique("cnc-vectoriser");
        let (mut seuil, mut inverse) = ui.data(|d| d.get_temp::<(u8, bool)>(id)).unwrap_or((128, false));
        ui.horizontal(|ui| {
            ui.label(t!("Seuil"));
            ui.add(egui::Slider::new(&mut seuil, 10..=245)).on_hover_text(t!("Les pixels plus sombres que ce seuil forment les zones vectorisées"));
        });
        ui.checkbox(&mut inverse, t!("Inverser (zones claires sur fond sombre)"));
        ui.data_mut(|d| d.insert_temp(id, (seuil, inverse)));
        if ui.button(t!("Vectoriser")).on_hover_text(t!("Les contours des zones sombres vont sur un nouveau contour du dessin")).clicked() {
            let m = c.vectoriser_fond(seuil, inverse).unwrap_or_else(|e| tf!("Vectorisation impossible : {e}"));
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

/// Contour que l'on glisse dans l'arbre.
struct ContourGlisse(String);

/// Range des contours dans l'ordre choisi ; ceux qui n'y sont pas gardent leur place, à la fin.
pub(super) fn ranger<T>(v: &mut [T], nom: impl Fn(&T) -> &String, ordre: &[String]) {
    if !ordre.is_empty() {
        v.sort_by_key(|x| ordre.iter().position(|n| n == nom(x)).unwrap_or(usize::MAX));
    }
}

/// Trait de dépôt sur la ligne d'un contour ; au lâcher : contour glissé, contour visé, avant ou après.
fn depose(ui: &Ui, pal: &Palette, r: egui::Rect, nom: &str) -> Option<(String, String, bool)> {
    let glisse = egui::DragAndDrop::payload::<ContourGlisse>(ui.ctx())?;
    let y = ui.input(|i| i.pointer.interact_pos()).filter(|p| r.expand2(vec2(0.0, 3.0)).contains(*p))?.y;
    let avant = y < r.center().y;
    ui.painter().hline(r.x_range(), if avant { r.top() - 1.5 } else { r.bottom() + 1.5 }, egui::Stroke::new(2.5, pal.blue));
    if !ui.input(|i| i.pointer.any_released()) {
        return None;
    }
    egui::DragAndDrop::clear_payload(ui.ctx());
    Some((glisse.0.clone(), nom.to_owned(), avant))
}

/// Ordre des contours une fois `nom` posé avant ou après `cible`.
fn deplace(mut noms: Vec<String>, nom: &str, cible: &str, avant: bool) -> Vec<String> {
    if nom != cible && noms.iter().any(|n| n == cible) {
        noms.retain(|n| n != nom);
        let k = noms.iter().position(|n| n == cible).unwrap_or(noms.len());
        noms.insert(if avant { k } else { k + 1 }, nom.to_owned());
    }
    noms
}

/// Renomme un contour (calque) ; les parcours et commentaires qui le visent suivent.
fn rename_contour(c: &mut Cnc, old: &str, new: &str) -> Option<String> {
    if new.is_empty() || new == old {
        return None;
    }
    if c.sketch.layers().iter().any(|l| l.name == new) {
        return Some(tf!("Un contour s'appelle déjà « {new} »"));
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
    for n in c.project.order.iter_mut().filter(|n| *n == old) {
        *n = new.to_owned();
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
        ui.label(RichText::new(tf!("Supprimer le contour « {name} » ?")).strong().size(15.0));
        ui.label(tf!("{n} objet(s) seront effacés (Ctrl+Z pour revenir en arrière)."));
        if !used.is_empty() {
            ui.label(RichText::new(tf!("Parcours qui l'utilisent : {}", used.join(", "))).color(pal_warn(ui)));
        }
        ui.horizontal(|ui| {
            if ui.button(t!("Supprimer")).clicked() {
                choice = Some(true);
            }
            if ui.button(t!("Annuler")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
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
    c.project.order.retain(|n| n != name);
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
        return t!("Choisir d'abord un outil de la banque").into();
    }
    if c.project.stock.material.is_empty() {
        return t!("Choisir d'abord la matière du brut (étape Brut)").into();
    }
    let (mat, projet) = (c.project.stock.material.clone(), c.project.clone());
    let r = c.tooldb().and_then(|db| outillage::coupe(db, &tp.tool.id, &mat, &outillage::machine(db, &projet)));
    match r {
        Ok(Some(p)) => {
            c.retenir(&tf!("vitesses de « {} »", tp.name));
            if let Some(t) = c.project.toolpaths.get_mut(i) {
                t.feed = p.feed_mm_min.round();
                t.plunge = p.plunge_mm_min.round();
                t.rpm = p.rpm.round();
                t.stepdown = (p.stepdown_mm * 100.0).round() / 100.0;
                if let Some(so) = p.stepover_mm {
                    t.stepover = (so * 100.0).round() / 100.0;
                }
            }
            tf!("Vitesses proposées : {:.0} mm/min, {:.0} tr/min, passe {:.2} mm", p.feed_mm_min, p.rpm, p.stepdown_mm)
        }
        Ok(None) => t!("Pas de référence de coupe pour cet outil et cette matière").into(),
        Err(e) => tf!("Banque d'outils : {e}"),
    }
}

// ---------------------------------------------------------------------- 6 Simulation

fn simulation(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let job = c.apercu().job.clone();
    let a_jour = c.parcours_a_jour();
    let controles = c.controles();
    super::onglets::carte(ui, pal, t!("Vérifications"), t!("Vérifications"), |ui| {
        if !a_jour {
            widgets::status_line(ui, pal, Icon::Info, pal.blue, t!("Calcul des parcours en cours : ces vérifications portent sur la version d'avant"));
        }
        if job.groups.is_empty() {
            widgets::status_line(ui, pal, Icon::Info, pal.blue, t!("Aucun parcours actif"));
            return;
        }
        for k in &controles {
            let (i, coul) = match k.niveau {
                Niveau::Bloquant => (Icon::Stop, pal.bad),
                Niveau::Corriger => (Icon::Error, pal.bad),
                Niveau::Lire => (Icon::Warn, pal.warn),
            };
            widgets::status_line(ui, pal, i, coul, &k.texte);
            if !k.remede.is_empty() {
                ui.label(RichText::new(&k.remede).size(12.0).color(pal.weak));
            }
        }
        if a_jour && !controles.iter().any(|k| k.niveau == Niveau::Bloquant) {
            widgets::status_line(ui, pal, Icon::Ok, pal.ok, t!("Rien qui empêche d'écrire le programme"));
        }
    });
    super::simulation::arbre(c, ui, pal);
    super::simulation::cartes(c, ui, pal);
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
    super::onglets::carte(ui, pal, t!("Programme"), t!("Programme"), |ui| {
        ui.label(tf!("{} outil(s), {} parcours", job.groups.len(), job.groups.iter().map(|g| g.ops.len()).sum::<usize>()));
        for g in &job.groups {
            ui.horizontal(|ui| {
                widgets::pill(ui, &format!("T{}", g.tool.number), pal.orange_soft, pal.orange);
                ui.add(
                    egui::Label::new(RichText::new(tf!("{}  -  Ø{} mm", makercraft_langue::banque(&g.tool.name), makercraft_cam::gcode::num(g.tool.diameter))).size(13.0))
                        .truncate(),
                );
            });
        }
        ui.label(
            RichText::new(t!("La fenêtre d'écriture montre les contrôles, puis propose un fichier par outil ou un seul fichier."))
                .size(12.5)
                .color(pal.weak),
        );
        ui.horizontal_wrapped(|ui| {
            let on = a_jour && !job.groups.is_empty();
            if widgets::button(ui, pal, Some(Icon::Export), t!("Écrire le .nc..."), Kind::Component, on).clicked() {
                write_gcode(c, req, false);
            }
            if widgets::button(ui, pal, Some(Icon::Play), t!("Vers Machines"), Kind::Plain, on).clicked() {
                write_gcode(c, req, true);
            }
        });
        // t164 : ISO pour GPilote, mode expérimental
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                t!("Charly Robot (expérimental, sans garantie) : fichier .iso à ouvrir dans GPilote, ou .pcb avec l'Interface Charly."),
            )
            .size(12.5)
            .color(pal.weak),
        );
        ui.horizontal_wrapped(|ui| {
            let on = a_jour && !job.groups.is_empty();
            if widgets::button(ui, pal, Some(Icon::Export), t!("Pour GPilote..."), Kind::Plain, on).clicked() {
                write_charly(c, req);
            }
            ui.checkbox(&mut c.charly_z0_martyr, t!("Z0 sur le martyr")).on_hover_text(
                t!("Coché : tout le fichier remonte de l'épaisseur du brut, saisir 0 dans GPilote.\nDécoché : Z0 = dessus du brut, saisir l'épaisseur du brut dans GPilote."),
            );
        });
        match &c.written {
            Some(Ok(p)) => widgets::status_line(ui, pal, Icon::Ok, pal.ok, &tf!("Écrit : {}", p.display())),
            Some(Err(e)) => widgets::status_line(ui, pal, Icon::Error, pal.bad, e),
            None => {}
        }
    });
    super::onglets::carte(ui, pal, t!("Sûreté"), t!("Sûreté"), |ui| {
        ui.label(RichText::new(t!("Avant d'usiner : brut bridé comme prévu, zéro pièce pris, passage à vide conseillé. L'envoi à une vraie machine demande une confirmation dans l'atelier Machines.")).size(12.5).color(pal.weak));
    });
}

/// Fenêtre d'avant l'écriture du G-code (t299) ; `send` : l'ouvrir ensuite dans l'atelier Machines.
pub fn write_gcode(c: &mut Cnc, req: &mut Vec<Request>, send: bool) {
    c.ouvrir_ecriture(send, Dialect::Grbl, req);
}

/// Même fenêtre pour l'ISO de GPilote (Charly Robot, t164), toujours vers un fichier choisi : rien
/// ne part vers une machine.
pub fn write_charly(c: &mut Cnc, req: &mut Vec<Request>) {
    let d = Dialect::Charly { z0_martyr: c.charly_z0_martyr };
    c.ouvrir_ecriture(false, d, req);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une image avec ces touches, et ce que le champ du nom en dit.
    fn frame(ctx: &egui::Context, buf: &mut String, keys: &[egui::Key]) -> Option<bool> {
        let events = keys
            .iter()
            .map(|k| egui::Event::Key { key: *k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE })
            .collect();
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
    fn contours_are_reordered_by_dragging() {
        let v = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(deplace(v("A B C"), "C", "A", true), v("C A B"));
        assert_eq!(deplace(v("A B C"), "A", "B", false), v("B A C"));
        assert_eq!(deplace(v("A B C"), "B", "B", true), v("A B C"));
        let mut noms = v("A B C D");
        ranger(&mut noms, |n| n, &v("D B"));
        assert_eq!(noms, v("D B A C"));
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
