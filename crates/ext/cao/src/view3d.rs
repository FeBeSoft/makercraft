//! Vue 3D en lecture seule, dessinée par le moteur de rendu sur processeur de SolidCraft
//! (`solidcraft-viewport`) : brut, brides, contours posés sur le brut, trajectoires.
//! L'application fournit une scène simple ([`Scene3`]) et reçoit une image RGBA.

use std::sync::Arc;

use solidcore_record::Vec3;
pub use solidcore_tess::Mesh;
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
    /// Translation à l'écran, en hauteurs de vue : à droite et vers le bas.
    pub pan: [f64; 2],
}

impl Default for Orbit {
    fn default() -> Self {
        let c = Camera::default();
        Self { yaw: c.yaw, pitch: c.pitch, zoom: 1.0, pan: [0.0; 2] }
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

/// Grille de hauteurs à dessiner (simulation de la matière, t062), rangée par lignes (Y croissant) :
/// `nx` x `ny` cases de `pas` mm, la première centrée en `origine` + `pas` / 2.
pub struct Grille<'a> {
    pub origine: [f64; 2],
    pub pas: f64,
    pub nx: usize,
    pub ny: usize,
    pub z: &'a [f32],
    /// Par case, distance de son centre au flanc de l'outil : [dedans, dehors]. Vide : la paroi
    /// passe à mi-chemin.
    pub flancs: &'a [[f32; 2]],
    /// Dessous du brut. Une case creusée jusque-là est un vide : on voit au travers.
    pub fond: f64,
}

/// Coin d'un morceau de surface : position et normale.
type Coin = ([f64; 3], [f64; 3]);

impl Grille<'_> {
    fn h(&self, i: usize, j: usize) -> f64 {
        self.z.get(j * self.nx + i).map_or(0.0, |v| f64::from(*v))
    }

    fn xy(&self, i: usize, j: usize) -> [f64; 2] {
        [self.origine[0] + (i as f64 + 0.5) * self.pas, self.origine[1] + (j as f64 + 0.5) * self.pas]
    }

    fn vide(&self, z: f64) -> bool {
        z <= self.fond + 0.005
    }

    /// Paroi entre deux cases voisines : sa place entre la première (0) et la seconde (1).
    fn paroi(&self, a: (usize, usize), b: (usize, usize)) -> Option<f64> {
        let (ha, hb) = (self.h(a.0, a.1), self.h(b.0, b.1));
        if (ha - hb).abs() < 0.02 {
            return None;
        }
        let f = |c: (usize, usize)| self.flancs.get(c.1 * self.nx + c.0).copied().unwrap_or([0.0, f32::INFINITY]);
        let (bas, haut) = if ha < hb { (f(a)[0], f(b)[1]) } else { (f(b)[0], f(a)[1]) };
        let (bas, haut) = (f64::from(bas), f64::from(haut));
        // trop loin l'un de l'autre : ce n'est pas le même flanc (fond en pente d'une fraise en V)
        if !haut.is_finite() || bas + haut > 1.5 * self.pas || bas + haut < 1e-9 {
            return None;
        }
        let t = (bas / (bas + haut)).clamp(0.001, 0.999);
        Some(if ha < hb { t } else { 1.0 - t })
    }

    /// Normale au centre d'une case, prise du côté le moins pentu : un fond plat le reste
    /// jusqu'au pied d'une paroi.
    fn normale(&self, i: usize, j: usize) -> [f64; 3] {
        let pente = |avant: f64, ici: f64, apres: f64| {
            let (a, b) = ((ici - avant) / self.pas, (apres - ici) / self.pas);
            if a.abs() <= b.abs() { a } else { b }
        };
        let gx = pente(self.h(i.saturating_sub(1), j), self.h(i, j), self.h((i + 1).min(self.nx - 1), j));
        let gy = pente(self.h(i, j.saturating_sub(1)), self.h(i, j), self.h(i, (j + 1).min(self.ny - 1)));
        let l = (gx * gx + gy * gy + 1.0).sqrt();
        [-gx / l, -gy / l, 1.0 / l]
    }
}

