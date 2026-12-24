//! Équipements déclarés d'une machine, état de référence des axes, garde des déplacements
//! manuels et droits selon le mode d'utilisation (maker, prof, élève).
//!
//! Tout est sans interface pour être testé : la page Machines ne fait que l'afficher.

use std::collections::BTreeMap;
use std::path::PathBuf;

use makercraft_langue::t;
use serde::{Deserialize, Serialize};

use crate::prefs::Mode;

/// Équipements installés sur une machine, déclarés par l'utilisateur dans l'onglet Fiche.
/// Les commandes qui en dépendent (prise d'origine, palpage...) restent grisées tant qu'ils
/// ne sont pas cochés.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equipment {
    /// Arrêt d'urgence branché sur le connecteur STOP de la carte.
    pub estop: bool,
    /// Fins de course X, Y, Z.
    pub limits: [bool; 3],
    /// Sonde de Z (plaque ou cylindre de palpage).
    pub probe: bool,
    /// Hauteur de la sonde (mm), face de contact comprise.
    pub probe_height_mm: f64,
    /// Diamètre de la sonde (mm).
    pub probe_diameter_mm: f64,
    /// Pointeur laser croix (repérage seulement).
    pub laser_cross: bool,
    /// Décalage du pointeur par rapport à l'axe de la broche, X et Y (mm).
    pub laser_offset_mm: [f64; 2],
    /// Module laser 12 V PWM à la place de la broche.
    pub laser_module: bool,
    /// Caméra de surveillance, et son adresse sur le réseau (image JPEG ou flux MJPEG).
    pub camera: bool,
    pub camera_url: String,
    /// Ce qui est prévu pour chaque équipement absent (dans l'ordre de `Item::ALL`).
    pub plans: [Plan; 6],
    /// Photo de la machine (fichier de l'utilisateur).
    pub photo: Option<PathBuf>,
    /// Logo du constructeur (fichier de l'utilisateur), son site et la page de la machine ;
    /// vides : ceux de la banque.
    pub logo: Option<PathBuf>,
    pub maker_url: String,
    pub page_url: String,
    /// Épaisseur de la planche martyr (mm).
    pub spoilboard_mm: f64,
    /// Corrections de calibrage (équerrage, planéité) appliquées d'office.
    pub corrections: bool,
    /// Défaut d'équerrage mesuré : dérive vers X par mm parcouru en Y.
    pub skew: f64,
    /// Pente du martyr mesurée, par mm en X et en Y.
    pub slope: [f64; 2],
    /// Derniers résultats des procédures de calibrage (une entrée par procédure faite).
    pub calibration: BTreeMap<Procedure, CalResult>,
}

impl Default for Equipment {
    fn default() -> Self {
        Self {
            estop: false,
            limits: [false; 3],
            probe: false,
            probe_height_mm: 19.5,
            probe_diameter_mm: 35.0,
            laser_cross: false,
            laser_offset_mm: [0.0, 0.0],
            laser_module: false,
            camera: false,
            camera_url: String::new(),
            plans: [Plan::Non; 6],
            photo: None,
            logo: None,
            maker_url: String::new(),
            page_url: String::new(),
            spoilboard_mm: 8.0,
            corrections: true,
            skew: 0.0,
            slope: [0.0; 2],
            calibration: BTreeMap::new(),
        }
    }
}

/// Procédures de l'onglet Calibrage, dans l'ordre d'affichage (t026g).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Procedure {
    /// Test des entrées : arrêt d'urgence, fins de course, sonde.
    Inputs,
    /// Décalage du laser croix par rapport à l'axe de la broche.
    LaserOffset,
    /// Zéro table manuel au coin avant gauche.
    TableZero,
    /// Pas par mm des trois axes.
    StepsPerMm,
    /// Équerrage X / Y (corrigé d'office).
    Squareness,
    /// Planéité et surfaçage du martyr (corrigé d'office).
    Flatness,
    /// Perpendicularité de la broche (mesure notée seulement).
    SpindleSquare,
    /// Vérification de l'épaisseur de la sonde.
    ProbeHeight,
    /// Jeu à l'inversion de chaque axe, au comparateur (mesure notée, Grbl ne compense pas).
    Backlash,
}

