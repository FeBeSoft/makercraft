//! Journal nominatif des usinages, chiffré ligne par ligne avec la clé de la classe.
//!
//! Il se garde de façon glissante, sur trois ans d'origine : à chaque ouverture, les lignes plus
//! anciennes sont effacées. Chaque session de chaque poste écrit dans son propre fichier
//! (`journal-<qui>.mcj`) : dans le dossier commun du poste, une session Windows ne peut pas toucher
//! au fichier d'une autre, et deux postes partagent un dossier synchronisé sans s'écraser.

use std::io::Write;
use std::path::PathBuf;

use makercraft_langue::t;
use serde::{Deserialize, Serialize};

use crate::acces::{Cle, remplacer};

pub const ANNEES: u32 = 3;
const AN: u64 = 365 * 86_400 + 21_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Depot,
    Valide,
    Usine,
    Refuse,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::Depot => t!("travail reçu"),
            Self::Valide => t!("validé"),
            Self::Usine => t!("usiné"),
            Self::Refuse => t!("à reprendre"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ligne {
    pub quand: u64,
    pub action: Action,
    /// Sessions Windows ou, sans session connue, noms donnés au dépôt.
    pub sessions: Vec<String>,
    pub noms: String,
    pub classe: String,
    pub projet: String,
    #[serde(default)]
    pub machine: String,
}

pub struct Journal {
    /// Le premier reçoit les nouvelles lignes, tous sont lus.
    dossiers: Vec<PathBuf>,
    qui: String,
    cle: Cle,
}

fn fichiers(d: &[PathBuf]) -> Vec<PathBuf> {
    let lus = d.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path());
    let mut v: Vec<PathBuf> = lus.filter(|p| p.extension().is_some_and(|e| e == "mcj")).collect();
    v.sort();
    v.dedup();
    v
}

impl Journal {
    pub fn new(dossiers: Vec<PathBuf>, qui: &str, cle: Cle) -> Self {
        Self { dossiers, qui: crate::nom_de_fichier(qui), cle }
    }

    pub fn noter(&self, l: &Ligne) -> Result<(), String> {
        let dossier = self.dossiers.first().ok_or(t!("aucun dossier pour le journal"))?;
        let f = dossier.join(format!("journal-{}.mcj", self.qui));
        let t = self.cle.chiffrer(&serde_json::to_vec(l).map_err(|e| e.to_string())?)?;
        std::fs::create_dir_all(dossier).map_err(|e| e.to_string())?;
        let mut h = std::fs::OpenOptions::new().create(true).append(true).open(&f).map_err(|e| format!("{} : {e}", f.display()))?;
        h.write_all(format!("{t}\n").as_bytes()).map_err(|e| e.to_string())
    }

    /// Toutes les lignes, la plus récente d'abord, et le nombre de lignes illisibles (autre clé).
    pub fn lire(&self) -> (Vec<Ligne>, usize) {
        let mut v = Vec::new();
        let mut perdues = 0;
        for f in fichiers(&self.dossiers) {
            for l in std::fs::read_to_string(&f).unwrap_or_default().lines().filter(|l| !l.is_empty()) {
                match self.dechiffrer(l) {
                    Some(x) => v.push(x),
                    None => perdues += 1,
                }
            }
        }
        v.sort_by_key(|l| std::cmp::Reverse(l.quand));
        (v, perdues)
    }

    fn dechiffrer(&self, l: &str) -> Option<Ligne> {
        serde_json::from_slice(&self.cle.dechiffrer(l)?).ok()
    }