/// Polygone en éventail depuis son premier coin.
fn eventail(m: &mut Mesh, coins: &[Coin], face: u32) {
    let base = m.positions.len() as u32;
    for (p, n) in coins {
        m.positions.push(v(*p));
        m.normals.push(v(*n));
    }
    for k in 1..coins.len().saturating_sub(1) as u32 {
        m.triangles.push([base, base + k, base + k + 1]);
        m.tri_face.push(face);
    }
}

/// Paroi verticale entre deux points au sol, de `z0` à `z1`, tournée vers la droite de `a` vers `b`.
fn mur(m: &mut Mesh, a: [f64; 2], b: [f64; 2], z0: [f64; 2], z1: [f64; 2], face: u32) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy).max(1e-12);
    let n = [dy / l, -dx / l, 0.0];
    eventail(m, &[([a[0], a[1], z0[0]], n), ([b[0], b[1], z0[1]], n), ([b[0], b[1], z1[1]], n), ([a[0], a[1], z1[0]], n)], face);
}

/// Triangles d'un polygone simple, parcouru dans le sens trigonométrique (oreilles retirées une à une).
fn oreilles(c: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let croix = |a: usize, b: usize, p: usize| (c[b][0] - c[a][0]) * (c[p][1] - c[a][1]) - (c[b][1] - c[a][1]) * (c[p][0] - c[a][0]);
    let mut reste: Vec<usize> = (0..c.len()).collect();
    let mut out = Vec::new();
    while reste.len() > 2 {
        let n = reste.len();
        let coin = |k: usize| [reste[(k + n - 1) % n], reste[k], reste[(k + 1) % n]];
        let oreille = (0..n).find(|k| {
            let [a, b, d] = coin(*k);
            croix(a, b, d) > 1e-9 && !reste.iter().any(|p| ![a, b, d].contains(p) && croix(a, b, *p) >= 0.0 && croix(b, d, *p) >= 0.0 && croix(d, a, *p) >= 0.0)
        });
        // plus d'oreille franche : un coin plat, ou un tracé qui se touche
        let k = oreille.unwrap_or(0);
        if oreille.is_some() {
            out.push(coin(k));
        }
        reste.remove(k);
    }
    out
}

/// Barre profilée, de X = 0 à `longueur` : `coupe` est son contour en (Y, Z), fermé d'office.
pub fn profile_mesh(coupe: &[[f64; 2]], longueur: f64) -> Mesh {
    let mut m = Mesh::default();
    let mut c = coupe.to_vec();
    let n = c.len();
    if n < 3 {
        return m;
    }
    let aire: f64 = (0..n).map(|i| c[i][0] * c[(i + 1) % n][1] - c[(i + 1) % n][0] * c[i][1]).sum();
    if aire < 0.0 {
        c.reverse();
    }
    let en = |x: f64, p: [f64; 2]| [x, p[0], p[1]];
    for t in oreilles(&c) {
        let bout = |x: f64, sens: f64, k: usize| (en(x, c[t[k]]), [sens, 0.0, 0.0]);
        eventail(&mut m, &[bout(longueur, 1.0, 0), bout(longueur, 1.0, 1), bout(longueur, 1.0, 2)], 0);
        eventail(&mut m, &[bout(0.0, -1.0, 2), bout(0.0, -1.0, 1), bout(0.0, -1.0, 0)], 1);
    }
    for i in 0..n {
        let (a, b) = (c[i], c[(i + 1) % n]);
        let (dy, dz) = (b[0] - a[0], b[1] - a[1]);
        let l = dy.hypot(dz).max(1e-12);
        let nn = [0.0, dz / l, -dy / l];
        eventail(&mut m, &[(en(0.0, b), nn), (en(longueur, b), nn), (en(longueur, a), nn), (en(0.0, a), nn)], i as u32 + 2);
        m.edges.push(vec![v(en(0.0, a)), v(en(longueur, a))]);
    }
    for x in [0.0, longueur] {
        m.edges.push(c.iter().chain(c.first()).map(|p| v(en(x, *p))).collect());
    }
    m.display_only_edges = true;
    m
}

