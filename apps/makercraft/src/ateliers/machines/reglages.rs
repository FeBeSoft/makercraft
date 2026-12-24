//! Onglet Réglages Grbl (t026h) : lecture des `$$` avec l'explication de chaque réglage en
//! français, modification d'une valeur, sauvegarde et restauration dans un fichier texte,
//! comparaison avec la fiche de la machine.

use std::collections::BTreeMap;

use eframe::egui::{self, RichText, ScrollArea, TextEdit, Ui};
use makercraft_langue::{t, tf, unites};
use makercraft_ext_machine::codes;

use super::journal::Genre;
use super::{Machines, Request, Run};
use crate::icons::Icon;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

#[derive(Debug, Clone, Default)]
pub(super) struct Reglages {
    /// Valeurs lues, par numéro de réglage.
    pub valeurs: BTreeMap<u16, String>,
    /// Valeur en cours de modification.
    pub saisie: Option<(u16, String)>,
    /// Réglages d'un fichier à envoyer, en attente de confirmation.
    pub restaurer: Option<Vec<(u16, String)>>,
}

/// Lit une ligne `$110=800.000` (Grbl 1.1) ; ignore `$N0=` (lignes de démarrage) et le reste.
pub(super) fn ligne(l: &str) -> Option<(u16, String)> {
    let r = l.trim().strip_prefix('$')?;
    let (n, v) = r.split_once('=')?;
    let n: u16 = n.trim().parse().ok()?;
    let v = v.split_once('(').map_or(v, |(a, _)| a).trim();
    if v.is_empty() || !v.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-') {
        return None;
    }
    Some((n, v.to_owned()))
}

/// Fichier de sauvegarde : une ligne `$n=v` par réglage, précédée d'un commentaire.
pub(super) fn fichier(v: &BTreeMap<u16, String>, machine: &str, date: &str) -> String {
    let mut t = tf!("; Réglages Grbl - {machine} - {date} - MakerCraft\n");
    for (n, x) in v {
        t.push_str(&format!("${n}={x}\n"));
    }
    t
}

pub(super) fn lire_fichier(t: &str) -> Vec<(u16, String)> {
    t.lines().filter_map(ligne).collect()
}

/// Nom court et explication en français des réglages de Grbl 1.1.
pub(super) fn fr(id: u16) -> Option<(&'static str, &'static str)> {
    // les valeurs de Grbl sont en mm : leur explication aussi
    unites::avec(false, || francais(id))
}

