//! Pièce en triangles (fichier STL, ASCII ou binaire, t283) : lecture, mise à l'échelle, coupe
//! à une hauteur Z pour en tirer des contours usinables, et relevé des hauteurs vues du dessus.
//!
//! Un STL ne dit pas son unité : il se lit en millimètres, et [`Maillage::unite_probable`] signale
//! une taille qui ressemble à des pouces, des centimètres ou des mètres.

use std::collections::HashMap;

use makercraft_langue::{t, tf};
use makercraft_c2d::Contour;
use makercraft_geom::{Vec2, Vec3};

/// Sommet d'un triangle.
pub type Point = Vec3;

/// Au-delà, le fichier est refusé (mémoire).
const MAX_TRIANGLES: usize = 5_000_000;
/// Deux sommets plus proches que cela n'en font qu'un (mm).
const COLLE: f64 = 1e-4;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Maillage {
    pub triangles: Vec<[Vec3; 3]>,
}

impl Maillage {
    /// Lit un STL. Un binaire peut commencer par « solid » lui aussi : sa taille le trahit.
    pub fn lire_stl(b: &[u8]) -> Result<Self, String> {
        let n = b.get(80..84).and_then(|x| x.try_into().ok()).map(u32::from_le_bytes).map_or(0, |n| n as usize);
        let binaire = n > 0 && b.len() >= 84 + n.saturating_mul(50) && (b.len() == 84 + n * 50 || !b.starts_with(b"solid"));
        let m = if binaire { Self::binaire(b, n)? } else { Self::ascii(b)? };
        if m.triangles.is_empty() {
            return Err(t!("aucun triangle dans ce fichier STL").into());
        }
        Ok(m)
    }

    fn binaire(b: &[u8], n: usize) -> Result<Self, String> {
        if n > MAX_TRIANGLES {
            return Err(tf!("{n} triangles : le fichier est trop lourd, à simplifier avant"));
        }
        let f = |o: usize| b.get(o..o + 4).and_then(|x| x.try_into().ok()).map_or(f64::NAN, |x| f64::from(f32::from_le_bytes(x)));
        let mut triangles = Vec::with_capacity(n);
        for i in 0..n {
            let o = 84 + i * 50 + 12;
            let p = |k: usize| Vec3::new(f(o + k * 12), f(o + k * 12 + 4), f(o + k * 12 + 8));
            triangles.push([p(0), p(1), p(2)]);
        }
        Self { triangles }.sain()
    }

    fn ascii(b: &[u8]) -> Result<Self, String> {
        let t = std::str::from_utf8(b).map_err(|_| t!("fichier STL illisible").to_owned())?;
        let mut pts: Vec<Vec3> = Vec::new();
        let mut triangles = Vec::new();
        for l in t.lines().map(str::trim) {
            let mut mots = l.split_whitespace();
            match mots.next() {
                Some("vertex") => {
                    let v: Vec<f64> = mots.filter_map(|m| m.parse().ok()).collect();
                    let [x, y, z] = v[..] else { return Err(tf!("sommet illisible : {l}")) };
                    pts.push(Vec3::new(x, y, z));
                }
                Some("endfacet") => {
                    if let [a, b, c] = pts[..] {
                        triangles.push([a, b, c]);
                    }
                    pts.clear();
                    if triangles.len() > MAX_TRIANGLES {
                        return Err(t!("trop de triangles : le fichier est à simplifier avant").into());
                    }
                }
                _ => {}
            }
        }
        Self { triangles }.sain()
    }

    fn sain(self) -> Result<Self, String> {
        if self.triangles.iter().flatten().all(|p| p.is_finite()) { Ok(self) } else { Err(t!("coordonnées illisibles dans ce STL").into()) }
    }

    /// STL binaire (la pièce rangée dans le projet, déjà en millimètres).
    pub fn ecrire_stl(&self) -> Vec<u8> {
        let mut o = vec![0u8; 80];
        o[..14].copy_from_slice(b"MakerCraft STL");
        o.extend((self.triangles.len() as u32).to_le_bytes());
        for t in &self.triangles {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            let l = n.length().max(1e-30);
            for v in [Vec3::new(n.x / l, n.y / l, n.z / l), t[0], t[1], t[2]] {
                for c in [v.x, v.y, v.z] {
                    o.extend((c as f32).to_le_bytes());
                }
            }
            o.extend([0, 0]);
        }
        o
    }

