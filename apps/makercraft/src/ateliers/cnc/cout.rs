//! Étape « Coût » (t262, t333) : ce que coûte la pièce (matière du brut, temps machine, usure des
//! outils) et combien de temps elle prend. Support pour parler de coût en technologie. Les prix se
//! gardent dans `cout.json` (dossier des préférences), pas dans le projet.

use std::collections::BTreeMap;

use eframe::egui::{self, CornerRadius, DragValue, Rect, RichText, Sense, Ui, pos2, vec2};
use makercraft_langue::{monnaie, t, tf};
use makercraft_assistant_ui::champs::{Unite as _, lire_nombre, saisie_prix};
use makercraft_cam::Job;
use serde::{Deserialize, Serialize};

use super::Cnc;
use crate::icons::Icon;
use crate::prefs::Prefs;
use crate::theme::{self, Palette};
use crate::widgets;

/// Plaque du commerce : format et prix payé.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Plaque {
    pub largeur: f64,
    pub hauteur: f64,
    pub prix: f64,
}

impl Default for Plaque {
    fn default() -> Self {
        Self { largeur: 2500.0, hauteur: 1220.0, prix: 0.0 }
    }
}

impl Plaque {
    /// Prix ramené au m² (0 si le format manque).
    fn au_m2(self) -> f64 {
        let s = self.largeur * self.hauteur / 1e6;
        if s > 0.0 { self.prix / s } else { 0.0 }
    }
}

/// Prix réglés par l'utilisateur.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Reglages {
    /// Prix de la matière au m² (TTC), par nom de matière du brut.
    pub prix_m2: BTreeMap<String, f64>,
    /// Matières achetées à la plaque : leur prix au m² s'en déduit.
    pub plaques: BTreeMap<String, Plaque>,
    /// Coût d'une heure de machine (électricité, amortissement...).
    pub heure_machine: f64,
}

impl Reglages {
    fn fichier() -> std::path::PathBuf {
        Prefs::dir().join("cout.json")
    }
    pub fn ouvrir() -> Self {
        std::fs::read_to_string(Self::fichier()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    fn enregistrer(&self) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::create_dir_all(Prefs::dir());
            let _ = std::fs::write(Self::fichier(), t);
        }
    }

    /// Prix au m² d'une matière, qu'elle soit réglée au m² ou à la plaque.
    pub fn au_m2(&self, matiere: &str) -> f64 {
        let nom = cle(matiere);
        self.plaques.get(nom).map_or_else(|| self.prix_m2.get(nom).copied().unwrap_or(0.0), |p| p.au_m2())
    }
}

/// Nom sous lequel le prix d'une matière est gardé.
// la clé est enregistrée dans les réglages : jamais traduite
fn cle(matiere: &str) -> &str {
    if matiere.is_empty() { "brut" } else { matiere }
}

/// Matière du brut en clair, dans la langue choisie ; le projet n'en garde que l'identifiant.
pub(super) fn nom_matiere(c: &mut Cnc) -> String {
    let id = c.project.stock.material.clone();
    if id.is_empty() {
        return t!("brut").to_owned();
    }
    c.tooldb().ok().and_then(|db| db.materials().ok()).and_then(|v| v.into_iter().find(|m| m.0 == id)).map_or(id, |m| m.1)
}

/// Usure d'un outil pour ce travail : prix, durée de vie et temps passé.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Usure {
    pub nom: String,
    pub prix: f64,
    pub vie_min: f64,
    pub minutes: f64,
}

impl Usure {
    /// Part du prix de l'outil consommée (0 si le prix ou la durée de vie manque).
    pub fn cout(&self) -> f64 {
        if self.prix > 0.0 && self.vie_min > 0.0 { self.prix * self.minutes / self.vie_min } else { 0.0 }
    }
}

/// Détail du coût de revient.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Cout {
    pub surface_m2: f64,
    pub matiere: f64,
    pub secondes: f64,
    pub machine: f64,
    pub outils: Vec<Usure>,
    /// Pièces sur la plaque.
    pub pieces: u32,
}

