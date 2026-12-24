//! Panneaux des étapes Outils et Parcours : arbre des parcours groupés par outil (glisser pour
//! changer l'ordre, double-clic pour régler) et outils retenus pour la pièce.

use eframe::egui::{self, Align2, CornerRadius, FontId, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use makercraft_langue::{pl, t, tf, unites};
use makercraft_mkc::{PathKind, PathTool};

use super::{Cnc, Request, gamme, outillage};
use crate::icons::{self, Icon};
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Ce que l'on glisse dans l'arbre.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Glisse {
    Groupe { debut: usize, fin: usize },
    Parcours(usize),
}

/// Action demandée par l'arbre, faite une fois le dessin fini.
enum Action {
    Choisir(usize),
    Regler(usize),
    Supprimer(usize),
    Activer(usize),
    Deplacer(std::ops::Range<usize>, usize),
}

pub(super) fn icone(kind: PathKind) -> Icon {
    match kind {
        PathKind::ContourExterieur => Icon::Rect,
        PathKind::ContourInterieur => Icon::Offset,
        PathKind::SurLeTrait => Icon::Line,
        PathKind::Poche => Icon::Pocket,
        PathKind::Percage => Icon::Drill,
        PathKind::Gravure => Icon::Engrave,
        PathKind::Surfacage => Icon::Stock,
        PathKind::GravureV => Icon::VCarve,
        PathKind::Chanfrein => Icon::Chamfer,
        PathKind::Texture => Icon::Texture,
        PathKind::Relief3d => Icon::Cube,
    }
}

/// Petit bouton icône dans une ligne de l'arbre.
fn bouton(ui: &Ui, pal: &Palette, r: Rect, id: egui::Id, icon: Icon, nom: &str) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nom));
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(5), pal.hover);
    }
    icons::paint(ui.painter(), r.shrink(4.0), icon, if resp.hovered() { pal.text } else { pal.weak });
    resp.on_hover_text(nom).clicked()
}

/// Trait de dépôt au-dessus ou au-dessous de la ligne survolée ; renvoie `true` pour « avant ».
fn depot(ui: &Ui, pal: &Palette, r: Rect, resp: &egui::Response) -> Option<bool> {
    resp.dnd_hover_payload::<Glisse>()?;
    let y = ui.input(|i| i.pointer.hover_pos())?.y;
    let avant = y < r.center().y;
    let ligne = if avant { r.top() } else { r.bottom() };
    ui.painter().hline(r.x_range(), ligne, Stroke::new(2.5, pal.blue));
    Some(avant)
}

fn plage(g: Glisse) -> std::ops::Range<usize> {
    match g {
        Glisse::Groupe { debut, fin } => debut..fin,
        Glisse::Parcours(i) => i..i + 1,
    }
}

/// Numéro T d'un outil du projet ; un projet d'avant les numéros prend celui du magasin.
fn numero(fiches: &[makercraft_assistant_parcours::OutilDispo], t: &PathTool) -> Option<u32> {
    t.number.or_else(|| outillage::fiche(fiches, t).and_then(|f| f.number))
}