impl Procedure {
    pub const ALL: [Self; 9] = [
        Self::Inputs,
        Self::LaserOffset,
        Self::TableZero,
        Self::StepsPerMm,
        Self::Squareness,
        Self::Flatness,
        Self::SpindleSquare,
        Self::ProbeHeight,
        Self::Backlash,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Inputs => t!("Test des entrées"),
            Self::LaserOffset => t!("Décalage laser / outil"),
            Self::TableZero => t!("Zéro table"),
            Self::StepsPerMm => t!("Pas par mm"),
            Self::Squareness => t!("Équerrage X/Y"),
            Self::Flatness => t!("Planéité du martyr"),
            Self::SpindleSquare => t!("Perpendicularité de la broche"),
            Self::ProbeHeight => t!("Épaisseur de la sonde"),
            Self::Backlash => t!("Jeu à l'inversion"),
        }
    }

    /// À quoi sert la procédure, en une phrase.
    pub fn purpose(self) -> &'static str {
        match self {
            Self::Inputs => t!("Vérifier que chaque contact est vu par la carte."),
            Self::LaserOffset => t!("Mesurer l'écart entre le laser croix et la broche."),
            Self::TableZero => t!("Situer la broche par rapport au martyr, à chaque séance."),
            Self::StepsPerMm => t!("Comparer la distance demandée et la distance parcourue."),
            Self::Squareness => t!("Percer un rectangle et comparer ses diagonales."),
            Self::Flatness => t!("Relever cinq hauteurs et suivre la pente du martyr."),
            Self::SpindleSquare => t!("Noter au comparateur si la broche est droite."),
            Self::ProbeHeight => t!("Mesurer la hauteur vraie de la sonde."),
            Self::Backlash => t!("Mesurer le jeu des vis au changement de sens."),
        }
    }
}

/// Résultat enregistré d'une procédure de calibrage.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CalResult {
    /// Date de la mesure, AAAA-MM-JJ.
    pub date: String,
    /// Ce qui a été mesuré, en clair (ex. « XY au laser croix, Z à la cale de 0,10 mm »).
    pub measure: String,
    /// Correction appliquée d'office, en clair ; aucune si la procédure ne corrige rien.
    pub correction: Option<String>,
}

impl CalResult {
    /// Résultat daté du jour.
    pub fn today(measure: impl Into<String>) -> Self {
        Self { date: today(), measure: measure.into(), correction: None }
    }

    /// Date au format JJ/MM/AAAA (la date telle quelle si elle n'est pas lisible).
    pub fn date_fr(&self) -> String {
        match self.date.split('-').collect::<Vec<_>>()[..] {
            [y, m, d] => format!("{d}/{m}/{y}"),
            _ => self.date.clone(),
        }
    }
}

/// Date du jour au format AAAA-MM-JJ (temps universel, sans bibliothèque de dates).
pub fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, m, d) = civil_from_days(i64::try_from(secs / 86_400).unwrap_or(0));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Jours depuis le 01/01/1970 vers (année, mois, jour), calendrier grégorien
/// (algorithme « civil_from_days » de Howard Hinnant, domaine public).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// Marge gardée de chaque côté de la course pour les déplacements de vérification (mm).
pub const TABLE_MARGIN_MM: f64 = 5.0;

/// Les trois autres coins à vérifier après un zéro table, en coordonnées table (mm) : la
/// course moins la marge de chaque côté, comptée depuis le coin de départ.
pub fn check_corners(travel: [f64; 3]) -> [(&'static str, [f64; 2]); 3] {
    let [x, y] = table_zone(travel);
    [(t!("Avant droit"), [x, 0.0]), (t!("Arrière droit"), [x, y]), (t!("Arrière gauche"), [0.0, y])]
}

/// Zone permise en X et Y avec le zéro table, comptée depuis lui : de 0 à la course moins la
/// marge de chaque côté (mm).
pub fn table_zone(travel: [f64; 3]) -> [f64; 2] {
    [(travel[0] - 2.0 * TABLE_MARGIN_MM).max(0.0), (travel[1] - 2.0 * TABLE_MARGIN_MM).max(0.0)]
}

/// Borne un déplacement relatif `d` partant de `pos` (coordonnées table) à la zone permise en X
/// et Y. Un outil déjà hors zone peut toujours y revenir ; Z n'est pas borné.
pub fn clamp_jog(pos: [f64; 3], d: [f64; 3], travel: [f64; 3]) -> [f64; 3] {
    let hi = table_zone(travel);
    let mut out = d;
    for i in 0..2 {
        let to = pos[i] + d[i];
        if d[i] > 0.0 && to > hi[i] {
            out[i] = (hi[i] - pos[i]).max(0.0);
        } else if d[i] < 0.0 && to < 0.0 {
            out[i] = (-pos[i]).min(0.0);
        }
    }
    out
}

/// Ce qui est prévu pour un équipement absent ; un clic sur l'état passe au suivant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Plan {
    #[default]
    Non,
    AVenir,
    ATester,
    AImprimer,
}

impl Plan {
    pub fn label(self) -> &'static str {
        match self {
            Self::Non => t!("non"),
            Self::AVenir => t!("à venir"),
            Self::ATester => t!("à tester"),
            Self::AImprimer => t!("support à imprimer"),
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Non => Self::AVenir,
            Self::AVenir => Self::ATester,
            Self::ATester => Self::AImprimer,
            Self::AImprimer => Self::Non,
        }
    }
}

