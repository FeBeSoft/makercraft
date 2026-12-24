//! Table des formes d'outils (`formes.toml`, intégrée à l'exécutable) : elle décrit les cotes de
//! chaque forme, leurs bornes, les cotes calculées et les règles de cohérence. Le formulaire de
//! l'étape Dimensions et le dessin coté en découlent.

use std::collections::BTreeMap;

use makercraft_langue::n;
use serde::Deserialize;

const TABLE: &str = include_str!("formes.toml");

/// Les textes de la table : la table garde le français, ces entrées les portent dans les fichiers
/// de langue.
const TEXTES: &[&str] = &[
    n!("Fraise plate"),
    n!("Fraise boule"),
    n!("Fraise torique"),
    n!("Fraise en V (chanfrein)"),
    n!("Pointe à graver"),
    n!("Foret"),
    n!("Foret à lamer"),
    n!("Fraise de forme"),
    n!("Ø de coupe"),
    n!("Longueur de coupe"),
    n!("Longueur totale"),
    n!("Ø de queue"),
    n!("Ø de pointe"),
    n!("Angle de pointe"),
    n!("Rayon de bout"),
    n!("Nombre de dents"),
    n!("La longueur de coupe L2 doit rester plus petite que la longueur totale L1."),
    n!("Le rayon de bout R1 ne peut pas dépasser la moitié du Ø de coupe D1."),
    n!("Le Ø de pointe D3 doit rester plus petit que le Ø de coupe D1."),
    n!("Le Ø de pointe D3 doit rester plus petit que le Ø de queue D2."),
];

/// Un texte de la table dans la langue choisie.
pub fn traduit(s: &str) -> &str {
    TEXTES.iter().find(|x| **x == s).map_or(s, |x| makercraft_langue::t(x))
}

/// Définition commune d'une cote (code D1, L2...).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DefCote {
    pub nom: String,
    #[serde(default)]
    pub unite: String,
    pub min: f64,
    pub max: f64,
    pub defaut: f64,
    #[serde(default)]
    pub entier: bool,
}

/// Cote calculée à partir d'une autre (R1 = D1 x 0,5 pour une fraise boule).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Calcul {
    pub code: String,
    pub de: String,
    pub facteur: f64,
}

/// Règle de cohérence : `a op b x facteur`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Regle {
    pub a: String,
    pub op: String,
    pub b: String,
    #[serde(default = "un")]
    pub facteur: f64,
    pub message: String,
}

fn un() -> f64 {
    1.0
}

/// Profil dessiné de l'outil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profil {
    Plate,
    Boule,
    Torique,
    V,
    Graveur,
    Foret,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Forme {
    pub id: String,
    pub nom: String,
    /// Type d'outil de la banque (flat, ballnose...).
    #[serde(rename = "type")]
    pub kind: String,
    pub profil: Profil,
    pub cotes: Vec<String>,
    #[serde(default)]
    pub defauts: BTreeMap<String, f64>,
    #[serde(default)]
    pub calculs: Vec<Calcul>,
    #[serde(default)]
    pub regles: Vec<Regle>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Formes {
    pub cote: BTreeMap<String, DefCote>,
    pub forme: Vec<Forme>,
}

impl Formes {
    /// Table intégrée. Elle est vérifiée par les tests : une erreur ici est une erreur de build.
    pub fn integrees() -> Self {
        toml::from_str(TABLE).unwrap_or_else(|_| Self { cote: BTreeMap::new(), forme: Vec::new() })
    }

    pub fn par_type(&self, kind: &str) -> Option<usize> {
        self.forme.iter().position(|f| f.kind == kind)
    }
}

impl Forme {
    /// La cote est-elle calculée (non saisie) ?
    pub fn calculee(&self, code: &str) -> bool {
        self.calculs.iter().any(|c| c.code == code)
    }

    /// Valeurs par défaut de la forme.
    pub fn valeurs_defaut(&self, t: &Formes) -> BTreeMap<String, f64> {
        let mut v: BTreeMap<String, f64> = self.cotes.iter().filter_map(|c| t.cote.get(c).map(|d| (c.clone(), self.defauts.get(c).copied().unwrap_or(d.defaut)))).collect();
        self.calculer(&mut v);
        v
    }

    /// Recalcule les cotes calculées.
    pub fn calculer(&self, v: &mut BTreeMap<String, f64>) {
        for c in &self.calculs {
            if let Some(x) = v.get(&c.de).copied() {
                v.insert(c.code.clone(), x * c.facteur);
            }
        }
    }

    /// Messages des règles non respectées.
    pub fn erreurs(&self, v: &BTreeMap<String, f64>) -> Vec<String> {
        self.regles
            .iter()
            .filter(|r| {
                let (Some(a), Some(b)) = (v.get(&r.a), v.get(&r.b)) else { return false };
                let b = b * r.facteur;
                let ok = match r.op.as_str() {
                    "<" => a < &b,
                    "<=" => a <= &b,
                    ">" => a > &b,
                    ">=" => a >= &b,
                    _ => true,
                };
                !ok
            })
            .map(|r| traduit(&r.message).to_owned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_table_se_lit_et_se_tient() {
        let t: Formes = match toml::from_str(TABLE) {
            Ok(t) => t,
            Err(e) => panic!("formes.toml : {e}"),
        };
        assert!(t.forme.len() >= 8);
        for f in &t.forme {
            for c in &f.cotes {
                assert!(t.cote.contains_key(c), "{} : cote {c} inconnue", f.id);
            }
            for c in f.calculs.iter().map(|c| &c.code).chain(f.regles.iter().flat_map(|r| [&r.a, &r.b])).chain(f.defauts.keys()) {
                assert!(f.cotes.contains(c), "{} : {c} hors de ses cotes", f.id);
            }
            assert!(f.erreurs(&f.valeurs_defaut(&t)).is_empty(), "{} : valeurs par défaut incohérentes", f.id);
            assert!(makercraft_tooldb::supported(&f.kind) || f.kind == "form" || f.kind == "counterbore", "{} : type {}", f.id, f.kind);
        }
    }

    #[test]
    fn tous_les_textes_se_traduisent() {
        let t = Formes::integrees();
        let regles = t.forme.iter().flat_map(|f| f.regles.iter().map(|r| &r.message));
        for x in t.forme.iter().map(|f| &f.nom).chain(t.cote.values().map(|c| &c.nom)).chain(regles) {
            assert!(TEXTES.contains(&x.as_str()), "{x} manque dans TEXTES");
        }
    }

    #[test]
    fn calculs_et_regles() {
        let t = Formes::integrees();
        let boule = &t.forme[t.par_type("ballnose").unwrap_or(0)];
        let mut v = boule.valeurs_defaut(&t);
        v.insert("D1".into(), 6.0);
        boule.calculer(&mut v);
        assert_eq!(v.get("R1"), Some(&3.0));
        v.insert("L2".into(), 50.0);
        assert_eq!(boule.erreurs(&v).len(), 1);
        let tor = &t.forme[t.par_type("bullnose").unwrap_or(0)];
        let mut v = tor.valeurs_defaut(&t);
        v.insert("R1".into(), 2.0);
        assert!(tor.erreurs(&v).iter().any(|m| m.contains("R1")));
    }
}