/// Trou dans une plaque : centre, diamètre au ras du dessus, diamètre du perçage. Un lamage de cette
/// profondeur, sinon une fraisure à 90°.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trou {
    pub centre: [f64; 2],
    pub tete: f64,
    pub corps: f64,
    pub lamage: Option<f64>,
}

/// Plaque percée, coin en (0, 0) et dessus à Z = 0. Un trou trop près d'un bord ou d'un autre est
/// laissé de côté.
pub fn plaque_mesh([l, h, e]: [f64; 3], trous: &[Trou]) -> Mesh {
    const N: usize = 32;
    let mut m = Mesh::default();
    // chaque trou dans son carré ; le reste de la plaque se découpe en rectangles entre ces carrés
    let mut carres: Vec<(Trou, f64)> = Vec::new();
    for t in trous {
        let d = t.tete.max(t.corps) / 2.0 + 1.0;
        let [x, y] = t.centre;
        let dedans = x - d > 0.0 && y - d > 0.0 && x + d < l && y + d < h;
        if dedans && carres.iter().all(|(o, k)| (o.centre[0] - x).abs() > d + k || (o.centre[1] - y).abs() > d + k) {
            carres.push((*t, d));
        }
    }
    let bornes = |axe: usize, fin: f64| {
        let mut b: Vec<f64> = carres.iter().flat_map(|(t, d)| [t.centre[axe] - d, t.centre[axe] + d]).chain([0.0, fin]).collect();
        b.sort_by(f64::total_cmp);
        b.dedup();
        b
    };
    let (xs, ys) = (bornes(0, l), bornes(1, h));
    // une facette du dessus et sa jumelle du dessous
    let faces = |m: &mut Mesh, haut: &[[f64; 2]], bas: &[[f64; 2]]| {
        let c: Vec<Coin> = haut.iter().map(|p| ([p[0], p[1], 0.0], [0.0, 0.0, 1.0])).collect();
        eventail(m, &c, 0);
        let c: Vec<Coin> = bas.iter().rev().map(|p| ([p[0], p[1], -e], [0.0, 0.0, -1.0])).collect();
        eventail(m, &c, 1);
    };
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let (cx, cy) = ((x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0);
            if carres.iter().any(|(t, d)| (t.centre[0] - cx).abs() < *d && (t.centre[1] - cy).abs() < *d) {
                continue;
            }
            let r = [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]];
            faces(&mut m, &r, &r);
        }
    }
    let b = box_mesh([0.0, 0.0, -e], [l, h, 0.0]);
    m.edges = b.edges;
    let coins = [[0.0, 0.0], [l, 0.0], [l, h], [0.0, h]];
    for k in 0..4 {
        mur(&mut m, coins[k], coins[(k + 1) % 4], [-e; 2], [0.0; 2], k as u32 + 2);
    }
    for (k, (t, d)) in carres.iter().enumerate() {
        let (r0, r1) = (t.tete.max(t.corps) / 2.0, t.corps / 2.0);
        // fraisure à 90°, ou fond du lamage
        let cone = t.lamage.unwrap_or(r0 - r1).min(e);
        let dir = |i: usize| {
            let a = std::f64::consts::TAU * (i % N) as f64 / N as f64;
            [a.cos(), a.sin()]
        };
        let en = |i: usize, r: f64| [t.centre[0] + r * dir(i)[0], t.centre[1] + r * dir(i)[1]];
        let carre = |i: usize| en(i, d / dir(i)[0].abs().max(dir(i)[1].abs()));
        let face = 6 + 2 * k as u32;
        for i in 0..N {
            faces(&mut m, &[en(i, r0), carre(i), carre(i + 1), en(i + 1, r0)], &[en(i, r1), carre(i), carre(i + 1), en(i + 1, r1)]);
            let paroi = |m: &mut Mesh, (ra, za): (f64, f64), (rb, zb): (f64, f64), pente: f64, face: u32| {
                let c = |i: usize, r: f64, z: f64| {
                    let (p, u) = (en(i, r), dir(i));
                    let q = (1.0 - pente * pente).sqrt();
                    ([p[0], p[1], z], [-u[0] * q, -u[1] * q, pente])
                };
                eventail(m, &[c(i, ra, za), c(i + 1, ra, za), c(i + 1, rb, zb), c(i, rb, zb)], face);
            };
            if t.lamage.is_some() {
                paroi(&mut m, (r0, 0.0), (r0, -cone), 0.0, face);
                paroi(&mut m, (r0, -cone), (r1, -cone), 1.0, face);
            } else if cone > 0.0 {
                paroi(&mut m, (r0, 0.0), (r1, -cone), std::f64::consts::FRAC_1_SQRT_2, face);
            }
            if cone < e {
                paroi(&mut m, (r1, -cone), (r1, -e), 0.0, face + 1);
            }
        }
        let fond = t.lamage.map(|_| (r0, -cone));
        for (r, z) in [(r0, 0.0), (r1, -cone)].into_iter().chain(fond) {
            m.edges.push((0..=N).map(|i| v([en(i, r)[0], en(i, r)[1], z])).collect());
        }
    }
    m.display_only_edges = true;
    m
}

