//! Entrées et sorties de passe : arc tangent, hélice ou rampe au lieu d'une plongée droite, sortie
//! tangente, recouvrement et point de départ.
//!
//! L'arc et l'hélice se font du côté de la chute, sur un cercle tangent au trajet au point de
//! départ. Ils ne sont retenus que si l'outil y tient sans toucher un contour du dessin ; sinon la
//! descente se fait en rampe le long du contour, qui ne demande aucune place.

use std::f64::consts::{FRAC_PI_2, TAU};

use makercraft_geom::{Vec2, Vec3};

use crate::Pen;
use crate::ops::Cut;
use crate::reliefs::Into;
use crate::tabs::{Ring, Tabbed, gap};

/// Façon d'atteindre la profondeur d'une passe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Entry {
    /// Plongée droite au point de départ.
    #[default]
    Plunge,
    /// Plongée à côté du trajet, rejoint en quart de cercle.
    Arc,
    /// Descente en hélice à côté du trajet.
    Helix,
    /// Descente le long du trajet.
    Ramp,
}

/// Réglages d'entrée et de sortie.
#[derive(Debug, Clone, PartialEq)]
pub struct Lead {
    pub entry: Entry,
    /// Rayon des arcs (mm) ; réduit là où la place manque.
    pub radius: f64,
    /// Pente de l'hélice et de la rampe (degrés).
    pub angle: f64,
    /// Quitter le contour par un quart de cercle.
    pub exit: bool,
    /// Trajet repassé au-delà du point de départ (mm).
    pub overlap: f64,
    /// Points de départ voulus, au plus un par contour ; les autres sont choisis d'office.
    pub starts: Vec<Vec2>,
    /// Coins à dégager, et dans quel sens.
    pub corners: Vec<(Vec2, Into)>,
}

impl Default for Lead {
    fn default() -> Self {
        Self { entry: Entry::Plunge, radius: 1.5, angle: 3.0, exit: false, overlap: 0.0, starts: Vec::new(), corners: Vec::new() }
    }
}

impl Lead {
    /// Ne change rien à une plongée droite au départ habituel.
    pub fn is_plain(&self) -> bool {
        self.entry == Entry::Plunge && !self.exit && self.overlap <= 0.0 && self.starts.is_empty()
    }

    fn slope(&self) -> f64 {
        self.angle.clamp(0.5, 45.0).to_radians()
    }

    /// Avance en descente : celle du parcours, sans descendre plus vite que la plongée.
    fn feed(&self, cut: &Cut) -> f64 {
        cut.feed.min(cut.plunge / self.slope().sin())
    }

    /// Rayons à essayer, du plus grand au plus petit.
    fn radii(&self, tool_radius: f64) -> [f64; 3] {
        // hélice plus étroite que l'outil : pas de noyau debout au milieu
        let r = if self.entry == Entry::Helix { self.radius.min(tool_radius * 0.95) } else { self.radius }.max(0.2);
        [r, (r * 0.6).max(0.2), (r * 0.35).max(0.2)]
    }
}

/// Entrée et sortie retenues pour une boucle.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Way {
    pub entry: Entry,
    pub radius: f64,
    pub exit: bool,
}

/// Cercle tangent au trajet en `p`, parcouru dans le sens de l'avance.
#[derive(Debug, Clone, Copy)]
struct Circle {
    center: Vec2,
    arm: Vec2,
    turn: f64,
}

impl Circle {
    /// `t` : direction d'avance ; `side` : 1 pour un centre à gauche, -1 à droite.
    fn tangent(p: Vec2, t: Vec2, side: f64, r: f64) -> Self {
        let center = p + Vec2::new(-t.y, t.x) * (side * r);
        Self { center, arm: p - center, turn: side }
    }

    /// Point atteint après l'angle `a` (négatif : avant `p`).
    fn at(&self, a: f64) -> Vec2 {
        let (s, c) = (a * self.turn).sin_cos();
        self.center + Vec2::new(self.arm.x * c - self.arm.y * s, self.arm.x * s + self.arm.y * c)
    }

    /// Nombre de segments pour l'angle `a`, à un centième près.
    fn segments(&self, a: f64) -> usize {
        let step = 2.0 * (1.0 - 0.01 / self.arm.length().max(0.011)).acos();
        ((a.abs() / step.clamp(0.02, 0.5)).ceil() as usize).max(1)
    }