    /// Coins de la boîte englobante.
    pub fn boite(&self) -> (Vec3, Vec3) {
        let mut a = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut b = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in self.triangles.iter().flatten() {
            a = Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z));
            b = Vec3::new(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z));
        }
        (a, b)
    }

    pub fn taille(&self) -> [f64; 3] {
        let (a, b) = self.boite();
        [b.x - a.x, b.y - a.y, b.z - a.z]
    }

    /// Facteur à proposer quand la taille n'est pas celle d'une pièce en millimètres.
    pub fn unite_probable(&self) -> Option<(&'static str, f64)> {
        let g = self.taille().into_iter().fold(0.0, f64::max);
        if g < 0.5 {
            Some((t!("mètres"), 1000.0))
        } else if g < 12.0 {
            Some(("pouces", 25.4))
        } else {
            None
        }
    }

    /// À l'échelle `k`, posée comme une pièce STEP : centrée en X et Y, dessus à Z0. `rotation` :
    /// 0 telle quelle, 1 couchée sur X (Z devient Y), 2 couchée sur Y, 3 retournée.
    pub fn poser(&self, k: f64, rotation: u8) -> Self {
        let tourne = |p: Vec3| match rotation {
            1 => Vec3::new(p.x, -p.z, p.y),
            2 => Vec3::new(p.z, p.y, -p.x),
            3 => Vec3::new(p.x, -p.y, -p.z),
            _ => p,
        };
        let mut m = Self { triangles: self.triangles.iter().map(|t| t.map(|p| tourne(p * k))).collect() };
        let (a, b) = m.boite();
        let d = Vec3::new(-(a.x + b.x) / 2.0, -(a.y + b.y) / 2.0, -b.z);
        for p in m.triangles.iter_mut().flatten() {
            *p = *p + d;
        }
        m
    }

    /// Contours de la pièce coupée à la hauteur `z`. Un maillage étanche donne des contours
    /// fermés ; un trou dans le maillage laisse un contour ouvert.
    pub fn coupe(&self, z: f64) -> Vec<Contour> {
        // un sommet pile à la hauteur compte comme au-dessus : la chaîne ne se casse pas
        let haut = |p: &Vec3| p.z >= z;
        let mut segs: Vec<(Vec2, Vec2)> = Vec::new();
        for t in &self.triangles {
            let mut e: [Option<Vec2>; 2] = [None, None];
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                if haut(&a) != haut(&b) {
                    // toujours calculé du bas vers le haut : deux triangles voisins trouvent
                    // exactement le même point
                    let (a, b) = if haut(&a) { (b, a) } else { (a, b) };
                    let k = (z - a.z) / (b.z - a.z);
                    let p = Vec2::new(a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k);
                    let place = usize::from(e[0].is_some());
                    e[place] = Some(p);
                }
            }
            if let [Some(a), Some(b)] = e
                && (a - b).length() > COLLE
            {
                segs.push((a, b));
            }
        }
        chainer(&segs)
    }

    /// Hauteurs vues du dessus : `nx` x `ny` cases de `pas` mm depuis `origine`, `fond` là où il
    /// n'y a pas de pièce.
    pub fn hauteurs(&self, origine: Vec2, pas: f64, nx: usize, ny: usize, fond: f64) -> Vec<f32> {
        let mut h = vec![fond as f32; nx * ny];
        let case = |v: f64, o: f64, n: usize| (((v - o) / pas - 0.5).max(0.0) as usize).min(n);
        for t in &self.triangles {
            let [a, b, c] = *t;
            let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
            if d.abs() < 1e-12 {
                continue; // paroi verticale : ses arêtes appartiennent aux faces voisines
            }
            let (x0, x1) = (a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x));
            let (y0, y1) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
            for j in case(y0, origine.y, ny)..(case(y1, origine.y, ny) + 2).min(ny) {
                for i in case(x0, origine.x, nx)..(case(x1, origine.x, nx) + 2).min(nx) {
                    let (x, y) = (origine.x + (i as f64 + 0.5) * pas, origine.y + (j as f64 + 0.5) * pas);
                    let u = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
                    let v = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
                    let w = 1.0 - u - v;
                    if u >= -1e-9 && v >= -1e-9 && w >= -1e-9 {
                        let z = (u * a.z + v * b.z + w * c.z) as f32;
                        if let Some(q) = h.get_mut(j * nx + i)
                            && z > *q
                        {
                            *q = z;
                        }
                    }
                }
            }
        }
        h
    }
}

/// Segments mis bout à bout.
pub(crate) fn chainer(segs: &[(Vec2, Vec2)]) -> Vec<Contour> {
    let cle = |p: Vec2| ((p.x / COLLE).round() as i64, (p.y / COLLE).round() as i64);
    let mut au: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, (a, b)) in segs.iter().enumerate() {
        au.entry(cle(*a)).or_default().push(i);
        au.entry(cle(*b)).or_default().push(i);
    }
    let mut pris = vec![false; segs.len()];
    // l'arrondi d'une même coordonnée peut tomber sur la case d'à côté : on regarde autour
    let suivant = |p: Vec2, pris: &[bool]| {
        let (x, y) = cle(p);
        (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy))).filter_map(|k| au.get(&k)).flatten().copied().find(|i| !pris[*i])
    };
    let mut out = Vec::new();
    for i in 0..segs.len() {
        if pris[i] {
            continue;
        }
        pris[i] = true;
        let mut pts = std::collections::VecDeque::from([segs[i].0, segs[i].1]);
        for bout in [true, false] {
            while let Some(p) = if bout { pts.back() } else { pts.front() }.copied()
                && let Some(k) = suivant(p, &pris)
            {
                pris[k] = true;
                let (a, b) = segs[k];
                let q = if (a - p).length() <= (b - p).length() { b } else { a };
                if bout { pts.push_back(q) } else { pts.push_front(q) }
            }
        }
        let mut points: Vec<Vec2> = pts.into();
        let closed = points.len() > 3 && points.first().zip(points.last()).is_some_and(|(a, b)| (*a - *b).length() < 4.0 * COLLE);
        if closed {
            points.pop();
        }
        aligner(&mut points, closed);
        out.push(Contour { points, closed });
    }
    out
}

