//! Pièces d'un dessin : un contour extérieur et tout ce qu'il contient (trous, poches, gravures,
//! points), pour les déplacer et les copier d'un bloc. Sert à l'imbrication.

use makercraft_langue::{t, tf};
use cadcraft_doc as doc;
use cadcraft_geom as cgeom;
use geo::{Area, BooleanOps, BoundingRect, Contains, ConvexHull, Coord, Intersects, LineString, MultiPoint, Point, Polygon};
use makercraft_geom::Vec2;

use crate::sketch::{Sketch, is_reference_layer};

/// Finesse du découpage des courbes (mm).
const FINE: f64 = 0.02;

/// Une pièce du dessin.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Calque du contour extérieur.
    pub layer: String,
    /// Contour extérieur, fermé.
    pub outline: Vec<Vec2>,
    /// Objets de la pièce, contour compris.
    pub handles: Vec<doc::Handle>,
}

impl Piece {
    pub fn size(&self) -> [f64; 2] {
        let (lo, hi) = self.outline.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), p| ([l[0].min(p.x), l[1].min(p.y)], [h[0].max(p.x), h[1].max(p.y)]));
        [hi[0] - lo[0], hi[1] - lo[1]]
    }
}

/// Déplacement d'un exemplaire : tourner de `angle` degrés autour de l'origine, puis déplacer.
pub type Move = (f64, Vec2);

fn polygon(p: &[Vec2]) -> Polygon<f64> {
    Polygon::new(LineString::from(p.iter().map(|q| Coord { x: q.x, y: q.y }).collect::<Vec<_>>()), Vec::new())
}

/// Objet du dessin : ses surfaces fermées et tous ses points.
struct Object {
    handle: doc::Handle,
    layer: String,
    areas: Vec<Polygon<f64>>,
    points: Vec<Vec2>,
}