fn francais(id: u16) -> Option<(&'static str, &'static str)> {
    Some(match id {
        0 => (t!("Durée d'impulsion de pas"), t!("Largeur des impulsions envoyées aux pilotes (µs). 10 convient à la plupart des pilotes.")),
        1 => (t!("Maintien des moteurs"), t!("Temps de maintien des moteurs après un mouvement (ms). 255 les garde toujours alimentés.")),
        2 => (t!("Inversion des impulsions"), t!("Masque des axes dont le signal de pas est inversé (1 = X, 2 = Y, 4 = Z).")),
        3 => (t!("Inversion du sens"), t!("Masque des axes qui tournent à l'envers (1 = X, 2 = Y, 4 = Z).")),
        4 => (t!("Inversion de l'activation"), t!("Inverse le signal d'activation des pilotes.")),
        5 => (t!("Inversion des fins de course"), t!("Inverse la lecture des fins de course (contacts normalement fermés).")),
        6 => (t!("Inversion de la sonde"), t!("Inverse la lecture de l'entrée de palpage.")),
        10 => (t!("Contenu des rapports d'état"), t!("Choisit ce que Grbl renvoie à chaque « ? » (position machine ou pièce, tampon).")),
        11 => (t!("Écart aux jonctions"), t!("Tolérance de vitesse dans les angles (mm). Plus grand : plus rapide, angles moins nets.")),
        12 => (t!("Tolérance des arcs"), t!("Précision du découpage des arcs G2 / G3 en segments (mm).")),
        13 => (t!("Rapports en pouces"), t!("1 : positions affichées en pouces. MakerCraft attend 0 (mm).")),
        20 => (t!("Limites logicielles"), t!("1 : Grbl refuse les mouvements hors des courses $130 à $132. Demande la prise d'origine.")),
        21 => (t!("Limites matérielles"), t!("1 : un fin de course touché arrête tout (alarme).")),
        22 => (t!("Prise d'origine"), t!("1 : autorise $H (fins de course nécessaires).")),
        23 => (t!("Sens de la prise d'origine"), t!("Masque des axes qui cherchent leur origine du côté négatif.")),
        24 => (t!("Avance d'approche de l'origine"), t!("Vitesse lente qui trouve précisément le contact (mm/min).")),
        25 => (t!("Avance de recherche de l'origine"), t!("Vitesse rapide qui cherche le fin de course (mm/min).")),
        26 => (t!("Anti-rebond"), t!("Attente après le contact d'un fin de course (ms).")),
        27 => (t!("Dégagement de l'origine"), t!("Recul après la prise d'origine pour libérer le contact (mm).")),
        30 => (t!("Vitesse de broche maximale"), t!("Tours par minute qui correspondent au signal maximal (S maximal).")),
        31 => (t!("Vitesse de broche minimale"), t!("Tours par minute du signal minimal.")),
        32 => (t!("Mode laser"), t!("1 : la puissance suit l'avance (laser). 0 pour une fraiseuse : Grbl marque alors un arrêt à chaque changement de S, le temps que la broche suive.")),
        100 => (t!("Pas par mm en X"), t!("Impulsions pour 1 mm en X. À recalibrer si une cote mesurée est fausse.")),
        101 => (t!("Pas par mm en Y"), t!("Impulsions pour 1 mm en Y.")),
        102 => (t!("Pas par mm en Z"), t!("Impulsions pour 1 mm en Z.")),
        110 => (t!("Vitesse maximale en X"), t!("Avance maximale et vitesse des rapides en X (mm/min).")),
        111 => (t!("Vitesse maximale en Y"), t!("Avance maximale et vitesse des rapides en Y (mm/min).")),
        112 => (t!("Vitesse maximale en Z"), t!("Avance maximale et vitesse des rapides en Z (mm/min).")),
        120 => (t!("Accélération en X"), t!("mm/s². Trop haute : pas perdus.")),
        121 => (t!("Accélération en Y"), t!("mm/s². Trop haute : pas perdus.")),
        122 => (t!("Accélération en Z"), t!("mm/s². Trop haute : pas perdus.")),
        130 => (t!("Course en X"), t!("Course utile en X (mm), utilisée par les limites logicielles.")),
        131 => (t!("Course en Y"), t!("Course utile en Y (mm).")),
        132 => (t!("Course en Z"), t!("Course utile en Z (mm).")),
        _ => return None,
    })
}

/// Écarts entre les réglages lus et la fiche de la machine : courses et vitesse de broche.
pub(super) fn ecarts(v: &BTreeMap<u16, String>, travel: [f64; 3], rpm_max: f64) -> Vec<String> {
    let num = |n: u16| v.get(&n).and_then(|s| s.parse::<f64>().ok());
    let mut out = Vec::new();
    for (i, axe) in ["X", "Y", "Z"].into_iter().enumerate() {
        if let Some(c) = num(130 + i as u16)
            && (c - travel[i]).abs() > 1.0
        {
            // le réglage de Grbl est en mm, quel que soit l'affichage
            out.push(unites::avec(false, || tf!("Course en {axe} : ${} = {c} mm, la fiche dit {} mm", 130 + i, travel[i])));
        }
    }
    if let Some(s) = num(30)
        && (s - rpm_max).abs() > 1.0
    {
        out.push(tf!("Broche : $30 = {s} tr/min, la fiche dit {rpm_max} tr/min (les vitesses S seraient fausses)"));
    }
    if num(32).is_some_and(|l| l > 0.5) {
        out.push(t!("Mode laser actif ($32 = 1) : à mettre à 0 pour une fraiseuse").to_owned());
    }
    if num(13).is_some_and(|l| l > 0.5) {
        out.push(t!("Rapports en pouces ($13 = 1) : MakerCraft attend des mm").to_owned());
    }
    out
}

impl Machines {
    /// Demande les réglages à Grbl (`$$`) ; les réponses arrivent par `poll`.
    pub(super) fn reglages_lire(&mut self) {
        if self.run == Run::Running {
            return;
        }
        if let Some(c) = &self.ctrl {
            c.send("$$");
            self.log(t!("> $$ (lecture des réglages)"));
        }
    }

