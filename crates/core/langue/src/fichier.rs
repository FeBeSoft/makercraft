//! Lecture d'un fichier de langue : quatre colonnes séparées par des tabulations (contexte,
//! français, anglais, traduction), ou trois pour l'anglais. Les lignes `# clé : valeur` du début
//! donnent la langue, l'auteur, la règle de pluriel et le signe décimal. Une ligne dont les
//! `{valeurs}` ne correspondent plus est laissée de côté.

pub(crate) const PLURIEL: &str = "pluriel";

/// Quelle forme prend un nombre d'éléments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Regle {
    /// Une seule forme (turc, hongrois, japonais).
    Aucun,
    /// Singulier pour 1 (anglais, allemand, espagnol, italien).
    #[default]
    Un,
    /// Singulier pour 0 et 1 (français, portugais du Brésil).
    ZeroUn,
    /// Trois formes : 1 et 21, 2 à 4, le reste (russe, ukrainien).
    Slave,
    /// Trois formes : 1, 2 à 4 (22 à 24 aussi), le reste (polonais).
    Polonais,
    /// Trois formes : 1, 2 à 4, le reste (tchèque, slovaque).
    Tcheque,
}

impl Regle {
    fn lire(s: &str) -> Option<Self> {
        Some(match s {
            "aucun" => Self::Aucun,
            "un" => Self::Un,
            "zero-un" => Self::ZeroUn,
            "slave" => Self::Slave,
            "polonais" => Self::Polonais,
            "tcheque" => Self::Tcheque,
            _ => return None,
        })
    }

    /// Nombre de formes attendues dans une ligne de pluriel.
    pub fn formes(self) -> usize {
        match self {
            Self::Aucun => 1,
            Self::Un | Self::ZeroUn => 2,
            Self::Slave | Self::Polonais | Self::Tcheque => 3,
        }
    }

