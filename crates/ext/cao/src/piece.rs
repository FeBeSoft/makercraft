//! Pièce 3D lue dans un fichier STEP et maillée pour l'affichage, par le noyau de SolidCraft, ou
//! prise telle quelle dans un fichier STL (triangles).

use std::sync::Arc;

use makercraft_langue::{t, tf};
use makercraft_cam::maillage::Maillage;
use solidcore_record::Vec3;
use solidcore_tess::{Mesh, MeshTolerance};

/// Couleur d'un corps sans couleur dans le fichier.
const GREY: [u8; 3] = [150, 160, 175];

/// Un corps de la pièce.
#[derive(Debug, Clone)]
pub struct PieceBody {
    pub name: String,
    pub mesh: Arc<Mesh>,
    pub rgb: [u8; 3],
}

/// La pièce, posée : centrée en X et Y, dessus à Z0 (repère de l'usinage).
#[derive(Debug, Clone, Default)]
pub struct Piece {
    pub bodies: Vec<PieceBody>,
    /// Encombrement X, Y, Z (mm).
    pub size: [f64; 3],
    pub warnings: Vec<String>,
}

impl Piece {
    /// Lit une pièce STEP ou STL, d'après son contenu.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.trim_ascii_start().starts_with(b"ISO-10303") { Self::from_step(bytes) } else { Ok(Self::from_mesh(&Maillage::lire_stl(bytes)?)) }
    }

    /// Pièce en triangles (en mm), reposée comme un STEP. Chaque face garde sa propre normale.
    pub fn from_mesh(m: &Maillage) -> Self {
        let m = m.poser(1.0, 0);
        let mut mesh = Mesh::default();
        let v = |p: makercraft_cam::maillage::Point| Vec3::new(p.x, p.y, p.z);
        for t in &m.triangles {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            let l = n.length();
            if l < 1e-15 {
                continue;
            }
            let base = mesh.positions.len() as u32;
            for p in t {
                mesh.positions.push(v(*p));
                mesh.normals.push(Vec3::new(n.x / l, n.y / l, n.z / l));
            }
            mesh.triangles.push([base, base + 1, base + 2]);
            mesh.tri_face.push(0);
        }
        Self { size: m.taille(), bodies: vec![PieceBody { name: "STL".into(), mesh: Arc::new(mesh), rgb: GREY }], warnings: Vec::new() }
    }

    /// Lit un fichier STEP. Les corps marqués invisibles dans le fichier sont laissés de côté.
    pub fn from_step(bytes: &[u8]) -> Result<Self, String> {
        let text = String::from_utf8_lossy(bytes);
        let import = solidcraft_kernel::step_import(&text).map_err(|e| e.to_string())?;
        let mut warnings = import.warnings.clone();
        let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut meshes: Vec<(String, Mesh, [u8; 3])> = Vec::new();
        for b in import.bodies.iter().filter(|b| !b.hidden) {
            let size = solidcraft_kernel::measure(&b.body).map_or(100.0, |m| {
                let d = m.bbox.max - m.bbox.min;
                (d.x * d.x + d.y * d.y + d.z * d.z).sqrt()
            });
            let mesh = match b.body.mesh(&MeshTolerance::display_of(size)) {
                Ok(m) if !m.positions.is_empty() => m,
                Ok(_) => continue,
                Err(e) => {
                    warnings.push(tf!("« {} » : corps non affiché ({e})", b.name));
                    continue;
                }
            };
            for p in &mesh.positions {
                for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                    min[k] = min[k].min(v);
                    max[k] = max[k].max(v);
                }
            }
            let rgb = b.color.map_or(GREY, |c| c.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8));
            meshes.push((b.name.clone(), mesh, rgb));
        }
        if meshes.is_empty() {
            return Err(t!("aucun volume à afficher dans ce fichier").to_owned());
        }
        let shift = Vec3::new(-(min[0] + max[0]) / 2.0, -(min[1] + max[1]) / 2.0, -max[2]);
        let bodies = meshes.into_iter().map(|(name, m, rgb)| PieceBody { name, mesh: Arc::new(moved(&m, shift)), rgb }).collect();
        Ok(Self { bodies, size: [max[0] - min[0], max[1] - min[1], max[2] - min[2]], warnings })
    }
}

impl Piece {
    /// Triangles de tous les corps.
    pub fn maillage(&self) -> Maillage {
        let points = |b: &PieceBody, t: &[u32; 3]| {
            t.map(|i| b.mesh.positions.get(i as usize).map_or_else(Default::default, |p| makercraft_cam::maillage::Point::new(p.x, p.y, p.z)))
        };
        Maillage { triangles: self.bodies.iter().flat_map(|b| b.mesh.triangles.iter().map(move |t| points(b, t))).collect() }
    }
}

/// Copie du maillage, déplacée de `d`.
pub(crate) fn moved(m: &Mesh, d: Vec3) -> Mesh {
    let mut m = m.clone();
    for p in m.positions.iter_mut().chain(m.edges.iter_mut().flatten()) {
        *p += d;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_stl_is_shown_like_a_step() {
        let mut t = b"solid t\n".to_vec();
        for f in ["0 0 0 10 0 0 0 10 0", "0 0 0 0 10 0 0 0 5"] {
            let v: Vec<&str> = f.split(' ').collect();
            t.extend(format!("facet\nvertex {}\nvertex {}\nvertex {}\nendfacet\n", v[..3].join(" "), v[3..6].join(" "), v[6..].join(" ")).bytes());
        }
        let p = Piece::from_bytes(&t).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((p.size, p.bodies[0].mesh.triangles.len()), ([10.0, 10.0, 5.0], 2));
        assert!(p.bodies[0].mesh.positions.iter().all(|q| q.z <= 1e-9));
    }

    #[test]
    fn a_text_that_is_not_step_is_refused() {
        assert!(Piece::from_step(b"ceci n'est pas un fichier STEP").is_err());
    }

    /// Aller-retour par le noyau : un pavé de 40 x 20 x 8 écrit en STEP puis relu.
    #[test]
    fn a_step_box_is_meshed_and_laid_on_z0() {
        let p = Piece::from_step(include_bytes!("../tests/pave.step")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.bodies.len(), 1);
        for (got, want) in p.size.into_iter().zip([40.0, 20.0, 8.0]) {
            assert!((got - want).abs() < 1e-6, "{:?}", p.size);
        }
        let top = p.bodies[0].mesh.positions.iter().map(|v| v.z).fold(f64::NEG_INFINITY, f64::max);
        let left = p.bodies[0].mesh.positions.iter().map(|v| v.x).fold(f64::INFINITY, f64::min);
        assert!(top.abs() < 1e-6 && (left + 20.0).abs() < 1e-6, "{top} {left}");
    }
}