/// Tête de vis de hauteur `h`, dessus à Z = 0, de rayon `r` en haut et `bas` en bas.
pub fn tete_mesh(r: f64, bas: f64, h: f64) -> Mesh {
    const N: usize = 32;
    let mut m = Mesh::default();
    let u = |i: usize| {
        let a = std::f64::consts::TAU * (i % N) as f64 / N as f64;
        [a.cos(), a.sin()]
    };
    let long = h.hypot(r - bas).max(1e-9);
    let (kr, kz) = (h / long, (bas - r) / long);
    let en = |i: usize, r: f64, z: f64| [u(i)[0] * r, u(i)[1] * r, z];
    for i in 0..N {
        eventail(&mut m, &[([0.0; 3], [0.0, 0.0, 1.0]), (en(i, r, 0.0), [0.0, 0.0, 1.0]), (en(i + 1, r, 0.0), [0.0, 0.0, 1.0])], 0);
        let n = |i: usize| [u(i)[0] * kr, u(i)[1] * kr, kz];
        eventail(&mut m, &[(en(i, bas, -h), n(i)), (en(i + 1, bas, -h), n(i + 1)), (en(i + 1, r, 0.0), n(i + 1)), (en(i, r, 0.0), n(i))], 1);
    }
    m.edges = vec![(0..=N).map(|i| v(en(i, r, 0.0))).collect()];
    m.display_only_edges = true;
    m
}

