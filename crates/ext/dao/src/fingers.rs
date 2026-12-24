//! Boîte à tenons : panneaux assemblés par des tenons droits, aux cotes voulues.
//!
//! Répartition des tenons reprise de l'idée de COPO (GPL-3.0, <https://github.com/gbulleryahen-hash/copo>) :
//! un nombre impair de tenons égaux entre les coins. Ici, chaque morceau d'arête a un seul
//! propriétaire parmi les deux panneaux qui s'y rencontrent ; les essais vérifient que les
//! panneaux montés remplissent les parois sans trou ni recouvrement.

use makercraft_langue::{t, tc, tf};
use geo::{BooleanOps, Coord, MultiPolygon, Rect};
use makercraft_geom::Vec2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lid {
    /// Dessus assemblé par des tenons comme le fond.
    Jointed,
    /// Dessus posé sur les côtés.
    #[default]
    Laid,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxSpec {
    /// Largeur (X), profondeur (Y), hauteur (Z), mm.
    pub size: [f64; 3],
    /// Les cotes sont celles de l'intérieur.
    pub inside: bool,
    /// Épaisseur mesurée de la plaque : profondeur des encoches.
    pub thickness: f64,
    /// Largeur de tenon souhaitée, ajustée pour tomber juste.
    pub finger: f64,
    /// Jeu entre un tenon et son encoche (mm).
    pub gap: f64,
    pub lid: Lid,
}

/// Panneau à découper, coin en bas à gauche en (0, 0).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub name: &'static str,
    pub size: [f64; 2],
    pub points: Vec<Vec2>,
}

/// Boîte calculée : panneaux, cotes hors tout et largeur du plus petit tenon.
#[derive(Debug, Clone, PartialEq)]
pub struct Fingers {
    pub panels: Vec<Panel>,
    pub outer: [f64; 3],
    pub smallest: f64,
}

/// Limites des tenons d'une arête de longueur `l` ; les tenons des bouts couvrent les coins.
fn cuts(l: f64, t: f64, finger: f64) -> Vec<f64> {
    let free = l - 2.0 * t;
    let n = ((free / finger).round() as i64).clamp(3, 199);
    // nombre impair : les deux bouts d'une arête se ressemblent
    let n = if n % 2 == 0 { if (n + 1) as f64 * finger <= free * 1.1 { n + 1 } else { n - 1 } } else { n };
    let s = free / n as f64;
    (0..=n)
        .map(|i| match i {
            0 => 0.0,
            i if i == n => l,
            i => t + s * i as f64,
        })
        .collect()
}

/// Bord d'un panneau : limites des tenons, et si le panneau garde ceux des bouts.
type Edge<'a> = Option<(&'a [f64], bool)>;

/// Contour d'un panneau `w` x `h`, bords bas, droite, haut et gauche.
fn outline(w: f64, h: f64, t: f64, gap: f64, edges: [Edge; 4]) -> Result<Vec<Vec2>, String> {
    let mut p = MultiPolygon::new(vec![Rect::new(Coord { x: 0.0, y: 0.0 }, Coord { x: w, y: h }).to_polygon()]);
    for (k, e) in edges.iter().enumerate() {
        let Some((cuts, ends)) = e else { continue };
        let n = cuts.len() - 1;
        for i in (0..n).filter(|i| (i % 2 == 0) != *ends) {
            // l'encoche prend le jeu, et déborde du panneau pour une coupe franche
            let a = if i == 0 { -1.0 } else { cuts[i] - gap / 2.0 };
            let b = if i + 1 == n { cuts[n] + 1.0 } else { cuts[i + 1] + gap / 2.0 };
            let (x, y) = match k {
                0 => ([a, b], [-1.0, t]),
                1 => ([w - t, w + 1.0], [a, b]),
                2 => ([a, b], [h - t, h + 1.0]),
                _ => ([-1.0, t], [a, b]),
            };
            p = p.difference(&Rect::new(Coord { x: x[0], y: y[0] }, Coord { x: x[1], y: y[1] }).to_polygon());
        }
    }
    let [one] = p.0.as_slice() else { return Err(t!("les encoches coupent un panneau en morceaux : agrandir la boîte").into()) };
    let round = |v: f64| (v * 1e4).round() / 1e4;
    let mut v: Vec<Vec2> = one.exterior().0.iter().map(|c| Vec2::new(round(c.x), round(c.y))).collect();
    v.pop();
    v.dedup();
    // points alignés
    let n = v.len();
    let keep: Vec<Vec2> = (0..n).filter(|&i| (v[i] - v[(i + n - 1) % n]).cross(v[(i + 1) % n] - v[i]).abs() > 1e-6).map(|i| v[i]).collect();
    Ok(keep)
}