/// Équipements de la fiche, dans l'ordre d'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Estop,
    Limits,
    Probe,
    LaserCross,
    Camera,
    LaserModule,
}

impl Item {
    pub const ALL: [Self; 6] = [Self::Estop, Self::Limits, Self::Probe, Self::LaserCross, Self::Camera, Self::LaserModule];

    pub fn index(self) -> usize {
        self as usize
    }
}

impl Equipment {
    /// Une correction de calibrage (équerrage, planéité) a été mesurée et peut s'appliquer.
    pub fn corrections_available(&self) -> bool {
        self.calibration.values().any(|r| r.correction.is_some())
    }

    /// Dernier résultat enregistré d'une procédure de calibrage.
    pub fn result(&self, p: Procedure) -> Option<&CalResult> {
        self.calibration.get(&p)
    }

    /// Enregistre le résultat d'une procédure (remplace le précédent).
    pub fn record(&mut self, p: Procedure, r: CalResult) {
        self.calibration.insert(p, r);
    }

    /// Équipement présent (fins de course : les trois axes).
    pub fn present(&self, i: Item) -> bool {
        match i {
            Item::Estop => self.estop,
            Item::Limits => self.can_home(),
            Item::Probe => self.probe,
            Item::LaserCross => self.laser_cross,
            Item::Camera => self.camera,
            Item::LaserModule => self.laser_module,
        }
    }

    pub fn set_present(&mut self, i: Item, on: bool) {
        match i {
            Item::Estop => self.estop = on,
            Item::Limits => self.limits = [on; 3],
            Item::Probe => self.probe = on,
            Item::LaserCross => self.laser_cross = on,
            Item::Camera => self.camera = on,
            Item::LaserModule => self.laser_module = on,
        }
    }

    /// Prise d'origine `$H` possible : fins de course sur les trois axes.
    pub fn can_home(&self) -> bool {
        self.limits.iter().all(|l| *l)
    }
}

/// Ce que vaut la position machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reference {
    /// Position inconnue (mise sous tension, alarme, arrêt, reconnexion).
    #[default]
    None,
    /// Zéro table pris à la main (coin avant gauche), en attendant les fins de course.
    TableZero,
    /// Prise d'origine faite par les fins de course.
    Homed,
}

impl Reference {
    pub fn valid(self) -> bool {
        self != Self::None
    }
}

/// Déplacement libre sans zéro valable (mm).
pub const FREE_MM: f64 = 1.0;
/// Déplacement accepté après une première validation (mm).
pub const FIRST_MM: f64 = 5.0;

/// Nombre de validations nécessaires pour un déplacement manuel de `dist` mm : aucune avec un
/// zéro valable ou sur l'émulateur ; sinon aucune sous 1 mm, une jusqu'à 5 mm, deux au-delà.
pub fn jog_validations(reference: Reference, emulator: bool, dist: f64) -> u8 {
    if emulator || reference.valid() || dist < FREE_MM {
        0
    } else if dist <= FIRST_MM {
        1
    } else {
        2
    }
}

/// Ce que le mode d'utilisation permet dans la page Machines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rights {
    /// Modifier la fiche (équipements, martyr, corrections).
    pub edit_fiche: bool,
    /// Onglets Calibrage, Réglages Grbl, Entretien et journal.
    pub expert_tabs: bool,
    /// Plus grand pas de déplacement manuel (mm).
    pub max_step_mm: f64,
    /// Vitesse de déplacement manuel la plus haute (mm/min).
    pub max_jog_feed: f64,
    /// Mettre la broche en marche à la main.
    pub spindle: bool,
    /// Déverrouiller (`$X`) et réinitialiser Grbl.
    pub unlock: bool,
    /// Saisie libre dans la console.
    pub console_input: bool,
    /// Démarrer un programme (en mode élève : seulement après le mot de passe du prof).
    pub run_program: bool,
}