/// Étape Parcours : l'arbre, et rien d'autre.
pub(super) fn parcours(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let (infos, plaque, secondes) = {
        let b = c.apercu();
        let s: f64 = b.job.groups.iter().map(|g| g.stats(b.job.heights).seconds).sum();
        (b.paths.clone(), b.job.warnings.clone(), s)
    };
    let groupes = gamme::groupes(&c.project.toolpaths);
    let fiches = c.fiches_outils();
    let mut action = None;
    super::onglets::carte(ui, pal, t!("Parcours"), t!("Parcours"), |ui| {
        if c.project.toolpaths.is_empty() {
            ui.label(RichText::new(t!("Aucun parcours. Choisis un type dans le ruban : un assistant propose l'outil et les vitesses.")).size(13.0).color(pal.weak));
            return;
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        let n = gamme::changements(&c.project.toolpaths);
        ui.label(RichText::new(tf!("{} parcours, {n} changement(s) d'outil, {}", c.project.toolpaths.len(), super::panels::duration(secondes))).size(12.5).color(pal.weak));
        ui.add_space(4.0);
        for g in &groupes {
            let mut outil = c.project.toolpaths[g.start].tool.clone();
            outil.number = numero(&fiches, &outil);
            ligne_groupe(ui, pal, &outil, g, &mut action);
            for i in g.clone() {
                let t = &c.project.toolpaths[i];
                let soucis = infos.iter().find(|p| p.index == i).map(|p| p.warnings.join("\n")).filter(|w| !w.is_empty());
                ligne_parcours(ui, pal, i, t, c.selected_path == Some(i), soucis, &mut action);
            }
            ui.add_space(4.0);
        }
        ui.label(RichText::new(t!("Double-clic : réglages. Glisser un outil ou un parcours : changer l'ordre.")).size(12.0).color(pal.weak));
    });
    for m in gamme::alertes(&c.project).iter().chain(&plaque) {
        widgets::status_line(ui, pal, Icon::Warn, pal.warn, m);
    }
    if c.project.grid.count() > 1 {
        let g = &c.project.grid;
        widgets::status_line(ui, pal, Icon::Array, pal.blue, &tf!("{} pièces sur la plaque ({} x {})", g.count(), g.columns, g.rows));
    }
    let Some(a) = action else { return };
    match a {
        Action::Choisir(i) => c.selected_path = if c.selected_path == Some(i) { None } else { Some(i) },
        Action::Regler(i) => c.regler_parcours(i),
        Action::Supprimer(i) => c.demander_suppression(i),
        Action::Activer(i) => {
            let t = &c.project.toolpaths[i];
            let quoi = format!("« {} » {}", t.name, if t.enabled { t!("désactivé") } else { t!("activé") });
            c.retenir(&quoi);
            c.project.toolpaths[i].enabled = !c.project.toolpaths[i].enabled;
        }
        Action::Deplacer(de, vers) => {
            let mut v = c.project.toolpaths.clone();
            let avant = gamme::changements(&v);
            let Some(i) = gamme::deplacer(&mut v, de, vers) else { return };
            let apres = gamme::changements(&v);
            c.retenir(t!("ordre des parcours"));
            c.project.toolpaths = v;
            c.selected_path = Some(i);
            req.push(Request::Status(match apres.cmp(&avant) {
                std::cmp::Ordering::Greater => tf!("Ordre changé : {} changement(s) d'outil de plus", apres - avant),
                std::cmp::Ordering::Less => tf!("Ordre changé : {} changement(s) d'outil de moins", avant - apres),
                std::cmp::Ordering::Equal => t!("Ordre changé").to_owned(),
            }));
        }
    }
}

fn ligne_groupe(ui: &mut Ui, pal: &Palette, outil: &PathTool, g: &std::ops::Range<usize>, action: &mut Option<Action>) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click_and_drag());
    let numero = outil.number.map_or_else(|| "T?".to_owned(), |n| format!("T{n}"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tf!("Outil {numero} {}", makercraft_langue::banque(&outil.name))));
    resp.dnd_set_drag_payload(Glisse::Groupe { debut: g.start, fin: g.end });
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(6), if resp.hovered() || resp.dragged() { pal.hover } else { pal.orange_soft });
    let x = r.left() + 10.0;
    let t = p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, &numero, theme::bold(13.0), pal.orange);
    let d = p.text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, format!("Ø {}", unites::nombre(outil.diameter)), theme::bold(12.5), pal.orange);
    p.with_clip_rect(Rect::from_min_max(pos2(t.right() + 8.0, r.top()), pos2(d.left() - 6.0, r.bottom()))).text(pos2(t.right() + 8.0, r.center().y), Align2::LEFT_CENTER, makercraft_langue::banque(&outil.name), FontId::proportional(13.0), pal.text);
    if let Some(avant) = depot(ui, pal, r, &resp)
        && let Some(x) = resp.dnd_release_payload::<Glisse>()
    {
        // sous l'en-tête : en tête du groupe pour un parcours, après le groupe pour un outil
        let vers = match *x {
            Glisse::Groupe { .. } if !avant => g.end,
            _ => g.start,
        };
        *action = Some(Action::Deplacer(plage(*x), vers));
    }
    resp.on_hover_text(tf!("{numero} {}\nGlisser pour changer l'ordre des outils", makercraft_langue::banque(&outil.name)));
}

