//! Corrections de calibrage appliquées au programme au moment de l'envoi : équerrage X / Y et
//! pente du martyr (t027, t028).
//!
//! Le programme reste écrit pour une machine parfaite. Un axe Y penché vers X et une table en pente
//! se corrigent par la même transformation affine : les droites restent des droites, seuls les arcs
//! deviennent des suites de petits segments.

use makercraft_langue::{t, tf};
use crate::program::{ProgramText, ecrit, mm_par, unite_de, words};
use crate::protocol::prepare_line;

/// Défauts mesurés, en mm par mm. Nuls sur une machine juste.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Correction {
    /// Écart en X de l'axe Y : un trajet de 100 mm en Y dévie de `100 * equerrage` vers X+.
    pub equerrage: f64,
    /// Montée de la table par mm de X et de Y.
    pub pente: [f64; 2],
    /// Endroit où le Z0 a été pris, en coordonnées pièce : la hauteur y est juste.
    pub z0: [f64; 2],
}

/// Défaut au-delà duquel la machine se règle, elle ne se corrige pas (mm par mm).
pub const LIMITE: f64 = 0.02;
/// Écart entre un arc et ses segments (mm).
const FLECHE: f64 = 0.005;

/// Programme corrigé, et ligne d'origine de chacune des siennes.
#[derive(Debug, Clone, PartialEq)]
pub struct Corrige {
    pub lines: Vec<String>,
    pub source: Vec<usize>,
}

impl Correction {
    pub fn nulle(&self) -> bool {
        self.equerrage.abs() < 1e-6 && self.pente.iter().all(|p| p.abs() < 1e-6)
    }

    fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let z = self.pente[0] * (p[0] - self.z0[0]) + self.pente[1] * (p[1] - self.z0[1]);
        [p[0] - self.equerrage * p[1], p[1], p[2] + z]
    }

    /// Le programme corrigé. Refusé, sans rien changer, s'il emploie ce qu'on ne sait pas suivre
    /// (coordonnées relatives, zéro déplacé, arcs hors du plan X Y).
    pub fn appliquer(&self, texte: &ProgramText) -> Result<Corrige, String> {
        if ![self.equerrage, self.pente[0], self.pente[1]].iter().all(|v| v.is_finite() && v.abs() <= LIMITE) {
            return Err(t!("défaut trop grand pour être corrigé, régler la machine").to_owned());
        }
        let mut out = Corrige { lines: Vec::new(), source: Vec::new() };
        let mut pos = [None::<f64>; 3];
        let mut mode = 0u8;
        // positions suivies en mm, réécrites dans l'unité du programme
        let mut unite = 21.0;
        for (k, brute) in texte.lines.iter().enumerate() {
            let mut garder = |l: String| {
                out.lines.push(l);
                out.source.push(k);
            };
            let Some(clean) = prepare_line(brute) else {
                garder(brute.clone());
                continue;
            };
            let w = words(&clean);
            let g = |v: f64| w.contains(&('G', v));
            if g(91.0)
                || g(18.0)
                || g(19.0)
                || g(92.0)
                || g(10.0)
                || g(28.0)
                || g(30.0)
                || w.iter().any(|(l, v)| *l == 'G' && (38.0..39.0).contains(v))
            {
                return Err(tf!("la ligne {} ne peut pas être corrigée ({})", k + 1, clean.trim()));
            }
            unite = unite_de(&w).unwrap_or(unite);
            let k_mm = mm_par(unite);
            let bouge = w.iter().any(|(l, _)| matches!(l, 'X' | 'Y' | 'Z' | 'I' | 'J'));
            if g(53.0) {
                // en coordonnées machine : laissé tel quel, la position pièce n'est plus connue
                for (l, _) in &w {
                    if let Some(i) = ['X', 'Y', 'Z'].iter().position(|a| a == l) {
                        pos[i] = None;
                    }
                }
                garder(clean);
                continue;
            }
            for (l, v) in &w {
                if *l == 'G' && (0.0..=3.0).contains(v) && v.fract() == 0.0 {
                    mode = *v as u8;
                }
            }
            if !bouge {
                garder(clean);
                continue;
            }
            let avant = pos;
            for (l, v) in &w {
                if let Some(i) = ['X', 'Y', 'Z'].iter().position(|a| a == l) {
                    pos[i] = Some(*v * k_mm);
                }
            }
            let reste: String = w
                .iter()
                .filter(|(l, v)| !matches!(l, 'X' | 'Y' | 'Z' | 'I' | 'J' | 'K' | 'R') && !(*l == 'G' && (0.0..=3.0).contains(v) && v.fract() == 0.0))
                .map(|(l, v)| format!("{l}{}", nombre(*v)))
                .collect();
            if mode < 2 {
                garder(format!("G{mode}{}{reste}", self.mots(pos, avant, unite)));
                continue;
            }
            let ([Some(x0), Some(y0), Some(z0)], [Some(x1), Some(y1), Some(z1)]) = (avant, pos) else {
                return Err(tf!("arc sans point de départ connu à la ligne {}", k + 1));
            };
            let val = |a: char| w.iter().find(|(l, _)| *l == a).map(|(_, v)| *v * k_mm);
            if val('R').is_some() {
                return Err(tf!("arc donné par son rayon à la ligne {}", k + 1));
            }
            let (cx, cy) = (x0 + val('I').unwrap_or(0.0), y0 + val('J').unwrap_or(0.0));
            let r = (x0 - cx).hypot(y0 - cy);
            let (a0, a1) = ((y0 - cy).atan2(x0 - cx), (y1 - cy).atan2(x1 - cx));
            let tour = std::f64::consts::TAU;
            let mut da = if mode == 3 { (a1 - a0).rem_euclid(tour) } else { -(a0 - a1).rem_euclid(tour) };
            if da.abs() < 1e-7 {
                da = if mode == 3 { tour } else { -tour };
            }
            let pas = 2.0 * (1.0 - FLECHE / r.max(FLECHE)).clamp(-1.0, 1.0).acos();
            let n = (da.abs() / pas.max(1e-3)).ceil().clamp(1.0, 2000.0) as u32;
            for i in 1..=n {
                let t = f64::from(i) / f64::from(n);
                let a = a0 + da * t;
                let p = if i == n { [x1, y1, z1] } else { [cx + r * a.cos(), cy + r * a.sin(), z0 + (z1 - z0) * t] };
                let debut = if i == 1 { reste.as_str() } else { "" };
                garder(format!("G1{}{debut}", self.mots(p.map(Some), [None; 3], unite)));
            }
        }
        Ok(out)
    }

    /// Axes à écrire : ceux qui changent, et ceux que la correction entraîne avec eux. Un axe dont
    /// la position n'est pas encore connue n'est pas inventé.
    fn mots(&self, p: [Option<f64>; 3], avant: [Option<f64>; 3], unite: f64) -> String {
        let c = self.point(p.map(|v| v.unwrap_or(0.0)));
        let a = avant.iter().all(Option::is_some).then(|| self.point(avant.map(|v| v.unwrap_or(0.0))));
        let mut out = String::new();
        for i in 0..3 {
            let change = a.is_none_or(|a| ecrit(a[i], unite) != ecrit(c[i], unite));
            if p[i].is_some() && change {
                out.push(['X', 'Y', 'Z'][i]);
                out.push_str(&ecrit(c[i], unite));
            }
        }
        out
    }
}

