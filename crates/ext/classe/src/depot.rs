//! Travail remis par un élève : le projet `.mkc`, tel quel, et sa fiche `.depot.json` à côté.

use makercraft_langue::t;
use serde::{Deserialize, Serialize};

use crate::eleves::Liste;

pub const FICHE: &str = ".depot.json";

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Depot {
    pub format: u32,
    pub quand: u64,
    /// Session Windows de l'élève qui remet le travail.
    pub session: String,
    /// Session partagée par toute la classe : ce que l'élève a écrit.
    pub nom: String,
    pub classe: String,
    /// Coéquipiers (sessions ou noms).
    pub equipe: Vec<String>,
    pub projet: String,
    /// Temps d'usinage calculé, en secondes.
    pub duree_s: f64,
    pub machine: String,
    pub matiere: String,
    pub outils: Vec<String>,
    /// Nom du fichier `.mkc` posé à côté.
    pub fichier: String,
}

/// Élèves d'un dépôt, une fois la liste du prof consultée.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Qui {
    pub sessions: Vec<String>,
    pub noms: String,
    pub classe: String,
    /// La personne qui a déposé est dans la liste.
    pub connu: bool,
}

impl Depot {
    /// Donne au dépôt son nom de fichier : classe, nom, projet et instant.
    pub fn nommer(&mut self) {
        let qui = if self.nom.trim().is_empty() { &self.session } else { &self.nom };
        self.format = 1;
        self.fichier = [&self.classe, qui, &self.projet, &self.quand.to_string()]
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(|s| crate::nom_de_fichier(s))
            .collect::<Vec<_>>()
            .join("_")
            + ".mkc";
    }

    pub fn nom_fiche(&self) -> String {
        format!("{}{FICHE}", self.fichier.trim_end_matches(".mkc"))
    }

    pub fn json(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|e| e.to_string())
    }

    /// Lit une fiche reçue. Son contenu vient d'un élève : le nom de fichier ne peut désigner que
    /// le projet posé à côté, et les textes sont bornés.
    pub fn lire(b: &[u8], nom_fiche: &str) -> Result<Self, String> {
        let mut d: Self = serde_json::from_slice(b).map_err(|e| e.to_string())?;
        let base = nom_fiche.strip_suffix(FICHE).ok_or(t!("ce n'est pas une fiche de dépôt"))?;
        if d.fichier != format!("{base}.mkc") || base.contains(['/', '\\', ':']) || base.starts_with('.') {
            return Err(t!("la fiche ne correspond pas au projet").into());
        }
        let court = |s: &mut String| *s = s.chars().filter(|c| !c.is_control()).take(80).collect();
        for s in [&mut d.session, &mut d.nom, &mut d.classe, &mut d.projet, &mut d.machine, &mut d.matiere] {
            court(s);
        }
        d.equipe.truncate(8);
        d.outils.truncate(20);
        d.equipe.iter_mut().chain(&mut d.outils).for_each(court);
        if !d.duree_s.is_finite() || !(0.0..360_000.0).contains(&d.duree_s) {
            d.duree_s = 0.0;
        }
        Ok(d)
    }

    pub fn qui(&self, l: &Liste) -> Qui {
        let e = l.de_la_session(&self.session);
        let mut q = Qui { connu: e.is_some(), ..Qui::default() };
        let mut noms = Vec::new();
        match e {
            Some(e) => {
                noms.push(e.complet());
                q.sessions.push(e.session.clone());
                q.classe.clone_from(&e.classe);
            }
            None => {
                noms.push(if self.nom.is_empty() { self.session.clone() } else { self.nom.clone() });
                q.classe.clone_from(&self.classe);
            }
        }
        for c in &self.equipe {
            match l.de_la_session(c) {
                Some(e) if !q.sessions.contains(&e.session) => {
                    noms.push(e.complet());
                    q.sessions.push(e.session.clone());
                }
                Some(_) => {}
                None => noms.push(c.clone()),
            }
        }
        q.noms = noms.join(", ");
        q
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_reads_back_and_finds_the_team() {
        let mut d = Depot {
            quand: 1_800_000_000,
            session: "zdurand".into(),
            projet: "Porte-clés Zoé".into(),
            equipe: vec!["lmartin".into(), "Sam".into(), "zdurand".into()],
            duree_s: 312.0,
            ..Depot::default()
        };
        d.nommer();
        assert_eq!(d.fichier, "zdurand_Porte-cles_Zoe_1800000000.mkc");
        let b = d.json().unwrap_or_default();
        assert_eq!(Depot::lire(&b, &d.nom_fiche()), Ok(d.clone()));
        let (l, _) = Liste::lire("zdurand;DURAND;Zoé;5A\nlmartin;MARTIN;Léo;5A").unwrap_or_else(|e| panic!("{e}"));
        let q = d.qui(&l);
        assert_eq!((q.noms.as_str(), q.classe.as_str(), q.connu), ("DURAND Zoé, MARTIN Léo, Sam", "5A", true));
    }

    #[test]
    fn a_forged_card_is_refused_or_cleaned() {
        let d = Depot { fichier: "../../x.mkc".into(), ..Depot::default() };
        assert!(Depot::lire(&d.json().unwrap_or_default(), "a.depot.json").is_err());
        assert!(Depot::lire(&d.json().unwrap_or_default(), "../../x.depot.json").is_err());
        let d = Depot { fichier: "a.mkc".into(), nom: "x\n".repeat(200), duree_s: -4.0, ..Depot::default() };
        let r = Depot::lire(&d.json().unwrap_or_default(), "a.depot.json").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((r.nom.len(), r.duree_s), (80, 0.0));
    }
}
