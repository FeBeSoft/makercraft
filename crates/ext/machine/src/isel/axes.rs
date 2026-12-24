//! Réglages des axes d'une machine Isel : impulsions par mm décimales (réglage fin, par exemple
//! 99,5), sens, courses, vitesses. Les conversions mm vers impulsions partent toujours d'une cible
//! absolue en mm : l'arrondi ne s'accumule pas d'un mouvement à l'autre.

use makercraft_langue::{t, tf};
use super::protocol::{Axis, MAX_PULSES, MAX_SPEED};

/// Un axe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IselAxis {
    /// Impulsions par mm, décimales permises (100 sur la CPM 2018-TS, vis de 4 mm).
    pub pulses_per_mm: f64,
    /// Sens inversé : un mm positif du G-code donne des impulsions négatives.
    pub inverted: bool,
    /// Course logicielle en mm, dans le repère du G-code compté depuis le zéro machine.
    pub min_mm: f64,
    pub max_mm: f64,
}

/// Sortie de la broche (`@0B port,valeur`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpindleOutput {
    pub port: u32,
    pub on: u32,
    pub off: u32,
}

/// Profil d'une machine Isel pilotée par l'IMC4.
#[derive(Clone, Debug, PartialEq)]
pub struct IselMachine {
    pub name: String,
    pub axes: [IselAxis; 3],
    /// Vitesse des déplacements rapides (G0), en mm/s.
    pub rapid_mm_s: f64,
    /// Avance maxi permise (G1), en mm/s : une avance plus forte du fichier est ramenée à celle-ci.
    pub max_feed_mm_s: f64,
    pub spindle: SpindleOutput,
}

impl IselMachine {
    /// Isel CPM 2018-TS (essais des 08 et 15/12/2026) : 100 imp/mm, Y inversé, courses X 200 et
    /// Y 172 mm (201,2 et 174,5 mesurés), Z 90 mm par prudence (à mesurer sans martyr), broche sur
    /// la sortie 2 (valeur 1), rapides à 15 mm/s (1840 imp/s essayés en jog).
    pub fn cpm_2018() -> Self {
        Self {
            name: t!("Isel CPM 2018-TS").to_owned(),
            axes: [
                IselAxis { pulses_per_mm: 100.0, inverted: false, min_mm: 0.0, max_mm: 200.0 },
                IselAxis { pulses_per_mm: 100.0, inverted: true, min_mm: -172.0, max_mm: 0.0 },
                IselAxis { pulses_per_mm: 100.0, inverted: false, min_mm: -90.0, max_mm: 0.0 },
            ],
            rapid_mm_s: 15.0,
            max_feed_mm_s: 20.0,
            spindle: SpindleOutput { port: 2, on: 1, off: 0 },
        }
    }

    pub fn axis(&self, a: Axis) -> &IselAxis {
        &self.axes[a.index()]
    }

    fn sign(&self, a: Axis) -> f64 {
        if self.axis(a).inverted { -1.0 } else { 1.0 }
    }

    /// Position absolue en mm vers impulsions machine (arrondi au plus proche).
    pub fn to_pulses(&self, a: Axis, mm: f64) -> i32 {
        let v = (mm * self.sign(a) * self.axis(a).pulses_per_mm).round();
        v.clamp(-f64::from(MAX_PULSES), f64::from(MAX_PULSES)) as i32
    }

    /// Impulsions machine vers mm.
    pub fn to_mm(&self, a: Axis, pulses: i32) -> f64 {
        let ppm = self.axis(a).pulses_per_mm;
        if ppm > 0.0 { f64::from(pulses) * self.sign(a) / ppm } else { 0.0 }
    }

    /// Vitesse de trajectoire en impulsions par seconde pour un déplacement de `pulses`
    /// (impulsions) long de `mm`, parcouru à `mm_s`. Avec les mêmes impulsions par mm sur tous les
    /// axes, c'est `mm_s x imp/mm`.
    pub fn speed_pulses(&self, pulses: [i32; 3], mm: f64, mm_s: f64) -> u32 {
        let norm = pulses.iter().map(|p| f64::from(*p).powi(2)).sum::<f64>().sqrt();
        let v = if mm > 1e-9 { mm_s * norm / mm } else { mm_s * self.axes[0].pulses_per_mm };
        v.round().clamp(1.0, f64::from(MAX_SPEED)) as u32
    }

    /// Une cible (mm) hors course logicielle ? Renvoie l'axe et la course.
    pub fn out_of_travel(&self, mm: [f64; 3]) -> Option<(Axis, f64, f64, f64)> {
        Axis::ALL.into_iter().find_map(|a| {
            let ax = self.axis(a);
            let v = mm[a.index()];
            (v < ax.min_mm - 1e-6 || v > ax.max_mm + 1e-6).then_some((a, v, ax.min_mm, ax.max_mm))
        })
    }

