//! Fabrication d'un relief (t200, t118) : une carte de hauteurs à partir de formes dessinées,
//! d'une image, des couleurs d'une image ou d'une pièce en triangles. Le résultat s'usine avec le
//! module `carte` et s'exporte en STL.

use makercraft_c2d::Contour;
use makercraft_geom::{Vec2, Vec3};

use crate::maillage::Maillage;

/// Cases régulières : coin, côté d'une case, nombre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grille {
    pub origine: Vec2,
    pub pas: f64,
    pub nx: usize,
    pub ny: usize,
}

impl Grille {
    /// Grille sur un rectangle, `cases` au plus dans sa longueur, sans descendre sous 0,1 mm.
    pub fn sur(min: Vec2, max: Vec2, cases: usize) -> Self {
        let t = max - min;
        let pas = (t.x.max(t.y) / cases.max(8) as f64).max(0.1);
        let n = |v: f64| ((v / pas).round() as usize).max(1);
        Self { origine: min, pas, nx: n(t.x), ny: n(t.y) }
    }

    pub fn centre(&self, i: usize, j: usize) -> Vec2 {
        Vec2::new(self.origine.x + (i as f64 + 0.5) * self.pas, self.origine.y + (j as f64 + 0.5) * self.pas)
    }

    fn cases(&self) -> usize {
        self.nx * self.ny
    }
}

/// Profil d'une forme, du bord vers le milieu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Genre {
    /// Dessus plat, bords droits.
    Plat,
    /// Bombée du bord au milieu.
    #[default]
    Dome,
    /// Bord arrondi sur une largeur, puis plat.
    Arrondi,
    /// Bord en pente sur une largeur, puis plat.
    Biseau,
}

/// Hauteurs au-dessus du fond (mm), `NAN` hors de la forme.
pub type Hauteurs = Vec<f32>;

/// Cases dont le centre est dans un nombre impair de contours fermés.
fn dedans(g: &Grille, contours: &[Contour]) -> Vec<bool> {
    let mut v = vec![false; g.cases()];
    for j in 0..g.ny {
        let y = g.centre(0, j).y;
        let mut x: Vec<f64> = Vec::new();
        for c in contours.iter().filter(|c| c.closed) {
            let mut a = c.points.last().copied().unwrap_or_default();
            for b in &c.points {
                if (a.y > y) != (b.y > y) {
                    x.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
                }
                a = *b;
            }
        }
        x.sort_by(f64::total_cmp);
        for p in x.as_chunks::<2>().0 {
            let i = |x: f64| (((x - g.origine.x) / g.pas - 0.5).ceil().max(0.0) as usize).min(g.nx);
            v[j * g.nx + i(p[0])..j * g.nx + i(p[1]).max(i(p[0]))].fill(true);
        }
    }
    v
}

/// Distance de chaque case à la case `vrai` la plus proche, en cases (distance exacte, une
/// dimension après l'autre).
fn distances(g: &Grille, vrai: impl Fn(usize) -> bool) -> Vec<f32> {
    const LOIN: f32 = 1e12;
    let mut d: Vec<f32> = (0..g.cases()).map(|k| if vrai(k) { 0.0 } else { LOIN }).collect();
    let mut passe = |n: usize, m: usize, at: &dyn Fn(usize, usize) -> usize| {
        let (mut sommets, mut bornes, mut f) = (vec![0usize; n], vec![0.0f32; n + 1], vec![0.0f32; n]);
        for l in 0..m {
            for (i, x) in f.iter_mut().enumerate() {
                *x = d[at(i, l)];
            }
            // enveloppe basse des paraboles centrées sur chaque case
            let mut k = 0;
            (sommets[0], bornes[0], bornes[1]) = (0, f32::NEG_INFINITY, f32::INFINITY);
            for q in 1..n {
                let croise = |p: usize| ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
                let mut s = croise(sommets[k]);
                while s <= bornes[k] {
                    k -= 1;
                    s = croise(sommets[k]);
                }
                k += 1;
                (sommets[k], bornes[k], bornes[k + 1]) = (q, s, f32::INFINITY);
            }
            k = 0;
            for q in 0..n {
                while bornes[k + 1] < q as f32 {
                    k += 1;
                }
                let p = sommets[k];
                d[at(q, l)] = (q as f32 - p as f32).powi(2) + f[p];
            }
        }
    };
    passe(g.nx, g.ny, &|i, l| l * g.nx + i);
    passe(g.ny, g.nx, &|j, l| j * g.nx + l);
    d.into_iter().map(f32::sqrt).collect()
}

