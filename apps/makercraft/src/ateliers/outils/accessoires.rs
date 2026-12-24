//! Atelier Accessoires (revu avec Manu le 06/12/2026) : la famille se choisit dans le ruban ;
//! à gauche, la liste de ce qui la compose (les pinces ER11 par exemple), comme la liste des
//! outils ; au centre, les informations de l'accessoire choisi ; à droite, son aperçu. Les
//! commandes (nouvel accessoire, modifier, stock, liste d'achat) sont dans le ruban seulement.
//!
//! Images : celle de l'accessoire, sinon le modèle SolidCraft de la bibliothèque pour sa
//! famille (ER11.sc pour les pinces). Vue 3D = aperçu de SolidCraft, 2D = mise en plan.

use makercraft_langue::unites;
use std::path::PathBuf;

use eframe::egui::{self, Align2, CornerRadius, RichText, ScrollArea, Sense, Ui, vec2};
use makercraft_langue::{t, tf};
use makercraft_tooldb::{ACCESSORY_FAMILIES, Accessory, StockItem, bibliotheque};

use super::images::{self, est_sc};
use super::{Outils, Request, mm};
use crate::icons::{self, Icon};
use crate::prefs::Prefs;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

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
pub(super) fn modele(a: &Accessory) -> PathBuf {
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
        p.rect_filled(r, CornerRadius::same(10), if plan { egui::Color32::WHITE } else { pal.panel });
        let m = modele(a);
        let tex = if plan { self.images.plan(ui.ctx(), &m) } else { self.images.get(ui.ctx(), &m) };
        if let Some(t) = tex {
            images::peindre(&p, r.shrink(8.0), &t);
            return true;
        }
        let s = r.width().min(r.height()) * 0.35;
        icons::paint(&p, egui::Rect::from_center_size(r.center(), vec2(s, s)), Icon::Stock, pal.dim);
        false
    }

    /// Accessoires de la famille choisie dans le ruban.
    fn famille_courante(&self) -> Vec<Accessory> {
        let family = ACCESSORY_FAMILIES.get(self.family).copied().unwrap_or("");
        self.accessories.iter().filter(|a| a.family == family).cloned().collect()
    }

    /// Accessoire choisi (dans la famille affichée).
    pub(super) fn acc_choisi(&self) -> Option<Accessory> {
        let id = self.acc_sel?;
        self.accessories.iter().find(|a| a.id == id).cloned()
    }

    pub(super) fn accessories_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let list = self.famille_courante();
        if self.acc_sel.is_none_or(|id| !list.iter().any(|a| a.id == id)) {
            self.acc_sel = list.first().map(|a| a.id);
        }
        let gauche = egui::Rect::from_min_size(full.min, vec2(300.0_f32.min(full.width() * 0.32), full.height()));
        let ap_w = if full.width() > 900.0 { ((full.width() - gauche.width()) * 0.3).min(300.0) } else { 0.0 };
        let droite = egui::Rect::from_min_max(egui::pos2(full.right() - ap_w, full.top()), full.max);
        let centre = egui::Rect::from_min_max(egui::pos2(gauche.right() + 14.0, full.top()), egui::pos2(if ap_w > 0.0 { droite.left() - 14.0 } else { full.right() }, full.bottom()));
        // composition de la famille, comme la liste des outils
        let family = ACCESSORY_FAMILIES.get(self.family).copied().unwrap_or("");
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(gauche));
        l.painter().rect_filled(gauche, CornerRadius::same(10), pal.panel);
        l.add_space(10.0);
        l.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new(t!(family)).font(theme::bold(15.0)).color(pal.orange));
            ui.label(RichText::new(format!("· {}", list.len())).color(pal.weak));
        });
        l.add_space(6.0);
        ScrollArea::vertical().id_salt("acc-liste").auto_shrink([false, false]).show(&mut l, |ui| {
            if list.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(12.0);
                    ui.label(RichText::new(t!("Rien dans cette famille : « Nouvel accessoire » dans le ruban.")).color(pal.weak));
                });
            }
            let mut clicked = None;
            for a in &list {
                let on = self.acc_sel == Some(a.id);
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                let r = r.shrink2(vec2(6.0, 0.0));
                let p = ui.painter();
                if on {
                    p.rect_filled(r, CornerRadius::same(6), theme::alpha(pal.blue, 0.18));
                } else if resp.hovered() {
                    p.rect_filled(r, CornerRadius::same(6), pal.hover);
                }
                let mut job = egui::text::LayoutJob::simple_singleline(a.name.clone(), theme::regular(13.0), pal.text);
                job.wrap.max_width = (r.width() - 20.0).max(20.0);
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                p.galley(r.left_top() + vec2(10.0, 6.0), p.layout_job(job), pal.text);
                let bas = a.threshold > 0 && a.qty < a.threshold;
                p.text(r.left_top() + vec2(10.0, 23.0), Align2::LEFT_TOP, tf!("{} en stock", a.qty), theme::regular(11.5), if bas { pal.warn } else { pal.weak });
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &a.name));
                if resp.on_hover_text(&a.name).clicked() {
                    clicked = Some(a.id);
                }
            }
            if clicked.is_some() {
                self.acc_sel = clicked;
            }
        });
        let sel = self.acc_sel.and_then(|id| list.iter().find(|a| a.id == id)).cloned();
        // informations
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(centre));
        ScrollArea::both().id_salt("acc-detail").auto_shrink([false, false]).show(&mut c, |ui| match &sel {
            None => {
                ui.label(RichText::new(t!("Aucun accessoire choisi.")).color(pal.weak));
            }
            Some(a) => self.detail_acc(ui, pal, req, a),
        });
        // aperçu
        if ap_w > 0.0
            && let Some(a) = &sel
        {
            let m = modele(a);
            let sc = est_sc(&m) && m.is_file();
            let mut d = ui.new_child(egui::UiBuilder::new().max_rect(droite));
            if sc {
                d.horizontal(|ui| {
                    ui.selectable_value(&mut self.acc_plan, false, t!("Vue 3D"));
                    ui.selectable_value(&mut self.acc_plan, true, t!("Mise en plan"));
                });
                d.add_space(4.0);
            }
            let plan = sc && self.acc_plan;
            let top = d.cursor().top();
            let ir = egui::Rect::from_min_size(egui::pos2(droite.left(), top), vec2(ap_w, ap_w.min(droite.bottom() - top)));
            if !self.image_acc(&d, pal, ir, a, plan) && plan {
                d.allocate_rect(ir, Sense::hover());
                d.label(RichText::new(t!("Mise en plan absente du fichier : SolidCraft ne l'y range pas encore en image.")).size(12.0).color(pal.weak));
            }
        }
    }

    fn detail_acc(&mut self, ui: &mut Ui, pal: &Palette, _req: &mut Vec<Request>, a: &Accessory) {
        widgets::card(ui, pal, None, |ui| {
            ui.label(RichText::new(&a.name).font(theme::bold(18.0)));
            ui.label(RichText::new(t!(&a.family)).color(pal.weak));
            ui.add_space(8.0);
            let bas = a.threshold > 0 && a.qty < a.threshold;
            ui.horizontal(|ui| {
                ui.label(RichText::new(a.qty.to_string()).font(theme::bold(26.0)).color(if bas { pal.warn } else { pal.text }));
                ui.label(RichText::new(if bas { t!("en stock, sous le seuil") } else { t!("en stock") }).color(if bas { pal.warn } else { pal.weak }));
            });
            ui.add_space(6.0);
            egui::Grid::new(("acc-kv", a.id)).num_columns(2).spacing([16.0, 5.0]).show(ui, |ui| {
                let tiret = |s: &str| if s.is_empty() { "-".to_owned() } else { s.to_owned() };
                let mut rows = vec![
                    (t!("Référence"), tiret(&a.maker_ref)),
                    (t!("Fournisseur"), tiret(&a.supplier)),
                    (t!("Prix"), if a.price_eur > 0.0 { makercraft_langue::monnaie::prix_court(a.price_eur) } else { "-".to_owned() }),
                    (t!("Seuil"), if a.threshold > 0 { tf!("{} minimum", a.threshold) } else { t!("pas de suivi").to_owned() }),
                ];
                if let Some(dm) = a.diameter_mm {
                    rows.push(("Ø", unites::texte(format!("{} mm", mm(dm)))));
                }
                if !a.note.is_empty() {
                    rows.push((t!("Remarque"), a.note.clone()));
                }
                for (k, v) in rows {
                    ui.label(RichText::new(k).color(pal.weak));
                    ui.label(v);
                    ui.end_row();
                }
            });
        });
        ui.add_space(10.0);
        widgets::card(ui, pal, Some(t!("Utilisé par")), |ui| {
            let outils = utilise_par(a, &self.items);
            if outils.is_empty() {
                ui.label(RichText::new(if a.diameter_mm.is_some() { t!("Aucun outil du magasin.") } else { t!("Calculé pour les pinces (Ø de queue des outils).") }).size(12.0).color(pal.weak));
            }
            let mut aller = None;
            for it in outils {
                if ui.link(format!("T{} {}", it.number, makercraft_langue::banque(&it.name))).clicked() {
                    aller = Some(it.number);
                }
            }
            if let Some(n) = aller {
                self.sel = Some(n);
                self.page = super::Page::Outils;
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
                ui.label(if l.supplier.is_empty() { t!("fournisseur à choisir").to_owned() } else { l.supplier.clone() });
                ui.label(if l.price_eur > 0.0 { makercraft_langue::monnaie::prix_court(l.price_eur * f64::from(l.qty)) } else { t!("prix à renseigner").to_owned() });
                if widgets::button(ui, pal, Some(Icon::Ok), t!("Reçu"), Kind::Component, true).on_hover_text(t!("Ajoute la quantité au stock")).clicked() {
                    recu = Some((l.id, l.qty, l.name.clone()));
                }
                ui.end_row();
            }
        });
        if let Some((id, q, nom)) = recu {
            self.apply(req, tf!("{nom} : {q} reçu(s), stock mis à jour"), |db| db.receive_accessory(id, q));
        }
    }
}