/// Retire les points alignés : une face plane coupée en triangles en laisse un par triangle.
fn aligner(p: &mut Vec<Vec2>, ferme: bool) {
    let n = p.len();
    if n < 3 {
        return;
    }
    let garde: Vec<bool> = (0..n)
        .map(|i| {
            if !ferme && (i == 0 || i == n - 1) {
                return true;
            }
            let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let l = (c - a).length();
            l < 1e-9 || ((b - a).cross(c - a) / l).abs() > 1e-5
        })
        .collect();
    if garde.iter().filter(|g| **g).count() >= if ferme { 3 } else { 2 } {
        let mut i = 0;
        p.retain(|_| {
            i += 1;
            garde[i - 1]
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pavé de `a` à `b`, douze triangles.
    pub(crate) fn pave(a: Vec3, b: Vec3) -> Maillage {
        let p = |i: usize| Vec3::new(if i & 1 == 0 { a.x } else { b.x }, if i & 2 == 0 { a.y } else { b.y }, if i & 4 == 0 { a.z } else { b.z });
        let faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        Maillage { triangles: faces.iter().flat_map(|f| [[p(f[0]), p(f[1]), p(f[2])], [p(f[0]), p(f[2]), p(f[3])]]).collect() }
    }

    #[test]
    fn stl_binaire_et_ascii_se_relisent() {
        let m = pave(Vec3::ZERO, Vec3::new(30.0, 20.0, 5.0));
        let b = m.ecrire_stl();
        assert_eq!(b.len(), 84 + 12 * 50);
        assert_eq!(Maillage::lire_stl(&b), Ok(m.clone()));
        // un binaire dont l'en-tête commence par « solid »
        let mut faux = b.clone();
        faux[..5].copy_from_slice(b"solid");
        assert_eq!(Maillage::lire_stl(&faux), Ok(m.clone()));
        let mut t = String::from("solid pave\n");
        for f in &m.triangles {
            t.push_str("facet normal 0 0 0\nouter loop\n");
            f.iter().for_each(|p| t.push_str(&format!("vertex {} {} {}\n", p.x, p.y, p.z)));
            t.push_str("endloop\nendfacet\n");
        }
        assert_eq!(Maillage::lire_stl(t.as_bytes()), Ok(m));
        assert!(Maillage::lire_stl(b"solid vide\nendsolid").is_err());
        assert!(Maillage::lire_stl(&[0, 255, 3]).is_err());
    }

    #[test]
    fn la_coupe_donne_un_contour_ferme_et_simple() {
        let m = pave(Vec3::ZERO, Vec3::new(30.0, 20.0, 5.0));
        let c = m.coupe(2.0);
        assert_eq!(c.len(), 1);
        assert!(c[0].closed && c[0].points.len() == 4, "{c:?}");
        assert!(m.coupe(9.0).is_empty());
        // tube : l'ouverture donne un second contour
        let mut tube = m;
        tube.triangles.extend(pave(Vec3::new(10.0, 5.0, 0.0), Vec3::new(20.0, 15.0, 5.0)).triangles);
        assert_eq!(tube.coupe(0.5).iter().filter(|c| c.closed).count(), 2);
    }

    #[test]
    fn posee_centree_dessus_a_zero() {
        let m = pave(Vec3::ZERO, Vec3::new(3.0, 2.0, 0.5));
        assert_eq!(m.unite_probable(), Some(("pouces", 25.4)));
        let p = m.poser(10.0, 0);
        let (a, b) = p.boite();
        assert_eq!((a.x, a.y, a.z, b.z), (-15.0, -10.0, -5.0, 0.0));
        assert_eq!(p.unite_probable(), None);
        // couchée : la hauteur devient la profondeur
        assert_eq!(m.poser(10.0, 1).taille(), [30.0, 5.0, 20.0]);
        assert_eq!(m.poser(10.0, 2).taille(), [5.0, 20.0, 30.0]);
    }

    #[test]
    fn hauteurs_vues_du_dessus() {
        let mut m = pave(Vec3::new(0.0, 0.0, -10.0), Vec3::new(20.0, 10.0, -4.0));
        m.triangles.extend(pave(Vec3::new(5.0, 0.0, -10.0), Vec3::new(10.0, 10.0, 0.0)).triangles);
        let h = m.hauteurs(Vec2::new(-2.0, 0.0), 1.0, 24, 10, -10.0);
        let z = |x: usize, y: usize| h[y * 24 + x];
        assert_eq!((z(0, 5), z(3, 5), z(8, 5), z(21, 5), z(23, 5)), (-10.0, -4.0, 0.0, -4.0, -10.0));
    }
}