/// Formes dessinées : hauteur `h`, bord travaillé sur `largeur` mm.
pub fn formes(g: &Grille, contours: &[Contour], genre: Genre, h: f64, largeur: f64) -> Hauteurs {
    let plein = dedans(g, contours);
    let bord = distances(g, |k| !plein[k]);
    // un dôme monte jusqu'au milieu de sa propre forme : chaque île a son sommet
    let sommet = if genre == Genre::Dome { iles(g, &plein, &bord) } else { Vec::new() };
    (0..g.cases())
        .map(|k| {
            if !plein[k] {
                return f32::NAN;
            }
            let d = (f64::from(bord[k]) - 0.5) * g.pas;
            let l = if genre == Genre::Dome { (f64::from(sommet[k]) - 0.5) * g.pas } else { largeur };
            let t = if l < 1e-6 { 1.0 } else { (d / l).clamp(0.0, 1.0) };
            let part = match genre {
                Genre::Plat => 1.0,
                Genre::Dome | Genre::Arrondi => (1.0 - (1.0 - t) * (1.0 - t)).max(0.0).sqrt(),
                Genre::Biseau => t,
            };
            (h * part) as f32
        })
        .collect()
}

/// Pour chaque case pleine, la plus grande distance au bord dans son île.
fn iles(g: &Grille, plein: &[bool], bord: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0f32; g.cases()];
    let mut vu = vec![false; g.cases()];
    for depart in 0..g.cases() {
        if vu[depart] || !plein[depart] {
            continue;
        }
        vu[depart] = true;
        let mut ile = vec![depart];
        let mut lu = 0;
        while lu < ile.len() {
            let k = ile[lu];
            lu += 1;
            let (i, j) = (k % g.nx, k / g.nx);
            let voisins = [(i > 0).then(|| k - 1), (i + 1 < g.nx).then_some(k + 1), (j > 0).then(|| k - g.nx), (j + 1 < g.ny).then_some(k + g.nx)];
            for v in voisins.into_iter().flatten() {
                if plein[v] && !vu[v] {
                    vu[v] = true;
                    ile.push(v);
                }
            }
        }
        let haut = ile.iter().map(|k| bord[*k]).fold(0.0, f32::max);
        ile.iter().for_each(|k| out[*k] = haut);
    }
    out
}

/// Image en couleurs, ligne du haut d'abord.
#[derive(Debug, Clone, Default)]
pub struct Image {
    pub l: usize,
    pub h: usize,
    pub rgb: Vec<[u8; 3]>,
}

impl Image {
    fn valide(&self) -> bool {
        self.l > 0 && self.h > 0 && self.rgb.len() == self.l * self.h
    }

    fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        self.rgb.get(y.min(self.h - 1) * self.l + x.min(self.l - 1)).copied().unwrap_or_default()
    }

    /// Clarté de 0 à 1, entre quatre pixels.
    fn clarte(&self, x: f64, y: f64) -> f64 {
        let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f64, y - j as f64);
        let g = |i, j| {
            let [r, g, b] = self.pixel(i, j).map(f64::from);
            (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
        };
        (g(i, j) * (1.0 - u) + g(i + 1, j) * u) * (1.0 - v) + (g(i, j + 1) * (1.0 - u) + g(i + 1, j + 1) * u) * v
    }

    /// Couleurs principales, de la plus présente à la moins présente, et le rang de chaque pixel.
    pub fn couleurs(&self, n: usize) -> (Vec<[u8; 3]>, Vec<u8>) {
        if !self.valide() {
            return (Vec::new(), Vec::new());
        }
        let ecart = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>();
        // un échantillon suffit pour trouver les couleurs
        let saut = (self.rgb.len() / 20_000).max(1);
        let v: Vec<[f64; 3]> = self.rgb.iter().step_by(saut).map(|c| c.map(f64::from)).collect();
        let moyenne = |v: &[[f64; 3]]| [0, 1, 2].map(|k| v.iter().map(|c| c[k]).sum::<f64>() / v.len().max(1) as f64);
        // départ sans hasard : à chaque fois la couleur la plus mal rendue
        let proche = |c: [f64; 3], m: &[[f64; 3]]| m.iter().map(|x| ecart(c, *x)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
        let centre = moyenne(&v);
        let mut m: Vec<[f64; 3]> = v.iter().copied().min_by(|a, b| ecart(*a, centre).total_cmp(&ecart(*b, centre))).into_iter().collect();
        while m.len() < n.clamp(1, 12) {
            let Some((c, e)) = v.iter().map(|c| (*c, proche(*c, &m).1)).max_by(|a, b| a.1.total_cmp(&b.1)) else { break };
            if e < 25.0 {
                break;
            }
            m.push(c);
        }
        for _ in 0..12 {
            let mut part: Vec<Vec<[f64; 3]>> = vec![Vec::new(); m.len()];
            v.iter().for_each(|c| part[proche(*c, &m).0].push(*c));
            for (c, p) in m.iter_mut().zip(&part) {
                if !p.is_empty() {
                    *c = moyenne(p);
                }
            }
        }
        let rang: Vec<usize> = self.rgb.iter().map(|c| proche(c.map(f64::from), &m).0).collect();
        let mut compte = vec![0usize; m.len()];
        rang.iter().for_each(|r| compte[*r] += 1);
        let mut ordre: Vec<usize> = (0..m.len()).filter(|k| compte[*k] > 0).collect();
        ordre.sort_by_key(|k| std::cmp::Reverse(compte[*k]));
        let place: Vec<u8> = (0..m.len()).map(|k| ordre.iter().position(|o| *o == k).unwrap_or(0) as u8).collect();
        (ordre.iter().map(|k| m[*k].map(|x| x.round() as u8)).collect(), rang.into_iter().map(|r| place[r]).collect())
    }
}

/// Image posée sur le rectangle `min`, `max` : le clair en haut, ou le sombre si `inverse`.
pub fn image(g: &Grille, img: &Image, min: Vec2, max: Vec2, h: f64, inverse: bool) -> Hauteurs {
    poser(g, img, min, max, |x, y| {
        let c = img.clarte(x, y);
        h * if inverse { 1.0 - c } else { c }
    })
}

/// Une hauteur par couleur : `rangs` vient de [`Image::couleurs`].
pub fn paliers(g: &Grille, img: &Image, min: Vec2, max: Vec2, rangs: &[u8], hauteurs: &[f64]) -> Hauteurs {
    poser(g, img, min, max, |x, y| {
        let k = (y as usize).min(img.h - 1) * img.l + (x as usize).min(img.l - 1);
        rangs.get(k).and_then(|r| hauteurs.get(usize::from(*r))).copied().unwrap_or(0.0)
    })
}

fn poser(g: &Grille, img: &Image, min: Vec2, max: Vec2, f: impl Fn(f64, f64) -> f64) -> Hauteurs {
    let t = max - min;
    (0..g.cases())
        .map(|k| {
            let p = g.centre(k % g.nx, k / g.nx);
            let (u, v) = ((p.x - min.x) / t.x, (max.y - p.y) / t.y);
            if !img.valide() || !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                return f32::NAN;
            }
            f(u * img.l as f64, v * img.h as f64) as f32
        })
        .collect()
}

