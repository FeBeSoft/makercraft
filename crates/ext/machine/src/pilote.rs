//! Gestes de pilotage communs à toutes les machines : l'atelier Machine demande un geste
//! (« déplacer de 5 mm en X », « broche en marche »), chaque contrôleur l'écrit dans sa langue.
//! Ainsi l'atelier n'écrit plus de commande propre à Grbl (`$J`, `$H`, `$X`, `G10`, `G53`, `M3`) :
//! une machine Isel n'en recevra aucune.
//!
//! Le contrôleur Grbl ([`crate::Controller`]) implémente ce trait ; le contrôleur Isel suivra.

/// Gestes de pilotage manuel. Longueurs en mm, avances en mm/min.
pub trait Pilote {
    /// Déplacement relatif ; un axe à 0 ne bouge pas.
    fn jog_by(&self, dx: f64, dy: f64, dz: f64, feed: f64);
    /// Retour au zéro pièce en X et Y (Z inchangé).
    fn jog_to_work_xy_zero(&self, feed: f64);
    /// Déplacement en coordonnées machine ; `None` : axe inchangé.
    fn jog_to_machine(&self, x: Option<f64>, y: Option<f64>, z: Option<f64>, feed: f64);
    /// Arrêt du déplacement manuel en cours.
    fn jog_stop(&self);
    /// Prise d'origine sur les contacts (zéro machine).
    fn home(&self);
    /// Lever le verrou après une alarme.
    fn unlock(&self);
    /// La position actuelle devient le zéro pièce sur les axes choisis.
    fn set_work_zero(&self, x: bool, y: bool, z: bool);
    /// La position actuelle devient Z = `z` (dessus de la pièce sous une cale, par exemple).
    fn set_work_z(&self, z: f64);
    /// Demande la position et l'état tout de suite.
    fn read_position(&self);
    /// Broche en marche (`rpm` tr/min, ignoré par une machine sans réglage de vitesse) ou arrêtée.
    fn spindle(&self, on: bool, rpm: f64);
}

/// Écriture Grbl 1.1 des gestes (ASCII strict).
pub mod grbl {
    fn num(v: f64) -> String {
        let s = format!("{v:.3}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s.is_empty() || s == "-" { "0".to_owned() } else { s.to_owned() }
    }

    pub fn jog_to_work_xy_zero(feed: f64) -> String {
        format!("$J=G90G21X0Y0F{}", num(feed))
    }

    /// Deux lignes : Z d'abord (dégagement), puis X et Y.
    pub fn jog_to_machine(x: Option<f64>, y: Option<f64>, z: Option<f64>, feed: f64) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(z) = z {
            out.push(format!("$J=G53G90G21Z{}F{}", num(z), num(feed)));
        }
        let mut xy = String::new();
        for (v, a) in [(x, 'X'), (y, 'Y')] {
            if let Some(v) = v {
                xy.push(a);
                xy.push_str(&num(v));
            }
        }
        if !xy.is_empty() {
            out.push(format!("$J=G53G90G21{xy}F{}", num(feed)));
        }
        out
    }

    pub fn set_work_z(z: f64) -> String {
        format!("G10L20P1Z{}", num(z))
    }

    pub fn spindle(on: bool, rpm: f64) -> String {
        if on { format!("M3S{}", num(rpm.max(0.0).round())) } else { "M5".to_owned() }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn lignes_grbl() {
            assert_eq!(jog_to_work_xy_zero(1200.0), "$J=G90G21X0Y0F1200");
            assert_eq!(jog_to_machine(Some(-5.5), Some(-2.0), Some(-1.25), 800.0), ["$J=G53G90G21Z-1.25F800", "$J=G53G90G21X-5.5Y-2F800"]);
            assert_eq!(jog_to_machine(None, Some(3.0), None, 500.0), ["$J=G53G90G21Y3F500"]);
            assert_eq!(set_work_z(19.0), "G10L20P1Z19");
            assert_eq!(spindle(true, 12000.4), "M3S12000");
            assert_eq!(spindle(false, 0.0), "M5");
            assert!(jog_to_machine(Some(1.0), None, Some(2.0), 100.0).iter().all(|l| l.is_ascii()));
        }
    }
}
