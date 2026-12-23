//! Vue 3D en lecture seule, dessinée par le moteur de rendu sur processeur de SolidCraft
//! (`solidcraft-viewport`) : brut, brides, contours posés sur le brut, trajectoires.
//! L'application fournit une scène simple ([`Scene3`]) et reçoit une image RGBA.

use std::sync::Arc;

use solidcore_record::Vec3;
use solidcore_tess::Mesh;
use solidcraft_viewport::vec::Bounds;
use solidcraft_viewport::{Camera, Rgb, Scene, SceneLine, SceneMesh};

/// Pavé (brut, bride...).
#[derive(Debug, Clone, PartialEq)]
pub struct Box3 {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub rgb: [u8; 3],
    /// 1 = opaque.
    pub opacity: f32,
}

/// Polyligne 3D (contour, trajectoire).
#[derive(Debug, Clone, PartialEq)]
pub struct Line3 {
    pub points: Vec<[f64; 3]>,
    pub rgb: [u8; 3],
    pub width: f64,
    /// Dessinée par-dessus les volumes.
    pub on_top: bool,
}

/// Corps d'une pièce 3D, déplacé de `at`.
#[derive(Debug, Clone)]
pub struct Mesh3 {
    pub mesh: Arc<Mesh>,
    pub at: [f64; 3],
    pub rgb: [u8; 3],
    pub opacity: f32,
}

/// Même maillage en mémoire : la comparaison sert à savoir s'il faut redessiner.
impl PartialEq for Mesh3 {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.mesh, &o.mesh) && self.at == o.at && self.rgb == o.rgb && self.opacity == o.opacity
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene3 {
    pub boxes: Vec<Box3>,
    pub lines: Vec<Line3>,
    pub meshes: Vec<Mesh3>,
}

/// Point de vue : rotation autour de Z, élévation (radians) et zoom (1 = tout voir).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orbit {
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
}

impl Default for Orbit {
    fn default() -> Self {
        let c = Camera::default();
        Self { yaw: c.yaw, pitch: c.pitch, zoom: 1.0 }
    }
}