    /// Écrit un réglage, le note au journal et relit les réglages.
    pub(super) fn reglage_ecrire(&mut self, n: u16, v: &str) {
        if self.run == Run::Running || self.ctrl.is_none() {
            return;
        }
        let avant = self.reglages.valeurs.get(&n).cloned().unwrap_or_else(|| "?".to_owned());
        if let Some(c) = &self.ctrl {
            c.send(format!("${n}={v}"));
        }
        self.log(format!("> ${n}={v}"));
        self.noter(Genre::Reglage, format!("${n} : {avant} -> {v}"));
        self.reglages.valeurs.insert(n, v.to_owned());
    }

    pub(super) fn reglages_sauver(&mut self, req: &mut Vec<Request>) {
        if self.reglages.valeurs.is_empty() {
            return;
        }
        let machine = self.profile().map_or_else(|| "machine".to_owned(), |p| p.name.clone());
        let nom = tf!("{machine} - réglages Grbl.txt");
        if let Some(f) = rfd::FileDialog::new().add_filter(t!("Réglages Grbl"), &["txt"]).set_file_name(nom).save_file() {
            let t = fichier(&self.reglages.valeurs, &machine, &super::equip::today());
            let msg = match std::fs::write(&f, t) {
                Ok(()) => tf!("Réglages enregistrés dans {}", f.display()),
                Err(e) => tf!("Enregistrement impossible : {e}"),
            };
            req.push(Request::Status(msg));
        }
    }

    pub(super) fn reglages_restaurer(&mut self, req: &mut Vec<Request>) {
        if !self.connected() || self.run == Run::Running {
            return;
        }
        let Some(f) = rfd::FileDialog::new().add_filter(t!("Réglages Grbl"), &["txt", "nc"]).pick_file() else { return };
        match std::fs::read_to_string(&f) {
            Ok(t) => {
                let v = lire_fichier(&t);
                if v.is_empty() {
                    req.push(Request::Status(t!("Aucun réglage $n=v dans ce fichier").to_owned()));
                } else {
                    self.reglages.restaurer = Some(v);
                }
            }
            Err(e) => req.push(Request::Status(tf!("Fichier illisible : {e}"))),
        }
    }

    /// Envoie les réglages d'un fichier, après confirmation.
    fn reglages_envoyer(&mut self, v: Vec<(u16, String)>) {
        let n = v.len();
        for (id, x) in v {
            if self.reglages.valeurs.get(&id) != Some(&x) {
                self.reglage_ecrire(id, &x);
            }
        }
        self.log(tf!("Restauration : {n} réglage(s) relus dans le fichier"));
        self.reglages_lire();
    }