impl Cout {
    pub fn calculer(brut_mm: [f64; 3], prix_m2: f64, secondes: f64, heure_machine: f64, outils: Vec<Usure>, pieces: u32) -> Self {
        let surface_m2 = brut_mm[0] * brut_mm[1] / 1e6;
        Self { surface_m2, matiere: surface_m2 * prix_m2, secondes, machine: secondes / 3600.0 * heure_machine, outils, pieces: pieces.max(1) }
    }
    pub fn usure(&self) -> f64 {
        self.outils.iter().map(Usure::cout).sum()
    }
    pub fn total(&self) -> f64 {
        self.matiere + self.machine + self.usure()
    }
    pub fn par_piece(&self) -> f64 {
        self.total() / f64::from(self.pieces.max(1))
    }

    /// Une ligne pour la fiche de gamme ; vide tant qu'aucun prix n'est réglé.
    pub fn resume(&self) -> String {
        if self.total() <= 0.0 {
            return String::new();
        }
        let detail = tf!("matière {}, machine {}, outils {}", euros(self.matiere), euros(self.machine), euros(self.usure()));
        if self.pieces > 1 {
            tf!("{} ({detail}), soit {} par pièce", euros(self.total()), euros(self.par_piece()))
        } else {
            format!("{} ({detail})", euros(self.total()))
        }
    }
}

fn euros(v: f64) -> String {
    monnaie::prix(v)
}

impl Cnc {
    /// Chiffre le travail avec les prix réglés et l'usure lue dans le magasin d'outils.
    pub(super) fn chiffrer(&mut self, job: &Job) -> Cout {
        let mut secondes = 0.0;
        let mut usures = Vec::new();
        for g in &job.groups {
            let s = g.stats(job.heights).seconds;
            secondes += s;
            let item = u32::try_from(g.tool.number).ok().and_then(|n| self.tooldb().ok().and_then(|db| db.stock_item(n).ok()));
            let (prix, vie_min) = item.map_or((0.0, 0.0), |i| (i.price_eur, i.life()));
            usures.push(Usure { nom: format!("T{} {}", g.tool.number, makercraft_langue::banque(&g.tool.name)), prix, vie_min, minutes: s / 60.0 });
        }
        let p = &self.project;
        Cout::calculer(p.stock.size, self.cout.au_m2(&p.stock.material), secondes, self.cout.heure_machine, usures, p.grid.count())
    }
}

/// Panneau de l'étape : le résultat d'abord, puis d'où il vient (durée par parcours), puis les
/// prix à régler.
pub(super) fn panneau(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let job = c.apercu().job.clone();
    if !c.parcours_a_jour() {
        widgets::status_line(ui, pal, Icon::Info, pal.blue, t!("Calcul des parcours en cours : chiffres de la version d'avant"));
    }
    let cout = c.chiffrer(&job);
    super::onglets::carte(ui, pal, t!("Coût"), t!("Coût de revient"), |ui| resultat(ui, pal, &cout, job.groups.is_empty()));
    let matiere = nom_matiere(c);
    super::onglets::carte(ui, pal, t!("Prix"), t!("Prix"), |ui| prix(ui, pal, &mut c.cout, &c.project.stock.material, &matiere));
    super::onglets::carte(ui, pal, t!("Durée"), t!("Durée estimée"), |ui| durees(ui, pal, &job, cout.secondes));
}

