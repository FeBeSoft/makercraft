//! Gravure en V : la fraise suit le milieu des formes et descend d'autant plus que la forme est
//! large, si bien que ses flancs touchent les deux bords et que les coins restent vifs.
//!
//! Le milieu (axe médian) vient du diagramme de Voronoï des segments du contour, calculé par la
//! crate `boostvoronoi` (portage de Boost.Polygon, licence Boost).

use std::collections::HashMap;

use makercraft_langue::{t, tf};
use boostvoronoi::prelude::*;
use geo::MultiPolygon;
use makercraft_c2d::Contour;
use makercraft_geom::{Vec2, Vec3};

use crate::leads::Lead;
use crate::ops::{Clearing, Cut, Side, contains, nearest_order, pocket, profile, rings};
use crate::{Heights, Pen, Step, depth_levels};

/// Coordonnées entières du diagramme : le millième de millimètre.
const UNITS: f64 = 1000.0;
/// Écart des directions des deux bords les plus proches (radians) sous lequel une branche ne mène
/// qu'à un arrondi découpé en segments, pas à un coin.
const SPREAD: f64 = 0.45;
/// Pas des branches courbes (mm).
const SAMPLE: f64 = 0.25;
/// Trajets plus courts que cela (mm) : poussières du centre d'une forme ronde, sans effet.
const SPECK: f64 = 0.05;

/// Réglages d'une gravure en V.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VCut {
    /// Angle complet de la pointe (degrés).
    pub angle: f64,
    /// Rayon de la fraise en haut de ses tranchants.
    pub radius: f64,
    pub start_depth: f64,
    /// Profondeur à ne pas dépasser : au-delà, le fond est plat.
    pub max_depth: f64,
    pub stepdown: f64,
    pub stepover: f64,
    pub feed: f64,
    pub plunge: f64,
    /// Vider aussi le fond plat des parties larges.
    pub floor: bool,
    /// La matière est encore là au-dessus de `start_depth` (tampon d'une incrustation) : elle est
    /// enlevée d'abord, par passes.
    pub solid: bool,
}

impl VCut {
    fn tan(&self) -> f64 {
        (self.angle.clamp(5.0, 170.0) / 2.0).to_radians().tan()
    }

    /// Demi-largeur gravée à la profondeur permise.
    pub fn reach(&self) -> f64 {
        ((self.max_depth - self.start_depth).max(0.0) * self.tan()).min(self.radius)
    }
}

/// Point du milieu et distance aux bords.
type Node = (Vec2, f64);

/// Plus proche point du segment `s` et sa distance.
fn foot(s: (Vec2, Vec2), p: Vec2) -> (Vec2, f64) {
    let d = s.1 - s.0;
    let t = ((p - s.0).dot(d) / d.dot(d).max(1e-18)).clamp(0.0, 1.0);
    let q = s.0 + d * t;
    (q, (q - p).length())
}

