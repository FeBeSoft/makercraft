//! Fenêtres de l'atelier Outils : casse ou remplacement, modification d'une fiche, accessoire,
//! inventaire. Ce sont des assistants à une page (crate `makercraft-assistant-outils`) dans la
//! fenêtre standard des assistants, comme la réception d'un outil (`reception.rs`).

use eframe::egui;
use makercraft_assistant_outils::{Casse, FicheAccessoire, FicheOutil, Inventaire};
use makercraft_assistant_ui::{Assistant, Fenetre, Issue, Reglages, Style};
use makercraft_tooldb::{Accessory, StockItem, Supplier, bibliotheque};

use super::{Outils, Request};
use crate::aide;
use crate::ateliers::machines::equip::today;
use crate::theme::Palette;

/// Assistant ouvert, avec sa fenêtre.
pub(super) enum Dialog {
    Casse(Box<(Casse, Fenetre)>),
    Edit(Box<(FicheOutil, Fenetre)>),
    Accessory(Box<(FicheAccessoire, Fenetre)>),
    Inventory(Box<(Inventaire, Fenetre)>),
}

fn page_aide(rubrique: &str) -> Option<String> {
    Some(aide::url(rubrique))
}

/// Affiche l'assistant et renvoie son état.
fn montrer<A: Assistant>(ctx: &egui::Context, pal: &Palette, reglages: &Reglages, b: &mut (A, Fenetre)) -> Issue {
    let st = if pal.dark { Style::SOMBRE } else { Style::CLAIR };
    let (a, f) = b;
    f.show(ctx, a, &st, reglages)
}

impl Outils {
    pub(super) fn ouvrir_casse(&mut self, numero: u32) {
        let nom = self.items.iter().find(|i| i.number == numero).map_or(String::new(), |i| i.name.clone());
        self.dialog = Some(Dialog::Casse(Box::new((Casse::new(numero, &nom, page_aide("outils.outils")), Fenetre::new("outils-casse")))));
    }

    pub(super) fn ouvrir_fiche(&mut self, it: StockItem) {
        let autres = self.items.iter().filter(|i| i.number != it.number).map(|i| (i.number, i.name.clone())).collect();
        self.dialog = Some(Dialog::Edit(Box::new((FicheOutil::new(it, autres, page_aide("outils.outils")), Fenetre::new("outils-fiche")))));
    }

    pub(super) fn ouvrir_accessoire(&mut self, a: Accessory) {
        let fournisseurs = self.suppliers.iter().map(|s| s.name.clone()).collect();
        let modeles = bibliotheque::modeles(&super::accessoires::dossier_bibliotheque());
        let outils = self.items.iter().filter(|i| !i.end_of_stock).map(|i| (i.number, i.collet_mm)).collect();
        self.dialog = Some(Dialog::Accessory(Box::new((FicheAccessoire::new(a, fournisseurs, modeles, outils, page_aide("outils.accessoires")).bibliotheque(super::accessoires::dossier_bibliotheque()), Fenetre::new("outils-accessoire")))));
    }

    pub(super) fn ouvrir_inventaire(&mut self) {
        self.dialog = Some(Dialog::Inventory(Box::new((Inventaire::new(&self.items, page_aide("outils.magasin")), Fenetre::new("outils-inventaire")))));
    }

    pub(super) fn dialog_ui(&mut self, ctx: &egui::Context, pal: &Palette, reglages: &Reglages, req: &mut Vec<Request>) {
        let Some(d) = self.dialog.take() else { return };
        self.dialog = match d {
            Dialog::Casse(b) => self.casse_ui(ctx, pal, reglages, req, b).map(Dialog::Casse),
            Dialog::Edit(b) => self.fiche_ui_dialog(ctx, pal, reglages, req, b).map(Dialog::Edit),
            Dialog::Accessory(b) => self.accessoire_ui(ctx, pal, reglages, req, b).map(Dialog::Accessory),
            Dialog::Inventory(b) => self.inventaire_ui(ctx, pal, reglages, req, b).map(Dialog::Inventory),
        };
    }

