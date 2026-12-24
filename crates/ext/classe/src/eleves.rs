//! Liste de correspondance importée par le prof : `session;nom;prénom;classe`.

use makercraft_langue::t;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Eleve {
    /// Nom de session Windows, en minuscules (« initialeprenomnom »).
    pub session: String,
    pub nom: String,
    pub prenom: String,
    pub classe: String,
}

impl Eleve {
    pub fn complet(&self) -> String {
        format!("{} {}", self.nom, self.prenom).trim().to_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Liste(pub Vec<Eleve>);

/// Texte d'un CSV enregistré par Excel : UTF-8 (avec ou sans marque) ou Windows-1252.
pub fn texte_csv(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_owned(),
        // de 0xA0 à 0xFF, Windows-1252 et Unicode se confondent ; les accents français y sont tous
        Err(_) => b.iter().map(|c| if *c == 0x9C { 'œ' } else { char::from(*c) }).collect(),
    }
}

/// Champs d'une ligne, guillemets compris (`"DUPONT; fils"`, `""` pour un guillemet).
fn champs(l: &str, sep: char) -> Vec<String> {
    let mut r = vec![String::new()];
    let mut dedans = false;
    let mut it = l.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if dedans && it.peek() == Some(&'"') => {
                it.next();
                if let Some(x) = r.last_mut() {
                    x.push('"');
                }
            }
            '"' => dedans = !dedans,
            c if c == sep && !dedans => r.push(String::new()),
            c => {
                if let Some(x) = r.last_mut() {
                    x.push(c);
                }
            }
        }
    }
    r.into_iter().map(|s| s.trim().to_owned()).collect()
}

impl Liste {
    /// Lit un CSV. Avec une ligne de titres, les colonnes se rangent dans n'importe quel ordre ;
    /// sans titres, l'ordre est session, nom, prénom, classe. Les lignes incomplètes sont comptées.
    pub fn lire(texte: &str) -> Result<(Self, usize), String> {
        let mut lignes = texte.lines().filter(|l| !l.trim().is_empty()).peekable();
        let premiere = *lignes.peek().ok_or(t!("le fichier est vide"))?;
        let sep = [';', '\t', ','].into_iter().max_by_key(|s| premiere.matches(*s).count()).unwrap_or(';');
        let titres: Vec<String> = champs(premiere, sep).iter().map(|t| crate::nom_de_fichier(t).to_lowercase()).collect();
        let colonne = |noms: &[&str]| titres.iter().position(|t| noms.contains(&t.as_str()));
        let (s, n, p, c) = (
            colonne(&["session", "identifiant", "login", "compte", "utilisateur"]),
            colonne(&["nom", "nom_de_famille"]),
            colonne(&["prenom"]),
            colonne(&["classe", "division", "groupe"]),
        );
        let ordre = match (s, n, p, c) {
            (Some(s), Some(n), p, Some(c)) => {
                lignes.next();
                [Some(s), Some(n), p, Some(c)]
            }
            (None, None, None, None) => [Some(0), Some(1), Some(2), Some(3)],
            _ => return Err(t!("il manque une colonne : il faut session, nom, prénom et classe").into()),
        };
        let mut r: Vec<Eleve> = Vec::new();
        let mut ecartes = 0;
        for l in lignes {
            let ch = champs(l, sep);
            let v = |i: usize| ordre[i].and_then(|k| ch.get(k)).cloned().unwrap_or_default();
            let e = Eleve { session: v(0).to_lowercase(), nom: v(1), prenom: v(2), classe: v(3) };
            if e.session.is_empty() || e.nom.is_empty() || e.classe.is_empty() {
                ecartes += 1;
                continue;
            }
            match r.iter_mut().find(|x| x.session == e.session) {
                Some(x) => *x = e,
                None => r.push(e),
            }
        }
        if r.is_empty() {
            return Err(t!("aucun élève lisible dans ce fichier").into());
        }
        r.sort_by(|a, b| (&a.classe, &a.nom, &a.prenom).cmp(&(&b.classe, &b.nom, &b.prenom)));
        Ok((Self(r), ecartes))
    }

    pub fn de_la_session(&self, session: &str) -> Option<&Eleve> {
        let s = session.trim().to_lowercase();
        self.0.iter().find(|e| e.session == s)
    }

    pub fn classes(&self) -> Vec<String> {
        let mut v: Vec<String> = self.0.iter().map(|e| e.classe.clone()).collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn de_la_classe<'a>(&'a self, classe: &'a str) -> impl Iterator<Item = &'a Eleve> {
        self.0.iter().filter(move |e| e.classe == classe)
    }

    /// Ajoute une autre liste ; un élève déjà connu prend ses nouvelles valeurs (changement de classe).
    pub fn fusionner(&mut self, autre: Self) {
        for e in autre.0 {
            match self.0.iter_mut().find(|x| x.session == e.session) {
                Some(x) => *x = e,
                None => self.0.push(e),
            }
        }
        self.0.sort_by(|a, b| (&a.classe, &a.nom, &a.prenom).cmp(&(&b.classe, &b.nom, &b.prenom)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_titles_in_any_order_and_counts_bad_lines() {
        let t = "Classe;Nom;Prénom;Identifiant\n5A;\"DURAND; fils\";Zoé;ZDurand\n5B;MARTIN;;lmartin\n;SEUL;;x\n";
        let (l, n) = Liste::lire(t).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((l.0.len(), n), (2, 1));
        let e = l.de_la_session(" zdurand ").unwrap_or_else(|| panic!("introuvable"));
        assert_eq!((e.complet().as_str(), e.classe.as_str()), ("DURAND; fils Zoé", "5A"));
        assert_eq!(l.classes(), ["5A", "5B"]);
        assert_eq!(l.de_la_classe("5B").count(), 1);
    }

    #[test]
    fn reads_without_titles_and_refuses_half_titles() {
        let (l, _) = Liste::lire("lmartin,MARTIN,Léo,5B").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(l.0[0].prenom, "Léo");
        assert!(Liste::lire("nom;classe\nMARTIN;5B").is_err());
        assert!(Liste::lire("  \n").is_err());
        assert_eq!(texte_csv(b"L\xe9o"), "Léo");
    }

    #[test]
    fn a_new_list_updates_the_class() {
        let lire = |t| Liste::lire(t).unwrap_or_else(|e| panic!("{e}")).0;
        let mut l = lire("a;A;;5A\nb;B;;5A");
        l.fusionner(lire("a;A;;4C\nc;C;;5A"));
        assert_eq!((l.0.len(), l.de_la_session("a").map(|e| e.classe.as_str())), (3, Some("4C")));
    }
}
