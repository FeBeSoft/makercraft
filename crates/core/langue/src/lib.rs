//! Textes de l'interface dans la langue choisie.
//!
//! Le français est écrit dans le code et sert de clé. Une langue est un fichier `langues/<code>.tsv`
//! (contexte, français, anglais, traduction) lu au démarrage : ajouter une langue ne demande pas de
//! recompiler. Un texte absent s'affiche en anglais, sinon en français.
//!
//! Dans le code :
//! - `t!("Annuler")` : un texte fixe ; `tc!("verbe", "Avance")` : le même mot dans un autre sens ;
//! - `tf!("Parcours « {nom} » ajouté")` : une phrase à valeurs, écrite comme avec `format!` ;
//! - `pl!(n, "{n} pièce", "{n} pièces")` : un nombre d'éléments ;
//! - `n!("Fond")` : un texte de table (`const`) ou enregistré tel quel, traduit à l'affichage par
//!   [`t`].
//!
//! `cargo xtask langues` relève ces textes et met les fichiers à jour.

// les macros écrivent `::makercraft_langue`, ici aussi
extern crate self as makercraft_langue;

pub mod fichier;
pub mod monnaie;
pub mod unites;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

pub use fichier::{Entete, Fichier, Ligne, Regle, cases, decoder, ecrire_case};
pub use makercraft_langue_macros::{pl, tf};

/// Code de la langue du code source.
pub const SOURCE: &str = "fr";
/// Choix « Automatique » : la langue de Windows.
pub const AUTO: &str = "auto";
/// Anglais livré dans l'exe : il sert aussi de repli aux autres langues.
const ANGLAIS: &str = include_str!("../../../../langues/en.tsv");

/// Une langue proposée dans les Options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Langue {
    pub code: String,
    /// Son nom dans la langue elle-même.
    pub nom: String,
    pub auteur: String,
    /// Fichier lu, vide pour les langues de l'exe.
    pub fichier: PathBuf,
    /// Textes traduits et lignes laissées de côté (numéro, raison).
    pub traduits: usize,
    pub refus: Vec<(usize, String)>,
}

/// Textes d'une langue, repli compris. Gardés jusqu'à la fermeture du programme.
#[derive(Debug, Default)]
pub struct Catalogue {
    code: String,
    decimale: char,
    /// (contexte, français) : traduction, et règle de pluriel de la langue dont elle vient.
    textes: HashMap<(&'static str, &'static str), (&'static str, Regle)>,
}

static COURANT: RwLock<Option<&'static Catalogue>> = RwLock::new(None);

fn courant() -> Option<&'static Catalogue> {
    *COURANT.read().unwrap_or_else(PoisonError::into_inner)
}

/// Le texte français `s` dans la langue choisie.
pub fn t(s: &str) -> &str {
    let x = courant().map_or(s, |c| c.texte("", s));
    unites::aide(x).unwrap_or(x)
}

/// Le texte `s` dans la langue choisie, pour un sens précis ; sans ligne à ce contexte, le texte
/// ordinaire.
pub fn tc<'a>(contexte: &str, s: &'a str) -> &'a str {
    courant().map_or(s, |c| c.texte(contexte, s))
}

/// Un nom de la banque livrée (outil, matière, machine) dans la langue choisie. Les données gardent
/// le français : un nom tapé par l'utilisateur n'a pas de traduction et s'affiche tel quel.
pub fn banque(s: &str) -> &str {
    tc("banque", s)
}

/// Phrase à valeurs (macro `tf!`).
pub fn rendre(cle: &str, valeurs: &[(&str, String)]) -> String {
    remplir(t(cle), valeurs)
}

/// Nombre d'éléments (macro `pl!`).
pub fn pluriel(cle: &str, n: u64) -> String {
    let (formes, regle) = courant().and_then(|c| c.formes(cle)).unwrap_or((cle, Regle::ZeroUn));
    let i = regle.forme(n);
    let f = formes.split('|').nth(i).or_else(|| formes.split('|').next_back()).unwrap_or(formes);
    remplir(f, &[("n", n.to_string())])
}

/// Un nombre déjà écrit avec un point, avec le signe décimal de la langue.
pub fn decimale(s: &str) -> String {
    match courant().map_or(',', |c| c.decimale) {
        '.' => s.to_owned(),
        d => s.replace('.', &d.to_string()),
    }
}