    pub fn forme(self, n: u64) -> usize {
        let (d, c) = (n % 10, n % 100);
        let quelques = (2..=4).contains(&d) && !(12..=14).contains(&c);
        match self {
            Self::Aucun => 0,
            Self::Un => usize::from(n != 1),
            Self::ZeroUn => usize::from(n > 1),
            Self::Slave if d == 1 && c != 11 => 0,
            Self::Polonais if n == 1 => 0,
            Self::Slave | Self::Polonais => {
                if quelques {
                    1
                } else {
                    2
                }
            }
            Self::Tcheque => match n {
                1 => 0,
                2..=4 => 1,
                _ => 2,
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entete {
    pub code: String,
    pub nom: String,
    pub auteur: String,
    pub regle: Regle,
    pub decimale: char,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligne {
    pub contexte: String,
    pub francais: String,
    pub traduction: String,
}

/// Fichier lu, avec les lignes refusées (numéro, raison).
#[derive(Debug, Clone)]
pub struct Fichier {
    pub entete: Entete,
    pub lignes: Vec<Ligne>,
    pub refus: Vec<(usize, String)>,
}

impl Fichier {
    pub fn lire(texte: &str, code: &str) -> Self {
        let entete = Entete { code: code.to_owned(), nom: code.to_owned(), auteur: String::new(), regle: Regle::Un, decimale: ',' };
        let mut f = Self { entete, lignes: Vec::new(), refus: Vec::new() };
        for (i, l) in texte.trim_start_matches('\u{feff}').lines().enumerate() {
            if let Some(c) = l.trim_start_matches('"').strip_prefix('#') {
                f.reglage(c.trim_end_matches(['\t', '"', ' ']));
                continue;
            }
            if l.trim().is_empty() {
                continue;
            }
            let c = cases(l);
            // la ligne de titres des colonnes
            if c.first().is_some_and(|x| x == "contexte") {
                continue;
            }
            // colonnes vides ajoutées par un tableur
            let traduction = match c.len() {
                0..=2 => {
                    f.refus.push((i + 1, "il manque une colonne".into()));
                    continue;
                }
                3 => &c[2],
                _ => &c[3],
            };
            if traduction.trim().is_empty() {
                continue;
            }
            let ligne = Ligne { contexte: c[0].clone(), francais: c[1].clone(), traduction: traduction.clone() };
            match f.defaut(&ligne) {
                Some(d) => f.refus.push((i + 1, d)),
                None => f.lignes.push(ligne),
            }
        }
        f
    }

    fn reglage(&mut self, s: &str) {
        let Some((k, v)) = s.split_once(':') else { return };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "langue" if !v.is_empty() => v.clone_into(&mut self.entete.nom),
            "auteur" => v.clone_into(&mut self.entete.auteur),
            "pluriel" => self.entete.regle = Regle::lire(v).unwrap_or_default(),
            "decimale" => self.entete.decimale = v.chars().next().unwrap_or(','),
            _ => {}
        }
    }

    /// Ce qui ne va pas dans une ligne.
    fn defaut(&self, l: &Ligne) -> Option<String> {
        if l.contexte == PLURIEL {
            let attendu = self.entete.regle.formes();
            let formes = l.traduction.split('|').count();
            return (formes != attendu).then(|| format!("{formes} formes de pluriel au lieu de {attendu}"));
        }
        let (a, b) = (noms(&l.francais), noms(&l.traduction));
        (a != b).then(|| format!("valeurs différentes : {} au lieu de {}", liste(&b), liste(&a)))
    }
}

fn liste(v: &[&str]) -> String {
    if v.is_empty() { "aucune".to_owned() } else { v.iter().map(|x| format!("{{{x}}}")).collect::<Vec<_>>().join(" ") }
}

/// Noms des `{valeurs}` d'une phrase, triés, sans doublon.
fn noms(s: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let mut r = s;
    while let Some(i) = r.find('{') {
        r = &r[i + 1..];
        if let Some(x) = r.strip_prefix('{') {
            r = x;
        } else if let Some(f) = r.find('}') {
            v.push(&r[..f]);
            r = &r[f + 1..];
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

/// Contenu d'un fichier : UTF-8 avec ou sans marque, ou le « Texte Unicode » d'Excel (UTF-16).
pub fn decoder(o: &[u8]) -> Option<String> {
    let seize = |o: &[u8], lire: fn([u8; 2]) -> u16| String::from_utf16(&o.as_chunks::<2>().0.iter().map(|c| lire(*c)).collect::<Vec<_>>()).ok();
    match o {
        [0xFF, 0xFE, r @ ..] => seize(r, u16::from_le_bytes),
        [0xFE, 0xFF, r @ ..] => seize(r, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, r @ ..] => std::str::from_utf8(r).ok().map(str::to_owned),
        _ => std::str::from_utf8(o).ok().map(str::to_owned),
    }
}

/// Cases d'une ligne : guillemets d'un tableur retirés, `\n`, `\t` et `\\` rendus.
pub fn cases(l: &str) -> Vec<String> {
    l.trim_start_matches('\u{feff}').trim_end_matches('\r').split('\t').map(lire_case).collect()
}

fn lire_case(c: &str) -> String {
    let nu = c
        .strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .filter(|x| !x.replace("\"\"", "").contains('"'))
        .map_or_else(|| c.to_owned(), |x| x.replace("\"\"", "\""));
    if !nu.contains('\\') {
        return nu;
    }
    let mut out = String::with_capacity(nu.len());
    let mut it = nu.chars();
    while let Some(ch) = it.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('\\') | None => out.push('\\'),
            Some(x) => {
                out.push('\\');
                out.push(x);
            }
        }
    }
    out
}

/// L'inverse de la lecture d'une case.
pub fn ecrire_case(s: &str) -> String {
    let e = s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t");
    if e.starts_with('"') { format!("\"{}\"", e.replace('"', "\"\"")) } else { e }
}

/// Le texte entre guillemets au début de `s`, sans ses échappements.
fn chaine(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut c = s.strip_prefix('"')?.chars();
    loop {
        match c.next()? {
            '"' => return Some(out),
            '\\' => out.push(c.next()?),
            x => out.push(x),
        }
    }
}

/// Textes à traduire d'un modèle de fiche Typst : ceux que prennent ses fonctions `t` et `r`.
pub fn textes_typst(source: &str) -> Vec<String> {
    source
        .match_indices("(\"")
        .filter(|(i, _)| {
            let avant = &source[..*i];
            (avant.ends_with('t') || avant.ends_with('r'))
                && !avant[..avant.len() - 1].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
        })
        .filter_map(|(i, _)| chaine(&source[i + 1..]))
        .collect()
}

/// Textes à traduire d'un fichier de la banque livrée (TOML) : noms, table et broche.
pub fn textes_banque(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| matches!(k.trim(), "name" | "table" | "spindle"))
        .filter_map(|(_, v)| chaine(v.trim()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entete_et_lignes_refusees() {
        let f = Fichier::lire(
            "\u{feff}# langue : Deutsch\n# pluriel : un\n# decimale : ,\ncontexte\tfrançais\tanglais\ttraduction\n\tOui\tYes\tJa\n\tNon\tNo\t\n\tLe {nom}\tThe {nom}\tDer {name}\npluriel\t{n} an|{n} ans\t{n} year|{n} years\t{n} Jahr\nx\ty\n",
            "de",
        );
        assert_eq!((f.entete.nom.as_str(), f.lignes.len()), ("Deutsch", 1));
        assert_eq!(f.refus.iter().map(|r| r.0).collect::<Vec<_>>(), [7, 8, 9]);
        assert!(f.refus[0].1.contains("{name} au lieu de {nom}"), "{:?}", f.refus);
    }

    #[test]
    fn passage_par_un_tableur() {
        for s in ["simple", "\"entre\" guillemets", "a\nb\tc\\d", "\"tout\"", "il a dit \"oui\""] {
            assert_eq!(lire_case(&ecrire_case(s)), s);
        }
        // Excel double les guillemets et entoure la case
        assert_eq!(cases("\t\"Parcours \"\"{nom}\"\"\"\tx\r"), ["", "Parcours \"{nom}\"", "x"]);
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("é\tb".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(decoder(&utf16).as_deref(), Some("é\tb"));
        assert_eq!(decoder(&[0xEF, 0xBB, 0xBF, b'a']).as_deref(), Some("a"));
        assert_eq!(decoder(&[b'a', 0xE9]), None);
    }

    #[test]
    fn regles_de_pluriel() {
        let f = |r: Regle| [0, 1, 2, 5, 12, 21, 22].map(|n| r.forme(n));
        assert_eq!(f(Regle::ZeroUn), [0, 0, 1, 1, 1, 1, 1]);
        assert_eq!(f(Regle::Slave), [2, 0, 1, 2, 2, 0, 1]);
        assert_eq!(f(Regle::Polonais), [2, 0, 1, 2, 2, 2, 1]);
        assert_eq!(f(Regle::Tcheque), [2, 0, 1, 2, 2, 2, 2]);
    }

    #[test]
    fn textes_hors_du_code() {
        let t = textes_typst(r##"#let t(s) = x.at("non") #text(8pt, t("n° {n}", n: 1)) sort("non") #r("un \"mot\"")"##);
        assert_eq!(t, ["n° {n}", "un \"mot\""]);
        assert_eq!(textes_banque("id = \"a\"\nname = \"V 1/8\\\"\"\nspindle.power_w = 60\n"), ["V 1/8\""]);
    }
}