/// Pièce vue du dessus, déjà en place (dessus à Z0) : hauteurs au-dessus de `-profondeur`.
pub fn piece(g: &Grille, m: &Maillage, profondeur: f64) -> Hauteurs {
    const RIEN: f64 = -1e6;
    m.hauteurs(g.origine, g.pas, g.nx, g.ny, RIEN)
        .into_iter()
        .map(|z| if f64::from(z) <= RIEN + 1.0 { f32::NAN } else { (f64::from(z) + profondeur).max(0.0) as f32 })
        .collect()
}

/// Arrondit les marches sur `rayon` mm ; ce qui est hors de la forme n'y participe pas.
pub fn lisser(g: &Grille, h: &mut Hauteurs, rayon: f64) {
    let r = (rayon / g.pas / 2.0).round() as usize;
    if r == 0 || h.len() != g.cases() {
        return;
    }
    // trois moyennes glissantes par direction : très proche d'une gaussienne
    let mut tampon = vec![0.0f32; g.nx.max(g.ny)];
    let mut passe = |n: usize, m: usize, at: &dyn Fn(usize, usize) -> usize| {
        for l in 0..m {
            for _ in 0..3 {
                let (mut somme, mut compte) = (0.0f64, 0usize);
                let ajoute = |i: usize, s: f64, somme: &mut f64, compte: &mut usize| {
                    let v = h[at(i, l)];
                    if !v.is_nan() {
                        *somme += s * f64::from(v);
                        *compte = if s > 0.0 { *compte + 1 } else { *compte - 1 };
                    }
                };
                (0..r.min(n)).for_each(|i| ajoute(i, 1.0, &mut somme, &mut compte));
                for (i, t) in tampon.iter_mut().take(n).enumerate() {
                    if i + r < n {
                        ajoute(i + r, 1.0, &mut somme, &mut compte);
                    }
                    if i > r {
                        ajoute(i - r - 1, -1.0, &mut somme, &mut compte);
                    }
                    *t = if compte == 0 { f32::NAN } else { (somme / compte as f64) as f32 };
                }
                for (i, t) in tampon.iter().take(n).enumerate() {
                    let v = &mut h[at(i, l)];
                    if !v.is_nan() {
                        *v = *t;
                    }
                }
            }
        }
    };
    passe(g.nx, g.ny, &|i, l| l * g.nx + i);
    passe(g.ny, g.nx, &|j, l| j * g.nx + l);
}

/// Ce que devient la matière autour de la forme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Autour {
    /// Laissée à sa hauteur.
    Garder,
    /// Creusée jusqu'au fond sur cette largeur (mm).
    Bande(f64),
    Tout,
}

/// Relief neuf, creusé de `profondeur` dans le brut : 0 au dessus, négatif en dessous.
pub fn creuser(g: &Grille, h: &Hauteurs, profondeur: f64, autour: Autour) -> Vec<f32> {
    let loin = if let Autour::Bande(_) = autour { distances(g, |k| !h[k].is_nan()) } else { Vec::new() };
    h.iter()
        .enumerate()
        .map(|(k, v)| {
            let garde = match autour {
                Autour::Garder => true,
                Autour::Bande(l) => f64::from(loin[k]) * g.pas > l,
                Autour::Tout => false,
            };
            if v.is_nan() { if garde { 0.0 } else { -profondeur as f32 } } else { (f64::from(*v) - profondeur).clamp(-profondeur, 0.0) as f32 }
        })
        .collect()
}

/// Façon d'ajouter une forme à un relief déjà là.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Melange {
    /// Le plus haut des deux.
    Fondre,
    /// Posée dessus.
    Ajouter,
    /// Enlevée.
    Creuser,
}