    /// Problèmes bloquants du profil.
    pub fn problems(&self) -> Vec<String> {
        let mut v = Vec::new();
        for a in Axis::ALL {
            let ax = self.axis(a);
            if !(ax.pulses_per_mm > 0.0 && ax.pulses_per_mm.is_finite() && ax.pulses_per_mm <= 2000.0) {
                v.push(tf!("{} : impulsions par mm invalides ({})", a.name(), ax.pulses_per_mm));
            }
            if ax.min_mm >= ax.max_mm {
                v.push(tf!("{} : course basse supérieure ou égale à la course haute", a.name()));
            }
        }
        for (name, s) in [(t!("rapides"), self.rapid_mm_s), (t!("avance maxi"), self.max_feed_mm_s)] {
            if !(s > 0.0 && s.is_finite()) {
                v.push(tf!("vitesse des {name} invalide"));
            }
        }
        v
    }
}

/// Impulsions par mm lues d'un texte, virgule ou point décimal (« 99,5 » ou « 99.5 »).
pub fn parse_pulses_per_mm(text: &str) -> Option<f64> {
    let v: f64 = text.trim().replace(',', ".").parse().ok()?;
    (v > 0.0 && v.is_finite() && v <= 2000.0).then_some(v)
}

/// Impulsions par mm corrigées d'après une mesure au réglet (`asked` mm demandés, `measured`
/// parcourus), arrondies au millième.
pub fn calibrated(current: f64, asked: f64, measured: f64) -> Option<f64> {
    let ok = |v: f64| v > 0.0 && v.is_finite();
    if !(ok(current) && ok(asked) && ok(measured)) {
        return None;
    }
    let v = (current * asked / measured * 1000.0).round() / 1000.0;
    (1.0..=2000.0).contains(&v).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impulsions_decimales_sans_derive() {
        let mut m = IselMachine::cpm_2018();
        m.axes[0].pulses_per_mm = 99.5;
        // 2000 pas de 0,1 mm : la position suit la cible absolue
        let mut pos = 0i32;
        for k in 1..=2000 {
            let target = f64::from(k) * 0.1;
            pos += m.to_pulses(Axis::X, target) - pos;
        }
        assert_eq!(pos, 19_900);
        assert!((m.to_mm(Axis::X, pos) - 200.0).abs() < 1e-9);
        assert_eq!(m.to_pulses(Axis::X, 1.0), 100); // 99,5 arrondi
        assert_eq!(m.to_pulses(Axis::X, 2.0), 199);
    }

    #[test]
    fn sens_et_vitesse() {
        let m = IselMachine::cpm_2018();
        assert_eq!(m.to_pulses(Axis::Y, -10.0), 1000);
        assert_eq!(m.to_pulses(Axis::Z, -2.0), -200);
        // 10 mm/s à 100 imp/mm : 1000 imp/s sur la trajectoire, quelle que soit sa direction
        assert_eq!(m.speed_pulses([1000, 0, 0], 10.0, 10.0), 1000);
        assert_eq!(m.speed_pulses([300, -400, 0], 5.0, 10.0), 1000);
        assert_eq!(m.speed_pulses([0, 0, 0], 0.0, 0.0001), 1);
    }

    #[test]
    fn lecture_et_calibrage() {
        assert_eq!(parse_pulses_per_mm("99,5"), Some(99.5));
        assert_eq!(parse_pulses_per_mm(" 100.25 "), Some(100.25));
        assert_eq!(parse_pulses_per_mm("0"), None);
        assert_eq!(parse_pulses_per_mm("abc"), None);
        assert_eq!(calibrated(100.0, 200.0, 201.0), Some(99.502));
        assert_eq!(calibrated(40.0, 10.0, 4.0), Some(100.0));
        assert_eq!(calibrated(100.0, 10.0, 0.0), None);
    }

    #[test]
    fn courses_de_la_cpm() {
        let m = IselMachine::cpm_2018();
        assert!(m.problems().is_empty());
        assert_eq!(m.out_of_travel([10.0, -171.0, -5.0]), None);
        // essai du 15/12 : pas de 5 mm parti de 170 mm, contact touché à 174,48 mm
        assert!(matches!(m.out_of_travel([10.0, -175.0, 0.0]), Some((Axis::Y, ..))));
        assert!(matches!(m.out_of_travel([0.0, 0.0, 1.0]), Some((Axis::Z, ..))));
    }
}