fn nombre(v: f64) -> String {
    let v = (v * 10_000.0).round() / 10_000.0;
    if v == 0.0 { "0".to_owned() } else { v.to_string() }
}

/// Plan le plus proche des points mesurés (moindres carrés) : pente en X et en Y, et plus grand
/// écart restant. Il faut au moins trois points qui ne sont pas alignés.
pub fn plan(points: &[[f64; 3]]) -> Option<([f64; 2], f64)> {
    if points.len() < 3 {
        return None;
    }
    let n = points.len() as f64;
    let m = [0, 1, 2].map(|i| points.iter().map(|p| p[i]).sum::<f64>() / n);
    let s = |i: usize, j: usize| points.iter().map(|p| (p[i] - m[i]) * (p[j] - m[j])).sum::<f64>();
    let (xx, yy, xy, xz, yz) = (s(0, 0), s(1, 1), s(0, 1), s(0, 2), s(1, 2));
    let det = xx * yy - xy * xy;
    if det.abs() < 1e-6 * (xx * yy).max(1e-12) {
        return None;
    }
    let (a, b) = ((xz * yy - yz * xy) / det, (yz * xx - xz * xy) / det);
    let reste = points.iter().map(|p| (p[2] - m[2] - a * (p[0] - m[0]) - b * (p[1] - m[1])).abs()).fold(0.0, f64::max);
    Some(([a, b], reste))
}

