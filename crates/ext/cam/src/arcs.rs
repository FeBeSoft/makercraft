//! Arcs retrouvés dans une suite de petits segments, pour les écrire en `G2` / `G3`.
//!
//! Les trajets sont calculés en points (arcs du dessin découpés à 0,01 mm près). À l'écriture, une
//! suite de points qui tient sur un même cercle redevient un arc : fichier plus court, avance plus
//! régulière. Un vrai polygone reste en segments, car ses côtés s'écartent trop du cercle.

use std::f64::consts::PI;

use makercraft_geom::Vec2;

/// Écart permis entre un point du trajet et l'arc (mm).
const ON_CIRCLE: f64 = 0.004;
/// Écart permis entre le milieu d'un segment et l'arc (mm).
const CHORD: f64 = 0.02;
/// Rayons écrits en arc (mm) : au-delà, un arc ne se distingue plus d'une droite.
const RADIUS: std::ops::RangeInclusive<f64> = 0.05..=2000.0;
/// Angle au plus d'un seul arc : un demi-tour, pour que le sens reste sans ambiguïté une fois les
/// coordonnées arrondies.
const SWEEP: f64 = PI + 1e-6;
/// Segments au moins pour faire un arc.
const MIN_SEGMENTS: usize = 3;

/// Morceau de trajet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Piece {
    Line(Vec2),
    Arc {
        end: Vec2,
        center: Vec2,
        /// Sens trigonométrique (`G3`), sinon horaire (`G2`).
        ccw: bool,
    },
}

impl Piece {
    pub fn end(&self) -> Vec2 {
        match self {
            Self::Line(p) | Self::Arc { end: p, .. } => *p,
        }
    }
}

/// Centre du cercle qui passe par trois points ; `None` s'ils sont alignés.
fn circle(a: Vec2, b: Vec2, c: Vec2) -> Option<Vec2> {
    let (u, v) = (b - a, c - a);
    let d = 2.0 * u.cross(v);
    if d.abs() < 1e-9 {
        return None;
    }
    let (uu, vv) = (u.dot(u), v.dot(v));
    Some(a + Vec2::new((v.y * uu - u.y * vv) / d, (u.x * vv - v.x * uu) / d))
}

/// Les points `p` (au moins 3) sont-ils sur un même arc ? Renvoie son centre et son sens.
fn arc_through(p: &[Vec2]) -> Option<(Vec2, bool)> {
    let (first, last) = (*p.first()?, *p.last()?);
    let center = circle(first, p[p.len() / 2], last)?;
    let r = (first - center).length();
    if !RADIUS.contains(&r) {
        return None;
    }
    let ccw = (p[0] - center).cross(p[1] - center) > 0.0;
    let mut sweep = 0.0;
    for w in p.windows(2) {
        let (a, b) = (w[0] - center, w[1] - center);
        let turn = a.cross(b).atan2(a.dot(b));
        if turn.abs() < 1e-12 || (turn > 0.0) != ccw {
            return None;
        }
        sweep += turn.abs();
        let middle = ((a + b) * 0.5).length();
        if sweep > SWEEP || (b.length() - r).abs() > ON_CIRCLE || (middle - r).abs() > CHORD {
            return None;
        }
    }
    Some((center, ccw))
}

