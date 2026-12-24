//! File d'attente de la machine : ordre de passage, et ce qui tient dans la séance.

use makercraft_langue::t;
use serde::{Deserialize, Serialize};

use crate::depot::Depot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Etat {
    #[default]
    Attente,
    Valide,
    Usine,
}

impl Etat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Attente => t!("à valider"),
            Self::Valide => t!("prêt"),
            Self::Usine => t!("usiné"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Passage {
    pub depot: Depot,
    pub etat: Etat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub passages: Vec<Passage>,
    /// Durée de la séance consacrée à l'usinage (minutes).
    pub seance_min: f64,
    /// Temps pour changer de brut et refaire les zéros, entre deux pièces (minutes).
    pub changement_min: f64,
}

impl Default for File {
    fn default() -> Self {
        Self { passages: Vec::new(), seance_min: 45.0, changement_min: 5.0 }
    }
}

impl File {
    /// Ajoute les dépôts nouveaux à la fin, du plus ancien au plus récent. Renvoie leur nombre.
    pub fn ajouter(&mut self, mut recus: Vec<Depot>) -> usize {
        recus.sort_by_key(|d| d.quand);
        let n = self.passages.len();
        for d in recus {
            if !self.passages.iter().any(|p| p.depot.fichier == d.fichier) {
                self.passages.push(Passage { depot: d, etat: Etat::Attente });
            }
        }
        self.passages.len() - n
    }

    /// Monte (`haut`) ou descend un passage.
    pub fn deplacer(&mut self, i: usize, haut: bool) {
        let j = if haut { i.checked_sub(1) } else { Some(i + 1) };
        if let Some(j) = j.filter(|j| i < self.passages.len() && *j < self.passages.len()) {
            self.passages.swap(i, j);
        }
    }

    /// Fin prévue de chaque passage, en minutes depuis maintenant ; `None` s'il est déjà usiné.
    pub fn fins(&self) -> Vec<Option<f64>> {
        let mut t = 0.0;
        self.passages
            .iter()
            .map(|p| {
                (p.etat != Etat::Usine).then(|| {
                    t += self.changement_min + p.depot.duree_s / 60.0;
                    t
                })
            })
            .collect()
    }

    /// Total à usiner (minutes) et nombre de passages qui tiennent dans la séance.
    pub fn bilan(&self) -> (f64, usize) {
        let f: Vec<f64> = self.fins().into_iter().flatten().collect();
        (f.last().copied().unwrap_or(0.0), f.iter().filter(|t| **t <= self.seance_min + 1e-9).count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: &str, quand: u64, min: f64) -> Depot {
        Depot { fichier: format!("{n}.mkc"), quand, duree_s: min * 60.0, ..Depot::default() }
    }

    #[test]
    fn the_queue_fills_the_session() {
        let mut f = File::default();
        assert_eq!(f.ajouter(vec![d("b", 2, 20.0), d("a", 1, 10.0), d("c", 3, 15.0)]), 3);
        assert_eq!(f.ajouter(vec![d("a", 1, 10.0)]), 0);
        assert_eq!(f.passages[0].depot.fichier, "a.mkc");
        assert_eq!(f.fins(), [Some(15.0), Some(40.0), Some(60.0)]);
        assert_eq!(f.bilan(), (60.0, 2));
        f.deplacer(2, true);
        f.deplacer(0, true);
        f.deplacer(2, false);
        assert_eq!(f.passages.iter().map(|p| p.depot.fichier.as_str()).collect::<Vec<_>>(), ["a.mkc", "c.mkc", "b.mkc"]);
        f.passages[0].etat = Etat::Usine;
        assert_eq!(f.bilan(), (45.0, 2));
    }
}