/// Ajoute `h` au relief `z` (même grille), sans dépasser du brut ni descendre sous `profondeur`.
pub fn meler(z: &[f32], h: &Hauteurs, m: Melange, profondeur: f64) -> Vec<f32> {
    z.iter()
        .zip(h)
        .map(|(z, h)| {
            if h.is_nan() {
                return *z;
            }
            let p = profondeur as f32;
            match m {
                Melange::Fondre => z.max(h - p),
                Melange::Ajouter => z + h,
                Melange::Creuser => z - h,
            }
            .clamp(-p, 0.0)
        })
        .collect()
}

/// Volume fermé du relief, posé sur une semelle à `fond` (mm, négatif), pour un STL.
pub fn volume(g: &Grille, z: &[f32], fond: f64) -> Maillage {
    let mut m = Maillage::default();
    if z.len() != g.cases() || g.nx < 2 || g.ny < 2 {
        return m;
    }
    let bas = z.iter().copied().fold(0.0f32, f32::min);
    let fond = fond.min(f64::from(bas) - 0.5);
    let haut = |i: usize, j: usize| {
        let p = g.centre(i, j);
        Vec3::new(p.x, p.y, f64::from(z[j * g.nx + i]))
    };
    let pied = |i: usize, j: usize| {
        let p = g.centre(i, j);
        Vec3::new(p.x, p.y, fond)
    };
    let mut quatre = |a, b, c, d| m.triangles.extend([[a, b, c], [a, c, d]]);
    let (x, y) = (g.nx - 1, g.ny - 1);
    for j in 0..y {
        for i in 0..x {
            quatre(haut(i, j), haut(i + 1, j), haut(i + 1, j + 1), haut(i, j + 1));
            quatre(pied(i, j), pied(i, j + 1), pied(i + 1, j + 1), pied(i + 1, j));
        }
    }
    for i in 0..x {
        quatre(pied(i, 0), pied(i + 1, 0), haut(i + 1, 0), haut(i, 0));
        quatre(pied(i + 1, y), pied(i, y), haut(i, y), haut(i + 1, y));
    }
    for j in 0..y {
        quatre(pied(0, j + 1), pied(0, j), haut(0, j), haut(0, j + 1));
        quatre(pied(x, j), pied(x, j + 1), haut(x, j + 1), haut(x, j));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cercle(c: Vec2, r: f64) -> Contour {
        let points =
            (0..180).map(|i| f64::from(i) * std::f64::consts::TAU / 180.0).map(|a| Vec2::new(c.x + r * a.cos(), c.y + r * a.sin())).collect();
        Contour { points, closed: true }
    }

    fn en(g: &Grille, h: &[f32], x: f64, y: f64) -> f64 {
        let i = ((x - g.origine.x) / g.pas) as usize;
        let j = ((y - g.origine.y) / g.pas) as usize;
        f64::from(h[j * g.nx + i])
    }

    #[test]
    fn shapes_have_the_right_section() {
        let g = Grille::sur(Vec2::ZERO, Vec2::new(60.0, 40.0), 300);
        assert_eq!((g.nx, g.ny), (300, 200));
        let deux = [cercle(Vec2::new(20.0, 20.0), 10.0), cercle(Vec2::new(45.0, 20.0), 5.0)];
        let h = formes(&g, &deux, Genre::Dome, 4.0, 0.0);
        // chaque dôme monte à sa hauteur, le petit comme le grand
        for (x, v) in [(20.0, 4.0), (45.0, 4.0), (15.0, 4.0 * 0.75f64.sqrt()), (12.0, 4.0 * 0.36f64.sqrt())] {
            assert!((en(&g, &h, x, 20.0) - v).abs() < 0.12, "{x} : {}", en(&g, &h, x, 20.0));
        }
        assert!(en(&g, &h, 33.0, 20.0).is_nan());
        let b = formes(&g, &deux, Genre::Biseau, 4.0, 2.0);
        assert!((en(&g, &b, 11.0, 20.0) - 2.0).abs() < 0.3 && (en(&g, &b, 13.0, 20.0) - 4.0).abs() < 1e-6);
        // un anneau : le trou n'est pas dans la forme
        let anneau = [cercle(Vec2::new(20.0, 20.0), 10.0), cercle(Vec2::new(20.0, 20.0), 5.0)];
        let a = formes(&g, &anneau, Genre::Plat, 1.0, 0.0);
        assert!(en(&g, &a, 20.0, 20.0).is_nan() && (en(&g, &a, 27.0, 20.0) - 1.0).abs() < 1e-6);
        let z = creuser(&g, &a, 3.0, Autour::Bande(2.0));
        for (x, v) in [(27.0, -2.0), (24.0, -3.0), (20.0, 0.0), (31.0, -3.0), (34.0, 0.0)] {
            assert!((en(&g, &z, x, 20.0) - v).abs() < 1e-6, "{x} : {}", en(&g, &z, x, 20.0));
        }
        let plus = meler(&z, &formes(&g, &[cercle(Vec2::new(20.0, 20.0), 4.0)], Genre::Plat, 1.0, 0.0), Melange::Creuser, 3.0);
        assert!((en(&g, &plus, 20.0, 20.0) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_picture_becomes_heights_and_steps() {
        // moitié gauche rouge, droite blanche, bande noire en bas
        let rgb = (0..20 * 10)
            .map(|k| {
                if k / 20 == 9 {
                    [0, 0, 0]
                } else if k % 20 < 10 {
                    [200, 0, 0]
                } else {
                    [255, 255, 255]
                }
            })
            .collect();
        let img = Image { l: 20, h: 10, rgb };
        let (min, max) = (Vec2::ZERO, Vec2::new(40.0, 20.0));
        let g = Grille::sur(min, max, 80);
        let h = image(&g, &img, min, max, 5.0, false);
        assert!((en(&g, &h, 35.0, 15.0) - 5.0).abs() < 1e-6 && en(&g, &h, 30.0, 0.5) < 0.1);
        let (c, rangs) = img.couleurs(3);
        assert_eq!(c.len(), 3);
        let r = |x: [u8; 3]| c.iter().position(|y| *y == x).unwrap_or_else(|| panic!("{c:?}"));
        let mut hs = vec![0.0; 3];
        (hs[r([200, 0, 0])], hs[r([255, 255, 255])], hs[r([0, 0, 0])]) = (1.0, 2.0, 3.0);
        let p = paliers(&g, &img, min, max, &rangs, &hs);
        assert_eq!([en(&g, &p, 5.0, 15.0), en(&g, &p, 35.0, 15.0), en(&g, &p, 20.0, 0.5)], [1.0, 2.0, 3.0]);
        // le lissage adoucit la marche sans changer les plats
        let mut l = p;
        lisser(&g, &mut l, 4.0);
        assert!((en(&g, &l, 20.0, 12.0) - 1.5).abs() < 0.2 && (en(&g, &l, 5.0, 15.0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn the_solid_is_closed_and_comes_back_from_an_stl() {
        let g = Grille::sur(Vec2::ZERO, Vec2::new(20.0, 10.0), 40);
        let h = formes(&g, &[cercle(Vec2::new(10.0, 5.0), 4.0)], Genre::Dome, 2.0, 0.0);
        let m = volume(&g, &creuser(&g, &h, 2.0, Autour::Tout), -5.0);
        // chaque arête est parcourue une fois dans chaque sens
        let cle = |p: Vec3| [p.x, p.y, p.z].map(|v| (v * 1e5).round() as i64);
        let mut aretes = std::collections::HashMap::new();
        for t in &m.triangles {
            for k in 0..3 {
                *aretes.entry((cle(t[k]), cle(t[(k + 1) % 3]))).or_insert(0) += 1;
            }
        }
        assert!(aretes.iter().all(|((a, b), n)| *n == 1 && aretes.get(&(*b, *a)) == Some(&1)));
        let relu = Maillage::lire_stl(&m.ecrire_stl()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(relu.triangles.len(), m.triangles.len());
        let bas = piece(&g, &relu.poser(1.0, 0), 2.0);
        assert!(!bas.is_empty());
    }
}