/// Surface d'une grille de hauteurs : le dessus en triangles, les parois verticales à leur vraie
/// place entre les cases, les quatre bords et le dessous jusqu'à `fond`.
pub fn surface_mesh(g: &Grille) -> Mesh {
    /// Côté des carrés dessinés d'un seul tenant quand ils sont plats.
    const BLOC: usize = 16;
    const HAUT: [f64; 3] = [0.0, 0.0, 1.0];
    const BAS: [f64; 3] = [0.0, 0.0, -1.0];
    let mut m = Mesh::default();
    let (nx, ny, fond) = (g.nx, g.ny, g.fond);
    if nx < 2 || ny < 2 || g.z.len() < nx * ny {
        return m;
    }
    let dessous = |m: &mut Mesh, coins: &[Coin]| {
        let c: Vec<Coin> = coins.iter().rev().map(|(p, _)| ([p[0], p[1], fond], BAS)).collect();
        eventail(m, &c, 5);
    };
    for j0 in (0..ny - 1).step_by(BLOC) {
        for i0 in (0..nx - 1).step_by(BLOC) {
            let (i1, j1) = ((i0 + BLOC).min(nx - 1), (j0 + BLOC).min(ny - 1));
            let h0 = g.h(i0, j0);
            let mut plat = true;
            let mut plein = true;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    plat &= g.h(i, j) == h0;
                    plein &= !g.vide(g.h(i, j));
                }
            }
            let (a, b) = (g.xy(i0, j0), g.xy(i1, j1));
            if plein {
                dessous(&mut m, &[(([a[0], a[1], 0.0]), HAUT), ([b[0], a[1], 0.0], HAUT), ([b[0], b[1], 0.0], HAUT), ([a[0], b[1], 0.0], HAUT)]);
            }
            if plat {
                if plein {
                    // en éventail depuis le centre, avec tous les points de son tour : aucun jour
                    // avec les voisins, et bien moins de triangles
                    let tour = (i0..i1)
                        .map(|i| (i, j0))
                        .chain((j0..j1).map(|j| (i1, j)))
                        .chain((i0 + 1..=i1).rev().map(|i| (i, j1)))
                        .chain((j0 + 1..=j1).rev().map(|j| (i0, j)));
                    let mut c: Vec<Coin> = vec![([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, h0], HAUT)];
                    c.extend(tour.map(|(i, j)| {
                        let q = g.xy(i, j);
                        ([q[0], q[1], h0], HAUT)
                    }));
                    if let Some(p) = c.get(1).copied() {
                        c.push(p);
                    }
                    eventail(&mut m, &c, 0);
                }
                continue;
            }
            for j in j0..j1 {
                for i in i0..i1 {
                    carreau(&mut m, g, i, j, !plein);
                }
            }
        }
    }
    // bords : chaque côté parcouru dans le sens trigonométrique vu de l'extérieur
    let cotes: [Vec<(usize, usize)>; 4] = [
        (0..nx).map(|i| (i, 0)).collect(),
        (0..ny).map(|j| (nx - 1, j)).collect(),
        (0..nx).rev().map(|i| (i, ny - 1)).collect(),
        (0..ny).rev().map(|j| (0, j)).collect(),
    ];
    for (k, pts) in cotes.iter().enumerate() {
        for p in pts.windows(2) {
            let (a, b) = (g.xy(p[0].0, p[0].1), g.xy(p[1].0, p[1].1));
            let (ha, hb) = (g.h(p[0].0, p[0].1), g.h(p[1].0, p[1].1));
            let mut pan = |a: [f64; 2], b: [f64; 2], za: f64, zb: f64| {
                if !(g.vide(za) && g.vide(zb)) {
                    mur(&mut m, a, b, [fond, fond], [za, zb], k as u32 + 1);
                }
            };
            match g.paroi(p[0], p[1]) {
                Some(t) => {
                    let c = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    pan(a, c, ha, ha);
                    pan(c, b, hb, hb);
                }
                None => pan(a, b, ha, hb),
            }
        }
    }
    let ([x0, y0], [x1, y1]) = (g.xy(0, 0), g.xy(nx - 1, ny - 1));
    m.edges = vec![vec![v([x0, y0, fond]), v([x1, y0, fond]), v([x1, y1, fond]), v([x0, y1, fond]), v([x0, y0, fond])]];
    m.display_only_edges = true;
    m
}

