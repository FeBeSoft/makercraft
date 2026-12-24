//! Modèle SolidCraft (`.sc`) : son maillage d'affichage, que SolidCraft y range à
//! l'enregistrement. L'historique de construction n'est pas rejoué ici.

use std::path::Path;

use makercraft_langue::t;
use makercraft_cam::maillage::{Maillage, Point};

/// Triangles du modèle, posés comme une pièce STEP (dessus à Z0, centrés).
pub fn lire_sc(chemin: &Path) -> Result<Maillage, String> {
    let m = solidcraft_design_preview::model(chemin)
        .ok_or(t!("ce modèle n'a pas d'aperçu 3D enregistré : l'ouvrir et l'enregistrer de nouveau dans SolidCraft, ou l'exporter en STEP"))?;
    let p = |v: &solidcraft_design_preview::Vertex| {
        let [x, y, z] = v.position.map(f64::from);
        Point::new(x, y, z)
    };
    let (trois, _) = m.vertices.as_chunks::<3>();
    Ok(Maillage { triangles: trois.iter().map(|t| [p(&t[0]), p(&t[1]), p(&t[2])]).collect() }.poser(1.0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_a_model_is_explained() {
        assert!(lire_sc(Path::new("absent.sc")).is_err_and(|e| e.contains("STEP")));
    }

    /// Vrai modèle, hors dépôt : `MC_SC` = son chemin.
    #[test]
    fn a_real_model_when_available() {
        let Some(f) = std::env::var_os("MC_SC") else { return };
        let m = lire_sc(Path::new(&f)).unwrap_or_else(|e| panic!("{e}"));
        let l = makercraft_cam::reconnaitre::lire(&m);
        println!("{:?} {} triangles", m.taille(), m.triangles.len());
        for u in &l.usinages {
            println!("{:?} {:.2} -> {:.2} Ø {} x{} {}", u.genre, u.de, u.a, u.diametre, u.contours.len(), u.largeur);
        }
        println!("{:?}", l.refus);
        assert!(m.triangles.len() > 10);
    }
}