fn v(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

/// Maillage d'un pavé : 4 sommets par face (normales franches), arêtes pour le trait.
fn box_mesh(min: [f64; 3], max: [f64; 3]) -> Mesh {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    // chaque face : 4 coins dans le sens trigonométrique vu de l'extérieur, et sa normale
    let faces: [([[f64; 3]; 4], [f64; 3]); 6] = [
        ([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0]),
        ([[x0, y1, z0], [x1, y1, z0], [x1, y0, z0], [x0, y0, z0]], [0.0, 0.0, -1.0]),
        ([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0]),
        ([[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]], [0.0, 1.0, 0.0]),
        ([[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]], [-1.0, 0.0, 0.0]),
        ([[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], [1.0, 0.0, 0.0]),
    ];
    let mut m = Mesh::default();
    for (fi, (corners, n)) in faces.iter().enumerate() {
        let base = m.positions.len() as u32;
        for c in corners {
            m.positions.push(v(*c));
            m.normals.push(v(*n));
        }
        m.triangles.push([base, base + 1, base + 2]);
        m.triangles.push([base, base + 2, base + 3]);
        m.tri_face.push(fi as u32);
        m.tri_face.push(fi as u32);
    }
    let c = |x, y, z| v([x, y, z]);
    m.edges = vec![
        vec![c(x0, y0, z0), c(x1, y0, z0), c(x1, y1, z0), c(x0, y1, z0), c(x0, y0, z0)],
        vec![c(x0, y0, z1), c(x1, y0, z1), c(x1, y1, z1), c(x0, y1, z1), c(x0, y0, z1)],
        vec![c(x0, y0, z0), c(x0, y0, z1)],
        vec![c(x1, y0, z0), c(x1, y0, z1)],
        vec![c(x1, y1, z0), c(x1, y1, z1)],
        vec![c(x0, y1, z0), c(x0, y1, z1)],
    ];
    m.display_only_edges = true;
    m
}

fn rgb(c: [u8; 3]) -> Rgb {
    Rgb(c[0], c[1], c[2])
}

impl Scene3 {
    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::default();
        for bx in &self.boxes {
            b.add(v(bx.min));
            b.add(v(bx.max));
        }
        for l in &self.lines {
            for p in &l.points {
                b.add(v(*p));
            }
        }
        for m in &self.meshes {
            for p in &m.mesh.positions {
                b.add(*p + v(m.at));
            }
        }
        b
    }

    fn to_scene(&self, background: ([u8; 3], [u8; 3])) -> Scene {
        let mut s = Scene { background: Some((rgb(background.0), rgb(background.1))), ..Scene::default() };
        for bx in &self.boxes {
            let mut m = SceneMesh::solid(Arc::new(box_mesh(bx.min, bx.max)), rgb(bx.rgb));
            m.opacity = bx.opacity;
            s.meshes.push(m);
        }
        for m in &self.meshes {
            let mut sm = SceneMesh::solid(Arc::new(crate::piece::moved(&m.mesh, v(m.at))), rgb(m.rgb));
            sm.opacity = m.opacity;
            s.meshes.push(sm);
        }
        for l in &self.lines {
            if l.points.len() < 2 {
                continue;
            }
            s.lines.push(SceneLine { points: l.points.iter().map(|p| v(*p)).collect(), color: rgb(l.rgb), alpha: 1.0, width: l.width, on_top: l.on_top, motion_slot: 0 });
        }
        s.radius = self.bounds().diagonal() / 2.0;
        s
    }
}

/// Surface d'une grille de hauteurs (simulation de la matière, t062) : le dessus en triangles,
/// les quatre bords jusqu'à `fond`. `z` est rangé par lignes (Y croissant) : `nx` x `ny`
/// cases de `pas` mm, la première centrée en `origine` + `pas` / 2.
pub fn surface_mesh(origine: [f64; 2], pas: f64, nx: usize, ny: usize, z: &[f32], fond: f64) -> Mesh {
    let mut m = Mesh::default();
    if nx < 2 || ny < 2 || z.len() < nx * ny {
        return m;
    }
    let h = |i: usize, j: usize| z.get(j * nx + i).map_or(0.0, |v| f64::from(*v));
    let xy = |i: usize, j: usize| (origine[0] + (i as f64 + 0.5) * pas, origine[1] + (j as f64 + 0.5) * pas);
    // pente vue d'un sommet : du côté le moins pentu, pour qu'un fond ou un dessus plat le
    // reste jusqu'au pied d'une paroi (sinon un halo sombre borde chaque poche)
    let pente = |avant: f64, ici: f64, apres: f64| {
        let (a, b) = ((ici - avant) / pas, (apres - ici) / pas);
        if a.abs() <= b.abs() { a } else { b }
    };
    for j in 0..ny {
        for i in 0..nx {
            let (x, y) = xy(i, j);
            m.positions.push(v([x, y, h(i, j)]));
            let gx = pente(h(i.saturating_sub(1), j), h(i, j), h((i + 1).min(nx - 1), j));
            let gy = pente(h(i, j.saturating_sub(1)), h(i, j), h(i, (j + 1).min(ny - 1)));
            let l = (gx * gx + gy * gy + 1.0).sqrt();
            m.normals.push(v([-gx / l, -gy / l, 1.0 / l]));
        }
    }
    let w = nx as u32;
    let pos = |k: u32| {
        let (i, j) = (k as usize % nx, k as usize / nx);
        let (x, y) = xy(i, j);
        [x, y, h(i, j)]
    };
    // une marche plus haute qu'une case est une paroi : ses triangles ont leurs propres
    // sommets et la normale de leur face, pour que la paroi se voie nette
    let tri = |m: &mut Mesh, t: [u32; 3]| {
        let p = t.map(pos);
        let (lo, hi) = p.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q[2]), hi.max(q[2])));
        if hi - lo > 1.5 * pas {
            let (u, w) = ([p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]);
            let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
            let base = m.positions.len() as u32;
            for q in p {
                m.positions.push(v(q));
                m.normals.push(v([n[0] / l, n[1] / l, n[2] / l]));
            }
            m.triangles.push([base, base + 1, base + 2]);
        } else {
            m.triangles.push(t);
        }
        m.tri_face.push(0);
    };
    // Un carré de cases à la même hauteur se dessine en éventail depuis son centre : il garde tous
    // les sommets de son tour, donc aucun jour avec ses voisins, et bien moins de triangles.
    const BLOC: usize = 16;
    for j0 in (0..ny - 1).step_by(BLOC) {
        for i0 in (0..nx - 1).step_by(BLOC) {
            let (i1, j1) = ((i0 + BLOC).min(nx - 1), (j0 + BLOC).min(ny - 1));
            let h0 = h(i0, j0);
            if (j0..=j1).all(|j| (i0..=i1).all(|i| h(i, j) == h0)) {
                let tour: Vec<usize> = (i0..i1)
                    .map(|i| j0 * nx + i)
                    .chain((j0..j1).map(|j| j * nx + i1))
                    .chain((i0 + 1..=i1).rev().map(|i| j1 * nx + i))
                    .chain((j0 + 1..=j1).rev().map(|j| j * nx + i0))
                    .collect();
                let (a, b) = (xy(i0, j0), xy(i1, j1));
                let centre = m.positions.len() as u32;
                m.positions.push(v([(a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, h0]));
                m.normals.push(v([0.0, 0.0, 1.0]));
                for (k, p) in tour.iter().enumerate() {
                    m.triangles.push([centre, *p as u32, tour[(k + 1) % tour.len()] as u32]);
                    m.tri_face.push(0);
                }
                continue;
            }
            for j in j0..j1 {
                for i in i0..i1 {
                    let a = (j * nx + i) as u32;
                    // la diagonale qui relie les deux hauteurs les plus proches : les bords de poche
                    // en biais ne font pas de dents de scie
                    if (h(i, j) - h(i + 1, j + 1)).abs() <= (h(i + 1, j) - h(i, j + 1)).abs() {
                        tri(&mut m, [a, a + 1, a + w + 1]);
                        tri(&mut m, [a, a + w + 1, a + w]);
                    } else {
                        tri(&mut m, [a, a + 1, a + w]);
                        tri(&mut m, [a + 1, a + w + 1, a + w]);
                    }
                }
            }
        }
    }
    // bords : chaque côté parcouru dans le sens trigonométrique vu de l'extérieur
    type Cote = (Vec<(usize, usize)>, [f64; 3]);
    let cotes: [Cote; 4] = [
        ((0..nx).map(|i| (i, 0)).collect(), [0.0, -1.0, 0.0]),
        ((0..ny).map(|j| (nx - 1, j)).collect(), [1.0, 0.0, 0.0]),
        ((0..nx).rev().map(|i| (i, ny - 1)).collect(), [0.0, 1.0, 0.0]),
        ((0..ny).rev().map(|j| (0, j)).collect(), [-1.0, 0.0, 0.0]),
    ];
    for (k, (pts, n)) in cotes.iter().enumerate() {
        for p in pts.windows(2) {
            let [(i0, j0), (i1, j1)] = [p[0], p[1]];
            let (x0, y0) = xy(i0, j0);
            let (x1, y1) = xy(i1, j1);
            let base = m.positions.len() as u32;
            for c in [[x0, y0, fond], [x1, y1, fond], [x1, y1, h(i1, j1)], [x0, y0, h(i0, j0)]] {
                m.positions.push(v(c));
                m.normals.push(v(*n));
            }
            m.triangles.push([base, base + 1, base + 2]);
            m.triangles.push([base, base + 2, base + 3]);
            m.tri_face.push(k as u32 + 1);
            m.tri_face.push(k as u32 + 1);
        }
    }
    let (x0, y0) = xy(0, 0);
    let (x1, y1) = xy(nx - 1, ny - 1);
    m.edges = vec![vec![v([x0, y0, fond]), v([x1, y0, fond]), v([x1, y1, fond]), v([x0, y1, fond]), v([x0, y0, fond])]];
    m.display_only_edges = true;
    m
}