    fn follow(&self, pen: &mut Pen, (a, b): (f64, f64), (za, zb): (f64, f64), feed: f64) {
        let n = self.segments(b - a);
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let p = self.at(a + (b - a) * t);
            pen.feed(Vec3::new(p.x, p.y, za + (zb - za) * t), feed);
        }
    }

    fn free(&self, (a, b): (f64, f64), room: &dyn Fn(Vec2) -> bool) -> bool {
        const N: usize = 24;
        (0..=N).all(|i| room(self.at(a + (b - a) * i as f64 / N as f64)))
    }
}

/// Côté de la chute : à droite de l'avance en opposition, à gauche en avalant.
fn side(cut: &Cut) -> f64 {
    if cut.climb { 1.0 } else { -1.0 }
}

/// Choisit le départ d'une boucle et la façon d'y entrer : (abscisse, entrée). `wanted` : abscisse
/// voulue ; `places` : ponts à éviter ; `waste` : faux sur le trait, où rien n'est de la chute.
pub(crate) fn choose(ring: &Ring, lead: &Lead, cut: &Cut, wanted: Option<f64>, places: &[(f64, f64)], waste: bool, room: &dyn Fn(Vec2) -> bool) -> (f64, Way) {
    let l = ring.length();
    let clear = |s: f64, r: f64| places.iter().all(|(c, h)| gap(s, *c, l) >= h + r - 1e-6);
    // milieu de la plus longue partie droite, puis tout le tour
    let first = wanted.unwrap_or_else(|| ring.longest().unwrap_or(0.0));
    let mut spots: Vec<f64> = (0..48).map(|i| (first + l * f64::from(i) / 48.0).rem_euclid(l)).collect();
    spots.sort_by(|a, b| gap(*a, first, l).total_cmp(&gap(*b, first, l)));
    let arcs = matches!(lead.entry, Entry::Arc | Entry::Helix);
    let fits = |s: f64, r: f64, exit: bool| {
        let around = if lead.entry == Entry::Helix { TAU } else { FRAC_PI_2 };
        (!arcs || Circle::tangent(ring.point(s), ring.heading(s), side(cut), r).free((-around, 0.0), room))
            && (!exit || {
                let e = s + lead.overlap.max(0.0);
                Circle::tangent(ring.point(e), ring.heading_before(e), side(cut), r).free((0.0, FRAC_PI_2), room)
            })
    };
    if waste && (arcs || lead.exit) {
        let radii = lead.radii(cut.tool_radius);
        let exits: &[bool] = if lead.exit && arcs { &[true, false] } else { &[lead.exit] };
        for &exit in exits {
            let found = if wanted.is_some() {
                // au plus près du point demandé, quitte à réduire l'arc
                spots.iter().flat_map(|s| radii.iter().map(move |r| (*s, *r))).find(|(s, r)| clear(*s, *r) && fits(*s, *r, exit))
            } else {
                radii.iter().flat_map(|r| spots.iter().map(move |s| (*s, *r))).find(|(s, r)| clear(*s, *r) && fits(*s, *r, exit))
            };
            if let Some((s, radius)) = found {
                return (s, Way { entry: lead.entry, radius, exit });
            }
        }
    }
    let s = spots.iter().copied().find(|s| clear(*s, 0.0)).unwrap_or(first);
    (s, Way { entry: if arcs { Entry::Ramp } else { lead.entry }, radius: 0.0, exit: false })
}