impl Sketch {
    /// Pièces du dessin, de la plus grande à la plus petite, et nombre d'objets hors de toute
    /// pièce (tracés ouverts, texte isolé). Deux contours qui se touchent ou se contiennent sont
    /// de la même pièce. Erreur si une pièce a un objet verrouillé ou caché : il resterait en place.
    pub fn pieces(&self) -> Result<(Vec<Piece>, usize), String> {
        let Some(d) = self.drawing() else { return Ok((Vec::new(), 0)) };
        let objects: Vec<Object> = d
            .model
            .iter()
            .filter(|e| !is_reference_layer(&e.common.layer))
            .map(|e| {
                let paths = self.paths_of(e.handle, FINE);
                let areas = paths.iter().filter(|p| p.closed).map(|p| polygon(&p.points)).filter(|p| p.unsigned_area() > 1e-3).collect();
                let mut points: Vec<Vec2> = paths.into_iter().flat_map(|p| p.points).collect();
                if points.is_empty() {
                    // point de perçage, texte : leur point d'insertion
                    points.extend(e.kind.prims().into_iter().filter_map(|p| if let doc::Prim::Point(q) = p { Some(Vec2::new(q.x, q.y)) } else { None }));
                }
                Object { handle: e.handle, layer: e.common.layer.clone(), areas, points }
            })
            .collect();

        // contours liés : ils se touchent, se croisent ou se contiennent
        let shapes: Vec<(usize, &Polygon<f64>)> = objects.iter().enumerate().flat_map(|(i, o)| o.areas.iter().map(move |a| (i, a))).collect();
        let boxes: Vec<Option<geo::Rect<f64>>> = shapes.iter().map(|s| s.1.bounding_rect()).collect();
        let mut group: Vec<usize> = (0..objects.len()).collect();
        for i in 0..shapes.len() {
            for j in 0..i {
                let (a, b) = (shapes[i].0, shapes[j].0);
                if group[a] == group[b] {
                    continue;
                }
                let near = boxes[i].zip(boxes[j]).is_some_and(|(p, q)| p.intersects(&q));
                if near && shapes[i].1.intersects(shapes[j].1) {
                    let (from, to) = (group[a], group[b]);
                    group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
                }
            }
        }

        let mut out: Vec<Piece> = Vec::new();
        let mut taken = vec![false; objects.len()];
        for g in 0..objects.len() {
            let members: Vec<usize> = (0..objects.len()).filter(|i| group[*i] == g && !objects[*i].areas.is_empty()).collect();
            let Some((first, rest)) = members.split_first() else { continue };
            let largest = |i: &usize| objects[*i].areas.iter().map(Area::unsigned_area).fold(0.0, f64::max);
            let main = rest.iter().fold(*first, |m, i| if largest(i) > largest(&m) { *i } else { m });
            let mut all = members.iter().flat_map(|i| &objects[*i].areas);
            let Some(one) = all.next() else { continue };
            let union = all.fold(geo::MultiPolygon::new(vec![one.clone()]), |u, a| u.union(a));
            let outer: Vec<Polygon<f64>> = union.into_iter().map(|p| Polygon::new(p.exterior().clone(), Vec::new())).collect();
            let mut handles: Vec<doc::Handle> = Vec::new();
            let mut beyond: Vec<Point<f64>> = Vec::new();
            for (i, o) in objects.iter().enumerate() {
                let inside = |p: &Vec2| outer.iter().any(|a| a.intersects(&Point::new(p.x, p.y)));
                if !members.contains(&i) && (taken[i] || !o.areas.is_empty() || !o.points.iter().any(inside)) {
                    continue;
                }
                taken[i] = true;
                handles.push(o.handle);
                if o.areas.is_empty() || o.points.iter().any(|p| !inside(p)) {
                    beyond.extend(o.points.iter().filter(|p| !inside(p)).map(|p| Point::new(p.x, p.y)));
                }
            }
            // un tracé qui sort du contour, ou plusieurs surfaces : l'enveloppe de l'ensemble
            let alone = outer.len() == 1 && beyond.iter().all(|p| outer[0].contains(p) || near_edge(&outer[0], *p));
            let shape = match outer.first() {
                Some(p) if alone => p.clone(),
                _ => {
                    beyond.extend(outer.iter().flat_map(|p| p.exterior().points()));
                    MultiPoint::new(beyond).convex_hull()
                }
            };
            let mut outline: Vec<Vec2> = shape.exterior().points().map(|p| Vec2::new(p.x(), p.y())).collect();
            outline.pop();
            if self.editable(&handles).len() != handles.len() {
                return Err(tf!("La pièce du contour « {} » a des objets verrouillés ou cachés : les déverrouiller et tout afficher avant d'imbriquer", objects[main].layer));
            }
            out.push(Piece { layer: objects[main].layer.clone(), outline, handles });
        }
        out.sort_by(|a, b| polygon(&b.outline).unsigned_area().total_cmp(&polygon(&a.outline).unsigned_area()));
        Ok((out, taken.iter().filter(|t| !**t).count()))
    }

    /// Déplace des groupes d'objets, en une seule étape d'annulation : le premier déplacement
    /// vaut pour les objets eux-mêmes, les suivants pour des copies. Renvoie tous les objets.
    pub fn place(&mut self, label: &str, groups: &[(Vec<doc::Handle>, Vec<Move>)]) -> Result<Vec<doc::Handle>, String> {
        let selection = self.session.selection();
        let st = self.session.state_mut().map_err(|e| e.to_string())?;
        let snap = cadcraft_engine::Snapshot { label: label.into(), doc: st.doc.clone(), selection };
        let mut next = st.doc.clone();
        let d = std::sync::Arc::make_mut(&mut next);
        let matrix = |m: &Move| cgeom::Mat3::translate(cgeom::Vec2::new(m.1.x, m.1.y)).then_before(cgeom::Mat3::rotate(m.0.to_radians()));
        let mut out = Vec::new();
        for (handles, moves) in groups {
            let Some((first, copies)) = moves.split_first() else { continue };
            for h in handles {
                let Some(e) = d.model.get(*h).map(|e| (e.common.clone(), e.kind.clone())) else { return Err(t!("objet introuvable").to_owned()) };
                for m in copies {
                    let mut kind = e.1.clone();
                    kind.transform(&matrix(m));
                    out.push(d.add(&doc::Space::Model, e.0.clone(), kind).map_err(|e| e.to_string())?);
                }
                d.model.modify(*h, |e| e.kind.transform(&matrix(first)));
                out.push(*h);
            }
        }
        st.doc = next;
        st.push_undo(snap);
        st.revision += 1;
        Ok(out)
    }
}