    /// Efface les lignes que `oter` désigne ; une ligne illisible est gardée. Renvoie leur nombre.
    fn retirer(&self, oter: impl Fn(&Ligne) -> bool) -> Result<usize, String> {
        let mut n = 0;
        let mut refus = None;
        for f in fichiers(&self.dossiers) {
            let t = std::fs::read_to_string(&f).map_err(|e| format!("{} : {e}", f.display()))?;
            let reste: Vec<&str> = t.lines().filter(|l| !l.is_empty() && !self.dechiffrer(l).is_some_and(|x| oter(&x))).collect();
            let otees = t.lines().filter(|l| !l.is_empty()).count() - reste.len();
            if otees > 0 {
                let mut s = reste.join("\n");
                if !s.is_empty() {
                    s.push('\n');
                }
                match remplacer(&f, s.as_bytes()) {
                    Ok(()) => n += otees,
                    // le fichier appartient à une autre session du poste : on continue avec les autres
                    Err(e) => refus = Some(e),
                }
            }
        }
        refus.map_or(Ok(n), Err)
    }

    /// Conservation glissante : oublie ce qui a plus de `annees` ans.
    pub fn purger(&self, maintenant: u64, annees: u32) -> Result<usize, String> {
        let limite = maintenant.saturating_sub(u64::from(annees.max(1)) * AN);
        self.retirer(|l| l.quand < limite)
    }

    /// Fin de séquence : efface les lignes d'une classe, ou toutes.
    pub fn effacer(&self, classe: Option<&str>) -> Result<usize, String> {
        self.retirer(|l| classe.is_none_or(|c| l.classe == c))
    }
}

/// Journal lisible dans un tableur (CSV à point-virgule, avec la marque UTF-8 pour Excel).
pub fn csv(l: &[Ligne]) -> String {
    let q = |s: &str| {
        // une cellule qui commence par = + - @ serait prise pour une formule
        let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.to_owned() };
        format!("\"{}\"", s.replace('"', "\"\""))
    };
    let mut t = "\u{feff}Date;Classe;Élèves;Projet;Action;Machine\r\n".to_owned();
    for x in l {
        t.push_str(&[crate::date_fr(x.quand), q(&x.classe), q(&x.noms), q(&x.projet), x.action.label().to_owned(), q(&x.machine)].join(";"));
        t.push_str("\r\n");
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acces::acces_d_essai;

    fn ligne(quand: u64, classe: &str) -> Ligne {
        Ligne {
            quand,
            action: Action::Usine,
            sessions: vec!["zdurand".into()],
            noms: "DURAND Zoé".into(),
            classe: classe.into(),
            projet: "=badge".into(),
            machine: String::new(),
        }
    }

    #[test]
    fn keeps_a_sliding_window_and_erases_a_class() {
        let d = std::env::temp_dir().join(format!("mc-classe-journal-{}", std::process::id()));
        let cle = acces_d_essai("copeaux-2026").1;
        let (a, b) = (Journal::new(vec![d.clone()], "SALLE 1", cle.clone()), Journal::new(vec![d.clone(), d.join("absent")], "SALLE 2", cle));
        let t = 1_800_000_000;
        for (j, q, c) in [(&a, t - 4 * AN, "5A"), (&a, t - 2 * AN, "5A"), (&b, t, "5B")] {
            j.noter(&ligne(q, c)).unwrap_or_else(|e| panic!("{e}"));
        }
        let brut = std::fs::read_to_string(d.join("journal-SALLE_1.mcj")).unwrap_or_default();
        assert!(!brut.contains("DURAND") && brut.lines().count() == 2);
        assert_eq!(a.lire().0.len(), 3);
        assert_eq!(a.purger(t, ANNEES), Ok(1));
        // une autre clé ne lit rien, et n'efface rien
        let autre = Journal::new(vec![d.clone()], "SALLE 1", acces_d_essai("copeaux-2026").1);
        assert_eq!((autre.lire().1, autre.effacer(None)), (2, Ok(0)));
        assert_eq!(b.effacer(Some("5A")), Ok(1));
        let (l, _) = a.lire();
        assert_eq!((l.len(), l[0].classe.as_str()), (1, "5B"));
        assert!(csv(&l).contains("\"'=badge\""));
        assert_eq!(a.effacer(None), Ok(1));
        assert!(a.lire().0.is_empty());
        let _ = std::fs::remove_dir_all(d);
    }
}