/// Branches du milieu d'une région, et son point le plus large.
fn skeleton(edges: &[Vec<Vec2>]) -> Result<(Vec<Vec<Node>>, Option<Node>), String> {
    let snap = |p: &Vec2| ((p.x * UNITS).round() as i32, (p.y * UNITS).round() as i32);
    let mut segments: Vec<[i32; 4]> = Vec::new();
    for r in edges {
        let mut v: Vec<(i32, i32)> = r.iter().map(snap).collect();
        v.dedup();
        while v.len() > 1 && v[0] == v[v.len() - 1] {
            v.pop();
        }
        if v.len() >= 3 {
            segments.extend((0..v.len()).map(|i| (v[i], v[(i + 1) % v.len()])).map(|(a, b)| [a.0, a.1, b.0, b.1]));
        }
    }
    if segments.is_empty() {
        return Ok((Vec::new(), None));
    }
    let fail = |e: BvError| tf!("milieu de la forme introuvable ({e})");
    let d = Builder::<i32>::default().with_segments(segments.iter()).map_err(fail)?.build().map_err(fail)?;
    let mm = |x: i32, y: i32| Vec2::new(f64::from(x) / UNITS, f64::from(y) / UNITS);
    let source = |cell: CellIndex| -> Result<(Vec2, Vec2), BvError> {
        let c = d.cell(cell)?;
        let s = segments[c.source_index().usize()];
        let (a, b) = (mm(s[0], s[1]), mm(s[2], s[3]));
        Ok(if c.contains_segment() {
            (a, b)
        } else if c.contains_segment_startpoint() {
            (a, a)
        } else {
            (b, b)
        })
    };
    let mut widest: Option<Node> = None;
    let mut kept: Vec<(usize, usize, Vec<Node>)> = Vec::new();
    for e in d.edges() {
        let twin = e.twin().map_err(fail)?;
        if e.id().usize() > twin.usize() || !e.is_primary() {
            continue;
        }
        let (Some(v0), Some(v1)) = (e.vertex0(), d.edge(twin).map_err(fail)?.vertex0()) else { continue };
        let at = |v: VertexIndex| d.vertex(v).map(|v| Vec2::new(v.x() / UNITS, v.y() / UNITS));
        let (a, b) = (at(v0).map_err(fail)?, at(v1).map_err(fail)?);
        let (s, t) = (source(e.cell().map_err(fail)?).map_err(fail)?, source(d.edge(twin).map_err(fail)?.cell().map_err(fail)?).map_err(fail)?);
        let point = |s: (Vec2, Vec2)| (s.0 - s.1).length() < 1e-9;
        let length = (b - a).length();
        let n = if point(s) || point(t) { (length / SAMPLE).ceil().clamp(1.0, 400.0) as usize } else { 1 };
        let pts: Vec<Vec2> = (0..=n).map(|i| a + (b - a) * (i as f64 / n as f64)).collect();
        // arc de parabole entre un point et un segment : à égale distance des deux
        let pts: Vec<Vec2> = if point(s) != point(t) {
            let (focus, line) = if point(s) { (s.0, t) } else { (t.0, s) };
            let u = (line.1 - line.0) * (1.0 / (line.1 - line.0).length().max(1e-12));
            let f = focus - line.0;
            let (along, up) = (f.dot(u), f - u * f.dot(u));
            let h = up.length();
            if h < 1e-9 {
                pts
            } else {
                pts.iter()
                    .map(|p| {
                        let x = (*p - line.0).dot(u);
                        line.0 + u * x + up * (((x - along).powi(2) + h * h) / (2.0 * h * h))
                    })
                    .collect()
            }
        } else {
            pts
        };
        let mid = if n == 1 { (a + b) * 0.5 } else { pts[n / 2] };
        if !contains(edges, mid) {
            continue;
        }
        let nodes: Vec<Node> = pts.iter().map(|p| (*p, foot(s, *p).1.min(foot(t, *p).1))).collect();
        for q in &nodes {
            if widest.is_none_or(|w| q.1 > w.1) {
                widest = Some(*q);
            }
        }
        let (p, q) = (foot(s, mid).0 - mid, foot(t, mid).0 - mid);
        if length > 1e-9 && p.cross(q).abs().atan2(p.dot(q)) > SPREAD {
            kept.push((v0.usize(), v1.usize(), nodes));
        }
    }
    let mut paths = chains(kept);
    paths.retain(|p| p.windows(2).map(|w| (w[1].0 - w[0].0).length()).sum::<f64>() > SPECK);
    Ok((paths, widest))
}

/// Enchaîne les branches qui se touchent en trajets aussi longs et droits que possible.
fn chains(edges: Vec<(usize, usize, Vec<Node>)>) -> Vec<Vec<Node>> {
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, (a, b, _)) in edges.iter().enumerate() {
        at.entry(*a).or_default().push(i);
        at.entry(*b).or_default().push(i);
    }
    let mut used = vec![false; edges.len()];
    let mut out = Vec::new();
    // d'abord depuis les bouts, puis ce qui reste (boucles)
    let mut starts: Vec<(usize, usize)> = edges.iter().enumerate().flat_map(|(i, e)| [(e.0, i), (e.1, i)]).filter(|(v, _)| at.get(v).is_some_and(|l| l.len() == 1)).collect();
    starts.extend(edges.iter().enumerate().map(|(i, e)| (e.0, i)));
    for (start, first) in starts {
        if used[first] {
            continue;
        }
        let (mut here, mut next) = (start, Some(first));
        let mut path: Vec<Node> = Vec::new();
        while let Some(i) = next {
            used[i] = true;
            let (a, b, nodes) = &edges[i];
            let ahead = *a == here;
            let step: Vec<Node> = if ahead { nodes.clone() } else { nodes.iter().rev().copied().collect() };
            path.extend(step.into_iter().skip(usize::from(!path.is_empty())));
            here = if ahead { *b } else { *a };
            let dir = |p: Vec2, q: Vec2| (q - p) * (1.0 / (q - p).length().max(1e-12));
            let n = path.len();
            let going = dir(path[n - 2].0, path[n - 1].0);
            next = at.get(&here).into_iter().flatten().copied().filter(|j| !used[*j]).max_by(|x, y| {
                let turn = |j: usize| {
                    let (a, _, v) = &edges[j];
                    if *a == here { dir(v[0].0, v[1].0) } else { dir(v[v.len() - 1].0, v[v.len() - 2].0) }.dot(going)
                };
                turn(*x).total_cmp(&turn(*y))
            });
        }
        out.push(path);
    }
    out
}

