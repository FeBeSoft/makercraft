//! Touche d'instrument à frettes : contour, traits des frettes et repères, aux cotes du diapason.
//!
//! Les réglages proposés suivent ceux de la touche de guitare de COPO (GPL-3.0,
//! <https://github.com/gbulleryahen-hash/copo>). Le calcul est celui du tempérament égal : chaque
//! frette raccourcit la corde de la racine douzième de deux.

use makercraft_langue::{t, tf};
use makercraft_geom::Vec2;

use crate::text::Stroke;

/// Segments d'un repère rond.
const ROND: u32 = 48;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fretboard {
    /// Longueur de corde vibrante, du sillet au chevalet (mm).
    pub scale: f64,
    pub frets: u32,
    /// Largeur au sillet et à la douzième frette (mm).
    pub nut: f64,
    pub twelfth: f64,
    /// Bois gardé après la dernière frette (mm).
    pub tail: f64,
    /// Retrait des traits à chaque bord : 0 pour des traits qui débouchent.
    pub inset: f64,
    /// Trait à la place du sillet (frette zéro).
    pub zero: bool,
    /// Diamètre des repères ; 0 : aucun.
    pub dots: f64,
}

/// Tracés de la touche, couchée selon X, sillet en X = 0, axe en Y = 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    pub outline: Stroke,
    pub frets: Vec<Stroke>,
    pub dots: Vec<Stroke>,
    pub length: f64,
    pub end_width: f64,
}

impl Fretboard {
    /// Distance du sillet à la frette `n`.
    pub fn position(&self, n: u32) -> f64 {
        self.scale * (1.0 - 2.0_f64.powf(-f64::from(n) / 12.0))
    }

    fn width(&self, x: f64) -> f64 {
        self.nut + (self.twelfth - self.nut) * x / (self.scale / 2.0)
    }

    pub fn build(&self) -> Result<Board, String> {
        if !(self.scale >= 100.0 && self.scale <= 1500.0 && (1..=36).contains(&self.frets)) {
            return Err(t!("diapason de 100 à 1500 mm, 36 frettes au plus").into());
        }
        if !(self.nut >= 10.0 && self.twelfth >= 10.0 && self.tail >= 0.0 && self.inset >= 0.0 && self.inset < self.nut.min(self.twelfth) / 2.0 && self.dots >= 0.0) {
            return Err(t!("largeurs d'au moins 10 mm, retrait plus petit que la demi-largeur").into());
        }
        let length = self.position(self.frets) + self.tail;
        let end_width = self.width(length);
        if end_width < 10.0 {
            return Err(t!("la touche se referme avant sa dernière frette").into());
        }
        let (a, b) = (self.nut / 2.0, end_width / 2.0);
        let p = Vec2::new;
        let outline = Stroke { points: vec![p(0.0, -a), p(length, -b), p(length, b), p(0.0, a)], closed: true };
        let frets = (u32::from(!self.zero)..=self.frets)
            .map(|n| {
                let x = self.position(n);
                let h = self.width(x) / 2.0 - self.inset;
                // un trait sur deux dans l'autre sens : moins de trajets à vide
                let (y0, y1) = if n % 2 == 0 { (-h, h) } else { (h, -h) };
                Stroke { points: vec![p(x, y0), p(x, y1)], closed: false }
            })
            .collect();
        let mut dots = Vec::new();
        for n in (1..=self.frets).filter(|_| self.dots > 0.0) {
            let x = (self.position(n - 1) + self.position(n)) / 2.0;
            let ys = match n % 12 {
                0 => vec![-self.width(x) / 4.0, self.width(x) / 4.0],
                3 | 5 | 7 | 9 => vec![0.0],
                _ => continue,
            };
            if self.dots >= self.position(n) - self.position(n - 1) {
                return Err(tf!("repères trop gros : pas de place avant la frette {n}"));
            }
            for y in ys {
                let points = (0..ROND).map(|i| std::f64::consts::TAU * f64::from(i) / f64::from(ROND)).map(|t| p(x + self.dots / 2.0 * t.cos(), y + self.dots / 2.0 * t.sin())).collect();
                dots.push(Stroke { points, closed: true });
            }
        }
        Ok(Board { outline, frets, dots, length, end_width })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: Fretboard = Fretboard { scale: 648.0, frets: 22, nut: 43.0, twelfth: 52.0, tail: 8.0, inset: 0.0, zero: false, dots: 6.0 };

    #[test]
    fn frets_follow_equal_temperament() {
        let b = F.build().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((b.frets.len(), b.dots.len()), (22, 10));
        assert!((F.position(12) - 324.0).abs() < 1e-9 && (F.position(1) - 36.369).abs() < 1e-3);
        // les traits arrivent au bord de la touche
        let f = &b.frets[11].points;
        assert!((f[0].y.abs() - 26.0).abs() < 1e-9 && (f[0].x - 324.0).abs() < 1e-9);
        assert!((b.length - F.position(22) - 8.0).abs() < 1e-9 && b.end_width > 52.0);
        assert_eq!(Fretboard { zero: true, ..F }.build().map(|b| b.frets.len()), Ok(23));
        for f in [Fretboard { scale: 0.0, ..F }, Fretboard { frets: 0, ..F }, Fretboard { dots: 20.0, ..F }, Fretboard { nut: 60.0, twelfth: 12.0, ..F }] {
            assert!(f.build().is_err(), "{f:?}");
        }
    }
}