/// Toutes les passes d'une boucle entière, commencée à son point de départ.
pub(crate) fn follow_levels(pen: &mut Pen, loop_: &Tabbed, levels: &[f64], top: f64, cut: &Cut, lead: &Lead, way: Way) {
    let ring = loop_.ring();
    let l = ring.length();
    if l <= 1e-9 {
        return;
    }
    let feed = lead.feed(cut);
    let leave = |pen: &mut Pen, end: f64, d: f64| {
        if way.exit && way.radius > 0.0 {
            Circle::tangent(ring.point(end), ring.heading_before(end), side(cut), way.radius).follow(pen, (0.0, FRAC_PI_2), (-d, -d), cut.feed);
        }
    };
    let start = cut.start_depth.max(0.0);
    let more = lead.overlap.max(0.0);
    match way.entry {
        Entry::Plunge | Entry::Ramp => {
            // une seule entrée : chaque passe part de la fin de la précédente
            let mut s = 0.0;
            let mut above = start;
            pen.approach(ring.point(0.0));
            for (k, d) in levels.iter().enumerate() {
                let run = if way.entry == Entry::Ramp { (d - above).max(0.0) / lead.slope().tan() } else { 0.0 };
                let end = s + run + l + if k + 1 == levels.len() { more } else { 0.0 };
                loop_.wind(pen, (s, end), (-above, -d, run), (top, feed), cut);
                (s, above) = (end, *d);
            }
            if let Some(d) = levels.last() {
                leave(pen, s, *d);
            }
        }
        Entry::Arc | Entry::Helix => {
            let c = Circle::tangent(ring.point(0.0), ring.heading(0.0), side(cut), way.radius);
            let pitch = TAU * way.radius * lead.slope().tan();
            let mut above = start;
            for (k, d) in levels.iter().enumerate() {
                let z = -d;
                if way.entry == Entry::Arc {
                    pen.approach(c.at(-FRAC_PI_2));
                    if k > 0 {
                        pen.rapid_down_to(-(above - 0.5).max(0.0));
                    }
                    pen.plunge(z, cut.plunge);
                    c.follow(pen, (-FRAC_PI_2, 0.0), (z, z), cut.feed);
                } else {
                    // le dernier tour de la passe d'avant a laissé un fond en pente
                    let from = (above - pitch).max(start).min(*d);
                    let a = ((d - from) / (way.radius * lead.slope().tan())).max(TAU);
                    pen.approach(c.at(-a));
                    if k > 0 {
                        pen.rapid_down_to(-(from - 0.5).max(0.0));
                    }
                    pen.plunge(-from, cut.plunge);
                    c.follow(pen, (-a, 0.0), (-from, z), feed);
                }
                loop_.wind(pen, (0.0, l + more), (z, z, 0.0), (top, feed), cut);
                leave(pen, l + more, *d);
                above = *d;
            }
        }
    }
}

/// Entre dans une poche au début de `path`, de la profondeur `above` (déjà vidée si `cleared`) à
/// `depth`. `room` : la pointe peut aller là. Renvoie faux s'il a fallu plonger droit.
pub(crate) fn enter_pocket(pen: &mut Pen, path: &[Vec2], (above, depth, cleared): (f64, f64, bool), cut: &Cut, lead: &Lead, room: &dyn Fn(Vec2) -> bool) -> bool {
    let Some(&p) = path.first() else { return true };
    let descend = |pen: &mut Pen| {
        if cleared {
            pen.rapid_down_to(-(above - 0.5).max(0.0));
        }
        pen.plunge(-above, cut.plunge);
    };
    let feed = lead.feed(cut);
    let drop = (depth - above).max(0.0);
    if lead.entry == Entry::Helix {
        for r in lead.radii(cut.tool_radius) {
            for i in 0..12 {
                let (s, c) = (TAU * f64::from(i) / 12.0).sin_cos();
                let circle = Circle::tangent(p, Vec2::new(c, s), side(cut), r);
                if circle.free((-TAU, 0.0), room) {
                    // tours entiers : l'hélice part et finit au début du trajet
                    let a = (drop / (r * lead.slope().tan()) / TAU).ceil().max(1.0) * TAU;
                    pen.approach(p);
                    descend(pen);
                    circle.follow(pen, (-a, 0.0), (-above, -depth), feed);
                    return true;
                }
            }
        }
    }
    pen.approach(p);
    if lead.entry == Entry::Plunge {
        pen.plunge(-depth, cut.plunge);
        return true;
    }
    // rampe en aller-retour sur le début du trajet
    const REACH: f64 = 20.0;
    let run = drop / lead.slope().tan();
    let mut pts = vec![p];
    let mut at = vec![0.0];
    for q in &path[1..] {
        let (a, s) = (pts[pts.len() - 1], at[at.len() - 1]);
        let d = (*q - a).length();
        let max = REACH.min(run / 2.0).max(1.0);
        if d < 1e-9 {
            continue;
        }
        let t = ((max - s) / d).min(1.0);
        pts.push(a + (*q - a) * t);
        at.push(s + d * t);
        if t < 1.0 {
            break;
        }
    }
    let reach = at[at.len() - 1];
    if reach < 0.5 {
        pen.plunge(-depth, cut.plunge);
        return false;
    }
    descend(pen);
    let halves = 2 * (run / (2.0 * reach)).ceil().max(1.0) as usize;
    let dz = drop / halves as f64;
    for h in 0..halves {
        let z0 = -above - dz * h as f64;
        let n = pts.len() - 1;
        for i in 1..=n {
            let (j, s) = if h % 2 == 0 { (i, at[i]) } else { (n - i, reach - at[n - i]) };
            pen.feed(Vec3::new(pts[j].x, pts[j].y, z0 - dz * s / reach), feed);
        }
    }
    true
}