/// Défaut d'équerrage d'un rectangle percé par la machine : `largeur` et `hauteur` mesurées, puis
/// la diagonale avant gauche - arrière droit et l'autre.
pub fn equerrage(largeur: f64, hauteur: f64, montante: f64, descendante: f64) -> Option<f64> {
    if ![largeur, hauteur, montante, descendante].iter().all(|v| v.is_finite() && *v > 0.0) {
        return None;
    }
    let sin = (montante * montante - descendante * descendante) / (4.0 * largeur * hauteur);
    (sin.abs() < 1.0).then(|| sin.asin().tan())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok<T>(r: Result<T, String>) -> T {
        r.unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn lines_follow_the_defects_and_keep_their_number() {
        let c = Correction { equerrage: 0.01, pente: [0.001, 0.0], z0: [0.0, 0.0] };
        let t = ProgramText::parse("G21 G90\nM3 S10000\nG0 Z5\nG0 X0 Y0\nG1 Z-1 F100\nG1 Y100 F600\nX100\nM5\n");
        let r = ok(c.appliquer(&t));
        assert_eq!(r.lines, ["G21G90", "M3S10000", "G0Z5", "G0X0Y0Z5", "G1Z-1F100", "G1X-1Y100F600", "G1X99Z-0.9", "M5"]);
        assert_eq!(r.source, [0, 1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn a_program_in_inches_is_corrected_like_the_same_in_mm() {
        let c = Correction { equerrage: 0.004, pente: [0.001, -0.0005], z0: [5.0, 5.0] };
        let mm = ok(c.appliquer(&ProgramText::parse("G21 G90\nG0 X0 Y0 Z5.08\nG1 Z-1.27 F254\nG1 X50.8 Y25.4\nG3 X76.2 Y50.8 I0 J25.4\nM5\n")));
        let po = ok(c.appliquer(&ProgramText::parse("G20 G90\nG0 X0 Y0 Z0.2\nG1 Z-0.05 F10\nG1 X2 Y1\nG3 X3 Y2 I0 J1\nM5\n")));
        assert_eq!(mm.source, po.source);
        assert!(po.lines.len() > 20 && po.lines[2].ends_with("F10"), "{:?}", po.lines);
        for (a, b) in mm.lines.iter().zip(&po.lines).skip(1) {
            let (a, b) = (words(a), words(b));
            let v = |w: &[(char, f64)], a: char| w.iter().find(|(l, _)| *l == a).map(|(_, v)| *v);
            for axe in ['X', 'Y', 'Z', 'F'] {
                match (v(&a, axe), v(&b, axe)) {
                    (Some(x), Some(y)) => assert!((x - y * 25.4).abs() < 1e-3, "{axe} {x} {y}"),
                    // un axe qui bouge de moins d'un pas d'écriture peut n'être écrit que d'un côté
                    (x, y) => assert_eq!(x.or(y).filter(|_| axe != 'Z'), None, "{axe}"),
                }
            }
        }
    }

    #[test]
    fn an_arc_becomes_segments_on_the_corrected_curve() {
        let c = Correction { equerrage: 0.005, ..Correction::default() };
        let t = ProgramText::parse("G90\nG0 X10 Y0 Z0\nG3 X10 Y0 I-10 J0 F300\nG0 Z5\n");
        let r = ok(c.appliquer(&t));
        assert!(r.lines.len() > 40, "{}", r.lines.len());
        assert_eq!((r.source.first(), r.source.last()), (Some(&0), Some(&3)));
        assert!(r.lines[2].ends_with("F300") && !r.lines[3].contains('F'));
        for l in r.lines.iter().zip(&r.source).filter(|(_, s)| **s == 2).map(|(l, _)| l) {
            let w = words(l);
            let v = |a: char| w.iter().find(|(l, _)| *l == a).map_or(0.0, |(_, v)| *v);
            let (x, y) = (v('X') + 0.005 * v('Y'), v('Y'));
            assert!((x.hypot(y) - 10.0).abs() < 1e-3, "{l}");
        }
    }

    #[test]
    fn unknown_things_are_refused() {
        let c = Correction { equerrage: 0.01, ..Correction::default() };
        for p in ["G91\nG0 X1\n", "G90\nG0 X0 Y0 Z0\nG2 X10 R5\n", "G92 X0\n"] {
            assert!(c.appliquer(&ProgramText::parse(p)).is_err(), "{p}");
        }
        let gros = Correction { equerrage: 0.05, ..Correction::default() };
        assert!(gros.appliquer(&ProgramText::parse("G0 X1\n")).is_err());
    }

    #[test]
    fn measures_give_the_defects() {
        let p: Vec<[f64; 3]> = [[20.0, 20.0], [280.0, 20.0], [280.0, 160.0], [20.0, 160.0], [150.0, 90.0]]
            .iter()
            .map(|p| [p[0], p[1], -30.0 + 0.001 * p[0] - 0.0005 * p[1]])
            .collect();
        let Some((s, reste)) = plan(&p) else { panic!("plan") };
        assert!((s[0] - 0.001).abs() < 1e-9 && (s[1] + 0.0005).abs() < 1e-9 && reste < 1e-9);
        assert_eq!(plan(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]), None);
        // Y penché de 1 mm vers X+ sur 140 mm
        let (l, h) = (260.0, 140.0_f64.hypot(1.0));
        let k = equerrage(l, h, 261.0_f64.hypot(140.0), 259.0_f64.hypot(140.0)).unwrap_or(0.0);
        assert!((k - 1.0 / 140.0).abs() < 1e-6, "{k}");
        // le rectangle repercé avec cette correction est droit
        let c = Correction { equerrage: k, ..Correction::default() };
        assert!((c.point([0.0, 140.0, 0.0])[0] + 1.0).abs() < 1e-4);
    }
}
