//! Atelier Accessoires (maquette validée le 06/12/2026) : familles à gauche, vignettes au
//! centre, détail de l'accessoire choisi à droite, liste d'achat en bas ; fiche accessoire
//! avec la liste des fournisseurs de la base (« Ajouter un fournisseur... » en tête) et
//! « Utilisé par », calculé d'après les pinces requises par les outils du magasin.
//!
//! Images : celle de l'accessoire, sinon le modèle SolidCraft de la bibliothèque pour sa
//! famille (ER11.sc pour les pinces). Vue 3D = aperçu de SolidCraft, 2D = mise en plan.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, CornerRadius, DragValue, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use makercraft_tooldb::{ACCESSORY_FAMILIES, Accessory, StockItem, Supplier, bibliotheque};

use super::dialogs::{Dialog, window};
use super::images::{self, est_sc};
use super::{Outils, Request, mm};
use crate::icons::{self, Icon};
use crate::prefs::Prefs;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Libellé de la première ligne de la liste des fournisseurs.
const AJOUTER: &str = "Ajouter un fournisseur...";

/// Fiche accessoire ouverte (création ou modification).
pub(super) struct FicheAcc {
    pub(super) a: Accessory,
    /// Nom du fournisseur en cours de création, si « Ajouter un fournisseur... » est choisi.
    nouveau: Option<String>,
}

impl FicheAcc {
    pub(super) fn new(a: Accessory) -> Self {
        Self { a, nouveau: None }
    }
}

/// Outils du magasin qui utilisent cet accessoire (pinces : Ø de queue requis).
pub(super) fn utilise_par<'a>(a: &Accessory, items: &'a [StockItem]) -> Vec<&'a StockItem> {
    let Some(d) = a.diameter_mm else { return Vec::new() };
    items.iter().filter(|i| !i.end_of_stock && i.collet_mm.is_some_and(|c| (c - d).abs() < 0.01)).collect()
}

/// Dossier de la bibliothèque de modèles de l'utilisateur.
pub(super) fn dossier_bibliotheque() -> PathBuf {
    Prefs::dir().join("bibliotheque")
}

/// Image ou modèle de l'accessoire : le sien, sinon celui de la bibliothèque pour sa famille.
fn modele(a: &Accessory) -> PathBuf {
    if !a.image.is_empty() {
        return PathBuf::from(&a.image);
    }
    bibliotheque::modele_famille(&dossier_bibliotheque(), &a.family).unwrap_or_default()
}

impl Outils {
    /// Image de l'accessoire dans `r` : image, vue 3D ou mise en plan (`plan`) de son modèle,
    /// sinon une icône. Renvoie faux si rien n'a pu être affiché.
    fn image_acc(&mut self, ui: &Ui, pal: &Palette, r: egui::Rect, a: &Accessory, plan: bool) -> bool {
        let p = ui.painter_at(r);
        p.rect_filled(r, CornerRadius::same(8), if plan { egui::Color32::WHITE } else { pal.panel });
        let m = modele(a);
        let tex = if plan { self.images.plan(ui.ctx(), &m) } else { self.images.get(ui.ctx(), &m) };
        if let Some(t) = tex {
            images::peindre(&p, r.shrink(6.0), &t);
            return true;
        }
        let s = r.width().min(r.height()) * 0.35;
        icons::paint(&p, egui::Rect::from_center_size(r.center(), vec2(s, s)), Icon::Stock, pal.dim);
        false
    }

