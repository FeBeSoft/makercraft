//! Aide de MakerCraft : livre mdBook (`docs/aide`), compilé en HTML et livré dans le dossier
//! `aide` à côté de l'exe ; en secours, la même aide sur le site.
//!
//! Chaque écran a un identifiant de rubrique (`cnc.dessin`, `machines.calibrage`...). F1 et le
//! menu Aide ouvrent la page de la rubrique en cours. Les pages de l'atelier
//! Outils et celle des parcours sont écrites ; une rubrique inconnue mène à
//! l'accueil du livre. Une commande de dessin (`cnc.cmd.<commande>`) mène à sa section de la page Dessin.

use std::path::{Path, PathBuf};

/// Aide en ligne (même livre que le dossier local).
pub const ONLINE: &str = "https://makercraft.fe-be.fr/aide/";
/// Aide en anglais, pour toutes les langues autres que le français.
const ONLINE_EN: &str = "https://makercraft.fe-be.fr/en/aide/";

/// Vrai si l'aide se lit en français.
pub fn en_francais() -> bool {
    makercraft_langue::code() == makercraft_langue::SOURCE
}
/// Rubrique par défaut.
pub const HOME: &str = "accueil";

/// Rubriques connues : identifiant, page du livre.
pub const TOPICS: &[(&str, &str)] = &[
    (HOME, "index.html"),
    ("cnc.machine", "cnc-machine.html"),
    ("cnc.brut", "cnc-brut.html"),
    ("cnc.dessin", "cnc-dessin.html"),
    ("cnc.outils", "cnc-parcours.html"),
    ("cnc.parcours", "cnc-parcours.html"),
    ("cnc.texte", "cnc-texte.html"),
    ("cnc.boite", "cnc-texte.html"),
    ("cnc.touche", "cnc-gadgets.html"),
    ("cnc.forme", "cnc-forme.html"),
    ("cnc.marqueterie", "cnc-gadgets.html"),
    ("cnc.piece", "cnc-piece.html"),
    ("cnc.formats", "cnc-formats.html"),
    ("cnc.relief", "cnc-relief.html"),
    ("cnc.incrustation", "cnc-gadgets.html"),
    ("cnc.imbrication", "cnc-imbrication.html"),
    ("cnc.imbrication.fichiers", "cnc-imbrication.html"),
    ("cnc.simulation", "cnc-simulation.html"),
    ("cnc.usinage", "cnc-usinage.html"),
    ("machines.pilotage", "machines-pilotage.html"),
    ("machines.fiche", "machines-fiche.html"),
    ("machines.calibrage", "machines-calibrage.html"),
    ("machines.reglages", "machines-reglages.html"),
    ("machines.entretien", "machines-reglages.html"),
    ("classe", "classe.html"),
    ("classe.webdav", "classe-webdav.html"),
    ("cnc.modeles", "cnc-modeles.html"),
    ("outils.accueil", "outils-fiche.html"),
    ("outils.reception", "outils-reception.html"),
    ("outils.outils", "outils-fiche.html"),
    ("outils.accessoires", "outils-accessoires.html"),
    ("outils.magasin", "outils-stock.html"),
    ("outils.achats", "outils-stock.html"),
    ("outils.statistiques", "outils-statistiques.html"),
    ("options.extensions", "extensions.html"),
];

/// Préfixe des rubriques des commandes de dessin.
pub const COMMANDE: &str = "cnc.cmd.";

/// Section de la page Dessin où une commande est expliquée (l'ancre `{#...}` du livre) : une même
/// section sert à toutes les cotes, à tous les réseaux, à toutes les contraintes.
pub fn ancre(topic: &str) -> Option<&str> {
    let id = topic.strip_prefix(COMMANDE)?;
    Some(match id {
        "ray" => "xline",
        "area" | "dist" => "dist",
        "dimconstraint" => "constraint",
        _ if id.starts_with("dim") => "dim",
        _ if id.starts_with("array") => "array",
        _ if id.contains("constrain") => "constraint",
        _ => id.split('.').next().unwrap_or(id),
    })
}

/// Page du livre pour une rubrique (l'accueil si la rubrique est inconnue).
pub fn page(topic: &str) -> &'static str {
    if topic.starts_with(COMMANDE) {
        return "cnc-dessin.html";
    }
    TOPICS.iter().find(|(id, _)| *id == topic).map_or("index.html", |(_, p)| p)
}

/// Dossier de l'aide compilée : `aide` à côté de l'exe, sinon `docs/aide/book` du dépôt (essais).
pub fn local_dir() -> Option<PathBuf> {
    let nom = if en_francais() { "aide" } else { "aide-en" };
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(nom)));
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(nom).join("book");
    [beside, Some(repo)].into_iter().flatten().find(|d| d.join("index.html").is_file())
}

/// Adresse à ouvrir pour une rubrique : fichier local s'il existe, sinon l'accueil du livre local,
/// sinon le site.
pub fn url(topic: &str) -> String {
    url_in(local_dir().as_deref(), topic)
}

fn url_in(dir: Option<&Path>, topic: &str) -> String {
    let fichier = page(topic);
    let page = ancre(topic).map_or_else(|| fichier.to_owned(), |a| format!("{fichier}#{a}"));
    match dir {
        Some(d) => {
            // livre compilé avant l'ajout de cette page : mieux vaut son sommaire qu'une erreur
            let page = if d.join(fichier).is_file() { page } else { "index.html".to_owned() };
            let p = d.join(&page).to_string_lossy().replace('\\', "/").replace(' ', "%20");
            if p.starts_with('/') { format!("file://{p}") } else { format!("file:///{p}") }
        }
        None => format!("{}{page}", if en_francais() { ONLINE } else { ONLINE_EN }),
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
        assert_eq!(url_in(None, "cnc.dessin"), "https://makercraft.fe-be.fr/aide/cnc-dessin.html");
        assert_eq!(url_in(None, "cnc.cmd.dimradius"), "https://makercraft.fe-be.fr/aide/cnc-dessin.html#dim");
        // une page absente du livre local mène à son accueil, jamais à un fichier introuvable
        assert_eq!(url_in(Some(Path::new("C:\\livre")), "cnc.usinage"), "file:///C:/livre/index.html");
        assert_eq!(url_in(Some(Path::new("C:\\Mes outils\\MakerCraft\\aide")), HOME), "file:///C:/Mes%20outils/MakerCraft/aide/index.html");
    }
}