/// Parties d'un trajet plus larges que `lo`, coupées à `lo` exactement, la largeur bornée à `hi`.
fn between(path: &[Node], lo: f64, hi: f64) -> Vec<Vec<Node>> {
    let mut out: Vec<Vec<Node>> = Vec::new();
    let mut now: Vec<Node> = Vec::new();
    let cross = |a: Node, b: Node, r: f64| (a.0 + (b.0 - a.0) * ((r - a.1) / (b.1 - a.1)), r);
    for (i, &p) in path.iter().enumerate() {
        if i > 0 {
            let q = path[i - 1];
            // croisements de `lo` et `hi`, dans l'ordre du parcours
            let mut cuts: Vec<f64> = [lo, hi].into_iter().filter(|r| (q.1 < *r) != (p.1 < *r) && (q.1 - p.1).abs() > 1e-9).collect();
            if q.1 > p.1 {
                cuts.reverse();
            }
            for r in cuts {
                let c = cross(q, p, r);
                now.push(c);
                if r == lo && p.1 < lo {
                    out.push(std::mem::take(&mut now));
                }
            }
        }
        if p.1 >= lo {
            now.push((p.0, p.1.min(hi)));
        }
    }
    out.push(now);
    out.retain(|v| v.len() > 1);
    out
}

/// Gravure en V des régions.
pub fn vcarve(h: Heights, regions: &[MultiPolygon<f64>], v: &VCut, warnings: &mut Vec<String>) -> Vec<Step> {
    let tan = v.tan();
    let reach = v.reach();
    if reach <= 1e-3 {
        warnings.push(t!("profondeur nulle : rien à graver").to_owned());
        return Vec::new();
    }
    let end = v.start_depth + reach / tan;
    let levels = depth_levels(v.start_depth, end, v.stepdown);
    let mut pen = Pen::new(h);
    let mut wide = 0usize;
    for region in regions {
        let edges = rings(region);
        let (paths, widest) = match skeleton(&edges) {
            Ok(s) => s,
            Err(e) => {
                warnings.push(e);
                continue;
            }
        };
        // forme ronde : un seul point, le plus large
        let paths = if paths.is_empty() { widest.map(|w| vec![w, w]).into_iter().collect() } else { paths };
        let flat = widest.is_some_and(|w| w.1 > reach + 1e-3);
        wide += usize::from(flat && !v.floor);
        if v.solid && v.start_depth > 0.0 {
            // la fraise relevée reste dans la matière que la dernière passe enlève
            let mut top = 0.0;
            for d in depth_levels(0.0, v.start_depth, v.stepdown) {
                let here = pen.position().map_or(Vec2::ZERO, |p| p.xy());
                for p in nearest_order(paths.clone(), here, |p| p[0].0) {
                    pen.approach(p[0].0);
                    pen.plunge(-d, v.plunge);
                    for n in &p[1..] {
                        pen.feed(Vec3::new(n.0.x, n.0.y, -d), v.feed);
                    }
                }
                pen.lift();
                let cut = Cut { tool_radius: 0.01, start_depth: top, end_depth: d, stepdown: v.stepdown, feed: v.feed, plunge: v.plunge, climb: false, leave: 0.0 };
                pen.steps.extend(pocket(h, std::slice::from_ref(region), &cut, v.stepover, Clearing::Rings, Some(&Lead::default()), &mut Vec::new()));
                top = d;
            }
        }
        let mut above = v.start_depth;
        for d in &levels {
            let (lo, hi) = ((above - v.start_depth) * tan, (d - v.start_depth) * tan);
            let mut parts: Vec<Vec<Node>> = paths.iter().flat_map(|p| between(p, lo, hi)).collect();
            if flat {
                // le fond plat est fait par les tours : inutile d'y suivre le milieu
                parts.retain(|p| p.iter().any(|n| n.1 < reach - 1e-6));
            }
            let here = pen.position().map_or(Vec2::ZERO, |p| p.xy());
            for mut p in nearest_order(parts, here, |p| p[0].0) {
                let near = pen.position().map_or(Vec2::ZERO, |q| q.xy());
                if (p[p.len() - 1].0 - near).length() < (p[0].0 - near).length() {
                    p.reverse();
                }
                let z = |r: f64| -(v.start_depth + r / tan);
                pen.approach(p[0].0);
                pen.plunge(z(p[0].1), v.plunge);
                let mut last = p[0];
                for n in &p[1..] {
                    let (dz, run) = (z(last.1) - z(n.1), (n.0 - last.0).length());
                    let feed = if dz > 1e-9 { v.feed.min(v.plunge * dz.hypot(run) / dz) } else { v.feed };
                    pen.feed(Vec3::new(n.0.x, n.0.y, z(n.1)), feed);
                    last = *n;
                }
            }
            above = *d;
        }
        pen.lift();
        if flat && v.floor {
            let cut = Cut { tool_radius: reach, start_depth: v.start_depth, end_depth: end, stepdown: v.stepdown, feed: v.feed, plunge: v.plunge, climb: false, leave: 0.0 };
            pen.steps.extend(pocket(h, std::slice::from_ref(region), &cut, v.stepover, Clearing::Rings, Some(&Lead::default()), &mut Vec::new()));
        }
    }
    if wide > 0 {
        warnings.push(tf!("{wide} forme(s) trop large(s) pour la profondeur : le milieu reste en relief"));
    }
    pen.lift();
    pen.steps
}

