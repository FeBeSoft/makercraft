//! Lecture des dessins SVG (Inkscape, Illustrator...) en tracés à poser sur le dessin (t157).
//!
//! Le SVG est lu par `usvg`, qui résout les transformations, les unités et les formes simples
//! (rectangles, cercles...) en chemins. Les courbes sont découpées en segments assez courts pour
//! l'usinage. Les textes ne sont pas lus : les passer en chemins dans le logiciel de dessin.
//! Un groupe de premier niveau (un calque Inkscape) donne un contour à son nom.

use makercraft_langue::tf;
use makercraft_geom::Vec2;
use usvg::tiny_skia_path::{PathSegment, Point};

use crate::text::Stroke;

/// Pixels SVG (96 par pouce) en millimètres.
const MM_PAR_PX: f64 = 25.4 / 96.0;
/// Écart toléré entre une courbe et ses segments (mm).
const TOLERANCE: f64 = 0.02;

/// Un dessin SVG lu : tracés par contour, en mm, Y vers le haut, origine au coin bas gauche
/// de la page.
#[derive(Debug, Clone, Default)]
pub struct DessinSvg {
    pub calques: Vec<(String, Vec<Stroke>)>,
    /// Largeur et hauteur de la page (mm).
    pub page: (f64, f64),
    /// Éléments laissés de côté (images, et textes quand ils sont signalés).
    pub ignores: usize,
}

pub fn lire(data: &[u8]) -> Result<DessinSvg, String> {
    let tree = usvg::Tree::from_data(data, &usvg::Options::default()).map_err(|e| tf!("SVG illisible : {e}"))?;
    let h = f64::from(tree.size().height()) * MM_PAR_PX;
    let mut d = DessinSvg { page: (f64::from(tree.size().width()) * MM_PAR_PX, h), ..DessinSvg::default() };
    calques(tree.root(), h, &mut d);
    d.calques.retain(|(_, v)| !v.is_empty());
    Ok(d)
}

/// Premier niveau du dessin : un groupe nommé donne un contour ; un groupe sans nom (celui que
/// `usvg` ajoute pour la viewBox, par exemple) est traversé.
fn calques(g: &usvg::Group, h: f64, d: &mut DessinSvg) {
    for n in g.children() {
        match n {
            usvg::Node::Group(g) if g.id().trim().is_empty() => calques(g, h, d),
            usvg::Node::Group(g) => {
                let mut v = Vec::new();
                parcourir(g, h, &mut v, &mut d.ignores);
                ajouter(&mut d.calques, g.id().trim().to_owned(), v);
            }
            autre => {
                let mut v = Vec::new();
                noeud(autre, h, &mut v, &mut d.ignores);
                ajouter(&mut d.calques, "SVG".to_owned(), v);
            }
        }
    }
}

fn ajouter(calques: &mut Vec<(String, Vec<Stroke>)>, nom: String, v: Vec<Stroke>) {
    if v.is_empty() {
        return;
    }
    match calques.iter_mut().find(|(n, _)| *n == nom) {
        Some((_, w)) => w.extend(v),
        None => calques.push((nom, v)),
    }
}

fn parcourir(g: &usvg::Group, h: f64, out: &mut Vec<Stroke>, ignores: &mut usize) {
    for n in g.children() {
        noeud(n, h, out, ignores);
    }
}

fn noeud(n: &usvg::Node, h: f64, out: &mut Vec<Stroke>, ignores: &mut usize) {
    match n {
        usvg::Node::Group(g) => parcourir(g, h, out, ignores),
        usvg::Node::Path(p) => {
            if p.is_visible() {
                chemin(p.data(), p.abs_transform(), h, out);
            }
        }
        _ => *ignores += 1,
    }
}