/// Unité affichée derrière une valeur dans les phrases (`mm`, `mm/min`).
pub fn unite(u: &'static str) -> &'static str {
    unites::unite(u)
}

/// Code de la langue affichée.
pub fn code() -> &'static str {
    courant().map_or(SOURCE, |c| c.code.as_str())
}

/// Remplace les `{nom}` ; une valeur insérée n'est jamais relue.
fn remplir(texte: &str, valeurs: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(texte.len() + 16);
    let mut reste = texte;
    while let Some(i) = reste.find(['{', '}']) {
        out.push_str(&reste[..i]);
        let apres = &reste[i..];
        if apres.starts_with("{{") || apres.starts_with("}}") {
            out.push_str(&apres[..1]);
            reste = &apres[2..];
            continue;
        }
        let nom = apres.strip_prefix('{').and_then(|r| r.split_once('}')).map(|(n, _)| n);
        if let Some((n, v)) = nom.and_then(|n| valeurs.iter().find(|(x, _)| *x == n)) {
            out.push_str(v);
            reste = &apres[n.len() + 2..];
        } else {
            out.push_str(&apres[..1]);
            reste = &apres[1..];
        }
    }
    out.push_str(reste);
    out
}

/// `t!("Texte")` ou `t!(variable)` : le texte dans la langue choisie.
#[macro_export]
macro_rules! t {
    ($s:expr) => {
        $crate::t($s)
    };
}

/// `tc!("contexte", "Texte")` : le même mot, dans un sens précis.
#[macro_export]
macro_rules! tc {
    ($c:literal, $s:expr) => {
        $crate::tc($c, $s)
    };
}

/// `n!("Texte")` : marque un texte à traduire sans le traduire ici (tables `const`, noms enregistrés).
#[macro_export]
macro_rules! n {
    ($s:literal) => {
        $s
    };
}

impl Catalogue {
    /// Textes de `f`, complétés par ceux de `repli`.
    pub fn nouveau(f: &Fichier, repli: Option<&Fichier>) -> Self {
        let mut c = Self { code: f.entete.code.clone(), decimale: f.entete.decimale, textes: HashMap::new() };
        for x in repli.into_iter().chain([f]) {
            for l in &x.lignes {
                let k = (&*l.contexte.clone().leak(), &*l.francais.clone().leak());
                c.textes.insert(k, (l.traduction.clone().leak(), x.entete.regle));
            }
        }
        c
    }

    fn texte<'a>(&self, contexte: &str, s: &'a str) -> &'a str {
        let exact = self.textes.get(&(contexte, s));
        let libre = || self.textes.get(&("", s)).filter(|_| !contexte.is_empty());
        exact.or_else(libre).map_or(s, |(x, _)| *x)
    }

    fn formes(&self, cle: &str) -> Option<(&'static str, Regle)> {
        self.textes.get(&(fichier::PLURIEL, cle)).copied()
    }
}

/// Dossiers où chercher les langues, du moins au plus prioritaire : à côté de l'exe, puis celui de
/// l'utilisateur.
pub fn dossiers(utilisateur: &Path) -> Vec<PathBuf> {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("langues")));
    exe.into_iter().chain([utilisateur.join("langues")]).collect()
}

/// Fichiers de langue lisibles : l'anglais de l'exe, puis ceux des dossiers. À code égal, le
/// dernier l'emporte.
fn fichiers(dossiers: &[PathBuf]) -> Vec<(PathBuf, Fichier)> {
    let mut v = vec![(PathBuf::new(), Fichier::lire(ANGLAIS, "en"))];
    for d in dossiers {
        let mut noms: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
        noms.sort();
        for p in noms {
            let code = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_owned();
            if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("tsv")) || code == "modele" || code == SOURCE {
                continue;
            }
            let Some(texte) = std::fs::read(&p).ok().and_then(|o| decoder(&o)) else { continue };
            v.retain(|(_, f)| f.entete.code != code);
            v.push((p, Fichier::lire(&texte, &code)));
        }
    }
    v
}

/// Langues proposées : le français, l'anglais, puis les autres par nom.
pub fn langues(dossiers: &[PathBuf]) -> Vec<Langue> {
    let source =
        Langue { code: SOURCE.into(), nom: "Français".into(), auteur: String::new(), fichier: PathBuf::new(), traduits: 0, refus: Vec::new() };
    let mut v: Vec<Langue> = fichiers(dossiers)
        .into_iter()
        .map(|(p, f)| Langue {
            code: f.entete.code,
            nom: f.entete.nom,
            auteur: f.entete.auteur,
            fichier: p,
            traduits: f.lignes.len(),
            refus: f.refus,
        })
        .collect();
    v.sort_by_key(|l| (l.code != "en", l.nom.to_lowercase()));
    v.insert(0, source);
    v
}

