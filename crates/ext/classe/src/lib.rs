//! Usage en classe (lot 11), sans interface graphique.
//!
//! - [`acces`] : mot de passe du prof, clé des données de la classe, délai après des échecs ;
//! - [`eleves`] : liste de correspondance entre sessions Windows et élèves ;
//! - [`journal`] : journal nominatif chiffré, gardé de façon glissante ;
//! - [`depot`] : travail remis par un élève (projet `.mkc` et sa fiche) ;
//! - [`passage`] : file d'attente de la machine ;
//! - [`stockage`] : dossier local ou synchronisé, espace WebDAV, lien de dépôt.
//!
//! Rien n'est transmis à l'auteur de MakerCraft : les données restent dans le dossier de la classe
//! ou dans l'espace en ligne choisi par le prof.

pub mod acces;
pub mod depot;
pub mod eleves;
pub mod journal;
pub mod passage;
pub mod stockage;

/// Secondes depuis le 01/01/1970.
pub fn maintenant() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Année, mois et jour d'un instant (algorithme « civil_from_days » de Howard Hinnant, domaine public).
pub fn date(quand: u64) -> (i64, u32, u32) {
    let z = i64::try_from(quand / 86_400).unwrap_or(0) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), u32::try_from(m).unwrap_or(1), u32::try_from(d).unwrap_or(1))
}

/// `23/12/2026`.
pub fn date_fr(quand: u64) -> String {
    let (a, m, j) = date(quand);
    format!("{j:02}/{m:02}/{a}")
}

/// Nom utilisable dans un fichier, sur Windows comme dans une adresse : lettres sans accent,
/// chiffres, tiret et souligné.
pub fn nom_de_fichier(s: &str) -> String {
    let mut r = String::new();
    for c in s.trim().chars() {
        let c = match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'À' | 'Â' | 'Ä' => 'A',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'Î' | 'Ï' => 'I',
            'Ô' | 'Ö' => 'O',
            'Ù' | 'Û' | 'Ü' => 'U',
            'Ç' => 'C',
            c if c.is_ascii_alphanumeric() || c == '-' => c,
            _ => '_',
        };
        if c != '_' || !r.ends_with('_') {
            r.push(c);
        }
    }
    r.truncate(60);
    let r = r.trim_matches('_');
    if r.is_empty() { "sans-nom".to_owned() } else { r.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_names() {
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(11_016 * 86_400), (2000, 2, 29));
        assert_eq!(date_fr(20_792 * 86_400 + 5_000), "05/12/2026");
        assert_eq!(nom_de_fichier(" Porte-clés Zoé / n° 2 "), "Porte-cles_Zoe_n_2");
        assert_eq!(nom_de_fichier("../.."), "sans-nom");
    }
}