pub fn finger_box(s: &BoxSpec) -> Result<Fingers, String> {
    let t = s.thickness;
    if !(t >= 0.5 && t.is_finite() && s.size.iter().all(|v| v.is_finite() && *v <= 5000.0)) {
        return Err(t!("épaisseur d'au moins 0,5 mm attendue").into());
    }
    let [mut w, mut d, mut h] = s.size;
    if s.inside {
        (w, d) = (w + 2.0 * t, d + 2.0 * t);
        h += if s.lid == Lid::None { t } else { 2.0 * t };
    }
    // sous un dessus posé, les côtés s'arrêtent une épaisseur plus bas
    let wall = if s.lid == Lid::Laid { h - t } else { h };
    if [w, d, wall].iter().any(|v| *v < 5.0 * t) {
        return Err(tf!("chaque cote extérieure doit faire au moins cinq épaisseurs ({:.1} mm)", 5.0 * t));
    }
    if !(s.finger >= 1.0 && s.gap >= 0.0 && s.gap < s.finger / 2.0) {
        return Err(t!("tenons d'au moins 1 mm, jeu plus petit qu'un demi-tenon").into());
    }
    let (cw, cd, ch) = (cuts(w, t, s.finger), cuts(d, t, s.finger), cuts(wall, t, s.finger));
    let smallest = [&cw, &cd, &ch].iter().map(|c| c[2] - c[1]).fold(f64::MAX, f64::min) - s.gap;
    let closed = s.lid == Lid::Jointed;
    let panel = |name, a: f64, b: f64, edges| Ok::<_, String>(Panel { name, size: [a, b], points: outline(a, b, t, s.gap, edges)? });
    let plate = [Some((cw.as_slice(), false)), Some((cd.as_slice(), true)), Some((cw.as_slice(), false)), Some((cd.as_slice(), true))];
    let front = [Some((cw.as_slice(), true)), Some((ch.as_slice(), true)), closed.then_some((cw.as_slice(), true)), Some((ch.as_slice(), true))];
    let side = [Some((cd.as_slice(), false)), Some((ch.as_slice(), false)), closed.then_some((cd.as_slice(), false)), Some((ch.as_slice(), false))];
    let mut panels = vec![
        panel(t!("Fond"), w, d, plate)?,
        panel(tc!("panneau", "Avant"), w, wall, front)?,
        panel(t!("Arrière"), w, wall, front)?,
        panel(t!("Côté gauche"), d, wall, side)?,
        panel(t!("Côté droit"), d, wall, side)?,
    ];
    match s.lid {
        Lid::Jointed => panels.push(panel(t!("Dessus"), w, d, plate)?),
        Lid::Laid => panels.push(panel(t!("Dessus"), w, d, [None; 4])?),
        Lid::None => {}
    }
    Ok(Fingers { panels, outer: [w, d, h], smallest })
}

