//! Trou fait à la fraise droite par interpolation circulaire : la fraise tourne autour de l'axe
//! du trou au lieu d'y plonger. Une ébauche par niveaux laisse un peu de matière sur le rayon,
//! puis une hélice de finition descend le long de la paroi jusqu'au fond. Une fraisure (cône
//! pour vis à tête conique) se fait de la même façon, avec la même fraise : l'hélice de finition
//! y descend à petit pas, chaque tour laissant une marche plus fine.

use makercraft_geom::{Vec2, Vec3};

use crate::{Heights, Pen, Step, depth_levels, equal_step};

/// Forme d'un trou : un cylindre, avec ou sans fraisure en haut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hole {
    pub center: Vec2,
    /// Rayon du trou droit (mm).
    pub radius: f64,
    /// Fraisure : rayon au départ et tangente du demi-angle du cône.
    pub cone: Option<(f64, f64)>,
}

impl Hole {
    /// Rayon du trou à `d` mm sous le départ.
    pub fn radius_at(&self, d: f64) -> f64 {
        match self.cone {
            Some((top, t)) => (top - d.max(0.0) * t).max(self.radius),
            None => self.radius,
        }
    }

    /// Profondeur sous le départ où la fraisure rejoint le trou droit (0 sans fraisure).
    pub fn cone_end(&self) -> f64 {
        self.cone.filter(|(_, t)| *t > 1e-6).map_or(0.0, |(top, t)| ((top - self.radius) / t).max(0.0))
    }
}

/// Réglages de l'interpolation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bore {
    pub tool_radius: f64,
    /// Profondeurs (positives) du départ et du fond, et pas de l'ébauche.
    pub start_depth: f64,
    pub end_depth: f64,
    pub stepdown: f64,
    /// Écart entre deux tours de l'ébauche quand le trou est large (mm).
    pub stepover: f64,
    pub feed: f64,
    pub plunge: f64,
    /// Matière laissée sur le rayon par l'ébauche ; 0 : pas de finition.
    pub finish_stock: f64,
    /// Pas de l'hélice de finition dans la fraisure (mm par tour).
    pub cone_pitch: f64,
}

/// Trous à la fraise droite : ébauche puis finition, trou par trou.
pub fn bore(h: Heights, holes: &[Hole], b: &Bore, warnings: &mut Vec<String>) -> Vec<Step> {
    let mut pen = Pen::new(h);
    let r = b.tool_radius.max(0.01);
    let (mut small, mut stock) = (0, false);
    for hole in holes {
        if hole.radius < r - 1e-6 {
            small += 1;
            continue;
        }
        let leave = b.finish_stock.max(0.0);
        if leave > 0.0 && hole.radius - r - leave < 0.0 {
            stock = true;
        }
        rough(&mut pen, hole, b, r, leave);
        if leave > 0.0 {
            pen.steps.push(Step::Comment("finition".to_owned()));
            finish(&mut pen, hole, b, r);
        }
    }
    if small > 0 {
        warnings.push(format!("{small} trou(s) plus petit(s) que la fraise : ignoré(s)"));
    }
    if stock {
        warnings.push("surépaisseur de finition plus large que le jeu entre la fraise et le trou : l'ébauche plonge au centre".to_owned());
    }
    pen.lift();
    pen.steps
}

/// Point du cercle de rayon `rho` autour de `c`, à l'angle `a`, à la profondeur `d`.
fn at(c: Vec2, rho: f64, a: f64, d: f64) -> Vec3 {
    Vec3::new(c.x + rho * a.cos(), c.y + rho * a.sin(), -d)
}

/// Segments par tour pour un cercle de rayon `rho` : des cordes de 0,25 mm au plus.
fn segments(rho: f64) -> usize {
    ((std::f64::consts::TAU * rho / 0.25).ceil() as usize).clamp(16, 360)
}