/// Découpe le trajet `start` puis `pts` en droites et en arcs. Tous les points d'origine sont sur le
/// résultat, à [`ON_CIRCLE`] près.
pub fn fit(start: Vec2, pts: &[Vec2]) -> Vec<Piece> {
    let mut all = Vec::with_capacity(pts.len() + 1);
    all.push(start);
    for p in pts {
        if all.last().is_none_or(|q: &Vec2| (*q - *p).length() > 1e-9) {
            all.push(*p);
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < all.len() {
        // le plus long arc qui commence ici
        let mut best = None;
        let mut j = i + MIN_SEGMENTS;
        while j < all.len() {
            let Some(found) = arc_through(&all[i..=j]) else { break };
            best = Some((j, found));
            j += 1;
        }
        match best {
            Some((j, (center, ccw))) => {
                out.push(Piece::Arc { end: all[j], center, ccw });
                i = j;
            }
            None => {
                i += 1;
                out.push(Piece::Line(all[i]));
            }
        }
    }
    out
}

/// Distance du point `p` au segment `a`-`b`.
fn ecart(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let u = b - a;
    let l = u.dot(u);
    let t = if l < 1e-12 { 0.0 } else { ((p - a).dot(u) / l).clamp(0.0, 1.0) };
    (p - (a + u * t)).length()
}

/// Moins de segments pour le même trajet : aucun point retiré ne s'écarte de plus de `tol` (mm) de ce
/// qui reste (t376). L'arrivée est toujours gardée.
pub fn alleger(start: Vec2, pts: &[Vec2], tol: f64) -> Vec<Vec2> {
    let all: Vec<Vec2> = std::iter::once(start).chain(pts.iter().copied()).collect();
    let mut garde = vec![false; all.len()];
    let mut pile = vec![(0, all.len() - 1)];
    while let Some((i, j)) = pile.pop() {
        garde[j] = true;
        let loin = (i + 1..j).map(|k| (k, ecart(all[k], all[i], all[j]))).max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, e)) = loin
            && e > tol
        {
            pile.push((i, k));
            pile.push((k, j));
        }
    }
    all.iter().zip(&garde).skip(1).filter(|(_, g)| **g).map(|(p, _)| *p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc(c: Vec2, r: f64, from: f64, to: f64, n: usize) -> Vec<Vec2> {
        (0..=n).map(|i| (from + (to - from) * i as f64 / n as f64).to_radians()).map(|a| c + Vec2::new(a.cos(), a.sin()) * r).collect()
    }

    #[test]
    fn a_rounded_corner_becomes_one_arc() {
        let c = Vec2::new(10.0, 10.0);
        let mut pts = arc(c, 5.0, 0.0, 90.0, 12);
        pts.push(Vec2::new(0.0, 15.0));
        let v = fit(Vec2::new(15.0, 0.0), &pts);
        assert_eq!(v.len(), 3, "{v:?}");
        assert_eq!(v[0], Piece::Line(Vec2::new(15.0, 10.0)));
        let Piece::Arc { end, center, ccw } = v[1] else { panic!("{v:?}") };
        assert!((center - c).length() < 1e-6 && (end - Vec2::new(10.0, 15.0)).length() < 1e-9 && ccw);
    }

    #[test]
    fn a_full_circle_is_cut_in_half_turns() {
        let pts = arc(Vec2::ZERO, 8.0, 0.0, -360.0, 72);
        let v = fit(pts[0], &pts[1..]);
        assert_eq!(v.len(), 2, "{v:?}");
        assert!(v.iter().all(|p| matches!(p, Piece::Arc { ccw: false, .. })));
        assert!((v[1].end() - pts[0]).length() < 1e-9);
    }

    #[test]
    fn polygons_and_lines_stay_as_they_are() {
        let hex = arc(Vec2::ZERO, 10.0, 0.0, 360.0, 6);
        assert!(fit(hex[0], &hex[1..]).iter().all(|p| matches!(p, Piece::Line(_))));
        let line: Vec<Vec2> = (1..9).map(|i| Vec2::new(f64::from(i), 0.0)).collect();
        let v = fit(Vec2::ZERO, &line);
        assert!(v.len() == 8 && v.iter().all(|p| matches!(p, Piece::Line(_))));
        assert!(fit(Vec2::ZERO, &[]).is_empty());
    }

    #[test]
    fn a_coarser_path_has_fewer_segments_and_stays_close() {
        let pts = arc(Vec2::ZERO, 20.0, 0.0, 360.0, 200);
        let v = alleger(pts[0], &pts[1..], 0.05);
        assert!(v.len() < 80 && v.len() > 12, "{}", v.len());
        assert_eq!(v.last(), pts.last());
        for p in &pts {
            let d = std::iter::once(&pts[0]).chain(&v).zip(&v).map(|(a, b)| ecart(*p, *a, *b)).fold(f64::MAX, f64::min);
            assert!(d <= 0.05 + 1e-9, "{p:?} {d}");
        }
        // les coins d'un carré restent
        let carre = [Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0), Vec2::new(0.0, 10.0), Vec2::ZERO];
        assert_eq!(alleger(Vec2::ZERO, &carre, 0.1), carre);
    }

    #[test]
    fn every_point_stays_on_the_path() {
        // deux arcs de sens contraire qui se suivent
        let mut pts = arc(Vec2::ZERO, 6.0, 0.0, 120.0, 20);
        let turn = pts[20] * 2.0;
        pts.extend(arc(turn, 6.0, 300.0, 200.0, 18).into_iter().skip(1));
        let v = fit(pts[0], &pts[1..]);
        assert_eq!(v.len(), 2, "{v:?}");
        for p in &pts {
            let near = v.iter().any(|q| matches!(q, Piece::Arc { center, .. } if ((*p - *center).length() - 6.0).abs() < 0.01));
            assert!(near, "{p:?}");
        }
    }
}