/// Point posé sur le bord, aux arrondis près.
fn near_edge(p: &Polygon<f64>, q: Point<f64>) -> bool {
    use geo::{Distance, Euclidean};
    Euclidean.distance(p, &q) < FINE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Stroke;

    fn add(s: &mut Sketch, layer: &str, v: &[(f64, f64)], closed: bool) -> doc::Handle {
        let t = Stroke { points: v.iter().map(|p| Vec2::new(p.0, p.1)).collect(), closed };
        s.add_strokes("essai", layer, &[t]).unwrap_or_else(|e| panic!("{e}"))[0]
    }

    fn square(x: f64, y: f64, a: f64) -> [(f64, f64); 4] {
        [(x, y), (x + a, y), (x + a, y + a), (x, y + a)]
    }

    #[test]
    fn a_piece_takes_what_it_contains() {
        let mut s = Sketch::new();
        let big = add(&mut s, "Contour", &square(0.0, 0.0, 50.0), true);
        let hole = add(&mut s, "Trou", &square(10.0, 10.0, 5.0), true);
        let line = add(&mut s, "Gravure", &[(20.0, 20.0), (40.0, 20.0)], false);
        let small = add(&mut s, "Contour", &square(100.0, 0.0, 20.0), true);
        add(&mut s, "Gravure", &[(200.0, 0.0), (210.0, 0.0)], false);
        add(&mut s, "Cotes", &square(0.0, 0.0, 500.0), true);
        let (p, out) = s.pieces().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.iter().map(|p| p.handles.clone()).collect::<Vec<_>>(), [vec![big, hole, line], vec![small]]);
        assert_eq!((p[0].layer.as_str(), p[0].size(), out), ("Contour", [50.0, 50.0], 1));
    }

    #[test]
    fn a_stroke_that_sticks_out_widens_the_piece() {
        let mut s = Sketch::new();
        add(&mut s, "Contour", &square(0.0, 0.0, 50.0), true);
        add(&mut s, "Gravure", &[(20.0, 20.0), (70.0, 20.0)], false);
        // deux contours qui se croisent : une seule pièce, de leur forme réunie
        add(&mut s, "Contour", &square(100.0, 0.0, 20.0), true);
        add(&mut s, "Contour", &square(110.0, 10.0, 20.0), true);
        let (p, out) = s.pieces().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((p.len(), out), (2, 0));
        assert_eq!((p[0].size(), p[1].size(), p[1].outline.len()), ([70.0, 50.0], [30.0, 30.0], 8));
    }

    #[test]
    fn a_hidden_or_locked_object_stops_everything() {
        let mut s = Sketch::new();
        add(&mut s, "Contour", &square(0.0, 0.0, 50.0), true);
        add(&mut s, "Trou", &square(10.0, 10.0, 5.0), true);
        let st = s.session.state_mut().unwrap_or_else(|e| panic!("{e}"));
        for l in std::sync::Arc::make_mut(&mut st.doc).layers.iter_mut().filter(|l| l.name == "Trou") {
            l.locked = true;
        }
        assert!(s.pieces().is_err_and(|e| e.contains("Contour")));
    }

    #[test]
    fn copies_are_placed_and_undone_at_once() {
        let mut s = Sketch::new();
        let a = add(&mut s, "Contour", &[(0.0, 0.0), (40.0, 0.0), (40.0, 10.0), (0.0, 10.0)], true);
        let hs = s.place("Imbriquer", &[(vec![a], vec![(90.0, Vec2::new(15.0, 5.0)), (0.0, Vec2::new(20.0, 5.0))])]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(hs.len(), 2);
        let (p, _) = s.pieces().unwrap_or_else(|e| panic!("{e}"));
        let mut sizes: Vec<[i64; 2]> = p.iter().map(|p| p.size().map(|v| v.round() as i64)).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [[10, 40], [40, 10]]);
        let b = s.bounds();
        assert!((b.min.x - 5.0).abs() < 1e-9 && (b.max.x - 60.0).abs() < 1e-9, "{b:?}");
        assert!(s.session.undo().is_ok());
        assert_eq!(s.objects(), 1);
        assert!((s.bounds().max.x - 40.0).abs() < 1e-9);
    }
}
