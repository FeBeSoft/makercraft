//! Usinages 2,5D reconnus dans une pièce en triangles (t302) : tour, poches, trous, ajours et
//! chanfreins, avec leurs profondeurs. La pièce est vue du dessus, posée à Z0. Elle est coupée
//! juste au-dessus de chacun de ses fonds plats ; ce qui change d'une tranche à l'autre dit où
//! commence et où finit chaque creux.

use std::collections::HashMap;

use makercraft_langue::{t, tf};
use geo::algorithm::buffer::Buffer;
use geo::{Area, BooleanOps, MultiPolygon, Polygon};
use makercraft_c2d::Contour;
use makercraft_geom::{Vec2, Vec3};

use crate::maillage::Maillage;
use crate::ops::{Region, inset, regions, rings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// Tour de la pièce.
    Tour,
    Trou,
    Poche,
    /// Ouverture qui traverse, d'une autre forme qu'un rond.
    Ajour,
    Chanfrein,
}

/// Un usinage à faire, entre deux profondeurs (mm, positives).
#[derive(Debug, Clone, PartialEq)]
pub struct Usinage {
    pub genre: Genre,
    pub contours: Vec<Contour>,
    pub de: f64,
    pub a: f64,
    pub traverse: bool,
    /// Diamètre d'un trou rond.
    pub diametre: f64,
    /// Chanfrein : largeur vue de dessus et angle complet de la fraise (degrés).
    pub largeur: f64,
    pub angle: f64,
    /// Chanfrein à l'intérieur du contour (fraisure d'un trou, bord d'une poche).
    pub interieur: bool,
    /// Poche qui débouche sur le côté : la fraise doit pouvoir en sortir.
    pub ouvert: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Lecture {
    /// Dans l'ordre d'usinage conseillé : les creux du haut vers le bas, le tour en dernier.
    pub usinages: Vec<Usinage>,
    /// Ce que la 2,5D ne sait pas faire d'ici.
    pub refus: Vec<String>,
    /// Plein de la pièce vue du dessus.
    silhouette: Option<Region>,
}

/// En dessous, une surface ou une hauteur est un reste de calcul.
const AIRE_MIN: f64 = 0.3;
const MARCHE: f64 = 0.02;

fn contour(points: Vec<Vec2>) -> Contour {
    Contour { points, closed: true }
}

/// Copeaux de calcul retirés : morceaux où même une pointe fine n'entre pas.
fn nettoyer(r: Region) -> Region {
    MultiPolygon::new(
        r.0.into_iter().filter(|p| p.unsigned_area() > AIRE_MIN && !inset(&MultiPolygon::new(vec![p.clone()]), 0.04).0.is_empty()).collect(),
    )
}

fn plein(r: &Region) -> Region {
    let v: Vec<Region> = r.0.iter().map(|p| MultiPolygon::new(vec![Polygon::new(p.exterior().clone(), vec![])])).collect();
    v.into_iter().reduce(|a, b| a.union(&b)).unwrap_or_else(|| MultiPolygon::new(Vec::new()))
}

/// Centre et diamètre d'un contour rond.
fn rond(p: &Polygon<f64>) -> Option<(Vec2, f64)> {
    if !p.interiors().is_empty() {
        return None;
    }
    let v = rings(&MultiPolygon::new(vec![p.clone()])).into_iter().next().filter(|v| v.len() >= 8)?;
    let (a, b) = v.iter().fold((v[0], v[0]), |(a, b), q| (Vec2::new(a.x.min(q.x), a.y.min(q.y)), Vec2::new(b.x.max(q.x), b.y.max(q.y))));
    let c = (a + b) * 0.5;
    let r: Vec<f64> = v.iter().map(|q| (*q - c).length()).collect();
    let (min, max) = r.iter().fold((f64::MAX, 0.0f64), |(a, b), r| (a.min(*r), b.max(*r)));
    // les coins d'un carré arrondi ou d'un hexagone s'écartent bien plus
    (max - min < 0.02 + 0.01 * max).then_some((c, 2.0 * max))
}

fn cercle(c: Vec2, d: f64) -> Contour {
    contour((0..96).map(|i| std::f64::consts::TAU * f64::from(i) / 96.0).map(|t| c + Vec2::new(t.cos(), t.sin()) * (d / 2.0)).collect())
}

fn normale(t: &[Vec3; 3]) -> Option<(Vec3, f64)> {
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    let l = n.length();
    (l > 1e-12).then(|| (n * (1.0 / l), l / 2.0))
}

/// Lit la pièce `m`, déjà posée (dessus à Z0).
pub fn lire(m: &Maillage) -> Lecture {
    let mut l = Lecture::default();
    let h = -m.boite().0.z;
    if !h.is_finite() || h < 0.1 {
        l.refus.push(t!("pièce trop mince pour être lue").into());
        return l;
    }
    // fonds plats vus du dessus, regroupés par hauteur
    let mut fonds: Vec<(f64, f64)> = Vec::new();
    let mut dessous = 0.0;
    for t in &m.triangles {
        let Some((n, aire)) = normale(t) else { continue };
        let z = -(t[0].z + t[1].z + t[2].z) / 3.0;
        if n.z > 0.9999 && z > MARCHE && z < h - MARCHE {
            match fonds.iter_mut().find(|f| (f.0 - z).abs() < MARCHE) {
                Some(f) => f.1 += aire,
                None => fonds.push((z, aire)),
            }
        } else if n.z < -0.1 && z < h - MARCHE {
            dessous += aire;
        }
    }
    fonds.retain(|f| f.1 > AIRE_MIN);
    let inclines = inclinees(m);
    for z in inclines.iter().filter_map(fond_de_foret) {
        if z < h - MARCHE && !fonds.iter().any(|f| (f.0 - z).abs() < MARCHE) {
            fonds.push((z, 1.0));
        }
    }
    fonds.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut bornes: Vec<f64> = fonds.iter().map(|f| f.0).collect();
    bornes.push(h);

    // matière de chaque étage, tout ce qui est au-dessus compris : la fraise vient d'en haut
    let couper = |prof: f64| -> (Region, usize) {
        let v = m.coupe(-prof);
        let ouverts = v.iter().filter(|c| !c.closed).count();
        (MultiPolygon::new(regions(&v.iter().collect::<Vec<_>>()).into_iter().flat_map(|r| r.0).collect()), ouverts)
    };
    let mut etages: Vec<Region> = Vec::new();
    let (mut haut, mut perces) = (0.0, 0);
    for b in &bornes {
        let (bas, n) = couper(b - (0.01f64).min((b - haut) / 4.0));
        let (milieu, _) = couper((haut + b) / 2.0);
        perces += n;
        let mut s = bas.union(&milieu);
        if let Some(d) = etages.last() {
            s = s.union(d);
        }
        etages.push(s);
        haut = *b;
    }
    if perces > 0 {
        l.refus.push(t!("le maillage a des trous : certains contours manquent peut-être").into());
    }
    let Some(tour) = etages.last().map(plein).map(nettoyer).filter(|t| !t.0.is_empty()) else {
        l.refus.push(t!("aucun contour fermé dans cette pièce").into());
        return l;
    };

    // creux de chaque étage, suivis vers le bas tant qu'ils gardent la même forme
    let mut finis: Vec<(Polygon<f64>, f64, f64, bool)> = Vec::new();
    let mut suivis: Vec<(Polygon<f64>, f64)> = Vec::new();
    haut = 0.0;
    for (s, b) in etages.iter().zip(&bornes) {
        let mut vides: Vec<Polygon<f64>> = nettoyer(tour.difference(s)).0;
        let mut garde = Vec::new();
        for (p, de) in std::mem::take(&mut suivis) {
            let a = p.unsigned_area();
            let pareil =
                vides.iter().position(|q| (q.unsigned_area() - a).abs() < 0.002 * a + 0.05 && p.intersection(q).unsigned_area() > 0.995 * a - 0.05);
            match pareil {
                Some(k) => {
                    vides.swap_remove(k);
                    garde.push((p, de));
                }
                None => finis.push((p, de, haut, false)),
            }
        }
        garde.extend(vides.into_iter().map(|q| (q, haut)));
        suivis = garde;
        haut = *b;
    }
    finis.extend(suivis.into_iter().map(|(p, de)| (p, de, h, true)));

    for (p, de, a, traverse) in finis {
        let ouvert = p.buffer(0.1).difference(&tour).unsigned_area() > 0.05;
        let base =
            Usinage { genre: Genre::Poche, contours: Vec::new(), de, a, traverse, diametre: 0.0, largeur: 0.0, angle: 0.0, interieur: true, ouvert };
        if let Some((c, d)) = rond(&p).filter(|_| !ouvert) {
            // les trous semblables se font ensemble
            let d = (d * 100.0).round() / 100.0;
            match l.usinages.iter_mut().find(|u| {
                u.genre == Genre::Trou
                    && u.traverse == traverse
                    && (u.diametre - d).abs() < 0.015
                    && (u.de - de).abs() < MARCHE
                    && (u.a - a).abs() < MARCHE
            }) {
                Some(u) => u.contours.push(cercle(c, d)),
                None => l.usinages.push(Usinage { genre: Genre::Trou, contours: vec![cercle(c, d)], diametre: d, ..base }),
            }
            continue;
        }
        let genre = if traverse && p.interiors().is_empty() { Genre::Ajour } else { Genre::Poche };
        let contours = rings(&MultiPolygon::new(vec![p])).into_iter().map(contour).collect();
        l.usinages.push(Usinage { genre, contours, ..base });
    }
    // de haut en bas, les grands creux avant les trous qui s'y trouvent
    let rang = |g: Genre| match g {
        Genre::Poche => 0,
        Genre::Trou => 1,
        _ => 2,
    };
    l.usinages.sort_by(|a, b| a.de.total_cmp(&b.de).then(rang(a.genre).cmp(&rang(b.genre))).then(a.a.total_cmp(&b.a)));
    pentes(&inclines, &mut l);
    if dessous > 1.0 {
        l.refus.push(tf!("{dessous:.0} mm² regardent vers le bas : à usiner sur l'autre face, pièce retournée"));
    }
    l.usinages.push(Usinage {
        genre: Genre::Tour,
        contours: rings(&tour).into_iter().map(contour).collect(),
        de: 0.0,
        a: h,
        traverse: true,
        diametre: 0.0,
        largeur: 0.0,
        angle: 0.0,
        interieur: false,
        ouvert: false,
    });
    l.silhouette = Some(tour);
    l
}

/// Triangles inclinés tournés vers le haut, avec leur normale et leur aire, réunis par voisinage.
type Pente = Vec<([Vec3; 3], Vec3, f64)>;

fn inclinees(m: &Maillage) -> Vec<Pente> {
    let cle = |p: Vec3| [p.x, p.y, p.z].map(|v| (v * 500.0).round() as i64);
    let mut faces: Vec<([Vec3; 3], Vec3, f64)> = Vec::new();
    for t in &m.triangles {
        if let Some((n, aire)) = normale(t)
            && (0.05..0.995).contains(&n.z)
        {
            faces.push((*t, n, aire));
        }
    }
    // triangles voisins par un sommet
    let mut chef: Vec<usize> = (0..faces.len()).collect();
    fn racine(chef: &mut [usize], mut i: usize) -> usize {
        while chef[i] != i {
            chef[i] = chef[chef[i]];
            i = chef[i];
        }
        i
    }
    let mut au: HashMap<[i64; 3], usize> = HashMap::new();
    for (i, (t, ..)) in faces.iter().enumerate() {
        for p in t {
            let j = *au.entry(cle(*p)).or_insert(i);
            let (a, b) = (racine(&mut chef, i), racine(&mut chef, j));
            chef[a] = b;
        }
    }
    let mut groupes: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..faces.len() {
        groupes.entry(racine(&mut chef, i)).or_default().push(i);
    }
    let mut ordre: Vec<Vec<usize>> = groupes.into_values().collect();
    ordre.sort_by_key(|g| g.first().copied());
    let v = ordre.into_iter().map(|g| g.into_iter().map(|i| faces[i]).collect::<Pente>());
    v.filter(|g| g.iter().map(|f| f.2).sum::<f64>() > AIRE_MIN).collect()
}

/// Fond conique laissé par un foret : profondeur du bord, là où le trou est encore rond.
fn fond_de_foret(g: &Pente) -> Option<f64> {
    let points = || g.iter().flat_map(|f| f.0);
    let pointe = points().min_by(|a, b| a.z.total_cmp(&b.z))?;
    let haut = points().map(|p| p.z).fold(f64::MIN, f64::max);
    let nz = g.first()?.1.z;
    let cone = haut - pointe.z > MARCHE
        && g.iter().all(|f| (f.1.z - nz).abs() < 0.02 && f.0.iter().any(|p| (*p - pointe).length() < 0.01))
        && points().all(|p| (p - pointe).length() < 0.01 || haut - p.z < MARCHE);
    cone.then_some(-haut)
}

/// Chanfreins réguliers, et ce qui reste à signaler.
fn pentes(groupes: &[Pente], l: &mut Lecture) {
    let (mut reste, mut zones) = (0.0, 0);
    let mut trouves: Vec<Usinage> = Vec::new();
    for g in groupes.iter().filter(|g| fond_de_foret(g).is_none()) {
        match biseau(&g.iter().map(|f| (f.0, f.1)).collect::<Vec<_>>()) {
            Some(u) => {
                let meme = trouves.iter_mut().find(|v| {
                    v.interieur == u.interieur
                        && (v.de - u.de).abs() < MARCHE
                        && (v.largeur - u.largeur).abs() < MARCHE
                        && (v.angle - u.angle).abs() < 0.5
                });
                match meme {
                    Some(v) => v.contours.extend(u.contours),
                    None => trouves.push(u),
                }
            }
            None => {
                reste += g.iter().map(|f| f.2).sum::<f64>();
                zones += 1;
            }
        }
    }
    l.usinages.extend(trouves);
    if zones > 0 {
        l.refus.push(tf!("{zones} surface(s) en pente ou arrondie(s) ({reste:.0} mm²) : à finir avec un relief"));
    }
}

/// Bande de pente constante autour d'un contour entier : un chanfrein.
fn biseau(g: &[([Vec3; 3], Vec3)]) -> Option<Usinage> {
    let nz = g.first()?.1.z;
    if g.iter().any(|f| (f.1.z - nz).abs() > 0.02) {
        return None;
    }
    let z = || g.iter().flat_map(|f| f.0).map(|p| p.z);
    let (bas, haut) = (z().fold(f64::MAX, f64::min), z().fold(f64::MIN, f64::max));
    if z().any(|v| v - bas > MARCHE && haut - v > MARCHE) {
        return None;
    }
    let pente = nz / (1.0 - nz * nz).sqrt();
    let largeur = (haut - bas) * pente;
    if largeur > 12.0 {
        return None;
    }
    // l'arête du bas est la paroi de la pièce : le contour que suit la fraise
    let pied: Vec<([Vec3; 2], Vec3)> = g
        .iter()
        .flat_map(|(t, n)| (0..3).map(move |i| ([t[i], t[(i + 1) % 3]], *n)))
        .filter(|(e, _)| e.iter().all(|p| p.z - bas < MARCHE) && (e[0] - e[1]).length() > 1e-4)
        .collect();
    let plat = |p: Vec3| Vec2::new(p.x, p.y);
    let contours = crate::maillage::chainer(&pied.iter().map(|(e, _)| (plat(e[0]), plat(e[1]))).collect::<Vec<_>>());
    if contours.is_empty() || contours.iter().any(|c| !c.closed) {
        return None;
    }
    let (e, n) = pied.first()?;
    let milieu = (plat(e[0]) + plat(e[1])) * 0.5;
    let dehors = Vec2::new(n.x, n.y) * (0.02 / (n.x * n.x + n.y * n.y).sqrt());
    let interieur = contours.iter().any(|c| c.contains(milieu + dehors));
    let angle = 2.0 * pente.atan().to_degrees();
    Some(Usinage {
        genre: Genre::Chanfrein,
        contours,
        de: -haut,
        a: -bas,
        traverse: false,
        diametre: 0.0,
        largeur: (largeur * 1000.0).round() / 1000.0,
        angle: (angle * 10.0).round() / 10.0,
        interieur,
        ouvert: false,
    })
}

impl Lecture {
    /// Contours à dessiner pour l'usinage `u`, avec une fraise de rayon `r` : une poche ouverte
    /// déborde de la pièce pour que la fraise en vide tout le bord.
    pub fn contours(&self, u: &Usinage, r: f64) -> Vec<Contour> {
        let Some(tour) = self.silhouette.as_ref().filter(|_| u.ouvert) else { return u.contours.clone() };
        let p: Region = MultiPolygon::new(regions(&u.contours.iter().collect::<Vec<_>>()).into_iter().flat_map(|r| r.0).collect());
        let large = p.union(&p.buffer(1.2 * r).difference(tour));
        rings(&nettoyer(large)).into_iter().map(contour).collect()
    }
}