/// Ébauche : à chaque niveau, une hélice près du centre, puis des tours de plus en plus larges
/// jusqu'à la paroi (moins la surépaisseur). Sens trigonométrique.
fn rough(pen: &mut Pen, hole: &Hole, b: &Bore, r: f64, leave: f64) {
    let (s, e) = (b.start_depth.max(0.0), b.end_depth);
    let levels = depth_levels(s, e, equal_step(s, e, b.stepdown.max(0.05)));
    let c = hole.center;
    let step = b.stepover.clamp(0.05, r);
    let mut done = s;
    for d in levels {
        let wall = (hole.radius_at(d - s) - r - leave).max(0.0);
        let first = wall.min(r * 0.5);
        if done <= s + 1e-9 {
            pen.approach(Vec2::new(c.x + first, c.y));
            pen.plunge(-s, b.plunge);
        } else {
            // retour vers le centre, dans ce qui est déjà vidé
            pen.feed(at(c, first, 0.0, done), b.feed);
        }
        if first < 0.05 {
            pen.plunge(-d, b.plunge);
        } else {
            let n = segments(first);
            for i in 1..=n {
                let k = i as f64 / n as f64;
                pen.feed(at(c, first, std::f64::consts::TAU * k, done + (d - done) * k), b.feed);
            }
        }
        circle(pen, c, first, d, b.feed);
        let rings = ((wall - first) / step - 1e-9).ceil().max(0.0) as usize;
        for j in 1..=rings {
            let rho = first + (wall - first) * j as f64 / rings as f64;
            pen.feed(at(c, rho, 0.0, d), b.feed);
            circle(pen, c, rho, d, b.feed);
        }
        done = d;
    }
}

/// Un tour complet à la profondeur `d`, en partant de l'angle 0.
fn circle(pen: &mut Pen, c: Vec2, rho: f64, d: f64, feed: f64) {
    if rho < 0.05 {
        return;
    }
    let n = segments(rho);
    for i in 1..=n {
        pen.feed(at(c, rho, std::f64::consts::TAU * i as f64 / n as f64, d), feed);
    }
}