fn resultat(ui: &mut Ui, pal: &Palette, c: &Cout, vide: bool) {
    if vide {
        ui.label(RichText::new(t!("Aucun parcours actif : seul le prix de la matière est compté.")).size(12.5).color(pal.weak));
    }
    if c.total() <= 0.0 {
        ui.label(RichText::new(t!("Réglez le prix de la matière et le coût d'une heure de machine, juste en dessous.")).size(13.0).color(pal.weak));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(euros(c.par_piece())).font(theme::bold(24.0)));
        ui.label(RichText::new(if c.pieces > 1 { t!("par pièce") } else { t!("la pièce") }).size(13.0).color(pal.dim));
    });
    if c.pieces > 1 {
        ui.label(RichText::new(tf!("{} pour la plaque de {} pièces", euros(c.total()), c.pieces)).size(13.0).color(pal.dim));
    }
    let parts = [
        (t!("Matière"), c.matiere, pal.orange, makercraft_langue::decimale(&tf!("{:.3} m² de brut", c.surface_m2))),
        (t!("Machine"), c.machine, pal.blue, super::panels::duration(c.secondes)),
        (t!("Outils"), c.usure(), pal.ok, tf!("{} outil(s)", c.outils.len())),
    ];
    // barre des trois parts, à l'échelle
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
    let mut x = r.left();
    for (_, v, col, _) in &parts {
        let w = r.width() * (v / c.total()) as f32;
        ui.painter().rect_filled(Rect::from_min_max(pos2(x, r.top()), pos2(x + w, r.bottom())), CornerRadius::ZERO, *col);
        x += w;
    }
    egui::Grid::new("cnc-cout-parts").num_columns(4).spacing(vec2(8.0, 4.0)).show(ui, |ui| {
        for (nom, v, col, detail) in &parts {
            let (p, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().rect_filled(p, CornerRadius::same(2), *col);
            ui.label(*nom);
            ui.label(RichText::new(euros(*v)).strong());
            ui.label(RichText::new(detail).size(12.0).color(pal.weak));
            ui.end_row();
        }
    });
    for u in &c.outils {
        if u.prix > 0.0 && u.vie_min > 0.0 {
            let t = tf!(
                "{} : {} sur {:.0} min de vie, {} neuf, soit {}",
                u.nom,
                super::panels::duration(u.minutes * 60.0),
                u.vie_min,
                euros(u.prix),
                euros(u.cout())
            );
            ui.label(RichText::new(t).size(12.0).color(pal.weak));
        } else {
            ui.label(
                RichText::new(tf!("{} : usure non comptée, prix ou durée de vie à renseigner dans l'atelier Outils", u.nom))
                    .size(12.0)
                    .color(pal.warn),
            );
        }
    }
}

fn saisie(ui: &mut Ui, pal: &Palette, libelle: &str, champ: DragValue<'_>) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(118.0, 20.0), Sense::hover());
        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, libelle, theme::regular(13.0), pal.weak);
        ui.add(champ);
    });
}

fn cote_plaque(v: &mut f64) -> DragValue<'_> {
    DragValue::new(v).custom_parser(lire_nombre).range(0.0..=10_000.0).speed(0.5).max_decimals(2).unite(" mm")
}

fn prix(ui: &mut Ui, pal: &Palette, reglages: &mut Reglages, matiere: &str, affichee: &str) {
    let avant = reglages.clone();
    let nom = cle(matiere).to_owned();
    ui.label(RichText::new(tf!("Matière : {affichee}")).strong());
    let mut plaque = reglages.plaques.contains_key(&nom);
    ui.horizontal(|ui| {
        ui.radio_value(&mut plaque, false, t!("au m²"));
        ui.radio_value(&mut plaque, true, t!("à la plaque"));
    });
    if plaque {
        let p = reglages.plaques.entry(nom.clone()).or_default();
        saisie(ui, pal, t!("Longueur"), cote_plaque(&mut p.largeur));
        saisie(ui, pal, t!("Largeur"), cote_plaque(&mut p.hauteur));
        saisie(ui, pal, t!("Prix de la plaque"), saisie_prix(&mut p.prix, ""));
        ui.label(RichText::new(tf!("Soit {} le m²", euros(p.au_m2()))).size(12.0).color(pal.weak));
    } else {
        // le prix à la plaque déjà saisi sert de départ au prix au m²
        if let Some(p) = reglages.plaques.remove(&nom) {
            reglages.prix_m2.insert(nom.clone(), (p.au_m2() * 100.0).round() / 100.0);
        }
        saisie(ui, pal, t!("Prix de la matière"), saisie_prix(reglages.prix_m2.entry(nom).or_insert(0.0), "/m²"));
    }
    saisie(ui, pal, t!("Heure de machine"), saisie_prix(&mut reglages.heure_machine, "/h"));
    ui.label(
        RichText::new(t!("L'heure de machine compte l'électricité et l'amortissement. Ces prix restent sur cet ordinateur.")).size(12.0).color(pal.weak),
    );
    if *reglages != avant {
        reglages.enregistrer();
    }
}