    pub(super) fn reglages_ui(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let on = self.connected() && self.run != Run::Running;
        let edit = on && self.rights().edit_fiche;
        ui.horizontal(|ui| {
            if widgets::button(ui, pal, Some(Icon::Sliders), t!("Lire les réglages ($$)"), Kind::Component, on).clicked() {
                self.reglages_lire();
            }
            if widgets::button(ui, pal, Some(Icon::Save), t!("Sauvegarder..."), Kind::Plain, !self.reglages.valeurs.is_empty()).clicked() {
                self.reglages_sauver(req);
            }
            if widgets::button(ui, pal, Some(Icon::Open), t!("Restaurer..."), Kind::Plain, edit).clicked() {
                self.reglages_restaurer(req);
            }
            if !self.connected() {
                ui.label(RichText::new(t!("Se connecter pour lire les réglages de la carte.")).color(pal.weak));
            }
        });
        ui.add_space(8.0);
        let ecarts = ecarts(&self.reglages.valeurs, self.travel(), self.rpm_max());
        if !ecarts.is_empty() {
            widgets::card(ui, pal, Some(t!("Écarts avec la fiche de la machine")), |ui| {
                for e in &ecarts {
                    widgets::status_line(ui, pal, Icon::Warn, pal.warn, e);
                }
            });
            ui.add_space(8.0);
        }
        let mut ecrire = None;
        widgets::card(ui, pal, Some(t!("Réglages de la carte")), |ui| {
            if self.reglages.valeurs.is_empty() {
                ui.label(RichText::new(t!("Aucun réglage lu pour l'instant.")).color(pal.weak));
                return;
            }
            ScrollArea::vertical().id_salt("mach-reglages").auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("mach-reglages-grille").num_columns(4).striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
                    for h in ["N°", t!("Réglage"), t!("Valeur"), t!("Explication")] {
                        ui.label(RichText::new(h).font(theme::bold(13.0)).color(pal.weak));
                    }
                    ui.end_row();
                    let valeurs: Vec<(u16, String)> = self.reglages.valeurs.iter().map(|(n, v)| (*n, v.clone())).collect();
                    for (n, v) in valeurs {
                        let info = codes::setting(n);
                        let (nom, expl) = fr(n).unwrap_or_else(|| (info.map_or(t!("Réglage inconnu"), |i| i.name), info.map_or("", |i| i.description)));
                        let unite = info.map_or("", |i| i.unit);
                        ui.label(RichText::new(format!("${n}")).font(theme::mono(13.0)));
                        ui.label(nom);
                        match &mut self.reglages.saisie {
                            Some((m, texte)) if *m == n => {
                                ui.horizontal(|ui| {
                                    let r = ui.add(TextEdit::singleline(texte).desired_width(90.0));
                                    let ok = widgets::button(ui, pal, Some(Icon::Ok), "", Kind::Component, edit).on_hover_text(t!("Écrire dans la carte")).clicked();
                                    if ok || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                                        ecrire = Some((n, texte.trim().to_owned()));
                                    }
                                });
                            }
                            _ => {
                                let r = ui.add_enabled(edit, egui::Button::new(RichText::new(format!("{v} {unite}")).font(theme::mono(13.0))).frame(false));
                                if r.on_hover_text(t!("Cliquer pour modifier")).clicked() {
                                    self.reglages.saisie = Some((n, v.clone()));
                                }
                            }
                        }
                        ui.add(egui::Label::new(RichText::new(expl).size(12.5).color(pal.weak)).wrap());
                        ui.end_row();
                    }
                });
            });
        });
        if let Some((n, v)) = ecrire {
            self.reglages.saisie = None;
            if ligne(&format!("${n}={v}")).is_some() {
                self.reglage_ecrire(n, &v);
                self.reglages_lire();
            } else {
                req.push(Request::Status(tf!("Valeur refusée pour ${n} : un nombre est attendu")));
            }
        }
        self.restaurer_window(ui.ctx(), pal);
    }

    fn restaurer_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(v) = &self.reglages.restaurer else { return };
        let n = v.len();
        let changes = v.iter().filter(|(id, x)| self.reglages.valeurs.get(id) != Some(x)).count();
        let (mut go, mut cancel) = (false, false);
        egui::Window::new(t!("Restaurer les réglages ?")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.label(tf!("{n} réglage(s) dans le fichier, {changes} différent(s) de ceux lus sur la carte."));
            ui.label(RichText::new(t!("Les pas par mm, vitesses et courses vont changer : relire la fiche de la machine après.")).color(pal.weak));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                go = widgets::button(ui, pal, Some(Icon::Ok), t!("Écrire dans la carte"), Kind::Component, true).clicked();
                cancel = widgets::button(ui, pal, None, t!("Annuler"), Kind::Plain, true).clicked();
            });
        });
        if cancel {
            self.reglages.restaurer = None;
        } else if go && let Some(v) = self.reglages.restaurer.take() {
            self.reglages_envoyer(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lignes_et_fichier() {
        assert_eq!(ligne("$110=800.000"), Some((110, "800.000".to_owned())));
        assert_eq!(ligne(" $0=10 (step pulse, usec)"), Some((0, "10".to_owned())));
        assert_eq!(ligne("$N0="), None);
        assert_eq!(ligne("ok"), None);
        assert_eq!(ligne("$1=abc"), None);
        let mut v = BTreeMap::new();
        v.insert(130, "300.000".to_owned());
        v.insert(30, "10000".to_owned());
        let t = fichier(&v, "3018", "2026-12-19");
        assert_eq!(lire_fichier(&t), vec![(30, "10000".to_owned()), (130, "300.000".to_owned())]);
        assert!(fr(100).is_some() && fr(9999).is_none());
    }

    #[test]
    fn ecarts_avec_la_fiche() {
        let mut v = BTreeMap::new();
        v.insert(130, "300".to_owned());
        v.insert(131, "200".to_owned());
        v.insert(30, "1000".to_owned());
        v.insert(32, "1".to_owned());
        let e = ecarts(&v, [300.0, 180.0, 45.0], 10_000.0);
        assert_eq!(e.len(), 3, "{e:?}");
        assert!(e.iter().any(|l| l.contains("$131")));
    }
}
