//! Coût de revient d'une pièce (t262) : matière du brut, temps machine et usure des outils.
//! Support pour parler de coût en technologie ; les prix se règlent dans la carte et se gardent
//! dans `cout.json` (dossier des préférences), pas dans le projet.

use std::collections::BTreeMap;

use eframe::egui::{DragValue, RichText, Ui};
use serde::{Deserialize, Serialize};

use crate::prefs::Prefs;
use crate::theme::{self, Palette};
use crate::widgets;

/// Prix réglés par l'utilisateur.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Reglages {
    /// Prix de la matière au m² (TTC), par nom de matière du brut.
    pub prix_m2: BTreeMap<String, f64>,
    /// Coût d'une heure de machine (électricité, amortissement...), en euros.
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
}

/// Usure d'un outil pour cette pièce : prix, durée de vie et temps passé.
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
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cout {
    pub surface_m2: f64,
    pub matiere: f64,
    pub heures: f64,
    pub machine: f64,
    pub outils: Vec<Usure>,
}

impl Cout {
    pub fn calculer(brut_mm: [f64; 3], prix_m2: f64, secondes: f64, heure_machine: f64, outils: Vec<Usure>) -> Self {
        let surface_m2 = brut_mm[0] * brut_mm[1] / 1e6;
        let heures = secondes / 3600.0;
        Self { surface_m2, matiere: surface_m2 * prix_m2, heures, machine: heures * heure_machine, outils }
    }
    pub fn usure(&self) -> f64 {
        self.outils.iter().map(Usure::cout).sum()
    }
    pub fn total(&self) -> f64 {
        self.matiere + self.machine + self.usure()
    }
}

fn euros(v: f64) -> String {
    format!("{v:.2} €").replace('.', ",")
}

/// Carte « Coût de revient » de l'étape Simulation.
pub(super) fn carte(ui: &mut Ui, pal: &Palette, reglages: &mut Reglages, matiere: &str, brut_mm: [f64; 3], secondes: f64, outils: Vec<Usure>) {
    widgets::card(ui, pal, Some("Coût de revient"), |ui| {
        let avant = reglages.clone();
        let nom = if matiere.is_empty() { "brut" } else { matiere };
        ui.horizontal(|ui| {
            ui.label(format!("{nom} :"));
            let prix = reglages.prix_m2.entry(nom.to_owned()).or_insert(0.0);
            ui.add(DragValue::new(prix).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.0..=10_000.0).speed(0.5).suffix(" €/m²"));
            ui.label("  machine :");
            ui.add(DragValue::new(&mut reglages.heure_machine).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.0..=500.0).speed(0.1).suffix(" €/h"));
        });
        let prix = *prix_m2(reglages, nom);
        let c = Cout::calculer(brut_mm, prix, secondes, reglages.heure_machine, outils);
        let ligne = |ui: &mut Ui, quoi: &str, detail: String, v: f64| {
            ui.label(RichText::new(format!("{quoi}  {}   ({detail})", euros(v))).size(13.0));
        };
        ligne(ui, "Matière", format!("{:.3} m² de brut", c.surface_m2).replace('.', ","), c.matiere);
        ligne(ui, "Machine", super::panels::duration(secondes), c.machine);
        for u in &c.outils {
            let detail = if u.prix > 0.0 && u.vie_min > 0.0 {
                format!("{} sur {:.0} min de vie, {}", super::panels::duration(u.minutes * 60.0), u.vie_min, euros(u.prix))
            } else {
                "prix ou durée de vie à renseigner dans l'atelier Outils".to_owned()
            };
            ligne(ui, &format!("Usure {}", u.nom), detail, u.cout());
        }
        ui.label(RichText::new(format!("Total : {}", euros(c.total()))).font(theme::bold(14.0)));
        if c.total() == 0.0 {
            ui.label(RichText::new("Indiquez le prix de la matière au m² pour obtenir un coût.").size(12.0).color(pal.weak));
        }
        if *reglages != avant {
            reglages.enregistrer();
        }
    });
}

fn prix_m2<'a>(r: &'a Reglages, nom: &str) -> &'a f64 {
    r.prix_m2.get(nom).unwrap_or(&0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cout_d_une_plaque() {
        let fraise = Usure { nom: "T1".into(), prix: 20.0, vie_min: 600.0, minutes: 30.0 };
        let sans_prix = Usure { nom: "T2".into(), prix: 0.0, vie_min: 600.0, minutes: 30.0 };
        let c = Cout::calculer([500.0, 400.0, 18.0], 25.0, 1800.0, 2.0, vec![fraise, sans_prix]);
        assert!((c.surface_m2 - 0.2).abs() < 1e-9);
        assert!((c.matiere - 5.0).abs() < 1e-9);
        assert!((c.machine - 1.0).abs() < 1e-9);
        assert!((c.usure() - 1.0).abs() < 1e-9);
        assert!((c.total() - 7.0).abs() < 1e-9);
        assert_eq!(euros(7.0), "7,00 €");
    }
}
