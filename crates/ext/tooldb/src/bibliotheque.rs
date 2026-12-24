//! Bibliothèque de modèles SolidCraft (.sc) livrés avec MakerCraft, pour les accessoires et
//! les outils. La 3D affichée est l'aperçu calculé par SolidCraft (`cache/thumbnail.png`) et le
//! 2D la mise en plan du modèle, quand le fichier en contient une image exportée : MakerCraft
//! ne fabrique lui-même ni rendu 3D ni contour (décision du 06/12/2026).
//!
//! Les modèles sont copiés au premier besoin dans le dossier de bibliothèque de l'utilisateur ;
//! un fichier déjà présent n'est jamais remplacé.

use makercraft_langue::n;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Modèles livrés : nom du fichier, famille d'accessoires servie, octets.
pub const MODELES: &[(&str, &str, &[u8])] = &[("ER11.sc", n!("Pinces ER11"), include_bytes!("../../../../banque/modeles/ER11.sc"))];

/// Copie les modèles livrés absents dans `dir`.
pub fn installer_bibliotheque(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (nom, _, octets) in MODELES {
        let p = dir.join(nom);
        if !p.exists() {
            std::fs::write(&p, octets)?;
        }
    }
    Ok(())
}

/// Modèle de la bibliothèque pour une famille d'accessoires (installé au besoin).
pub fn modele_famille(dir: &Path, famille: &str) -> Option<PathBuf> {
    let (nom, _, _) = MODELES.iter().find(|(_, f, _)| *f == famille)?;
    installer_bibliotheque(dir).ok()?;
    Some(dir.join(nom))
}

/// Modèles de la bibliothèque présents dans `dir` (livrés et ajoutés par l'utilisateur).
pub fn modeles(dir: &Path) -> Vec<PathBuf> {
    let _ = installer_bibliotheque(dir);
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|it| it.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sc"))).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn entree(p: &Path, choisir: impl Fn(&str) -> bool) -> Option<Vec<u8>> {
    let f = std::fs::File::open(p).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let nom = z.file_names().filter_map(Result::ok).find(|n| choisir(n))?.into_owned();
    let mut e = z.by_name(&nom).ok()?;
    let mut o = Vec::new();
    e.read_to_end(&mut o).ok()?;
    Some(o)
}

/// Vue 3D d'un modèle : l'aperçu PNG calculé par SolidCraft.
pub fn apercu_3d(p: &Path) -> Option<Vec<u8>> {
    entree(p, |n| n == "cache/thumbnail.png")
}

/// Mise en plan d'un modèle, si SolidCraft en a rangé une image PNG dans le fichier
/// (`drawings/` ou `cache/`, nom contenant « drawing »). Le JSON de la mise en plan seul ne
/// contient pas le tracé : il est recalculé par SolidCraft à l'ouverture.
pub fn mise_en_plan(p: &Path) -> Option<Vec<u8>> {
    entree(p, |n| n.to_ascii_lowercase().ends_with(".png") && n.to_ascii_lowercase().contains("drawing"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn er11_livre() {
        let dir = std::env::temp_dir().join(format!("mc-biblio-{}", std::process::id()));
        let p = modele_famille(&dir, "Pinces ER11").unwrap_or_default();
        assert!(p.is_file(), "ER11.sc installé");
        let png = apercu_3d(&p).unwrap_or_default();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']), "aperçu PNG de SolidCraft");
        assert!(mise_en_plan(&p).is_none(), "la mise en plan n'est pas exportée en image dans ce fichier");
        assert!(modele_famille(&dir, "Brides").is_none());
        assert_eq!(modeles(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