/// Finition : une hélice continue le long de la paroi, du départ au fond, à petit pas dans la
/// fraisure, puis un tour au fond. La fraise revient au centre avant de remonter.
fn finish(pen: &mut Pen, hole: &Hole, b: &Bore, r: f64) {
    let (s, e) = (b.start_depth.max(0.0), b.end_depth);
    let c = hole.center;
    let wall = |d: f64| (hole.radius_at(d - s) - r).max(0.0);
    let cone = s + hole.cone_end();
    let fine = b.cone_pitch.clamp(0.01, b.stepdown.max(0.05));
    let coarse = b.stepdown.max(0.05);
    // retour au centre au fond de l'ébauche, remontée, puis départ de l'hélice
    if let Some(p) = pen.position() {
        pen.feed(Vec3::new(c.x, c.y, p.z), b.feed);
    }
    pen.up_to(-s);
    pen.feed(at(c, wall(s), 0.0, s), b.feed);
    let n = segments(hole.radius_at(0.0));
    let (mut d, mut a) = (s, 0.0);
    let mut guard = 0;
    while d < e - 1e-9 && guard < 1_000_000 {
        guard += 1;
        let pitch = if d < cone - 1e-9 { fine } else { coarse };
        let da = std::f64::consts::TAU / n as f64;
        let mut next = d + pitch / n as f64;
        // pas de la fraisure jusqu'au bout du cône, pas du trou droit ensuite
        if d < cone - 1e-9 && next > cone {
            next = cone;
        }
        d = next.min(e);
        a += da;
        pen.feed(at(c, wall(d), a, d), b.feed);
    }
    let rho = wall(e);
    let n = segments(rho);
    for i in 1..=n {
        pen.feed(at(c, rho, a + std::f64::consts::TAU * i as f64 / n as f64, e), b.feed);
    }
    pen.feed(Vec3::new(c.x, c.y, -e), b.feed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Move;

    const H: Heights = Heights { safe_z: 10.0, clear_z: 1.0, travel_z: 10.0 };

    fn feeds(steps: &[Step]) -> Vec<Vec3> {
        steps.iter().filter_map(|s| if let Step::Move(Move::Feed(p, _)) = s { Some(*p) } else { None }).collect()
    }

    fn bore_of(stock: f64) -> Bore {
        Bore { tool_radius: 1.0, start_depth: 0.0, end_depth: 3.0, stepdown: 1.0, stepover: 0.8, feed: 600.0, plunge: 200.0, finish_stock: stock, cone_pitch: 0.1 }
    }

    /// Ébauche et finition, séparées par leur commentaire.
    fn parts(steps: &[Step]) -> (Vec<Step>, Vec<Step>) {
        let i = steps.iter().position(|s| matches!(s, Step::Comment(c) if c == "finition")).unwrap_or(steps.len());
        (steps[..i].to_vec(), steps[i..].to_vec())
    }

    /// Plus grande distance à l'axe atteinte par le bord de la fraise à la profondeur `d`.
    fn reach(steps: &[Step], c: Vec2, r: f64, d: f64) -> f64 {
        feeds(steps).iter().filter(|p| (p.z + d).abs() < 1e-6).map(|p| (p.xy() - c).length() + r).fold(0.0, f64::max)
    }

    #[test]
    fn a_hole_is_roughed_then_finished_to_size() {
        let hole = Hole { center: Vec2::new(10.0, 5.0), radius: 1.75, cone: None };
        let mut w = Vec::new();
        let steps = bore(H, &[hole], &bore_of(0.1), &mut w);
        assert!(w.is_empty(), "{w:?}");
        let pts = feeds(&steps);
        // jamais au-delà de la paroi
        assert!(pts.iter().all(|p| (p.xy() - hole.center).length() + 1.0 <= 1.75 + 1e-6));
        // la finition atteint le diamètre au fond, l'ébauche s'arrête 0,1 mm avant
        let (ebauche, finition) = parts(&steps);
        assert!(!finition.is_empty());
        assert!((reach(&finition, hole.center, 1.0, 3.0) - 1.75).abs() < 1e-6);
        assert!((reach(&ebauche, hole.center, 1.0, 1.0) - 1.65).abs() < 1e-6);
        assert!((reach(&ebauche, hole.center, 1.0, 3.0) - 1.65).abs() < 1e-6);
        assert!(pts.iter().map(|p| p.z).fold(0.0, f64::min) >= -3.0 - 1e-9);
    }

    #[test]
    fn a_wide_hole_is_cleared_to_the_middle() {
        let hole = Hole { center: Vec2::ZERO, radius: 4.0, cone: None };
        let steps = bore(H, &[hole], &bore_of(0.0), &mut Vec::new());
        // à chaque niveau, les tours se suivent à moins d'un diamètre de fraise : pas d'îlot
        for d in [1.0, 2.0, 3.0] {
            let mut radii: Vec<f64> = feeds(&steps).iter().filter(|p| (p.z + d).abs() < 1e-6).map(|p| p.xy().length()).collect();
            radii.sort_by(f64::total_cmp);
            radii.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            assert!(radii[0] <= 1.0 + 1e-6, "{radii:?}");
            assert!(radii.windows(2).all(|w| w[1] - w[0] <= 2.0 + 1e-6));
            assert!((radii[radii.len() - 1] - 3.0).abs() < 1e-6);
        }
    }

    #[test]
    fn the_countersink_follows_the_cone() {
        // vis M3 : trou de 3,4, tête de 6,5 à 90°
        let hole = Hole { center: Vec2::ZERO, radius: 1.7, cone: Some((3.25, 1.0)) };
        assert!((hole.cone_end() - 1.55).abs() < 1e-9);
        let steps = bore(H, &[hole], &bore_of(0.1), &mut Vec::new());
        let pts = feeds(&steps);
        // le bord de la fraise ne passe jamais au-delà du cône ni du trou
        assert!(pts.iter().all(|p| (p.xy()).length() + 1.0 <= hole.radius_at(-p.z) + 1e-6));
        // dans le cône, la finition le suit de près : moins de 0,11 mm de marche
        let fin = feeds(&parts(&steps).1);
        let cone: Vec<&Vec3> = fin.iter().filter(|p| -p.z > 0.05 && -p.z < 1.5).collect();
        assert!(cone.iter().all(|p| (hole.radius_at(-p.z) - (p.xy().length() + 1.0)).abs() < 1e-6));
        let tours = cone.len();
        assert!(tours > 15 * 16, "{tours}");
    }

    #[test]
    fn a_hole_smaller_than_the_tool_is_skipped() {
        let hole = Hole { center: Vec2::ZERO, radius: 0.8, cone: None };
        let mut w = Vec::new();
        assert!(feeds(&bore(H, &[hole], &bore_of(0.1), &mut w)).is_empty());
        assert_eq!(w.len(), 1);
    }
}