fn ligne_parcours(ui: &mut Ui, pal: &Palette, i: usize, t: &makercraft_mkc::Toolpath, choisi: bool, soucis: Option<String>, action: &mut Option<Action>) {
    let (tout, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let r = Rect::from_min_max(pos2(tout.left() + 14.0, tout.top()), tout.max);
    let base = ui.scope_id().with(("parcours", i));
    let resp = ui.interact(r, base, Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, choisi, &t.name));
    resp.dnd_set_drag_payload(Glisse::Parcours(i));
    let p = ui.painter();
    if choisi {
        p.rect_filled(r, CornerRadius::same(6), pal.blue_soft);
    } else if resp.hovered() || resp.dragged() {
        p.rect_filled(r, CornerRadius::same(6), pal.hover);
    }
    // case « usiner ce parcours »
    let case = Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(16.0, 16.0));
    let cr = ui.interact(case.expand(3.0), base.with("actif"), Sense::click());
    cr.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, t.enabled, tf!("Usiner {}", t.name)));
    p.rect_stroke(case, CornerRadius::same(4), Stroke::new(1.4, if t.enabled { pal.blue } else { pal.weak }), egui::StrokeKind::Inside);
    if t.enabled {
        icons::paint(p, case.shrink(2.0), Icon::Check, pal.blue);
    }
    if cr.on_hover_text(t!("Usiner ce parcours")).clicked() {
        *action = Some(Action::Activer(i));
    }
    let coul = if t.enabled { pal.text } else { pal.weak };
    icons::paint(p, Rect::from_center_size(pos2(r.left() + 36.0, r.center().y), vec2(16.0, 16.0)), icone(t.kind), coul);
    let mut droite = r.right() - 4.0;
    if resp.contains_pointer() {
        for (icon, nom, a) in [(Icon::Trash, t!("Supprimer"), Action::Supprimer(i)), (Icon::Machines, t!("Réglages"), Action::Regler(i))] {
            let b = Rect::from_min_max(pos2(droite - 24.0, r.center().y - 12.0), pos2(droite, r.center().y + 12.0));
            if bouton(ui, pal, b, base.with(nom), icon, nom) {
                *action = Some(a);
            }
            droite -= 26.0;
        }
    } else if soucis.is_some() {
        icons::paint(p, Rect::from_center_size(pos2(droite - 12.0, r.center().y), vec2(15.0, 15.0)), Icon::Warn, pal.warn);
        droite -= 26.0;
    }
    let zone = Rect::from_min_max(pos2(r.left() + 50.0, r.top()), pos2(droite - 4.0, r.bottom()));
    p.with_clip_rect(zone).text(zone.left_center(), Align2::LEFT_CENTER, &t.name, if choisi { theme::bold(13.5) } else { FontId::proportional(13.5) }, coul);
    if let Some(avant) = depot(ui, pal, r, &resp)
        && let Some(x) = resp.dnd_release_payload::<Glisse>()
    {
        *action = Some(Action::Deplacer(plage(*x), if avant { i } else { i + 1 }));
    }
    if resp.double_clicked() {
        *action = Some(Action::Regler(i));
    } else if resp.clicked() && action.is_none() {
        *action = Some(Action::Choisir(i));
    }
    let depart = if t.start_depth > 0.0 { tf!(" à partir de {} mm", t.start_depth) } else { String::new() };
    let mut bulle = tf!("{} : {} mm de profondeur{depart}", t.kind.label(), t.depth);
    if t.tabs.enabled && t.kind.is_cutout() {
        bulle.push_str(t!(", avec des ponts"));
    }
    if let Some(s) = soucis {
        bulle.push_str(&tf!("\nAttention : {s}"));
    }
    resp.on_hover_text(bulle);
}