/// Découpe un chemin en tracés (un par sous-chemin), en mm.
fn chemin(data: &usvg::tiny_skia_path::Path, t: usvg::Transform, h: f64, out: &mut Vec<Stroke>) {
    let mm = |p: Point| {
        let mut q = p;
        t.map_point(&mut q);
        Vec2::new(f64::from(q.x) * MM_PAR_PX, h - f64::from(q.y) * MM_PAR_PX)
    };
    let mut cur: Vec<Vec2> = Vec::new();
    let mut dernier = Point::zero();
    for s in data.segments() {
        match s {
            PathSegment::MoveTo(p) => {
                fin(&mut cur, false, out);
                cur.push(mm(p));
                dernier = p;
            }
            PathSegment::LineTo(p) => {
                cur.push(mm(p));
                dernier = p;
            }
            PathSegment::QuadTo(c, p) => {
                let (a, b, e) = (mm(dernier), mm(c), mm(p));
                let n = pas(&[a, b, e]);
                for i in 1..=n {
                    let u = i as f64 / n as f64;
                    let v = 1.0 - u;
                    cur.push(a * (v * v) + b * (2.0 * u * v) + e * (u * u));
                }
                dernier = p;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let (a, b, c, e) = (mm(dernier), mm(c1), mm(c2), mm(p));
                let n = pas(&[a, b, c, e]);
                for i in 1..=n {
                    let u = i as f64 / n as f64;
                    let v = 1.0 - u;
                    cur.push(a * (v * v * v) + b * (3.0 * u * v * v) + c * (3.0 * u * u * v) + e * (u * u * u));
                }
                dernier = p;
            }
            PathSegment::Close => fin(&mut cur, true, out),
        }
    }
    fin(&mut cur, false, out);
}

/// Termine le sous-chemin en cours.
fn fin(cur: &mut Vec<Vec2>, closed: bool, out: &mut Vec<Stroke>) {
    if closed && cur.len() > 2 && cur.first().zip(cur.last()).is_some_and(|(a, b)| (*a - *b).length() < 1e-9) {
        cur.pop();
    }
    if cur.len() >= 2 {
        out.push(Stroke { points: std::mem::take(cur), closed });
    } else {
        cur.clear();
    }
}

/// Nombre de segments d'une courbe d'après la longueur de son polygone de contrôle.
fn pas(ctrl: &[Vec2]) -> usize {
    let l: f64 = ctrl.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    ((l / (8.0 * TOLERANCE).sqrt()).sqrt() * 2.0).ceil().clamp(2.0, 256.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">
        <g id="Pieces"><rect x="10" y="10" width="20" height="10"/></g>
        <g id="Trous"><circle cx="70" cy="25" r="5"/></g>
        <text x="1" y="1">non lu</text>
    </svg>"#;

    #[test]
    fn layers_shapes_and_millimetres_are_kept() {
        let d = lire(PAGE.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert!((d.page.0 - 100.0).abs() < 1e-3 && (d.page.1 - 50.0).abs() < 1e-3, "{:?}", d.page);
        let noms: Vec<&str> = d.calques.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(noms, ["Pieces", "Trous"]);
        let r = &d.calques[0].1[0];
        assert!(r.closed && r.points.len() == 4, "{r:?}");
        let (xs, ys): (Vec<f64>, Vec<f64>) = r.points.iter().map(|p| (p.x, p.y)).unzip();
        let (x0, x1) = (xs.iter().copied().fold(f64::MAX, f64::min), xs.iter().copied().fold(f64::MIN, f64::max));
        let (y0, y1) = (ys.iter().copied().fold(f64::MAX, f64::min), ys.iter().copied().fold(f64::MIN, f64::max));
        // Y retourné : le haut de la page SVG est en haut du dessin
        assert!((x0 - 10.0).abs() < 1e-3 && (x1 - 30.0).abs() < 1e-3 && (y0 - 30.0).abs() < 1e-3 && (y1 - 40.0).abs() < 1e-3, "{x0} {x1} {y0} {y1}");
        let c = &d.calques[1].1[0];
        assert!(c.closed && c.points.len() > 12);
        assert!(c.points.iter().all(|p| ((p.x - 70.0).hypot(p.y - 25.0) - 5.0).abs() < 0.05));
        // le texte n'est pas lu (au plus signalé)
        assert!(d.ignores <= 1);
    }

    #[test]
    fn a_broken_file_is_refused() {
        assert!(lire(b"<svg").is_err());
    }
}