/// Panneaux en rangées dans la largeur `width`, écartés de `space` ; coin en bas à gauche de
/// chacun, et encombrement.
pub fn arrange(panels: &[Panel], width: f64, space: f64) -> (Vec<Vec2>, [f64; 2]) {
    let (mut x, mut y, mut row) = (0.0, 0.0, 0.0_f64);
    let mut size = [0.0_f64; 2];
    let at = panels
        .iter()
        .map(|p| {
            if x > 0.0 && x + p.size[0] > width + 1e-6 {
                (x, y, row) = (0.0, y + row + space, 0.0);
            }
            let o = Vec2::new(x, y);
            size = [size[0].max(x + p.size[0]), size[1].max(y + p.size[1])];
            x += p.size[0] + space;
            row = row.max(p.size[1]);
            o
        })
        .collect();
    (at, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: BoxSpec = BoxSpec { size: [120.0, 80.0, 60.0], inside: false, thickness: 5.2, finger: 12.0, gap: 0.0, lid: Lid::Jointed };

    fn build(s: &BoxSpec) -> Fingers {
        finger_box(s).unwrap_or_else(|e| panic!("{e}"))
    }

    fn inside(v: &[Vec2], x: f64, y: f64) -> bool {
        (0..v.len()).filter(|&i| {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            (a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x
        }).count() % 2 == 1
    }

    /// Panneaux présents en un point de la boîte montée.
    fn owners(b: &Fingers, t: f64, p: [f64; 3]) -> usize {
        let [w, d, h] = b.outer;
        b.panels
            .iter()
            .filter(|q| {
                let (on, u, v) = match q.name {
                    "Fond" => (p[2] < t, p[0], p[1]),
                    "Dessus" => (p[2] > h - t, p[0], p[1]),
                    "Avant" => (p[1] < t, p[0], p[2]),
                    "Arrière" => (p[1] > d - t, p[0], p[2]),
                    "Côté gauche" => (p[0] < t, p[1], p[2]),
                    _ => (p[0] > w - t, p[1], p[2]),
                };
                on && inside(&q.points, u, v)
            })
            .count()
    }

    #[test]
    fn mounted_panels_fill_the_walls_exactly_once() {
        for lid in [Lid::Jointed, Lid::Laid, Lid::None] {
            for (finger, gap) in [(12.0, 0.0), (7.3, 0.0), (25.0, 0.0), (12.0, 0.2)] {
                let b = build(&BoxSpec { lid, finger, gap, ..SPEC });
                let (t, [w, d, h]) = (SPEC.thickness, b.outer);
                let (mut empty, mut seen) = (0, 0);
                for i in 0..61 {
                    for j in 0..41 {
                        for k in 0..31 {
                            let p = [w * (f64::from(i) + 0.47) / 61.0, d * (f64::from(j) + 0.53) / 41.0, h * (f64::from(k) + 0.51) / 31.0];
                            let wall = p[0] < t || p[0] > w - t || p[1] < t || p[1] > d - t || p[2] < t || (lid != Lid::None && p[2] > h - t);
                            let n = owners(&b, t, p);
                            assert!(n <= usize::from(wall), "{lid:?} {finger} {p:?} : {n}");
                            seen += usize::from(wall);
                            empty += usize::from(wall && n == 0);
                        }
                    }
                }
                // sans jeu, aucun vide ; avec 0,2 mm, presque rien
                assert!(if gap == 0.0 { empty == 0 } else { empty * 50 < seen }, "{lid:?} {finger} {gap} : {empty} / {seen}");
            }
        }
    }

    #[test]
    fn sizes_gap_and_limits() {
        let b = build(&BoxSpec { inside: true, lid: Lid::None, ..SPEC });
        assert!((b.outer[0] - 130.4).abs() < 1e-9 && (b.outer[2] - 65.2).abs() < 1e-9);
        // le jeu est pris sur les encoches : le tenon qui y entre ne change pas, l'encoche s'élargit
        let (a, b) = (build(&SPEC), build(&BoxSpec { gap: 0.2, ..SPEC }));
        assert!((a.smallest - b.smallest - 0.2).abs() < 1e-9);
        assert!(a.panels.iter().all(|p| p.points.len() > 20));
        for bad in [BoxSpec { thickness: 0.0, ..SPEC }, BoxSpec { size: [20.0, 80.0, 60.0], ..SPEC }, BoxSpec { finger: 0.1, ..SPEC }, BoxSpec { gap: 9.0, ..SPEC }] {
            assert!(finger_box(&bad).is_err());
        }
    }

    #[test]
    fn panels_are_laid_out_without_overlap() {
        let b = build(&SPEC);
        let (at, size) = arrange(&b.panels, 260.0, 8.0);
        assert!(size[0] <= 260.0);
        for i in 0..at.len() {
            for j in 0..i {
                let apart = |k: usize, a: Vec2, b: Vec2, sa: [f64; 2], sb: [f64; 2]| {
                    let (a, b) = if k == 0 { (a.x, b.x) } else { (a.y, b.y) };
                    a + sa[k] + 8.0 <= b + 1e-9 || b + sb[k] + 8.0 <= a + 1e-9
                };
                assert!((0..2).any(|k| apart(k, at[i], at[j], b.panels[i].size, b.panels[j].size)), "{i} {j}");
            }
        }
    }
}