/// Dessine la scène en `w` x `h` pixels ; renvoie l'image RGBA (vide si la scène l'est).
pub fn render(scene: &Scene3, orbit: &Orbit, w: usize, h: usize, background: ([u8; 3], [u8; 3])) -> Vec<u8> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let b = scene.bounds();
    let mut cam = Camera { yaw: orbit.yaw, pitch: orbit.pitch, ..Camera::default() };
    if !b.is_empty() {
        cam.fit_aspect(&b, w as f64 / h as f64);
        cam.distance /= orbit.zoom.clamp(0.05, 50.0);
    }
    let canvas = solidcraft_viewport::render(&scene.to_scene(background), &cam, w, h);
    if canvas.w == w && canvas.h == h { canvas.rgba } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_mesh_is_closed_and_consistent() {
        let m = box_mesh([0.0, 0.0, 0.0], [10.0, 5.0, 2.0]);
        assert_eq!(m.positions.len(), 24);
        assert_eq!(m.triangles.len(), 12);
        assert_eq!(m.tri_face.len(), 12);
        assert_eq!(m.normals.len(), m.positions.len());
    }

    /// Le dessus couvre toute la grille, tourné vers le haut, avec bien moins de triangles.
    #[test]
    fn flat_blocks_cover_the_grid_without_a_gap() {
        let (nx, ny) = (101, 70);
        let mut z = vec![0.0f32; nx * ny];
        for j in 30..40 {
            for i in 20..80 {
                z[j * nx + i] = -2.0;
            }
        }
        let m = surface_mesh([0.0, 0.0], 0.5, nx, ny, &z, -3.0);
        let mut aire = 0.0;
        let mut n = 0;
        for (t, f) in m.triangles.iter().zip(&m.tri_face) {
            if *f != 0 {
                continue;
            }
            let [a, b, c] = t.map(|k| m.positions[k as usize]);
            let s = ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)) / 2.0;
            assert!(s > 0.0);
            aire += s;
            n += 1;
        }
        assert!((aire - 100.0 * 69.0 * 0.25).abs() < 1e-6, "{aire}");
        assert!(n < 100 * 69, "{n} triangles");
    }

    #[test]
    fn renders_a_stock_with_its_outline() {
        let scene = Scene3 {
            boxes: vec![Box3 { min: [0.0, 0.0, -10.0], max: [100.0, 60.0, 0.0], rgb: [190, 150, 100], opacity: 1.0 }],
            lines: vec![Line3 { points: vec![[10.0, 10.0, 0.1], [90.0, 10.0, 0.1], [90.0, 50.0, 0.1]], rgb: [80, 140, 255], width: 2.0, on_top: true }],
            ..Scene3::default()
        };
        let img = render(&scene, &Orbit::default(), 160, 120, ([20, 22, 28], [30, 33, 40]));
        assert_eq!(img.len(), 160 * 120 * 4);
        // le brut occupe le centre : le pixel central n'est pas le fond
        let i = (60 * 160 + 80) * 4;
        assert_ne!(&img[i..i + 3], &[20, 22, 28]);
    }
}