/// Langue du système (`fr-FR`), sous Windows par la variable du profil, sinon `LANG`.
fn systeme() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok()).filter(|s| !s.is_empty())
}

/// Meilleure langue disponible pour un code comme `pt-BR` ou `fr_FR.UTF-8` ; anglais à défaut.
fn choisir<'a>(voulu: &str, codes: &[&'a str]) -> &'a str {
    let v = voulu.split('.').next().unwrap_or_default().replace('_', "-").to_lowercase();
    let base = v.split('-').next().unwrap_or_default();
    let trouve = |c: &str| codes.iter().copied().find(|x| x.to_lowercase() == c);
    trouve(&v).or_else(|| trouve(base)).or_else(|| trouve("en")).unwrap_or("")
}

/// Affiche la langue `choix` (un code, ou [`AUTO`] avec la langue du système si elle est connue).
/// Sans langue du système, reste en français.
pub fn activer(choix: &str, windows: Option<&str>, dossiers: &[PathBuf]) {
    let voulu = if choix == AUTO || choix.is_empty() {
        windows.map(str::to_owned).or_else(systeme).unwrap_or_else(|| SOURCE.to_owned())
    } else {
        choix.to_owned()
    };
    let liste = fichiers(dossiers);
    let codes: Vec<&str> = std::iter::once(SOURCE).chain(liste.iter().map(|(_, f)| f.entete.code.as_str())).collect();
    let code = choisir(&voulu, &codes);
    let trouve = |c: &str| liste.iter().map(|(_, f)| f).find(|f| f.entete.code == c);
    let nouveau = trouve(code).map(|f| &*Box::leak(Box::new(Catalogue::nouveau(f, trouve("en")))));
    *COURANT.write().unwrap_or_else(PoisonError::into_inner) = nouveau;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(tsv: &str) -> Catalogue {
        Catalogue::nouveau(&Fichier::lire(tsv, "de"), Some(&Fichier::lire("\tOui\tYes\n\tNon\tNo\n", "en")))
    }

    #[test]
    fn repli_anglais_puis_francais() {
        let c = cat("\tOui\tYes\tJa\nverbe\tAvance\tFeed\tVorschieben\n\tAvance\tFeed\tVorschub\n");
        assert_eq!([c.texte("", "Oui"), c.texte("", "Non"), c.texte("", "Peut-être")], ["Ja", "No", "Peut-être"]);
        assert_eq!([c.texte("verbe", "Avance"), c.texte("nom", "Avance")], ["Vorschieben", "Vorschub"]);
    }

    #[test]
    fn valeurs_inserees_telles_quelles() {
        assert_eq!(remplir("{b} de {a} {{x}} {c}", &[("a", "{b}".into()), ("b", "2".into())]), "2 de {b} {x} {c}");
    }

    #[test]
    fn macros_en_francais() {
        let (nom, v) = ("A", 2.345);
        assert_eq!(tf!("« {nom} » : {:.1} mm, {}", v, nom.len()), "« A » : 2.3 mm, 1");
        assert_eq!(pl!(0, "{n} pièce", "{n} pièces"), "0 pièce");
        assert_eq!(pl!(2_usize, "{n} pièce", "{n} pièces"), "2 pièces");
        const TABLE: &[&str] = &[n!("Fond")];
        assert_eq!(t!(TABLE[0]), "Fond");
        assert_eq!(decimale("3.175"), "3,175");
    }

    #[test]
    fn choix_automatique() {
        let codes = ["fr", "en", "pt-BR", "de"];
        assert_eq!(["fr-CA", "pt_BR.UTF-8", "de-AT", "ja-JP", "C"].map(|v| choisir(v, &codes)), ["fr", "pt-BR", "de", "en", "en"]);
    }

    #[test]
    fn anglais_de_l_exe_lisible() {
        let f = Fichier::lire(ANGLAIS, "en");
        assert!(f.refus.is_empty(), "{:?}", f.refus);
        assert_eq!((f.entete.nom.as_str(), f.entete.decimale), ("English", '.'));
    }
}