    pub(super) fn accessories_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let bas_h = if self.acc_purchase.is_empty() { 0.0 } else { (36.0 + 24.0 * self.acc_purchase.len().min(5) as f32).min(full.height() * 0.3) };
        let haut = egui::Rect::from_min_max(full.min, egui::pos2(full.right(), full.bottom() - bas_h - if bas_h > 0.0 { 12.0 } else { 0.0 }));
        let fam = egui::Rect::from_min_size(haut.min, vec2(210.0, haut.height()));
        let det_w = 320.0_f32.min(haut.width() * 0.32);
        let det = egui::Rect::from_min_max(egui::pos2(haut.right() - det_w, haut.top()), haut.max);
        let mil = egui::Rect::from_min_max(egui::pos2(fam.right() + 14.0, haut.top()), egui::pos2(det.left() - 14.0, haut.bottom()));
        // familles
        let mut f = ui.new_child(egui::UiBuilder::new().max_rect(fam));
        f.painter().rect_filled(fam, CornerRadius::same(10), pal.panel);
        f.add_space(10.0);
        f.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new("FAMILLES").font(theme::bold(10.5)).color(pal.dim).extra_letter_spacing(0.9));
        });
        f.add_space(4.0);
        for (i, nom) in ACCESSORY_FAMILIES.iter().enumerate() {
            let n = self.accessories.iter().filter(|a| a.family == *nom).count();
            let bas = self.accessories.iter().any(|a| a.family == *nom && a.threshold > 0 && a.qty < a.threshold);
            let (r, resp) = f.allocate_exact_size(vec2(fam.width() - 16.0, 34.0), Sense::click());
            let r = r.translate(vec2(8.0, 0.0));
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, self.family == i, *nom));
            let p = f.painter();
            if self.family == i {
                p.rect_filled(r, CornerRadius::same(7), theme::alpha(pal.orange, 0.16));
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(7), pal.hover);
            }
            p.text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, *nom, if self.family == i { theme::bold(13.5) } else { theme::regular(13.5) }, pal.text);
            p.text(r.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), theme::regular(12.0), pal.weak);
            if bas {
                p.circle_filled(r.right_center() - vec2(30.0, 0.0), 3.5, pal.warn);
            }
            if resp.clicked() {
                self.family = i;
                self.acc_sel = None;
            }
        }
        // vignettes
        let family = ACCESSORY_FAMILIES.get(self.family).copied().unwrap_or("");
        let list: Vec<Accessory> = self.accessories.iter().filter(|a| a.family == family).cloned().collect();
        if self.acc_sel.is_none_or(|id| !list.iter().any(|a| a.id == id)) {
            self.acc_sel = list.first().map(|a| a.id);
        }
        let mut m = ui.new_child(egui::UiBuilder::new().max_rect(mil));
        m.horizontal(|ui| {
            ui.label(RichText::new(family).font(theme::bold(20.0)).color(pal.orange));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, pal, Some(Icon::New), "Nouvel accessoire", Kind::Component, true).clicked() {
                    self.dialog = Some(Dialog::Accessory(Box::new(FicheAcc::new(Accessory { family: family.to_owned(), qty: 1, ..Accessory::default() }))));
                }
            });
        });
        m.add_space(8.0);
        ScrollArea::vertical().id_salt("acc-vignettes").auto_shrink([false, false]).show(&mut m, |ui| {
            if list.is_empty() {
                ui.label(RichText::new("Rien dans cette famille pour l'instant.").color(pal.weak));
            }
            let (cw, ch) = (150.0, 178.0);
            let par_ligne = ((ui.available_width() + 10.0) / (cw + 10.0)).floor().max(1.0) as usize;
            for ligne in list.chunks(par_ligne) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for a in ligne {
                        let (r, resp) = ui.allocate_exact_size(vec2(cw, ch), Sense::click());
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, self.acc_sel == Some(a.id), &a.name));
                        let on = self.acc_sel == Some(a.id);
                        let p = ui.painter().clone();
                        p.rect_filled(r, CornerRadius::same(10), pal.card);
                        p.rect_stroke(r, CornerRadius::same(10), Stroke::new(if on { 2.0 } else { 1.0 }, if on { pal.orange } else if resp.hovered() { pal.line2 } else { pal.card_line }), egui::StrokeKind::Inside);
                        let ir = egui::Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(cw - 16.0, 110.0));
                        self.image_acc(ui, pal, ir, a, false);
                        let mut job = egui::text::LayoutJob::simple_singleline(a.name.clone(), theme::bold(12.5), pal.text);
                        job.wrap.max_width = cw - 16.0;
                        job.wrap.max_rows = 1;
                        job.wrap.break_anywhere = true;
                        p.galley(egui::pos2(r.left() + 8.0, ir.bottom() + 8.0), p.layout_job(job), pal.text);
                        let bas = a.threshold > 0 && a.qty < a.threshold;
                        p.text(egui::pos2(r.left() + 8.0, r.bottom() - 10.0), Align2::LEFT_BOTTOM, format!("{} en stock", a.qty), theme::regular(11.5), if bas { pal.warn } else { pal.weak });
                        if resp.on_hover_text(&a.name).clicked() {
                            self.acc_sel = Some(a.id);
                        }
                    }
                });
                ui.add_space(10.0);
            }
            ui.label(RichText::new("Bibliothèque en ligne des pièces à imprimer (makercraft.fe-be.fr) : à venir.").size(12.0).color(pal.weak));
        });
        // détail
        let mut d = ui.new_child(egui::UiBuilder::new().max_rect(det));
        let sel = self.acc_sel.and_then(|id| list.iter().find(|a| a.id == id)).cloned();
        ScrollArea::vertical().id_salt("acc-detail").auto_shrink([false, false]).show(&mut d, |ui| {
            let Some(a) = sel else {
                ui.label(RichText::new("Aucun accessoire choisi.").color(pal.weak));
                return;
            };
            self.detail_acc(ui, pal, req, &a);
        });
        // liste d'achat
        if bas_h > 0.0 {
            let br = egui::Rect::from_min_max(egui::pos2(full.left(), full.bottom() - bas_h), full.max);
            let mut b = ui.new_child(egui::UiBuilder::new().max_rect(br));
            widgets::card(&mut b, pal, Some("Liste d'achat des accessoires"), |ui| {
                ScrollArea::vertical().id_salt("acc-achat").auto_shrink([false, true]).show(ui, |ui| self.lignes_achat_acc(ui, pal, req));
            });
        }
    }

    fn detail_acc(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>, a: &Accessory) {
        let w = ui.available_width();
        let m = modele(a);
        let sc = est_sc(&m) && m.is_file();
        if sc {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.acc_plan, false, "Vue 3D");
                ui.selectable_value(&mut self.acc_plan, true, "Mise en plan");
            });
        }
        let plan = sc && self.acc_plan;
        let (ir, _) = ui.allocate_exact_size(vec2(w, w * 0.75), Sense::hover());
        if !self.image_acc(ui, pal, ir, a, plan) && plan {
            ui.label(RichText::new("Mise en plan absente du fichier : SolidCraft ne l'y range pas encore en image.").size(12.0).color(pal.weak));
        }
        if sc {
            let chemin = m.display().to_string();
            if ui.link("Ouvrir le modèle dans SolidCraft (.sc)").on_hover_text(&chemin).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("file:///{}", chemin.replace('\\', "/"))));
            }
        }
        ui.add_space(6.0);
        ui.label(RichText::new(&a.name).font(theme::bold(17.0)));
        ui.label(RichText::new(&a.family).color(pal.weak));
        ui.add_space(8.0);
        let bas = a.threshold > 0 && a.qty < a.threshold;
        ui.horizontal(|ui| {
            ui.label(RichText::new(a.qty.to_string()).font(theme::bold(24.0)).color(if bas { pal.warn } else { pal.text }));
            ui.label(RichText::new("en stock").color(pal.weak));
            if widgets::button(ui, pal, None, "-1", Kind::Plain, a.qty > 0).clicked() {
                let b = Accessory { qty: a.qty - 1, ..a.clone() };
                self.apply(req, format!("{} : {} en stock", b.name, b.qty), |db| db.save_accessory(&b).map(|_| ()));
            }
            if widgets::button(ui, pal, None, "+1", Kind::Plain, true).clicked() {
                let b = Accessory { qty: a.qty + 1, ..a.clone() };
                self.apply(req, format!("{} : {} en stock", b.name, b.qty), |db| db.save_accessory(&b).map(|_| ()));
            }
        });
        ui.add_space(6.0);
        egui::Grid::new(("acc-kv", a.id)).num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
            let tiret = |s: &str| if s.is_empty() { "-".to_owned() } else { s.to_owned() };
            let mut rows = vec![
                ("Référence", tiret(&a.maker_ref)),
                ("Fournisseur", tiret(&a.supplier)),
                ("Prix", if a.price_eur > 0.0 { format!("{} €", mm(a.price_eur)) } else { "-".to_owned() }),
                ("Seuil", if a.threshold > 0 { format!("{} minimum", a.threshold) } else { "pas de suivi".to_owned() }),
            ];
            if let Some(dm) = a.diameter_mm {
                rows.push(("Ø", format!("{} mm", mm(dm))));
            }
            if !a.note.is_empty() {
                rows.push(("Remarque", a.note.clone()));
            }
            for (k, v) in rows {
                ui.label(RichText::new(k).color(pal.weak));
                ui.label(v);
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Utilisé par").font(theme::bold(13.0)));
        let outils = utilise_par(a, &self.items);
        if outils.is_empty() {
            ui.label(RichText::new(if a.diameter_mm.is_some() { "Aucun outil du magasin." } else { "Calculé pour les pinces (Ø de queue des outils)." }).size(12.0).color(pal.weak));
        }
        let mut aller = None;
        for it in outils {
            if ui.link(format!("T{} {}", it.number, it.name)).clicked() {
                aller = Some(it.number);
            }
        }
        if let Some(n) = aller {
            self.sel = Some(n);
            self.page = super::Page::Outils;
        }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if widgets::button(ui, pal, Some(Icon::IdCard), "Modifier", Kind::Plain, true).clicked() {
                self.dialog = Some(Dialog::Accessory(Box::new(FicheAcc::new(a.clone()))));
            }
            if widgets::button(ui, pal, Some(Icon::New), "À la liste d'achat", Kind::Plain, true).on_hover_text("Ajoute un exemplaire à la liste d'achat").clicked() {
                let id = a.id;
                self.apply(req, format!("{} ajouté à la liste d'achat", a.name), |db| db.want_accessory(id, 1));
            }
        });
    }

    /// Lignes d'accessoires de la liste d'achat, avec « Reçu ».
    pub(super) fn lignes_achat_acc(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let mut recu = None;
        egui::Grid::new("acc-achat-g").num_columns(6).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
            for l in &self.acc_purchase {
                ui.label(&l.name);
                ui.label(format!("x {}", l.qty));
                ui.label(RichText::new(&l.reason).color(pal.weak));
                ui.label(if l.supplier.is_empty() { "fournisseur à choisir".to_owned() } else { l.supplier.clone() });
                ui.label(if l.price_eur > 0.0 { format!("{} €", mm(l.price_eur * f64::from(l.qty))) } else { "prix à renseigner".to_owned() });
                if widgets::button(ui, pal, Some(Icon::Ok), "Reçu", Kind::Component, true).on_hover_text("Ajoute la quantité au stock").clicked() {
                    recu = Some((l.id, l.qty, l.name.clone()));
                }
                ui.end_row();
            }
        });
        if let Some((id, q, nom)) = recu {
            self.apply(req, format!("{nom} : {q} reçu(s), stock mis à jour"), |db| db.receive_accessory(id, q));
        }
    }

    /// Fiche accessoire (fenêtre).
    pub(super) fn fiche_acc_ui(&mut self, ctx: &egui::Context, pal: &Palette, req: &mut Vec<Request>, mut f: Box<FicheAcc>) -> Option<Box<FicheAcc>> {
        let mut close = false;
        let mut save = false;
        let mut delete = false;
        let mut ajout: Option<String> = None;
        let mut image_changee: Option<PathBuf> = None;
        let suppliers: Vec<Supplier> = self.suppliers.clone();
        window(if f.a.id == 0 { "Nouvel accessoire" } else { "Fiche accessoire" }).show(ctx, |ui| {
            let FicheAcc { a, nouveau } = &mut *f;
            egui::Grid::new("outils-accessoire").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Famille");
                egui::ComboBox::from_id_salt("acc-famille").width(280.0).selected_text(a.family.clone()).show_ui(ui, |ui| {
                    for fam in ACCESSORY_FAMILIES {
                        ui.selectable_value(&mut a.family, fam.to_owned(), fam);
                    }
                });
                ui.end_row();
                ui.label("Nom");
                ui.add(egui::TextEdit::singleline(&mut a.name).desired_width(280.0));
                ui.end_row();
                ui.label("Quantité en stock");
                ui.add(DragValue::new(&mut a.qty).range(0..=500));
                ui.end_row();
                ui.label("Seuil de réappro");
                ui.add(DragValue::new(&mut a.threshold).range(0..=100)).on_hover_text("0 : pas de suivi");
                ui.end_row();
                if a.family == "Pinces ER11" {
                    ui.label("Ø de la pince");
                    let mut d = a.diameter_mm.unwrap_or(3.175);
                    if ui.add(DragValue::new(&mut d).range(0.5..=7.0).speed(0.05).suffix(" mm")).changed() || a.diameter_mm.is_none() {
                        a.diameter_mm = Some(d);
                    }
                    ui.end_row();
                }
                ui.label("Référence");
                ui.add(egui::TextEdit::singleline(&mut a.maker_ref).desired_width(280.0));
                ui.end_row();
                ui.label("Fournisseur");
                ui.vertical(|ui| {
                    let texte = if a.supplier.is_empty() { "choisir...".to_owned() } else { a.supplier.clone() };
                    egui::ComboBox::from_id_salt("acc-fournisseur").width(280.0).selected_text(texte).show_ui(ui, |ui| {
                        if ui.selectable_label(nouveau.is_some(), RichText::new(AJOUTER).color(pal.blue)).clicked() {
                            *nouveau = Some(String::new());
                        }
                        ui.separator();
                        if ui.selectable_label(a.supplier.is_empty(), "aucun").clicked() {
                            a.supplier.clear();
                        }
                        for s in &suppliers {
                            if ui.selectable_label(a.supplier == s.name, &s.name).clicked() {
                                a.supplier = s.name.clone();
                                *nouveau = None;
                            }
                        }
                    });
                    if let Some(n) = nouveau {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(n).hint_text("Nom du fournisseur").desired_width(190.0));
                            if widgets::button(ui, pal, Some(Icon::Ok), "Ajouter", Kind::Plain, !n.trim().is_empty()).clicked() {
                                ajout = Some(n.trim().to_owned());
                            }
                        });
                    }
                });
                ui.end_row();
                ui.label("Prix unitaire TTC");
                ui.add(DragValue::new(&mut a.price_eur).range(0.0..=1000.0).speed(0.1).suffix(" €"));
                ui.end_row();
                ui.label("Modèle de la bibliothèque");
                let biblio = bibliotheque::modeles(&dossier_bibliotheque());
                let courant = biblio.iter().find(|p| p.to_string_lossy() == a.image.as_str()).and_then(|p| p.file_name()).map_or("aucun".to_owned(), |n| n.to_string_lossy().into_owned());
                egui::ComboBox::from_id_salt("acc-biblio").width(280.0).selected_text(courant).show_ui(ui, |ui| {
                    for p in &biblio {
                        let nom = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if ui.selectable_label(p.to_string_lossy() == a.image.as_str(), nom).clicked() {
                            a.image = p.to_string_lossy().into_owned();
                        }
                    }
                });
                ui.end_row();
                ui.label("Image ou modèle");
                ui.horizontal(|ui| {
                    let nom = Path::new(&a.image).file_name().map_or("aucun".to_owned(), |n| n.to_string_lossy().into_owned());
                    ui.label(RichText::new(nom).color(pal.weak));
                    if widgets::button(ui, pal, Some(Icon::Open), "Choisir...", Kind::Plain, true).clicked()
                        && let Some(p) = rfd::FileDialog::new().add_filter("Image ou modèle SolidCraft", &["png", "jpg", "jpeg", "webp", "sc"]).pick_file()
                    {
                        a.image = p.to_string_lossy().into_owned();
                        image_changee = Some(p);
                    }
                    if !a.image.is_empty() && widgets::button(ui, pal, None, "Retirer", Kind::Plain, true).clicked() {
                        a.image.clear();
                    }
                });
                ui.end_row();
                ui.label("Remarque");
                ui.add(egui::TextEdit::singleline(&mut a.note).desired_width(280.0));
                ui.end_row();
                ui.label("Utilisé par");
                let outils = utilise_par(a, &self.items);
                let t: Vec<String> = outils.iter().map(|i| format!("T{}", i.number)).collect();
                ui.label(RichText::new(if t.is_empty() { "aucun outil (calculé d'après les pinces requises)".to_owned() } else { t.join(", ") }).color(pal.weak));
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                save = widgets::button(ui, pal, Some(Icon::Save), "Enregistrer", Kind::Component, !a.name.trim().is_empty()).clicked();
                close = widgets::button(ui, pal, None, "Annuler", Kind::Plain, true).clicked();
                if a.id != 0 {
                    delete = widgets::button(ui, pal, Some(Icon::Trash), "Supprimer", Kind::Danger, true).clicked();
                }
            });
        });
        if let Some(p) = image_changee {
            self.images.oublier(&p);
        }
        if let Some(nom) = ajout {
            let s = Supplier { name: nom.clone(), ..Supplier::default() };
            if self.apply(req, format!("Fournisseur « {nom} » ajouté"), |db| db.save_supplier(&s).map(|_| ())) {
                f.a.supplier = nom;
                f.nouveau = None;
            }
        }
        if save || delete {
            let b = Accessory { name: f.a.name.trim().to_owned(), ..f.a.clone() };
            let ok = if delete {
                self.apply(req, format!("{} supprimé", b.name), |db| db.delete_accessory(b.id))
            } else {
                self.apply(req, format!("{} enregistré", b.name), |db| db.save_accessory(&b).map(|_| ()))
            };
            if ok {
                return None;
            }
        }
        (!close).then_some(f)
    }
}
