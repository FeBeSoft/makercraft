//! Texture : coups de gouge alignés, de longueur et de profondeur un peu irrégulières.

use std::f64::consts::PI;

use geo::MultiPolygon;
use makercraft_geom::{Vec2, Vec3};

use crate::ops::{Cut, inset, raster};
use crate::{Heights, Pen, Step};

/// Réglages d'une texture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Texture {
    /// Direction des coups (degrés) et écart entre deux rangées (mm).
    pub angle: f64,
    pub pitch: f64,
    /// Longueur d'un coup (mm).
    pub min_length: f64,
    pub max_length: f64,
    /// Part de la profondeur laissée au hasard, de 0 (coups identiques) à 1.
    pub variation: f64,
    /// Même graine, même dessin : le fichier G-code ne change pas d'un calcul à l'autre.
    pub seed: u32,
}

/// Points d'un coup de gouge.
const POINTS: usize = 12;

/// Suite pseudo aléatoire (xorshift), entre 0 et 1.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX)
    }
}

/// Texture d'une région : chaque coup descend puis remonte en douceur, sans sortir du contour.
pub fn texture(h: Heights, regions: &[MultiPolygon<f64>], cut: &Cut, t: &Texture) -> Vec<Step> {
    let mut pen = Pen::new(h);
    let mut dice = Dice(t.seed.wrapping_mul(2_654_435_761).max(1));
    let short = t.min_length.max(0.5);
    let long = t.max_length.max(short);
    let deep = (cut.end_depth - cut.start_depth).max(0.0);
    for region in regions {
        let mut back = false;
        for chain in raster(&inset(region, cut.tool_radius), t.pitch.max(0.05), t.angle) {
            for line in chain.as_chunks::<2>().0 {
                let (a, b) = if back { (line[1], line[0]) } else { (line[0], line[1]) };
                back = !back;
                stroke_line(&mut pen, (a, b), (short, long), &mut dice, (cut, deep, t.variation.clamp(0.0, 1.0)));
            }
        }
    }
    pen.lift();
    pen.steps
}

/// Coups bout à bout le long d'une ligne.
fn stroke_line(pen: &mut Pen, (a, b): (Vec2, Vec2), (short, long): (f64, f64), dice: &mut Dice, (cut, deep, variation): (&Cut, f64, f64)) {
    let total = (b - a).length();
    let dir = (b - a) * (1.0 / total.max(1e-9));
    let mut s = 0.0;
    while total - s > short / 2.0 {
        let mut len = short + (long - short) * dice.roll();
        // pas de miette en bout de ligne
        if total - s - len < short / 2.0 {
            len = total - s;
        }
        let d = deep * (1.0 - variation * dice.roll());
        let at = |k: usize| {
            let u = k as f64 / POINTS as f64;
            let p = a + dir * (s + len * u);
            Vec3::new(p.x, p.y, -(cut.start_depth + d * (PI * u).sin()))
        };
        let mut last = at(0);
        pen.approach(last.xy());
        pen.plunge(last.z, cut.plunge);
        for k in 1..=POINTS {
            let p = at(k);
            let down = last.z - p.z;
            let feed = if down > 1e-9 { cut.feed.min(cut.plunge * (p - last).length() / down) } else { cut.feed };
            pen.feed(p, feed);
            last = p;
        }
        s += len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Move;
    use crate::ops::rectangle;

    #[test]
    fn strokes_stay_inside_and_never_go_too_deep() {
        let h = Heights { safe_z: 10.0, clear_z: 1.0, travel_z: 10.0 };
        let cut = Cut { tool_radius: 1.5, start_depth: 0.0, end_depth: 1.0, stepdown: 1.0, feed: 800.0, plunge: 200.0, climb: false, leave: 0.0 };
        let t = Texture { angle: 30.0, pitch: 2.0, min_length: 4.0, max_length: 12.0, variation: 0.5, seed: 7 };
        let region = [rectangle(Vec2::ZERO, Vec2::new(60.0, 40.0))];
        let steps = texture(h, &region, &cut, &t);
        let feeds: Vec<Vec3> = steps.iter().filter_map(|s| if let Step::Move(Move::Feed(p, _)) = s { Some(*p) } else { None }).collect();
        assert!(feeds.len() > 500, "{}", feeds.len());
        for p in &feeds {
            assert!(p.x > 1.49 && p.x < 58.51 && p.y > 1.49 && p.y < 38.51 && p.z > -1.0001, "{p:?}");
        }
        let low = feeds.iter().map(|p| p.z).fold(0.0, f64::min);
        assert!(low < -0.8, "{low}");
        // même graine, même résultat ; une autre graine change les coups
        assert_eq!(steps, texture(h, &region, &cut, &t));
        assert_ne!(steps, texture(h, &region, &cut, &Texture { seed: 8, ..t }));
    }
}
