//! Vérification des tracés (t278) : ce qui empêcherait un parcours de se calculer ou le
//! rendrait faux. Segments de longueur nulle, contours en double, contour qui se recoupe,
//! contour ouvert là où un parcours demande une forme fermée.

use makercraft_c2d::Contour;
use makercraft_geom::Vec2;
use makercraft_mkc::{PathKind, Toolpath};

/// Au-delà, on ne cherche pas les recoupements (calcul en n², tracés importés très fins).
const MAX_POINTS_RECOUPE: usize = 4000;
const EPS: f64 = 1e-4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Genre {
    SegmentNul,
    Doublon,
    Recoupe,
    Ouvert,
}

impl Genre {
    pub fn texte(self) -> &'static str {
        match self {
            Self::SegmentNul => "segment de longueur nulle",
            Self::Doublon => "tracé en double, superposé à un autre",
            Self::Recoupe => "le contour se recoupe",
            Self::Ouvert => "contour ouvert, alors que le parcours demande une forme fermée",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Defaut {
    pub calque: String,
    pub genre: Genre,
    pub ou: Vec2,
}

/// Segments du contour (le dernier referme une forme fermée).
fn segments(c: &Contour) -> Vec<(Vec2, Vec2)> {
    let p = &c.points;
    let mut s: Vec<(Vec2, Vec2)> = p.windows(2).map(|w| (w[0], w[1])).collect();
    if c.closed && p.len() > 2 && let (Some(a), Some(b)) = (p.last(), p.first()) && (*a - *b).length() > EPS {
        s.push((*a, *b));
    }
    s
}

fn croise(a: (Vec2, Vec2), b: (Vec2, Vec2)) -> Option<Vec2> {
    let r = a.1 - a.0;
    let s = b.1 - b.0;
    let d = r.x * s.y - r.y * s.x;
    if d.abs() < 1e-12 {
        return None;
    }
    let q = b.0 - a.0;
    let t = (q.x * s.y - q.y * s.x) / d;
    let u = (q.x * r.y - q.y * r.x) / d;
    let m = 1e-9;
    (t > m && t < 1.0 - m && u > m && u < 1.0 - m).then(|| a.0 + r * t)
}

/// Premier point où le contour se recoupe, s'il y en a un.
fn recoupe(c: &Contour) -> Option<Vec2> {
    let s = segments(c);
    if s.len() > MAX_POINTS_RECOUPE {
        return None;
    }
    let n = s.len();
    for i in 0..n {
        for j in i + 2..n {
            if c.closed && i == 0 && j == n - 1 {
                continue; // segments voisins par la fermeture
            }
            if let Some(p) = croise(s[i], s[j]) {
                return Some(p);
            }
        }
    }
    None
}

/// Empreinte d'un contour pour repérer les doublons : boîte, longueur et aire.
fn empreinte(c: &Contour) -> Option<[f64; 6]> {
    let first = c.points.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in &c.points {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let s = segments(c);
    let long: f64 = s.iter().map(|(a, b)| (*b - *a).length()).sum();
    let aire: f64 = s.iter().map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>().abs() / 2.0;
    Some([x0, y0, x1, y1, long, aire])
}

fn proches(a: &[f64; 6], b: &[f64; 6]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

/// Calques qu'un parcours veut fermés.
fn veut_ferme(k: PathKind) -> bool {
    matches!(k, PathKind::ContourExterieur | PathKind::ContourInterieur | PathKind::Poche)
}

/// Défauts des tracés, calque par calque.
pub(super) fn verifier(calques: &[(String, Vec<Contour>)], parcours: &[Toolpath]) -> Vec<Defaut> {
    let mut out = Vec::new();
    let mut vus: Vec<[f64; 6]> = Vec::new();
    for (calque, cs) in calques {
        let ferme = parcours.iter().any(|t| t.enabled && veut_ferme(t.kind) && t.layers.iter().any(|l| l == calque));
        for c in cs {
            let d = |genre, ou| Defaut { calque: calque.clone(), genre, ou };
            if let Some((a, _)) = segments(c).into_iter().find(|(a, b)| (*b - *a).length() < EPS) {
                out.push(d(Genre::SegmentNul, a));
            }
            if let Some(e) = empreinte(c) {
                if vus.iter().any(|f| proches(f, &e)) {
                    out.push(d(Genre::Doublon, Vec2::new(e[0], e[1])));
                }
                vus.push(e);
            }
            if let Some(p) = recoupe(c) {
                out.push(d(Genre::Recoupe, p));
            }
            if ferme && !c.closed && let Some(p) = c.points.first() {
                out.push(d(Genre::Ouvert, *p));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carre(x: f64) -> Contour {
        Contour { points: vec![Vec2::new(x, 0.0), Vec2::new(x + 10.0, 0.0), Vec2::new(x + 10.0, 10.0), Vec2::new(x, 10.0)], closed: true }
    }

    #[test]
    fn defauts_trouves() {
        let huit = Contour { points: vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0), Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)], closed: true };
        let nul = Contour { points: vec![Vec2::new(0.0, 0.0), Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0)], closed: false };
        let calques = vec![("A".to_owned(), vec![carre(0.0), carre(0.0)]), ("B".to_owned(), vec![huit]), ("C".to_owned(), vec![nul])];
        let tp = Toolpath { kind: PathKind::Poche, layers: vec!["C".into()], enabled: true, ..Toolpath::default() };
        let d = verifier(&calques, &[tp]);
        let genres: Vec<(String, Genre)> = d.iter().map(|x| (x.calque.clone(), x.genre)).collect();
        assert!(genres.contains(&("A".into(), Genre::Doublon)));
        assert!(genres.contains(&("B".into(), Genre::Recoupe)));
        assert!(genres.contains(&("C".into(), Genre::SegmentNul)));
        assert!(genres.contains(&("C".into(), Genre::Ouvert)));
        assert_eq!(d.len(), 4);
    }

    #[test]
    fn carres_sains() {
        let calques = vec![("A".to_owned(), vec![carre(0.0), carre(20.0)])];
        assert!(verifier(&calques, &[]).is_empty());
    }
}