/// Réglages d'un chanfrein fait à la fraise en V.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chamfer {
    /// Angle complet de la pointe (degrés) et rayon de la fraise.
    pub angle: f64,
    pub radius: f64,
    /// Largeur du chanfrein, vu de dessus.
    pub width: f64,
    /// Descente supplémentaire : la pointe, qui coupe mal, reste sous l'arête.
    pub tip: f64,
    pub start_depth: f64,
    pub stepdown: f64,
    pub feed: f64,
    pub plunge: f64,
}

impl Chamfer {
    fn tan(&self) -> f64 {
        (self.angle.clamp(5.0, 170.0) / 2.0).to_radians().tan()
    }

    /// Profondeur de la pointe.
    pub fn depth(&self) -> f64 {
        self.start_depth + self.width / self.tan() + self.tip
    }
}

/// Chanfreine l'arête des contours fermés. `side` : côté où passe la fraise ; absent, un contour
/// dans un autre est pris pour un trou.
pub fn chamfer(h: Heights, contours: &[&Contour], side: Option<Side>, c: &Chamfer, warnings: &mut Vec<String>) -> Vec<Step> {
    let closed: Vec<&Contour> = contours.iter().copied().filter(|c| c.closed && c.points.len() >= 3).collect();
    let nested = |i: usize| {
        let (me, p) = (closed[i].signed_area().abs(), closed[i].points[0]);
        closed.iter().enumerate().filter(|(j, o)| *j != i && o.signed_area().abs() > me && o.contains(p)).count()
    };
    let auto = |i: usize| if nested(i) % 2 == 0 { Side::Outside } else { Side::Inside };
    let items: Vec<(&Contour, Side)> = closed.iter().enumerate().map(|(i, c)| (*c, side.unwrap_or_else(|| auto(i)))).collect();
    let away = c.tip * c.tan();
    if c.width + away > c.radius + 1e-6 {
        warnings.push(tf!("chanfrein de {:.2} mm trop large pour cette fraise : {:.2} mm au plus", c.width, (c.radius - away).max(0.0)));
    }
    let cut = Cut { tool_radius: away, start_depth: c.start_depth, end_depth: c.depth(), stepdown: c.stepdown, feed: c.feed, plunge: c.plunge, climb: false, leave: 0.0 };
    profile(h, &items, &cut, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Move;
    use crate::ops::regions;

    const H: Heights = Heights { safe_z: 10.0, clear_z: 1.0, travel_z: 10.0 };
    const V: VCut = VCut { angle: 90.0, radius: 6.0, start_depth: 0.0, max_depth: 5.0, stepdown: 10.0, stepover: 0.5, feed: 800.0, plunge: 300.0, floor: true, solid: false };

    fn poly(p: &[(f64, f64)]) -> Contour {
        Contour { points: p.iter().map(|p| Vec2::new(p.0, p.1)).collect(), closed: true }
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Contour {
        poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
    }

    fn circle(x: f64, y: f64, r: f64, n: u32) -> Contour {
        Contour { points: (0..n).map(|i| std::f64::consts::TAU * f64::from(i) / f64::from(n)).map(|a| Vec2::new(x + r * a.cos(), y + r * a.sin())).collect(), closed: true }
    }

    fn cut(steps: &[Step]) -> Vec<Vec3> {
        steps.iter().filter_map(|s| if let Step::Move(Move::Feed(p, _)) = s { Some(*p) } else { None }).collect()
    }

    /// La pointe à 90° ne dépasse jamais le bord : profondeur au plus égale à la distance au bord.
    fn never_gouges(steps: &[Step], cs: &[Contour]) {
        let rings: Vec<_> = cs.iter().map(|c| crate::tabs::Ring::new(c.points.clone())).collect();
        let mut last: Option<Vec3> = None;
        for s in steps {
            let Step::Move(m) = s else { continue };
            let p = m.target();
            if let (Some(q), Move::Feed(..)) = (last, m) {
                for i in 0..=10 {
                    let c = q + (p - q) * (f64::from(i) / 10.0);
                    let d = rings.iter().map(|r| r.nearest(c.xy()).1).fold(f64::INFINITY, f64::min);
                    assert!(-c.z <= d + 0.02, "{c:?} à {d} du bord");
                }
            }
            last = Some(p);
        }
    }

    #[test]
    fn a_strip_is_cut_to_its_half_width_and_its_corners_stay_sharp() {
        let c = [rect(0.0, 0.0, 40.0, 6.0)];
        let mut w = Vec::new();
        let s = vcarve(H, &regions(&[&c[0]]), &V, &mut w);
        assert!(w.is_empty(), "{w:?}");
        never_gouges(&s, &c);
        let p = cut(&s);
        let low = p.iter().map(|p| p.z).fold(0.0, f64::min);
        assert!((low + 3.0).abs() < 0.01, "{low}");
        for (x, y) in [(0.0, 0.0), (40.0, 0.0), (40.0, 6.0), (0.0, 6.0)] {
            let up = p.iter().chain(&[]).any(|p| (p.xy() - Vec2::new(x, y)).length() < 0.01 && p.z.abs() < 0.01);
            let rapid = s.iter().any(|s| matches!(s, Step::Move(m) if (m.target().xy() - Vec2::new(x, y)).length() < 0.01));
            assert!(up || rapid, "coin {x},{y} pas atteint");
        }
    }

    /// Coupe dans la largeur d'une bande : le creux et le tampon retourné se touchent sur les
    /// flancs, avec le jeu voulu au fond.
    #[test]
    fn a_plug_fits_its_pocket() {
        let motif = rect(0.0, 0.0, 40.0, 12.0);
        let cadre = rect(-8.0, -8.0, 56.0, 28.0);
        // hauteur restante sous la pointe conique, au milieu de la longueur
        let releve = |steps: &[Step], y: f64| {
            let mut z = 0.0_f64;
            let mut last: Option<Vec3> = None;
            for s in steps {
                let Step::Move(m) = s else { continue };
                let p = m.target();
                if let (Some(q), Move::Feed(..)) = (last, m) {
                    for i in 0..=40 {
                        let c = q + (p - q) * (f64::from(i) / 40.0);
                        z = z.min(c.z + (c.xy() - Vec2::new(20.0, y)).length());
                    }
                }
                last = Some(p);
            }
            -z
        };
        let mut w = Vec::new();
        let creux = vcarve(H, &regions(&[&motif]), &VCut { max_depth: 3.0, stepover: 0.2, stepdown: 1.0, ..V }, &mut w);
        let tampon = vcarve(H, &regions(&[&motif, &cadre]), &VCut { start_depth: 2.7, max_depth: 4.2, stepover: 0.2, stepdown: 1.0, solid: true, ..V }, &mut w);
        assert!(w.is_empty(), "{w:?}");
        for y in [0.5, 1.0, 2.0, 2.6, 4.0, 6.0] {
            let (c, t) = (releve(&creux, y), 2.7 - releve(&tampon, y));
            let jeu = (c - t).max(0.0);
            let voulu = if y < 2.7 { 0.0 } else { y.min(3.0) - 2.7 };
            assert!((c - t - voulu).abs() < 0.12, "{y} : creux {c}, tampon {t}, jeu {jeu}");
        }
        assert!(releve(&tampon, -4.0) > 4.0);
        // chaque passe n'enlève pas plus qu'une passe
        let z: Vec<f64> = cut(&tampon).iter().map(|p| p.z).collect();
        assert!((z.first().copied().unwrap_or(0.0)) > -1.001);
    }

    #[test]
    fn round_shapes_have_no_useless_branches() {
        // disque : une seule plongée au centre
        let c = [circle(0.0, 0.0, 3.0, 72)];
        let mut w = Vec::new();
        let p = cut(&vcarve(H, &regions(&[&c[0]]), &V, &mut w));
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].xy().length() < 0.02 && (p[0].z + 3.0).abs() < 0.02, "{:?}", p[0]);
        // anneau : un tour au milieu, à profondeur constante
        let c = [circle(0.0, 0.0, 10.0, 180), circle(0.0, 0.0, 6.0, 180)];
        let s = vcarve(H, &regions(&[&c[0], &c[1]]), &V, &mut w);
        never_gouges(&s, &c);
        let p = cut(&s);
        assert!(p.iter().all(|p| (p.xy().length() - 8.0).abs() < 0.02 && (p.z + 2.0).abs() < 0.02));
        assert!(w.is_empty(), "{w:?}");
    }

    #[test]
    fn letters_with_concave_corners() {
        // un L et un trou : les branches courbes contournent les coins rentrants
        let c = [poly(&[(0.0, 0.0), (30.0, 0.0), (30.0, 8.0), (9.0, 8.0), (9.0, 40.0), (0.0, 40.0)]), rect(12.0, 3.0, 4.0, 2.0)];
        let refs: Vec<&Contour> = c.iter().collect();
        let mut w = Vec::new();
        for stepdown in [10.0, 1.0] {
            let s = vcarve(H, &regions(&refs), &VCut { stepdown, ..V }, &mut w);
            never_gouges(&s, &c);
            let low = cut(&s).iter().map(|p| p.z).fold(0.0, f64::min);
            assert!(low < -4.49, "{low}");
        }
        assert!(w.is_empty(), "{w:?}");
    }

    #[test]
    fn a_chamfer_runs_beside_the_edge() {
        // pièce de 40 percée d'un carré de 10 : la fraise passe autour de l'une, dans l'autre
        let cs = [rect(0.0, 0.0, 40.0, 40.0), rect(15.0, 15.0, 10.0, 10.0)];
        let refs: Vec<&Contour> = cs.iter().collect();
        let c = Chamfer { angle: 90.0, radius: 3.0, width: 1.0, tip: 0.5, start_depth: 0.0, stepdown: 5.0, feed: 600.0, plunge: 200.0 };
        assert!((c.depth() - 1.5).abs() < 1e-9);
        let mut w = Vec::new();
        let p = cut(&chamfer(H, &refs, None, &c, &mut w));
        assert!(w.is_empty(), "{w:?}");
        assert!(p.iter().all(|p| (p.z + 1.5).abs() < 1e-6));
        let near = |x: f64, y: f64| p.iter().any(|q| (q.x - x).abs() < 0.01 && (q.y - y).abs() < 0.6);
        assert!(near(-0.5, 0.0) && near(40.5, 0.0) && near(15.5, 15.5) && near(24.5, 15.5));
        // tout dedans, au choix ; et une fraise trop petite est signalée
        let p = cut(&chamfer(H, &refs[..1], Some(Side::Inside), &Chamfer { width: 2.8, ..c }, &mut w));
        assert!(p.iter().all(|p| p.x > 0.49 && p.x < 39.51));
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn wide_shapes_get_a_flat_floor() {
        let c = [rect(0.0, 0.0, 30.0, 20.0)];
        let v = VCut { max_depth: 2.0, ..V };
        let mut w = Vec::new();
        let s = vcarve(H, &regions(&[&c[0]]), &v, &mut w);
        never_gouges(&s, &c);
        let p = cut(&s);
        assert!(p.iter().all(|p| p.z > -2.001));
        // bord du fond à 2 mm de la paroi, et milieu vidé
        assert!(p.iter().any(|p| (p.y - 2.0).abs() < 0.01 && (p.z + 2.0).abs() < 0.001));
        assert!(p.iter().any(|p| (p.y - 10.0).abs() < 0.6 && (p.z + 2.0).abs() < 0.001));
        assert!(w.is_empty());
        vcarve(H, &regions(&[&c[0]]), &VCut { floor: false, ..v }, &mut w);
        assert_eq!(w.len(), 1);
    }
}
