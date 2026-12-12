//! Dégagements d'angle : une fraise ronde laisse un arrondi dans les coins rentrants ; un petit
//! aller-retour vers le coin enlève cette matière, pour qu'un tenon à angle vif y entre.

use makercraft_c2d::Contour;
use makercraft_geom::Vec2;

use crate::ops::{Side, regions};

/// Sens dans lequel la fraise entre dans la paroi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Into {
    /// Selon la bissectrice : encoche dans les deux parois.
    Diagonal,
    /// Selon X : encoche dans la paroi gauche ou droite.
    Horizontal,
    /// Selon Y : encoche dans la paroi haute ou basse.
    Vertical,
}

/// En dessous de ce changement de direction (radians), ce n'est pas un coin mais un arrondi
/// découpé en segments.
const SHARP: f64 = 0.45;

/// Coins vifs d'une boucle où l'outil ne peut pas aller au fond : saillants quand il travaille à
/// l'intérieur, rentrants quand il tourne à l'extérieur.
fn tight(points: &[Vec2], side: Side) -> Vec<Vec2> {
    let mut v: Vec<Vec2> = Vec::with_capacity(points.len());
    for p in points {
        if v.last().is_none_or(|q| (*q - *p).length() > 1e-6) {
            v.push(*p);
        }
    }
    while v.len() > 1 && (v[0] - v[v.len() - 1]).length() < 1e-6 {
        v.pop();
    }
    let n = v.len();
    if n < 3 || side == Side::OnLine {
        return Vec::new();
    }
    let area: f64 = (0..n).map(|i| v[i].cross(v[(i + 1) % n])).sum();
    let wanted = if side == Side::Inside { area.signum() } else { -area.signum() };
    (0..n)
        .filter(|i| {
            let (a, b) = (v[*i] - v[(i + n - 1) % n], v[(i + 1) % n] - v[*i]);
            let turn = a.cross(b).atan2(a.dot(b));
            turn * wanted > SHARP
        })
        .map(|i| v[i])
        .collect()
}

/// Coins à dégager d'une découpe.
pub fn cutout_corners(contours: &[&Contour], side: Side) -> Vec<Vec2> {
    contours.iter().filter(|c| c.closed).flat_map(|c| tight(&c.points, side)).collect()
}

/// Coins à dégager d'une poche, îlots compris.
pub fn pocket_corners(contours: &[&Contour]) -> Vec<Vec2> {
    let points = |l: &geo::LineString<f64>| l.coords().map(|c| Vec2::new(c.x, c.y)).collect::<Vec<_>>();
    let mut out = Vec::new();
    for p in regions(contours).iter().flat_map(|r| &r.0) {
        out.extend(tight(&points(p.exterior()), Side::Inside));
        for hole in p.interiors() {
            out.extend(tight(&points(hole), Side::Outside));
        }
    }
    out
}

/// Centre de l'outil au fond du dégagement : à `reach` du coin, en partant de `v`.
fn bottom(v: Vec2, corner: Vec2, into: Into, reach: f64) -> Vec2 {
    let d = corner - v;
    let far = d.length();
    let along = |axis: Vec2| {
        let (t, across) = (d.dot(axis), d.cross(axis));
        let half = (reach * reach * (1.0 + 1e-9) - across * across).max(0.0).sqrt();
        // paroi en biais : l'outil n'atteindrait pas le coin dans cette direction
        (across.abs() <= reach * (1.0 + 1e-6) && t.abs() > half).then(|| v + axis * (t - half.copysign(t)))
    };
    match into {
        Into::Horizontal => along(Vec2::new(1.0, 0.0)),
        Into::Vertical => along(Vec2::new(0.0, 1.0)),
        Into::Diagonal => None,
    }
    .unwrap_or_else(|| corner - d * (reach / far.max(1e-9)))
}

/// Ajoute à une boucle de l'outil, décalée de `reach`, l'aller-retour de chaque coin.
pub(crate) fn relieve(ring: &mut Vec<Vec2>, corners: &[(Vec2, Into)], reach: f64) -> usize {
    let mut done = 0;
    for &(corner, into) in corners {
        let near = ring.iter().enumerate().map(|(i, p)| (i, (*p - corner).length())).min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, d)) = near else { continue };
        // l'outil touche déjà le coin, ou cette boucle n'y passe pas
        if d < reach + 0.01 || d > reach * 4.0 {
            continue;
        }
        let v = ring[i];
        // le sommet de la boucle doit être celui de ce coin : sur sa bissectrice, à la bonne place
        let n = ring.len();
        let (a, b) = (v - ring[(i + n - 1) % n], ring[(i + 1) % n] - v);
        let half = (std::f64::consts::PI - a.cross(b).atan2(a.dot(b)).abs()) / 2.0;
        if (d * half.sin() - reach).abs() > 0.05 {
            continue;
        }
        let p = bottom(v, corner, into, reach);
        ring.splice(i + 1..i + 1, [p, v]);
        done += 1;
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(s: f64) -> Contour {
        Contour { points: vec![Vec2::ZERO, Vec2::new(s, 0.0), Vec2::new(s, s), Vec2::new(0.0, s)], closed: true }
    }

    #[test]
    fn corners_depend_on_the_side() {
        let c = square(20.0);
        assert_eq!(cutout_corners(&[&c], Side::Inside).len(), 4);
        assert!(cutout_corners(&[&c], Side::Outside).is_empty());
        let l = Contour { points: [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0), (10.0, 20.0), (0.0, 20.0)].iter().map(|p| Vec2::new(p.0, p.1)).collect(), closed: true };
        assert_eq!(cutout_corners(&[&l], Side::Outside), [Vec2::new(10.0, 10.0)]);
        // le sens du tracé ne compte pas
        let back = Contour { points: l.points.iter().rev().copied().collect(), closed: true };
        assert_eq!(cutout_corners(&[&back], Side::Outside), [Vec2::new(10.0, 10.0)]);
        assert_eq!(cutout_corners(&[&back], Side::Inside).len(), 5);
        // un cercle n'a pas de coin
        let round = Contour { points: (0..24).map(|i| f64::from(i) * 0.2618).map(|a| Vec2::new(a.cos(), a.sin()) * 5.0).collect(), closed: true };
        assert!(cutout_corners(&[&round], Side::Inside).is_empty());
        // poche avec un îlot en L : le coin rentrant de l'îlot compte aussi
        let big = Contour { points: square(60.0).points.iter().map(|p| *p - Vec2::new(20.0, 20.0)).collect(), closed: true };
        assert_eq!(pocket_corners(&[&big, &l]).len(), 5);
    }

    #[test]
    fn the_three_ways_reach_the_corner() {
        let r = 1.5;
        for (into, want) in [(Into::Horizontal, Vec2::new(0.0, r)), (Into::Vertical, Vec2::new(r, 0.0)), (Into::Diagonal, Vec2::new(r, r) * std::f64::consts::FRAC_1_SQRT_2)] {
            let mut ring = vec![Vec2::new(r, r), Vec2::new(20.0 - r, r), Vec2::new(20.0 - r, 20.0 - r), Vec2::new(r, 20.0 - r)];
            assert_eq!(relieve(&mut ring, &[(Vec2::ZERO, into)], r), 1);
            assert_eq!(ring.len(), 6);
            assert!((ring[1] - want).length() < 1e-4, "{into:?} : {:?}", ring[1]);
            assert_eq!(ring[0], ring[2]);
        }
    }
}