/// Étape Outils : ceux qui serviront à la pièce, et ce qui a changé dans leur fiche.
pub(super) fn outils(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let liste = outillage::de_la_piece(&c.project);
    let fiches = c.fiches_outils();
    let eleve = c.eleve;
    let mut ouvrir = false;
    let mut retirer = None;
    let mut maj: Option<(PathTool, PathTool)> = None;
    super::onglets::carte(ui, pal, t!("Outils"), t!("Outils de la pièce"), |ui| {
        if liste.is_empty() {
            ui.label(RichText::new(t!("Aucun outil retenu. Les parcours en ajouteront, ou choisis-les dès maintenant dans la bibliothèque.")).size(13.0).color(pal.weak));
        }
        for t in &liste {
            let n = c.project.toolpaths.iter().filter(|p| p.tool.same(t)).count();
            let num = numero(&fiches, t);
            let numero = num.map_or_else(|| "T?".to_owned(), |n| format!("T{n}"));
            ui.horizontal(|ui| {
                widgets::pill(ui, &numero, pal.orange_soft, pal.orange).on_hover_text(if num.is_some() { t!("Numéro du magasin, repris dans le G-code") } else { t!("Pas au magasin : MakerCraft lui donne un numéro libre") });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if n == 0 {
                        let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                        if bouton(ui, pal, r, ui.scope_id().with(("retirer", &t.name, t.number)), Icon::Trash, t!("Retirer de la liste")) {
                            retirer = Some(t.clone());
                        }
                    }
                    ui.label(RichText::new(format!("Ø {}", unites::nombre(t.diameter))).font(theme::bold(12.5)).color(pal.orange));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(RichText::new(makercraft_langue::banque(&t.name)).size(13.5)).truncate()));
                });
            });
            let pince = t.collet.map_or_else(String::new, |p| tf!(", pince {p} mm"));
            ui.label(RichText::new(if n == 0 { tf!("pas encore utilisé{pince}") } else { format!("{}{pince}", pl!(n as u64, "{n} parcours", "{n} parcours")) }).size(12.0).color(pal.weak));
            if let Some(f) = outillage::fiche(&fiches, t) {
                let d = outillage::differences(t, &f);
                for x in &d {
                    widgets::status_line(ui, pal, Icon::Info, pal.blue, x);
                }
                if !d.is_empty() && !eleve && widgets::button(ui, pal, Some(Icon::Redo), t!("Reprendre la fiche"), Kind::Plain, true).clicked() {
                    maj = Some((t.clone(), f));
                }
            } else if !t.id.is_empty() {
                widgets::status_line(ui, pal, Icon::Info, pal.blue, t!("Plus dans la banque : la copie du projet est gardée"));
            }
            ui.add_space(4.0);
        }
        ouvrir = widgets::button(ui, pal, Some(Icon::Library), t!("Bibliothèque d'outils..."), Kind::Component, true).clicked();
    });
    if ouvrir {
        c.ouvrir_bibliotheque();
    }
    if let Some(t) = retirer {
        c.retenir(t!("outils retenus"));
        c.project.tools.retain(|o| !o.same(&t));
    }
    if let Some((ancien, nouveau)) = maj {
        c.retenir(&tf!("fiche de « {} »", makercraft_langue::banque(&nouveau.name)));
        outillage::mettre_a_jour(&mut c.project, &ancien, &nouveau);
        req.push(Request::Status(tf!("« {} » repris de sa fiche : vérifie les vitesses de ses parcours", makercraft_langue::banque(&nouveau.name))));
    }
}