/// Surface entre quatre centres de cases voisins. Les parois qui le traversent le partagent en
/// morceaux à des hauteurs différentes, reliés par des murs verticaux.
fn carreau(m: &mut Mesh, g: &Grille, i: usize, j: usize, dessous: bool) {
    let cases = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
    let hauteur = cases.map(|c| g.h(c.0, c.1));
    let paroi: [Option<f64>; 4] = std::array::from_fn(|k| g.paroi(cases[k], cases[(k + 1) % 4]));
    let coin = |k: usize| -> Coin {
        let q = g.xy(cases[k].0, cases[k].1);
        ([q[0], q[1], hauteur[k]], g.normale(cases[k].0, cases[k].1))
    };
    let mut poser = |coins: &[Coin]| {
        if coins.iter().all(|c| g.vide(c.0[2])) {
            return;
        }
        eventail(m, coins, 0);
        if dessous {
            let c: Vec<Coin> = coins.iter().rev().map(|(p, _)| ([p[0], p[1], g.fond], [0.0, 0.0, -1.0])).collect();
            eventail(m, &c, 5);
        }
    };
    let coupes: Vec<usize> = (0..4).filter(|k| paroi[*k].is_some()).collect();
    if coupes.is_empty() {
        let mut triangle = |t: [usize; 3]| {
            let mut c = t.map(coin);
            let (lo, hi) = c.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.0[2]), hi.max(q.0[2])));
            if hi - lo > 1.5 * g.pas {
                // pente raide : la normale de la face, pour qu'elle se voie nette
                let [p, q, r] = c.map(|x| x.0);
                let (u, w) = ([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [r[0] - p[0], r[1] - p[1], r[2] - p[2]]);
                let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
                for x in &mut c {
                    x.1 = n.map(|v| v / l);
                }
            }
            poser(&c);
        };
        // la diagonale qui relie les deux hauteurs les plus proches
        if (hauteur[0] - hauteur[2]).abs() <= (hauteur[1] - hauteur[3]).abs() {
            triangle([0, 1, 2]);
            triangle([0, 2, 3]);
        } else {
            triangle([0, 1, 3]);
            triangle([1, 2, 3]);
        }
        return;
    }
    let point = |k: usize| {
        let (a, b, t) = (g.xy(cases[k].0, cases[k].1), g.xy(cases[(k + 1) % 4].0, cases[(k + 1) % 4].1), paroi[k].unwrap_or(0.5));
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    // deux parois : une seule ligne droite entre elles ; sinon elles se rejoignent au milieu
    let milieu = (coupes.len() != 2).then(|| {
        let n = coupes.len() as f64;
        let s = coupes.iter().map(|k| point(*k)).fold([0.0; 2], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
        if coupes.len() == 1 { [g.origine[0] + (i as f64 + 1.0) * g.pas, g.origine[1] + (j as f64 + 1.0) * g.pas] } else { s }
    });
    // un morceau par suite de coins entre deux parois, dans le sens trigonométrique
    let mut bords: Vec<(usize, f64, f64)> = Vec::new();
    let moyenne: Vec<f64> = coupes
        .iter()
        .enumerate()
        .map(|(n, debut)| {
            let fin = coupes[(n + 1) % coupes.len()];
            let (mut k, mut s, mut c) = ((debut + 1) % 4, 0.0, 0.0);
            loop {
                s += hauteur[k];
                c += 1.0;
                if k == fin {
                    return s / c;
                }
                k = (k + 1) % 4;
            }
        })
        .collect();
    for (n, debut) in coupes.iter().enumerate() {
        let fin = coupes[(n + 1) % coupes.len()];
        let mut c: Vec<Coin> = Vec::with_capacity(7);
        let (premier, dernier) = (coin((debut + 1) % 4), coin(fin));
        if let Some(q) = milieu {
            c.push(([q[0], q[1], moyenne[n]], [0.0, 0.0, 1.0]));
        }
        let p = point(*debut);
        c.push(([p[0], p[1], premier.0[2]], premier.1));
        let mut k = (debut + 1) % 4;
        loop {
            c.push(coin(k));
            if k == fin {
                break;
            }
            k = (k + 1) % 4;
        }
        let p = point(fin);
        c.push(([p[0], p[1], dernier.0[2]], dernier.1));
        poser(&c);
        // hauteurs de part et d'autre de la paroi `debut`
        bords.push((*debut, hauteur[*debut], premier.0[2]));
    }
    let mut murer = |a: [f64; 2], b: [f64; 2], za: [f64; 2], zb: [f64; 2]| {
        // za, zb : hauteurs à gauche et à droite de a vers b ; le mur regarde le côté bas
        if za[0] + zb[0] > za[1] + zb[1] {
            mur(m, a, b, [za[1], zb[1]], [za[0], zb[0]], 6);
        } else {
            mur(m, b, a, [zb[0], za[0]], [zb[1], za[1]], 6);
        }
    };
    match (milieu, bords.as_slice()) {
        (None, [(k, avant, apres), (l, avant2, apres2)]) => {
            // de la première à la seconde : le morceau qui les suit est à droite
            murer(point(*k), point(*l), [*avant, *apres], [*apres2, *avant2]);
        }
        (Some(q), _) => {
            for (n, (k, avant, apres)) in bords.iter().enumerate() {
                let precedent = moyenne[(n + moyenne.len() - 1) % moyenne.len()];
                murer(point(*k), q, [*avant, *apres], [precedent, moyenne[n]]);
            }
        }
        _ => {}
    }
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
        // au zoom près : la scène suit la souris
        cam.pan(orbit.pan[0], orbit.pan[1], 1.0);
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

    /// Volume enfermé par le maillage : juste seulement s'il est fermé et bien tourné partout.
    fn volume(m: &Mesh) -> f64 {
        let p = |i: u32| m.positions[i as usize];
        m.triangles.iter().map(|t| (p(t[0]), p(t[1]), p(t[2]))).map(|(a, b, c)| a.x * (b.y * c.z - b.z * c.y) + a.y * (b.z * c.x - b.x * c.z) + a.z * (b.x * c.y - b.y * c.x)).sum::<f64>() / 6.0
    }

    #[test]
    fn table_parts_are_closed_solids() {
        // un U, donné dans un sens puis dans l'autre : 100 - 24 = 76 mm² sur 30 mm
        let mut u = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [8.0, 10.0], [8.0, 6.0], [2.0, 6.0], [2.0, 10.0], [0.0, 10.0]];
        assert!((volume(&profile_mesh(&u, 30.0)) - 76.0 * 30.0).abs() < 1e-6);
        u.reverse();
        assert!((volume(&profile_mesh(&u, 30.0)) - 76.0 * 30.0).abs() < 1e-6);

        let trou = |x: f64| Trou { centre: [x, 20.0], tete: 13.5, corps: 6.6, lamage: None };
        assert!((volume(&plaque_mesh([60.0, 40.0, 8.0], &[])) - 19200.0).abs() < 1e-6);
        // le deuxième touche le bord : il est laissé de côté
        let v = volume(&plaque_mesh([60.0, 40.0, 8.0], &[trou(30.0), trou(3.0)]));
        let (r0, r1, c) = (6.75_f64, 3.3_f64, 3.45_f64);
        // cercles en 32 côtés
        let pi = 16.0 * (std::f64::consts::PI / 16.0).sin();
        let perce = pi * (c / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1) + (8.0 - c) * r1 * r1);
        assert!((v - (19200.0 - perce)).abs() < 1e-6, "{v}");
        // lamage de 12 sur 5, perçage de 6
        let v = volume(&plaque_mesh([60.0, 40.0, 12.0], &[Trou { centre: [30.0, 20.0], tete: 12.0, corps: 6.0, lamage: Some(5.0) }]));
        assert!((v - (28800.0 - pi * (36.0 * 5.0 + 9.0 * 7.0))).abs() < 1e-6, "{v}");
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
        let m = surface_mesh(&Grille { origine: [0.0, 0.0], pas: 0.5, nx, ny, z: &z, flancs: &[], fond: -3.0 });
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