impl Rights {
    pub fn of(mode: Mode) -> Self {
        match mode {
            Mode::Maker | Mode::Prof => Self {
                edit_fiche: true,
                expert_tabs: true,
                max_step_mm: f64::INFINITY,
                max_jog_feed: 2_000.0,
                spindle: true,
                unlock: true,
                console_input: true,
                run_program: true,
            },
            Mode::Eleve => Self {
                edit_fiche: false,
                expert_tabs: false,
                max_step_mm: 5.0,
                max_jog_feed: 1_000.0,
                spindle: false,
                unlock: false,
                console_input: false,
                run_program: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homing_needs_three_limit_switches() {
        let mut e = Equipment::default();
        assert!(!e.can_home());
        e.limits = [true, true, false];
        assert!(!e.can_home());
        e.limits = [true; 3];
        assert!(e.can_home());
    }

    #[test]
    fn presence_and_plans() {
        let mut e = Equipment::default();
        e.set_present(Item::Limits, true);
        assert!(e.can_home() && e.present(Item::Limits));
        e.set_present(Item::Camera, true);
        assert!(e.camera);
        assert_eq!(Plan::AImprimer.next(), Plan::Non);
        assert_eq!(Item::ALL.iter().map(|i| i.index()).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn defaults_match_the_3018_probe() {
        let e = Equipment::default();
        assert!((e.probe_height_mm - 19.5).abs() < 1e-9);
        assert!((e.probe_diameter_mm - 35.0).abs() < 1e-9);
        assert!(e.corrections, "corrections appliquées d'office");
    }

    #[test]
    fn jog_guard_without_valid_zero() {
        let r = Reference::None;
        assert_eq!(jog_validations(r, false, 0.1), 0);
        assert_eq!(jog_validations(r, false, 1.0), 1);
        assert_eq!(jog_validations(r, false, 5.0), 1);
        assert_eq!(jog_validations(r, false, 10.0), 2);
        assert_eq!(jog_validations(r, true, 50.0), 0, "émulateur : rien à valider");
        assert_eq!(jog_validations(Reference::TableZero, false, 50.0), 0);
        assert_eq!(jog_validations(Reference::Homed, false, 50.0), 0);
    }

    #[test]
    fn pupil_mode_is_restricted() {
        let e = Rights::of(Mode::Eleve);
        assert!(!e.edit_fiche && !e.expert_tabs && !e.spindle && !e.unlock && !e.console_input && !e.run_program);
        assert!(e.max_step_mm <= 5.0 && e.max_jog_feed <= 1_000.0);
        let m = Rights::of(Mode::Maker);
        assert_eq!(m, Rights::of(Mode::Prof));
        assert!(m.edit_fiche && m.spindle && m.console_input);
    }

    #[test]
    fn equipment_json_fills_missing_fields() {
        let e: Equipment = serde_json::from_str(r#"{"probe":true}"#).unwrap_or_default();
        assert!(e.probe);
        assert!((e.probe_height_mm - 19.5).abs() < 1e-9);
    }

    #[test]
    fn calendar_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(civil_from_days(20_792), (2026, 12, 5));
        let r = CalResult { date: "2026-12-05".into(), ..CalResult::default() };
        assert_eq!(r.date_fr(), "05/12/2026");
        assert_eq!(today().len(), 10);
    }

    #[test]
    fn calibration_results_are_kept_and_saved() {
        let mut e = Equipment::default();
        assert!(e.result(Procedure::TableZero).is_none());
        assert!(!e.corrections_available(), "rien de mesuré : rien à corriger");
        e.record(Procedure::TableZero, CalResult::today("cale de 0,10 mm"));
        assert!(e.result(Procedure::TableZero).is_some());
        assert!(!e.corrections_available(), "le zéro table ne corrige rien");
        e.record(
            Procedure::Squareness,
            CalResult { date: "2026-12-05".into(), measure: "0,3 mm sur 200".into(), correction: Some("équerrage".into()) },
        );
        assert!(e.corrections_available());
        // aller-retour par preferences.json
        let json = serde_json::to_string(&e).unwrap_or_default();
        let back: Equipment = serde_json::from_str(&json).unwrap_or_default();
        assert_eq!(back, e);
        // ancienne fiche sans calibrage : lue quand même
        let old: Equipment = serde_json::from_str("{\"estop\": true}").unwrap_or_default();
        assert!(old.estop && old.calibration.is_empty());
    }

    #[test]
    fn jogs_stay_in_the_table_zone() {
        let t = [300.0, 180.0, 45.0];
        // libre au milieu
        assert_eq!(clamp_jog([100.0, 50.0, 3.0], [10.0, -10.0, -1.0], t), [10.0, -10.0, -1.0]);
        // arrêté au bord : 290 en X, 0 en Y
        assert_eq!(clamp_jog([285.0, 2.0, 0.0], [10.0, -5.0, 0.0], t), [5.0, -2.0, 0.0]);
        // déjà dehors : on peut revenir, pas s'éloigner
        assert_eq!(clamp_jog([-3.0, 0.0, 0.0], [-1.0, 0.0, 0.0], t), [0.0, 0.0, 0.0]);
        assert_eq!(clamp_jog([-3.0, 0.0, 0.0], [1.0, 0.0, 0.0], t), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn corners_keep_the_margin() {
        let c = check_corners([300.0, 180.0, 45.0]);
        assert_eq!(c[0].1, [290.0, 0.0]);
        assert_eq!(c[1].1, [290.0, 170.0]);
        assert_eq!(c[2].1, [0.0, 170.0]);
    }
}