/// Durée de chaque outil et de chaque parcours (t140), avec sa part du total.
fn durees(ui: &mut Ui, pal: &Palette, job: &Job, total: f64) {
    let part = |s: f64| if total > 0.0 { format!("{:.0} %", s / total * 100.0) } else { String::new() };
    ui.label(RichText::new(super::panels::duration(total)).font(theme::bold(16.0)));
    for g in &job.groups {
        let st = g.stats(job.heights);
        ui.horizontal(|ui| {
            widgets::pill(ui, &format!("T{}", g.tool.number), pal.orange_soft, pal.orange);
            ui.label(RichText::new(super::panels::duration(st.seconds)).size(13.0));
            let detail = RichText::new(tf!("{:.0} mm usinés, {}", st.cut_length, part(st.seconds))).size(12.0).color(pal.weak);
            ui.add(egui::Label::new(detail).truncate());
        });
        let mut pos = makercraft_geom::Vec3::new(0.0, 0.0, job.heights.safe_z);
        for o in &g.ops {
            let s = makercraft_cam::stats(o.moves(), pos);
            if let Some(m) = o.moves().last() {
                pos = m.target();
            }
            ui.label(
                RichText::new(tf!("      {} : {} ({})", o.name, super::panels::duration(s.seconds), part(s.seconds))).size(12.0).color(pal.weak),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cout_d_une_plaque() {
        let fraise = Usure { nom: "T1".into(), prix: 20.0, vie_min: 600.0, minutes: 30.0 };
        let sans_prix = Usure { nom: "T2".into(), prix: 0.0, vie_min: 600.0, minutes: 30.0 };
        let c = Cout::calculer([500.0, 400.0, 18.0], 25.0, 1800.0, 2.0, vec![fraise, sans_prix], 7);
        assert!((c.surface_m2 - 0.2).abs() < 1e-9);
        assert!((c.matiere - 5.0).abs() < 1e-9);
        assert!((c.machine - 1.0).abs() < 1e-9);
        assert!((c.usure() - 1.0).abs() < 1e-9);
        assert!((c.total() - 7.0).abs() < 1e-9);
        assert!((c.par_piece() - 1.0).abs() < 1e-9);
        assert!(c.resume().ends_with("soit 1,00 € par pièce"), "{}", c.resume());
        assert_eq!(Cout::default().resume(), "", "sans prix, la fiche de gamme n'en parle pas");
    }

    #[test]
    fn prix_a_la_plaque() {
        let mut r = Reglages::default();
        r.prix_m2.insert("contreplaqué".into(), 12.0);
        assert!((r.au_m2("contreplaqué") - 12.0).abs() < 1e-9);
        r.plaques.insert("contreplaqué".into(), Plaque { largeur: 2500.0, hauteur: 1200.0, prix: 45.0 });
        assert!((r.au_m2("contreplaqué") - 15.0).abs() < 1e-9);
        assert_eq!(r.au_m2("inconnue"), 0.0);
        // un ancien cout.json, sans plaques, se relit
        let vieux: Reglages = serde_json::from_str(r#"{"prix_m2":{"mdf":8.0},"heure_machine":2.0}"#).unwrap_or_default();
        assert!((vieux.au_m2("mdf") - 8.0).abs() < 1e-9);
    }
}