    fn casse_ui(&mut self, ctx: &egui::Context, pal: &Palette, reglages: &Reglages, req: &mut Vec<Request>, mut b: Box<(Casse, Fenetre)>) -> Option<Box<(Casse, Fenetre)>> {
        match montrer(ctx, pal, reglages, &mut b) {
            Issue::EnCours => Some(b),
            Issue::Annule => None,
            Issue::Termine => {
                let c = &b.0;
                let (n, kind, note, cause) = (c.numero, c.kind, c.note.trim().to_owned(), c.cause_txt());
                match self.essayer(|db| db.record_move_cause(n, kind, 1, &note, cause, &today())) {
                    Ok(()) => {
                        let seuil = if self.items.iter().any(|i| i.number == n && i.below_threshold()) { ", sous le seuil : ajouté à la liste d'achat" } else { "" };
                        req.push(Request::Status(format!("T{n} : {} enregistrée{seuil}", kind.label())));
                        None
                    }
                    Err(e) => {
                        b.1.signaler(e);
                        Some(b)
                    }
                }
            }
        }
    }

    fn fiche_ui_dialog(&mut self, ctx: &egui::Context, pal: &Palette, reglages: &Reglages, req: &mut Vec<Request>, mut b: Box<(FicheOutil, Fenetre)>) -> Option<Box<(FicheOutil, Fenetre)>> {
        match montrer(ctx, pal, reglages, &mut b) {
            Issue::EnCours => Some(b),
            Issue::Annule => None,
            Issue::Termine => {
                let it = b.0.resultat();
                match self.essayer(|db| db.update_stock_item(&it)) {
                    Ok(()) => {
                        req.push(Request::Status(format!("Fiche T{} enregistrée", it.number)));
                        None
                    }
                    Err(e) => {
                        b.1.signaler(e);
                        Some(b)
                    }
                }
            }
        }
    }

    fn accessoire_ui(&mut self, ctx: &egui::Context, pal: &Palette, reglages: &Reglages, req: &mut Vec<Request>, mut b: Box<(FicheAccessoire, Fenetre)>) -> Option<Box<(FicheAccessoire, Fenetre)>> {
        let issue = montrer(ctx, pal, reglages, &mut b);
        if let Some(p) = b.0.image_changee.take() {
            self.images.oublier(&p);
        }
        if let Some(nom) = b.0.ajout_fournisseur.take() {
            let s = Supplier { name: nom.clone(), ..Supplier::default() };
            match self.essayer(|db| db.save_supplier(&s).map(|_| ())) {
                Ok(()) => {
                    b.0.fournisseur_ajoute(&nom);
                    req.push(Request::Status(format!("Fournisseur « {nom} » ajouté")));
                }
                Err(e) => b.1.signaler(e),
            }
        }
        if std::mem::take(&mut b.0.supprimer) {
            let a = b.0.resultat();
            match self.essayer(|db| db.delete_accessory(a.id)) {
                Ok(()) => {
                    req.push(Request::Status(format!("{} supprimé", a.name)));
                    return None;
                }
                Err(e) => b.1.signaler(e),
            }
        }
        match issue {
            Issue::EnCours => Some(b),
            Issue::Annule => None,
            Issue::Termine => {
                let a = b.0.resultat();
                match self.essayer(|db| db.save_accessory(&a).map(|_| ())) {
                    Ok(()) => {
                        req.push(Request::Status(format!("{} enregistré", a.name)));
                        None
                    }
                    Err(e) => {
                        b.1.signaler(e);
                        Some(b)
                    }
                }
            }
        }
    }

    fn inventaire_ui(&mut self, ctx: &egui::Context, pal: &Palette, reglages: &Reglages, req: &mut Vec<Request>, mut b: Box<(Inventaire, Fenetre)>) -> Option<Box<(Inventaire, Fenetre)>> {
        match montrer(ctx, pal, reglages, &mut b) {
            Issue::EnCours => Some(b),
            Issue::Annule => None,
            Issue::Termine => {
                let changes = b.0.changements();
                let n = changes.len();
                let res = self.essayer(|db| {
                    let date = today();
                    for (num, counts) in &changes {
                        db.inventory(*num, *counts, &date)?;
                    }
                    Ok(())
                });
                match res {
                    Ok(()) => {
                        req.push(Request::Status(format!("Inventaire enregistré : {n} outil(s) corrigé(s)")));
                        None
                    }
                    Err(e) => {
                        b.1.signaler(e);
                        Some(b)
                    }
                }
            }
        }
    }
}
