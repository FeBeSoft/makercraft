//! Aide de MakerCraft : livre mdBook (`docs/aide`), compilé en HTML et livré dans le dossier
//! `aide` à côté de l'exe ; en secours, la même aide sur le site.
//!
//! Chaque écran a un identifiant de rubrique (`cnc.dessin`, `machines.calibrage`...). F1 et le
//! menu Aide ouvrent la page de la rubrique en cours. Les pages de l'atelier
//! Outils et celle des parcours sont écrites ; les autres rubriques mènent pour l'instant à l'accueil du livre.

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
    ("cnc.outils", "cnc-parcours.html"),
    ("cnc.parcours", "cnc-parcours.html"),
    ("cnc.texte", "cnc-texte.html"),
    ("cnc.boite", "cnc-texte.html"),
    ("cnc.imbrication", "cnc-imbrication.html"),
    ("cnc.simulation", "cnc-simulation.html"),
    ("cnc.usinage", "index.html"),
    ("machines.pilotage", "index.html"),
    ("machines.fiche", "index.html"),
    ("machines.calibrage", "index.html"),
    ("machines.reglages", "machines-reglages.html"),
    ("machines.entretien", "machines-reglages.html"),
    ("outils.accueil", "outils-fiche.html"),
    ("outils.reception", "outils-reception.html"),
    ("outils.outils", "outils-fiche.html"),
    ("outils.accessoires", "outils-accessoires.html"),
    ("outils.magasin", "outils-stock.html"),
    ("outils.achats", "outils-stock.html"),
    ("outils.statistiques", "outils-statistiques.html"),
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

    /// Chaque page citée a sa source dans le livre, et figure au sommaire.
    #[test]
    fn pages_exist_in_the_book() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/aide/src");
        let toc = std::fs::read_to_string(src.join("SUMMARY.md")).unwrap_or_default();
        for (id, page) in TOPICS {
            let md = page.replace(".html", ".md");
            assert!(src.join(&md).is_file(), "{id} : {md} absent");
            assert!(toc.contains(&format!("({md})")), "{id} : {md} hors du sommaire");
        }
    }

    #[test]
    fn local_book_first_then_website() {
        assert_eq!(url_in(None, "cnc.dessin"), "https://makercraft.fe-be.fr/aide/index.html");
        assert_eq!(url_in(Some(Path::new("C:\\Mes outils\\MakerCraft\\aide")), HOME), "file:///C:/Mes%20outils/MakerCraft/aide/index.html");
    }
}
