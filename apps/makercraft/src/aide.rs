//! Aide de MakerCraft : livre mdBook (`docs/aide`), compilé en HTML et livré dans le dossier
//! `aide` à côté de l'exe ; en secours, la même aide sur le site.
//!
//! Chaque écran a un identifiant de rubrique (`cnc.dessin`, `machines.calibrage`...). F1 et le
//! menu Aide ouvrent la page de la rubrique en cours. Les pages ne sont pas encore écrites :
//! toutes les rubriques mènent pour l'instant à l'accueil du livre.

use std::path::{Path, PathBuf};

/// Aide en ligne (même livre que le dossier local).
pub const ONLINE: &str = "https://makercraft.fe-be.fr/aide/";
/// Rubrique par défaut.
pub const HOME: &str = "accueil";

/// Rubriques connues : identifiant, page du livre.
pub const TOPICS: &[(&str, &str)] = &[
    (HOME, "index.html"),
    ("cnc.machine", "index.html"),
    ("cnc.brut", "index.html"),
    ("cnc.dessin", "index.html"),
    ("cnc.parcours", "index.html"),
    ("cnc.simulation", "index.html"),
    ("cnc.usinage", "index.html"),
    ("machines.pilotage", "index.html"),
    ("machines.fiche", "index.html"),
    ("machines.calibrage", "index.html"),
    ("machines.reglages", "index.html"),
    ("machines.entretien", "index.html"),
    ("outils.accueil", "index.html"),
    ("outils.reception", "outils-reception.html"),
    ("outils.outils", "index.html"),
    ("outils.accessoires", "index.html"),
    ("outils.magasin", "index.html"),
    ("outils.achats", "index.html"),
    ("outils.statistiques", "index.html"),
];

/// Page du livre pour une rubrique (l'accueil si la rubrique est inconnue).
pub fn page(topic: &str) -> &'static str {
    TOPICS.iter().find(|(id, _)| *id == topic).map_or("index.html", |(_, p)| p)
}

/// Dossier de l'aide compilée : `aide` à côté de l'exe, sinon `docs/aide/book` du dépôt (essais).
pub fn local_dir() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("aide")));
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/aide/book");
    [beside, Some(repo)].into_iter().flatten().find(|d| d.join("index.html").is_file())
}

/// Adresse à ouvrir pour une rubrique : fichier local s'il existe, sinon le site.
pub fn url(topic: &str) -> String {
    url_in(local_dir().as_deref(), topic)
}

fn url_in(dir: Option<&Path>, topic: &str) -> String {
    let page = page(topic);
    match dir {
        Some(d) => {
            let p = d.join(page).to_string_lossy().replace('\\', "/").replace(' ', "%20");
            if p.starts_with('/') { format!("file://{p}") } else { format!("file:///{p}") }
        }
        None => format!("{ONLINE}{page}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics_are_unique_and_fall_back_to_home() {
        let mut ids: Vec<&str> = TOPICS.iter().map(|(i, _)| *i).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), TOPICS.len());
        assert_eq!(page("inconnu"), "index.html");
    }

    #[test]
    fn local_book_first_then_website() {
        assert_eq!(url_in(None, "cnc.dessin"), "https://makercraft.fe-be.fr/aide/index.html");
        assert_eq!(url_in(Some(Path::new("C:\\Mes outils\\MakerCraft\\aide")), HOME), "file:///C:/Mes%20outils/MakerCraft/aide/index.html");
    }
}
