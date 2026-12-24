//! Journal et entretien d'une machine (t026i, t009, t272, t273) : heures de broche, usinages,
//! alarmes, calibrages, changements de réglages Grbl, bilans d'usinage et rappels d'entretien.
//! Un fichier JSON par machine dans `Prefs::dir()/journal/<id>.json`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use makercraft_langue::{n, t, tf};
use serde::{Deserialize, Serialize};

use super::equip;
use crate::prefs::Prefs;

/// Entrées gardées au plus (les plus anciennes partent).
const ENTREES_MAX: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Genre {
    Usinage,
    Bilan,
    Alarme,
    Calibrage,
    Reglage,
    Entretien,
}

impl Genre {
    pub const TOUS: [Self; 6] = [Self::Usinage, Self::Bilan, Self::Alarme, Self::Calibrage, Self::Reglage, Self::Entretien];

    pub fn label(self) -> &'static str {
        match self {
            Self::Usinage => t!("Usinage"),
            Self::Bilan => t!("Bilan"),
            Self::Alarme => t!("Alarme"),
            Self::Calibrage => t!("Calibrage"),
            Self::Reglage => t!("Réglage Grbl"),
            Self::Entretien => t!("Entretien"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entree {
    pub date: String,
    pub genre: Genre,
    pub texte: String,
}

/// Dernière fois qu'un entretien a été fait : date et heures de broche à ce moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fait {
    pub date: String,
    pub heures: f64,
}

/// Entretien périodique : tous les `heures` de broche ou tous les `jours`, au premier atteint.
pub struct Soin {
    pub id: &'static str,
    pub nom: &'static str,
    pub conseil: &'static str,
    pub heures: f64,
    pub jours: i64,
}

/// Rappels proposés (valeurs prudentes pour une petite fraiseuse de loisir ou de classe).
pub const SOINS: [Soin; 5] = [
    Soin { id: "poussiere", nom: n!("Nettoyage des copeaux et de la poussière"), conseil: n!("Aspirer la table, les rails et les vis ; jamais de soufflette sur les guidages."), heures: 10.0, jours: 14 },
    Soin { id: "pinces", nom: n!("Nettoyage des pinces et des outils"), conseil: n!("Retirer la résine (pin, MDF) des pinces, de l'écrou et des queues d'outil."), heures: 10.0, jours: 30 },
    Soin { id: "graissage", nom: n!("Graissage des vis et des tiges lisses"), conseil: n!("Essuyer puis graisser légèrement les vis trapézoïdales et les tiges lisses."), heures: 20.0, jours: 30 },
    Soin { id: "serrages", nom: n!("Serrages, courroies et jeux"), conseil: n!("Vérifier les vis des chariots, les accouplements, la tension des courroies et le jeu des écrous."), heures: 50.0, jours: 90 },
    Soin { id: "remplacement-pinces", nom: n!("Remplacement des pinces"), conseil: n!("Une pince usée fait vibrer l'outil et le laisse glisser : à changer vers 500 h ou après 2 à 3 ans."), heures: 500.0, jours: 900 },
];

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Journal {
    /// Minutes de programme cumulées (pauses déduites), comptées comme heures de broche.
    pub broche_minutes: f64,
    pub entrees: Vec<Entree>,
    /// Dernier entretien fait, par identifiant de `SOINS`.
    pub soins: BTreeMap<String, Fait>,
}

/// Où en est un entretien : heures et jours restants (négatifs si dépassés).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Echeance {
    pub heures: f64,
    pub jours: Option<i64>,
}

impl Echeance {
    pub fn due(&self) -> bool {
        self.heures <= 0.0 || self.jours.is_some_and(|j| j <= 0)
    }
}

fn chemin(machine: &str) -> PathBuf {
    let nom: String = machine.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    Prefs::dir().join("journal").join(format!("{nom}.json"))
}

impl Journal {
    /// Journal de la machine `id` (vide s'il n'existe pas ou s'il est illisible).
    pub fn ouvrir(id: &str) -> Self {
        std::fs::read_to_string(chemin(id)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn enregistrer(&self, id: &str) -> Result<(), String> {
        let f = chemin(id);
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let t = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&f, t).map_err(|e| format!("{} : {e}", f.display()))
    }

    pub fn heures(&self) -> f64 {
        self.broche_minutes / 60.0
    }

    pub fn ajouter(&mut self, genre: Genre, texte: impl Into<String>) {
        self.entrees.push(Entree { date: equip::today(), genre, texte: texte.into() });
        if self.entrees.len() > ENTREES_MAX {
            let trop = self.entrees.len() - ENTREES_MAX;
            self.entrees.drain(..trop);
        }
    }

    /// Note un entretien fait aujourd'hui.
    pub fn soin_fait(&mut self, s: &Soin) {
        let heures = self.heures();
        self.soins.insert(s.id.to_owned(), Fait { date: equip::today(), heures });
        self.ajouter(Genre::Entretien, tf!("{} (à {:.1} h de broche)", t!(s.nom), heures));
    }

    /// Échéance d'un entretien à la date `aujourd_hui` (AAAA-MM-JJ). Jamais fait : compté depuis
    /// le début du journal (0 h), sans limite de date.
    pub fn echeance(&self, s: &Soin, aujourd_hui: &str) -> Echeance {
        match self.soins.get(s.id) {
            Some(f) => {
                let jours = jours_entre(&f.date, aujourd_hui).map(|n| s.jours - n);
                Echeance { heures: s.heures - (self.heures() - f.heures), jours }
            }
            None => Echeance { heures: s.heures - self.heures(), jours: None },
        }
    }

    /// Journal en texte (une ligne par entrée), pour l'enregistrer ou l'imprimer.
    pub fn texte(&self, machine: &str) -> String {
        let mut t = tf!("Journal de la machine {machine}\nHeures de broche : {:.1} h\n\n", self.heures());
        for e in &self.entrees {
            t.push_str(&format!("{}  {:<13} {}\n", e.date, e.genre.label(), e.texte));
        }
        t
    }
}

/// Jours entre deux dates AAAA-MM-JJ (`b` - `a`).
pub fn jours_entre(a: &str, b: &str) -> Option<i64> {
    Some(jours(b)? - jours(a)?)
}

/// Jours depuis le 01/01/1970 (algorithme « days_from_civil » de Howard Hinnant, domaine public).
fn jours(date: &str) -> Option<i64> {
    let mut it = date.trim().splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(jours("1970-01-01"), Some(0));
        assert_eq!(jours_entre("2026-12-19", "2027-01-18"), Some(30));
        assert_eq!(jours_entre("2024-02-28", "2024-03-01"), Some(2));
        assert_eq!(jours("n'importe quoi"), None);
    }

    #[test]
    fn echeances() {
        let mut j = Journal { broche_minutes: 25.0 * 60.0, ..Journal::default() };
        let graissage = &SOINS[2];
        let e = j.echeance(graissage, "2026-12-19");
        assert!(e.due(), "25 h sans graissage : à faire");
        j.soin_fait(graissage);
        let date = j.soins.get("graissage").map(|f| f.date.clone()).unwrap_or_default();
        let e = j.echeance(graissage, &date);
        assert!(!e.due());
        assert!((e.heures - 20.0).abs() < 1e-9);
        assert_eq!(e.jours, Some(30));
        j.broche_minutes += 21.0 * 60.0;
        assert!(j.echeance(graissage, &date).due(), "20 h dépassées");
        assert!(j.entrees.iter().any(|e| e.genre == Genre::Entretien));
    }

    #[test]
    fn entrees_bornees() {
        let mut j = Journal::default();
        for i in 0..ENTREES_MAX + 5 {
            j.ajouter(Genre::Usinage, format!("{i}"));
        }
        assert_eq!(j.entrees.len(), ENTREES_MAX);
        assert_eq!(j.entrees.first().map(|e| e.texte.as_str()), Some("5"));
        assert!(j.texte("3018").contains("Usinage"));
    }
}
