//! Extension `mkc` : le projet MakerCraft.
//!
//! Un fichier `.mkc` est une archive zip à parties (format 2, `docs/reference/format-mkc.md`) :
//! `mimetype`, `manifest.json`, `projet/*.json` (données MakerCraft), `dessin/dessin.dxf` ou
//! `.dwg` (natif CadCraft), `modele/modele.sc` (natif SolidCraft, facultatif). Les natifs restent
//! tels quels : on peut les extraire et les ouvrir dans CadCraft ou SolidCraft.
//!
//! Les projets au format 1 (v0.1.x : `makercraft.json` à la racine) s'ouvrent et sont convertis
//! en mémoire sans rien demander ; ils sont écrits au format 2 au prochain enregistrement.

mod archive;

pub use archive::{FORMAT_VERSION, MIMETYPE, Manifest, ManifestPart, Part, is_v2, sha256_hex};

use std::io::{Cursor, Read};
use std::path::Path;

use makercraft_ext_api::{CommandSpec, ExtError, Extension, Registry, Value, json};
use serde::{Deserialize, Serialize};

/// Extension des fichiers projet.
pub const EXT: &str = "mkc";
/// Version des données du projet en mémoire (le format 1 lisait `makercraft.json`).
pub const FORMAT: u32 = 1;
/// Format 1 : données MakerCraft et modèle à la racine de l'archive.
pub const PROJECT_ENTRY: &str = "makercraft.json";
pub const MODEL_ENTRY: &str = "modele.sc";

/// Parties du format 2.
pub const PROJET_PART: &str = "projet/projet.json";
pub const MACHINE_PART: &str = "projet/machine.json";
pub const BRUT_PART: &str = "projet/brut.json";
pub const PARCOURS_PART: &str = "projet/parcours.json";
pub const CONTOURS_PART: &str = "dessin/contours.json";
pub const MODELE_PART: &str = "modele/modele.sc";
/// Pièce 3D importée, fichier STEP d'origine.
pub const PIECE_PART: &str = "modele/piece.step";
/// G-code gardé dans le projet (t150) et sa fiche (parties dont il dépend).
pub const GCODE_PART: &str = "usinage/programme.nc";
pub const USINAGE_PART: &str = "usinage/usinage.json";
/// Parties dont dépend le G-code : s'il en change une, il est « périmé ».
const GCODE_DEPENDS: [&str; 5] = [MACHINE_PART, BRUT_PART, PARCOURS_PART, "dessin/dessin.dxf", "dessin/dessin.dwg"];
/// Version de chacune de nos parties : monte à chaque changement incompatible.
pub const PART_VERSION: u64 = 1;
/// Version de `projet/parcours.json` quand il contient des ponts ou une grille. Une version de
/// MakerCraft qui ne les connaît pas doit refuser la partie : en les ignorant, elle écrirait un
/// programme qui détache les pièces.
pub const PARCOURS_PONTS_VERSION: u64 = 2;
/// Version de `projet/parcours.json` avec une profondeur de départ, ou un ordre qui reprend un
/// outil plus tard (avant elle, les parcours d'un même outil étaient toujours usinés ensemble).
pub const PARCOURS_ORDRE_VERSION: u64 = 3;
/// Version de `parcours.json` avec un sens d'usinage, un balayage, des finitions, des réglages de
/// perçage, des entrées et sorties, des hauteurs propres ou un surfaçage.
pub const PARCOURS_FINITION_VERSION: u64 = 4;
/// Version de `parcours.json` avec des copies retirées de la grille : une version plus ancienne
/// usinerait aussi les cases vides.
pub const PARCOURS_CASES_VERSION: u64 = 5;
/// Version de `parcours.json` avec des copies posées une à une (imbrication) : une version plus
/// ancienne n'usinerait que le dessin.
pub const PARCOURS_PLACES_VERSION: u64 = 6;
/// Versions des natifs écrits (à garder en accord avec le Cargo.toml du dépôt).
pub const CADCRAFT_VERSION: &str = "0.21.0";
pub const SOLIDCRAFT_VERSION: &str = "0.61.0";

/// Machine choisie (étape 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MachineSetup {
    /// Identifiant de la machine dans la banque d'outils (classe de machine, vitesses).
    pub tooldb_id: String,
    pub name: String,
    /// Courses X, Y, Z (mm).
    pub travel: [f64; 3],
    pub controller: String,
}

impl Default for MachineSetup {
    fn default() -> Self {
        Self { tooldb_id: String::new(), name: "CNC 3018 Pro".into(), travel: [300.0, 180.0, 45.0], controller: "Grbl 1.1".into() }
    }
}

/// Un des 9 points d'un rectangle (coins, milieux des côtés, centre) : zéro pièce X0 Y0 dans le
/// brut, ou position du brut sur la table (t132).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum XyOrigin {
    ArriereGauche,
    ArriereMilieu,
    ArriereDroit,
    MilieuGauche,
    Centre,
    MilieuDroit,
    #[default]
    AvantGauche,
    AvantMilieu,
    AvantDroit,
}

impl XyOrigin {
    /// Dans l'ordre de lecture d'une grille 3 x 3 vue de dessus (arrière en haut).
    pub const ALL: [Self; 9] = [Self::ArriereGauche, Self::ArriereMilieu, Self::ArriereDroit, Self::MilieuGauche, Self::Centre, Self::MilieuDroit, Self::AvantGauche, Self::AvantMilieu, Self::AvantDroit];

    pub fn label(self) -> &'static str {
        match self {
            Self::ArriereGauche => "coin arrière gauche",
            Self::ArriereMilieu => "milieu du bord arrière",
            Self::ArriereDroit => "coin arrière droit",
            Self::MilieuGauche => "milieu du bord gauche",
            Self::Centre => "centre",
            Self::MilieuDroit => "milieu du bord droit",
            Self::AvantGauche => "coin avant gauche",
            Self::AvantMilieu => "milieu du bord avant",
            Self::AvantDroit => "coin avant droit",
        }
    }

    /// Position dans le rectangle, en fraction de la largeur (X) et de la profondeur (Y),
    /// depuis le coin avant gauche.
    pub fn fraction(self) -> (f64, f64) {
        let i = Self::ALL.iter().position(|o| *o == self).unwrap_or(6);
        let (col, row) = (i % 3, i / 3);
        (col as f64 / 2.0, (2 - row) as f64 / 2.0)
    }
}

/// Sens du fil d'un brut en bois massif (t266).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Grain {
    #[default]
    Aucun,
    X,
    Y,
}

impl Grain {
    pub const ALL: [Self; 3] = [Self::Aucun, Self::X, Self::Y];
    pub fn label(self) -> &'static str {
        match self {
            Self::Aucun => "pas de fil (panneau, plastique, métal)",
            Self::X => "fil le long de X",
            Self::Y => "fil le long de Y",
        }
    }
}

/// Où se trouve le zéro pièce Z0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ZOrigin {
    #[default]
    Dessus,
    Dessous,
}

impl ZOrigin {
    pub const ALL: [Self; 2] = [Self::Dessus, Self::Dessous];
    pub fn label(self) -> &'static str {
        match self {
            Self::Dessus => "dessus du brut",
            Self::Dessous => "dessous du brut (martyr)",
        }
    }
}

/// Brut à usiner (étape 2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stock {
    /// Largeur (X), profondeur (Y), épaisseur (Z), mm.
    pub size: [f64; 3],
    /// Matière (clé de la banque d'outils, ex. « bois tendre »).
    pub material: String,
    pub xy_origin: XyOrigin,
    pub z_origin: ZOrigin,
    /// Position du brut sur la table de la machine (t132) et décalage depuis ce point (mm).
    pub table_anchor: XyOrigin,
    pub table_offset: [f64; 2],
    /// Sens du fil du bois (t266).
    pub grain: Grain,
}

impl Default for Stock {
    fn default() -> Self {
        Self { size: [200.0, 150.0, 10.0], material: String::new(), xy_origin: XyOrigin::AvantGauche, z_origin: ZOrigin::Dessus, table_anchor: XyOrigin::AvantGauche, table_offset: [0.0; 2], grain: Grain::Aucun }
    }
}

impl Stock {
    /// Coin avant gauche du brut sur la table (mm depuis le coin avant gauche de la course).
    pub fn on_table(&self, travel: [f64; 3]) -> [f64; 2] {
        let (fx, fy) = self.table_anchor.fraction();
        [fx * (travel[0] - self.size[0]) + self.table_offset[0], fy * (travel[1] - self.size[1]) + self.table_offset[1]]
    }

    /// Coin avant gauche du brut dans le repère du zéro pièce.
    pub fn corner_from_zero(&self) -> [f64; 2] {
        let (fx, fy) = self.xy_origin.fraction();
        [-fx * self.size[0], -fy * self.size[1]]
    }
}

/// Zone de bridage : rectangle interdit à l'outil, avec la hauteur de la bride au-dessus du brut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clamp {
    pub name: String,
    /// Coin bas gauche et dimensions (mm, repère du brut : X0 Y0 au coin avant gauche).
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Hauteur au-dessus du dessus du brut (mm).
    pub height: f64,
}

impl Default for Clamp {
    fn default() -> Self {
        Self { name: "Bride".into(), x: 0.0, y: 0.0, w: 20.0, h: 20.0, height: 15.0 }
    }
}

/// Type de parcours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PathKind {
    #[default]
    ContourExterieur,
    ContourInterieur,
    SurLeTrait,
    Poche,
    Percage,
    Gravure,
    /// Dresse le dessus du brut : ne suit aucun calque.
    Surfacage,
    /// Gravure en V : la profondeur suit la largeur des formes.
    GravureV,
    /// Arête abattue à la fraise en V.
    Chanfrein,
    /// Coups de gouge alignés.
    Texture,
}

impl PathKind {
    pub const ALL: [Self; 10] = [
        Self::ContourExterieur,
        Self::ContourInterieur,
        Self::SurLeTrait,
        Self::Poche,
        Self::Percage,
        Self::Gravure,
        Self::GravureV,
        Self::Chanfrein,
        Self::Texture,
        Self::Surfacage,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::ContourExterieur => "Contour extérieur",
            Self::ContourInterieur => "Contour intérieur",
            Self::SurLeTrait => "Sur le trait",
            Self::Poche => "Poche",
            Self::Percage => "Perçage",
            Self::Gravure => "Gravure",
            Self::Surfacage => "Surfaçage",
            Self::GravureV => "Gravure en V",
            Self::Chanfrein => "Chanfrein",
            Self::Texture => "Texture",
        }
    }

    /// Vrai pour les parcours qui demandent une fraise en V.
    pub fn needs_angle(self) -> bool {
        matches!(self, Self::GravureV | Self::Chanfrein)
    }

    /// Vrai pour les parcours qui laissent un arrondi dans les coins rentrants.
    pub fn has_corners(self) -> bool {
        matches!(self, Self::ContourExterieur | Self::ContourInterieur | Self::Poche)
    }

    /// Vrai pour les parcours qui détachent une pièce ou une chute (ils peuvent garder des ponts).
    pub fn is_cutout(self) -> bool {
        matches!(self, Self::ContourExterieur | Self::ContourInterieur | Self::SurLeTrait)
    }
}

/// Outil d'un parcours (copie des valeurs utiles, pour que le projet reste lisible sans la banque).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PathTool {
    /// Identifiant dans la banque d'outils (vide : outil saisi à la main).
    pub id: String,
    pub name: String,
    pub kind: String,
    pub diameter: f64,
    /// Angle (fraise en V), degrés.
    pub angle: f64,
    pub flutes: u32,
    /// Numéro T du magasin (absent : outil hors magasin).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// Pince à monter et queue (Ø mm), pour le rappel avant un changement d'outil.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collet: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shank: Option<f64>,
}

impl PathTool {
    /// Même outil à monter : même référence ou même nom, mêmes cotes, et pas deux numéros
    /// différents du magasin.
    pub fn same(&self, o: &Self) -> bool {
        let reference = (!self.id.is_empty() && self.id == o.id) || self.name == o.name;
        let numero = self.number.zip(o.number).is_none_or(|(a, b)| a == b);
        reference && numero && (self.diameter - o.diameter).abs() < 1e-9 && (self.angle - o.angle).abs() < 1e-9
    }
}

impl Default for PathTool {
    fn default() -> Self {
        Self { id: String::new(), name: "Fraise droite 3,175 mm".into(), kind: "flat".into(), diameter: 3.175, angle: 0.0, flutes: 2, number: None, collet: None, shank: None }
    }
}

/// Ponts d'attache d'une découpe : matière laissée au fond pour retenir la pièce.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabSettings {
    pub enabled: bool,
    /// Largeur et hauteur de matière laissée (mm).
    pub width: f64,
    pub height: f64,
    /// Espacement visé en placement automatique (mm).
    pub spacing: f64,
    /// Nombre de ponts par contour, au milieu des côtés ; absent : déduit de l'espacement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Positions choisies à la main (points du dessin) ; absent : placement automatique.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<[f64; 2]>>,
}

impl Default for TabSettings {
    fn default() -> Self {
        Self { enabled: false, width: 4.0, height: 2.0, spacing: 50.0, count: None, points: None }
    }
}

impl TabSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Débord d'un surfaçage autour du brut, par défaut (mm).
pub const OVERHANG: f64 = 13.0;

/// Perçage : remontées, pénétrations de plus en plus courtes, trous choisis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DrillSettings {
    /// Brise-copeaux (petit recul sur place) au lieu du débourrage (sortie du trou).
    pub chip_break: bool,
    /// Recul du brise-copeaux, ou distance au fond à la redescente (mm).
    pub back: f64,
    /// Ce que perd chaque pénétration sur la précédente (mm) ; 0 : toutes égales.
    pub decrease: f64,
    /// Pénétration la plus courte (mm).
    pub min_peck: f64,
    /// Descendre de la hauteur de la pointe en plus, pour un trou traversant.
    pub tip_through: bool,
    /// Ne percer que les cercles de ce diamètre (mm).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only: Option<f64>,
    /// Fraise droite plus petite que le trou : matière laissée sur le rayon par l'ébauche,
    /// enlevée ensuite par une passe de finition (mm ; 0 : pas de finition).
    pub finish_stock: f64,
    /// Passes dans la fraisure, en % de sa profondeur (descente de l'hélice de finition par
    /// tour) : plus elles sont fines, moins le cône garde de marches. 10 % par défaut.
    pub cone_pass_pct: f64,
    /// Fraisure faite par la même fraise droite, par interpolation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub countersink: Option<Countersink>,
    /// Genre de trou choisi dans l'assistant (pour le rouvrir tel quel).
    #[serde(skip_serializing_if = "is_default_kind")]
    pub hole: HoleKind,
    /// Diamètre à usiner, à la place de celui des cercles dessinés : avant-trou d'un taraudage,
    /// alésage à la cote (mm).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    /// Lamage pour une vis à tête cylindrique, fait par la même fraise droite.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counterbore: Option<Counterbore>,
    /// Filet usiné en hélice avec une fraise à fileter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<ThreadMill>,
    /// Trou de serrure à la fraise en T (t280).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyhole: Option<Keyhole>,
}

/// Fente d'un trou de serrure : la fraise en T plonge au centre du cercle, glisse de `length`
/// dans la direction `angle`, revient, puis remonte.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keyhole {
    /// Longueur de la fente (mm).
    pub length: f64,
    /// Direction, en degrés depuis +X (90 : vers le fond de la machine, le haut du dessin).
    pub angle: f64,
}

impl Default for Keyhole {
    fn default() -> Self {
        Self { length: 10.0, angle: 90.0 }
    }
}

fn is_default_kind(k: &HoleKind) -> bool {
    *k == HoleKind::default()
}

impl Default for DrillSettings {
    fn default() -> Self {
        Self {
            chip_break: false,
            back: 0.5,
            decrease: 0.0,
            min_peck: 0.5,
            tip_through: false,
            only: None,
            finish_stock: 0.1,
            cone_pass_pct: 10.0,
            countersink: None,
            hole: HoleKind::Simple,
            diameter: None,
            counterbore: None,
            thread: None,
            keyhole: None,
        }
    }
}

/// Genre de trou de l'assistant Trous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoleKind {
    /// Trou droit (ou déduit des autres réglages pour un ancien projet).
    #[default]
    Simple,
    /// Fraisure pour vis à tête conique.
    Fraise,
    /// Chanfrein d'entrée.
    Chanfrein,
    /// Lamage pour vis à tête cylindrique.
    Lame,
    /// Avant-trou de taraudage, ou filet à la fraise à fileter.
    Taraude,
    /// Agrandir un trou existant à la cote.
    Alesage,
    /// Empreinte de centrage avant le foret.
    Pointage,
    /// Trou de serrure (accroche murale) à la fraise en T.
    Serrure,
}

/// Lamage : un cylindre plus large en haut du trou.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counterbore {
    /// Diamètre du lamage (mm).
    pub diameter: f64,
    /// Profondeur du lamage sous le départ (mm).
    pub depth: f64,
}

impl Default for Counterbore {
    fn default() -> Self {
        Self { diameter: 6.5, depth: 3.4 }
    }
}

/// Filetage intérieur à la fraise à fileter : une hélice d'un pas par tour, du fond vers le haut.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThreadMill {
    /// Diamètre nominal du filet (mm), 3 pour un M3.
    pub major: f64,
    /// Pas (mm par tour).
    pub pitch: f64,
    /// Longueur filetée sous le départ (mm).
    pub length: f64,
}

impl Default for ThreadMill {
    fn default() -> Self {
        Self { major: 6.0, pitch: 1.0, length: 6.0 }
    }
}

/// Filetage métrique ISO à pas gros : diamètre, pas et diamètre de l'avant-trou au foret.
pub const METRIC_THREADS: [(f64, f64, f64); 8] = [(2.0, 0.4, 1.6), (2.5, 0.45, 2.05), (3.0, 0.5, 2.5), (4.0, 0.7, 3.3), (5.0, 0.8, 4.2), (6.0, 1.0, 5.0), (8.0, 1.25, 6.8), (10.0, 1.5, 8.5)];

/// Fraisure pour une vis à tête conique.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Countersink {
    /// Diamètre en surface (mm).
    pub diameter: f64,
    /// Angle de la tête de vis (degrés), 90° pour les vis métriques et la plupart des vis à bois.
    pub angle: f64,
}

impl Default for Countersink {
    fn default() -> Self {
        Self { diameter: 6.0, angle: 90.0 }
    }
}

impl Countersink {
    /// Profondeur où le cône rejoint un trou de diamètre `hole`, sous le départ.
    pub fn depth(&self, hole: f64) -> f64 {
        let t = (self.angle.clamp(10.0, 170.0) / 2.0).to_radians().tan();
        ((self.diameter - hole) / 2.0 / t).max(0.0)
    }
}

impl DrillSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Profondeurs successives de `start` à `end`, la première pénétration valant `first`.
    pub fn levels(&self, start: f64, end: f64, first: f64) -> Vec<f64> {
        let mut out = Vec::new();
        let (mut d, mut peck) = (start.max(0.0), first);
        while first > 1e-3 && d + peck < end - 1e-6 && out.len() < 10_000 {
            d += peck;
            out.push(d);
            peck = (peck - self.decrease.max(0.0)).max(self.min_peck.max(0.05).min(first));
        }
        out.push(end);
        out
    }
}

/// Façon d'atteindre la profondeur d'une passe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EntryKind {
    #[default]
    Plongee,
    Arc,
    Helice,
    Rampe,
}

impl EntryKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Plongee => "Plongée droite",
            Self::Arc => "Arc tangent",
            Self::Helice => "Hélice",
            Self::Rampe => "Rampe",
        }
    }

    /// Entrées possibles pour un type de parcours : rien n'est de la chute sur le trait, et une
    /// poche n'a pas de côté où plonger avant l'arc.
    pub fn of(kind: PathKind) -> &'static [Self] {
        match kind {
            PathKind::ContourExterieur | PathKind::ContourInterieur => &[Self::Plongee, Self::Arc, Self::Helice, Self::Rampe],
            PathKind::SurLeTrait => &[Self::Plongee, Self::Rampe],
            PathKind::Poche => &[Self::Plongee, Self::Helice, Self::Rampe],
            _ => &[Self::Plongee],
        }
    }
}

/// Entrée, sortie et point de départ d'un contour ou d'une poche.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeadSettings {
    pub entry: EntryKind,
    /// Rayon des arcs (mm) ; absent : celui de l'outil.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// Pente de l'hélice et de la rampe (degrés).
    pub angle: f64,
    /// Sortie en arc tangent.
    pub exit: bool,
    /// Trajet repassé au-delà du point de départ (mm).
    pub overlap: f64,
    /// Points de départ choisis à la main (points du dessin).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub starts: Vec<[f64; 2]>,
}

impl Default for LeadSettings {
    fn default() -> Self {
        Self { entry: EntryKind::Plongee, radius: None, angle: 3.0, exit: false, overlap: 0.0, starts: Vec::new() }
    }
}

impl LeadSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Arête à chanfreiner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EdgeSide {
    /// Un contour dans un autre est un trou.
    #[default]
    Auto,
    /// Tour d'une pièce : la fraise passe dehors.
    Piece,
    /// Bord d'un trou : la fraise passe dedans.
    Trou,
}

impl EdgeSide {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Piece, Self::Trou];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Pièce dehors, trous dedans",
            Self::Piece => "Tour d'une pièce",
            Self::Trou => "Bord d'un trou",
        }
    }
}

/// Réglages d'un chanfrein.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChamferSettings {
    /// Largeur vue de dessus (mm).
    pub width: f64,
    /// Descente supplémentaire de la pointe sous l'arête (mm).
    pub tip: f64,
    pub side: EdgeSide,
}

impl Default for ChamferSettings {
    fn default() -> Self {
        Self { width: 1.0, tip: 0.5, side: EdgeSide::Auto }
    }
}

impl ChamferSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Réglages d'une texture ; la direction est `raster`, l'écart des rangées `stepover`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextureSettings {
    /// Longueur des coups (mm).
    pub min_length: f64,
    pub max_length: f64,
    /// Part de la profondeur laissée au hasard, de 0 à 1.
    pub variation: f64,
    /// Tirage : un autre nombre donne d'autres coups.
    pub seed: u32,
}

impl Default for TextureSettings {
    fn default() -> Self {
        Self { min_length: 5.0, max_length: 15.0, variation: 0.4, seed: 1 }
    }
}

impl TextureSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Dégagement d'un angle rentrant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReliefKind {
    /// Le coin garde l'arrondi de la fraise.
    #[default]
    Aucun,
    /// À 45°, sur la bissectrice.
    Diagonal,
    /// Encoche dans la paroi gauche ou droite.
    Horizontal,
    /// Encoche dans la paroi haute ou basse.
    Vertical,
}

impl ReliefKind {
    pub const ALL: [Self; 4] = [Self::Aucun, Self::Diagonal, Self::Horizontal, Self::Vertical];

    pub fn label(self) -> &'static str {
        match self {
            Self::Aucun => "Aucun",
            Self::Diagonal => "À 45°",
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
        }
    }
}

/// Dégagements d'angle d'un parcours : le même partout, sauf les coins réglés à part.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReliefSettings {
    pub kind: ReliefKind,
    /// Coins réglés un par un (point du dessin).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<([f64; 2], ReliefKind)>,
}

impl ReliefSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Dégagement du coin placé en `p`.
    pub fn at(&self, p: [f64; 2]) -> ReliefKind {
        self.corners.iter().find(|(c, _)| same_place(*c, p)).map_or(self.kind, |(_, k)| *k)
    }

    /// Passe le coin `p` au dégagement suivant.
    pub fn next(&mut self, p: [f64; 2]) -> ReliefKind {
        let now = self.at(p);
        let i = ReliefKind::ALL.iter().position(|k| *k == now).unwrap_or(0);
        let k = ReliefKind::ALL[(i + 1) % ReliefKind::ALL.len()];
        self.corners.retain(|(c, _)| !same_place(*c, p));
        if k != self.kind {
            self.corners.push((p, k));
        }
        k
    }
}

fn same_place(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 0.05
}

/// Ébauche et finitions d'un contour ou d'une poche : matière laissée par l'ébauche contre les
/// flancs et au fond, et passes qui l'enlèvent, chacune pouvant être faite seule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FinishSettings {
    pub roughing: bool,
    /// Surépaisseur des flancs et du fond (mm).
    pub side_stock: f64,
    pub floor_stock: f64,
    /// Passes de finition des flancs (en une seule hauteur) et du fond.
    pub side: bool,
    pub floor: bool,
    /// Avance de chaque finition (mm/min) ; absente : celle du parcours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side_feed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor_feed: Option<f64>,
}

impl Default for FinishSettings {
    fn default() -> Self {
        Self { roughing: true, side_stock: 0.0, floor_stock: 0.0, side: false, floor: false, side_feed: None, floor_feed: None }
    }
}

impl FinishSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Grille de copies du projet sur la plaque : le dessin est la copie en bas à gauche.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub columns: u32,
    pub rows: u32,
    /// Écart entre deux copies (mm) ; absent : diamètre de la fraise du contour extérieur, pour que
    /// deux pièces voisines partagent la même saignée.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Avec un même outil, finir une pièce avant de passer à la suivante.
    pub piece_by_piece: bool,
    /// Cases de la grille laissées vides (colonne, rangée, à partir de 0). La case 0, 0 est le
    /// dessin : elle reste toujours.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<[u32; 2]>,
    /// Copies posées une à une (imbrication, copie déplacée ou tournée à la main), en plus du
    /// dessin. Quand il y en a, elles remplacent les colonnes et les rangées.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placed: Vec<Placed>,
}

/// Une copie posée : le dessin tourné de `angle` degrés autour de son origine, puis déplacé de
/// `x`, `y` (mm).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Placed {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
}

impl Placed {
    /// Point du dessin reporté sur cette copie.
    pub fn apply(&self, p: [f64; 2]) -> [f64; 2] {
        let (s, c) = self.angle.to_radians().sin_cos();
        [p[0] * c - p[1] * s + self.x, p[0] * s + p[1] * c + self.y]
    }

    /// La même copie tournée de `delta` degrés autour du point `pivot` (sur la plaque).
    pub fn turned(&self, delta: f64, pivot: [f64; 2]) -> Self {
        let (s, c) = delta.to_radians().sin_cos();
        let (dx, dy) = (self.x - pivot[0], self.y - pivot[1]);
        let angle = (self.angle + delta).rem_euclid(360.0);
        Self { x: pivot[0] + dx * c - dy * s, y: pivot[1] + dx * s + dy * c, angle: if (angle - 360.0).abs() < 1e-9 { 0.0 } else { angle } }
    }
}

impl Default for Grid {
    fn default() -> Self {
        Self { columns: 1, rows: 1, gap: None, piece_by_piece: false, removed: Vec::new(), placed: Vec::new() }
    }
}

impl Grid {
    /// Nombre de copies, dessin compris.
    pub fn count(&self) -> u32 {
        if !self.placed.is_empty() {
            return u32::try_from(self.placed.len()).unwrap_or(u32::MAX).saturating_add(1);
        }
        let (c, r) = (self.columns.max(1), self.rows.max(1));
        let empty = (0..c).flat_map(|i| (0..r).map(move |j| (i, j))).filter(|(i, j)| !self.has(*i, *j)).count();
        c.saturating_mul(r).saturating_sub(u32::try_from(empty).unwrap_or(u32::MAX))
    }

    /// La case `column`, `row` porte une copie.
    pub fn has(&self, column: u32, row: u32) -> bool {
        (column, row) == (0, 0) || !self.removed.contains(&[column, row])
    }

    /// Retire la copie de la case, ou la remet. La case du dessin ne change pas.
    pub fn toggle(&mut self, column: u32, row: u32) {
        if (column, row) == (0, 0) {
            return;
        }
        if let Some(k) = self.removed.iter().position(|c| *c == [column, row]) {
            self.removed.remove(k);
        } else {
            self.removed.push([column, row]);
        }
    }

    /// Oublie les cases vides qui sortent de la grille.
    pub fn prune(&mut self) {
        let (c, r) = (self.columns.max(1), self.rows.max(1));
        self.removed.retain(|[i, j]| *i < c && *j < r && (*i, *j) != (0, 0));
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Parcours d'usinage (étape 4) : un outil qui suit les contours d'un ou plusieurs calques.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Toolpath {
    pub name: String,
    pub enabled: bool,
    pub kind: PathKind,
    /// Calques visés (un calque = un contour).
    pub layers: Vec<String>,
    pub tool: PathTool,
    /// Profondeur de départ sous le dessus du brut (mm) : 0, ou le fond d'un parcours précédent.
    #[serde(skip_serializing_if = "is_zero")]
    pub start_depth: f64,
    /// Profondeur finale (mm, positive) et passe.
    pub depth: f64,
    pub stepdown: f64,
    /// Recouvrement des poches (mm).
    pub stepover: f64,
    /// Avance, plongée (mm/min), rotation (tr/min).
    pub feed: f64,
    pub plunge: f64,
    pub rpm: f64,
    /// Ponts d'attache (découpes seulement).
    #[serde(skip_serializing_if = "TabSettings::is_default")]
    pub tabs: TabSettings,
    /// Usinage en avalant (contours et poches) ; sinon en opposition.
    #[serde(skip_serializing_if = "is_false")]
    pub climb: bool,
    /// Poche vidée en lignes parallèles à cet angle (degrés) ; absent : en anneaux.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raster: Option<f64>,
    #[serde(skip_serializing_if = "FinishSettings::is_default")]
    pub finish: FinishSettings,
    #[serde(skip_serializing_if = "DrillSettings::is_default")]
    pub drill: DrillSettings,
    #[serde(skip_serializing_if = "LeadSettings::is_default")]
    pub lead: LeadSettings,
    #[serde(skip_serializing_if = "ReliefSettings::is_default")]
    pub relief: ReliefSettings,
    /// Hauteur des déplacements entre deux zones du parcours, et début de la plongée (mm au-dessus
    /// du brut) ; absentes : la hauteur de sécurité du projet, et 1 mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retract: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approach: Option<f64>,
    /// Poche : diamètre de la fraise passée avant ; seule la matière qu'elle a laissée est reprise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest: Option<f64>,
    /// Gravure en V : laisser en relief le milieu des formes trop larges pour la profondeur.
    #[serde(skip_serializing_if = "is_false")]
    pub keep_middle: bool,
    #[serde(skip_serializing_if = "ChamferSettings::is_default")]
    pub chamfer: ChamferSettings,
    #[serde(skip_serializing_if = "TextureSettings::is_default")]
    pub texture: TextureSettings,
    /// Débord d'un surfaçage autour du brut (mm) ; absent : [`OVERHANG`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overhang: Option<f64>,
    /// Parcours liés : un trou fait par deux outils (la fraisure à la fraise conique, puis le
    /// perçage) porte le même numéro sur ses deux parcours, réglés ensemble dans l'assistant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<u32>,
}

impl Toolpath {
    /// Hauteur de la pointe à ajouter pour qu'un foret débouche (mm).
    /// Perçage fait par interpolation : une fraise droite, pas un foret ni une fraise conique.
    pub fn interpolated(&self) -> bool {
        self.kind == PathKind::Percage && self.tool.kind == "flat"
    }

    /// Filet usiné en hélice : une fraise à fileter et un filetage réglé.
    pub fn threaded(&self) -> bool {
        self.kind == PathKind::Percage && self.tool.kind == "thread" && self.drill.thread.is_some()
    }

    pub fn tip(&self) -> f64 {
        if self.kind != PathKind::Percage || !self.drill.tip_through || self.tool.kind != "drill" {
            return 0.0;
        }
        let angle = if self.tool.angle > 1.0 { self.tool.angle } else { 118.0 };
        self.tool.diameter / 2.0 / (angle.min(179.0) / 2.0).to_radians().tan()
    }

    /// Tangente du demi-angle d'une fraise en V ; `None` si l'outil n'a pas d'angle.
    pub fn half_angle_tan(&self) -> Option<f64> {
        (5.0..=170.0).contains(&self.tool.angle).then(|| (self.tool.angle / 2.0).to_radians().tan())
    }

    /// Profondeur de la pointe pour la largeur de chanfrein demandée.
    pub fn chamfer_depth(&self) -> Option<f64> {
        Some(self.start_depth + self.chamfer.width / self.half_angle_tan()? + self.chamfer.tip)
    }

    /// Type de parcours qui peut laisser une surépaisseur et la reprendre.
    pub fn can_finish(&self) -> bool {
        matches!(self.kind, PathKind::ContourExterieur | PathKind::ContourInterieur | PathKind::Poche)
    }

    /// Réglages qu'une version sans finitions ignorerait en usinant autre chose.
    fn has_strategy(&self) -> bool {
        self.climb
            || self.raster.is_some()
            || !self.finish.is_default()
            || !self.drill.is_default()
            || !self.lead.is_default()
            || !self.relief.is_default()
            || self.retract.is_some()
            || self.approach.is_some()
            || self.rest.is_some()
            || self.interpolated()
            || matches!(self.kind, PathKind::Surfacage | PathKind::GravureV | PathKind::Chanfrein | PathKind::Texture)
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)] // signature demandée par serde
fn is_false(v: &bool) -> bool {
    !*v
}

#[allow(clippy::trivially_copy_pass_by_ref)] // signature demandée par serde
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for Toolpath {
    fn default() -> Self {
        Self {
            name: "Parcours".into(),
            enabled: true,
            kind: PathKind::ContourExterieur,
            layers: Vec::new(),
            tool: PathTool::default(),
            start_depth: 0.0,
            depth: 3.0,
            stepdown: 1.0,
            stepover: 1.5,
            feed: 600.0,
            plunge: 200.0,
            rpm: 10_000.0,
            tabs: TabSettings::default(),
            climb: false,
            raster: None,
            finish: FinishSettings::default(),
            drill: DrillSettings::default(),
            lead: LeadSettings::default(),
            relief: ReliefSettings::default(),
            retract: None,
            approach: None,
            rest: None,
            keep_middle: false,
            chamfer: ChamferSettings::default(),
            texture: TextureSettings::default(),
            overhang: None,
            link: None,
        }
    }
}

/// Données MakerCraft d'un projet, dans l'ordre des étapes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format: u32,
    pub machine: MachineSetup,
    pub stock: Stock,
    pub clamps: Vec<Clamp>,
    /// Parcours, dans l'ordre d'usinage.
    pub toolpaths: Vec<Toolpath>,
    /// Outils retenus pour la pièce (copie des fiches, pour relire le projet sans la banque).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<PathTool>,
    /// Copies du projet sur la plaque.
    #[serde(skip_serializing_if = "Grid::is_default")]
    pub grid: Grid,
    /// Hauteur de sécurité au-dessus du brut (mm) ; relevée au-dessus des brides si besoin.
    pub safe_z: f64,
    /// Commentaires libres, par contour (nom du calque).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub comments: std::collections::BTreeMap<String, String>,
    /// Placement de l'image de fond (l'image elle-même est dans [`MkcFile::fond`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fond: Option<Fond>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            format: FORMAT,
            machine: MachineSetup::default(),
            stock: Stock::default(),
            clamps: Vec::new(),
            toolpaths: Vec::new(),
            tools: Vec::new(),
            grid: Grid::default(),
            safe_z: 5.0,
            comments: std::collections::BTreeMap::new(),
            fond: None,
        }
    }
}

impl Project {
    /// Hauteur de dégagement réelle : au-dessus des brides les plus hautes.
    pub fn clearance(&self) -> f64 {
        self.clamps.iter().map(|c| c.height + 2.0).fold(self.safe_z, f64::max)
    }
}

/// Contenu d'un fichier `.mkc`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MkcFile {
    pub project: Project,
    /// Dessin CadCraft : nom (`dessin.dxf` ou `dessin.dwg`) et octets.
    pub drawing: Option<(String, Vec<u8>)>,
    /// Modèle SolidCraft.
    pub model: Option<Vec<u8>>,
    /// Pièce 3D : le fichier STEP importé, tel quel.
    pub piece: Option<Vec<u8>>,
    /// Image de fond (t282) : type (`image/png` ou `image/jpeg`) et octets du fichier d'origine.
    pub fond: Option<(String, Vec<u8>)>,
    /// Parties que cette version ne lit pas (type inconnu, version plus récente) : recopiées
    /// telles quelles à l'enregistrement, avec leur ligne du manifeste.
    pub extra: Vec<Part>,
    /// G-code gardé dans le projet (option, t150).
    pub gcode: Option<Gcode>,
    /// Avertissements de lecture (partie abîmée, trop récente, entrée hors manifeste...).
    pub warnings: Vec<String>,
    /// Format du fichier lu : 1 (converti en mémoire), 2, ou 0 pour un projet neuf.
    pub source_format: u32,
}

fn zerr(e: impl std::fmt::Display) -> String {
    format!("archive .mkc : {e}")
}

/// G-code gardé dans le projet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gcode {
    pub program: Vec<u8>,
    /// Empreinte des parties dont il dépend, au moment où il a été produit. Vide : G-code tout
    /// juste produit, les empreintes sont prises à l'enregistrement.
    pub depends: std::collections::BTreeMap<String, String>,
    /// À la lecture : une des parties a changé depuis (le G-code ne correspond plus au projet).
    pub stale: bool,
}

impl Gcode {
    /// G-code tout juste produit à partir du projet.
    pub fn fresh(program: Vec<u8>) -> Self {
        Self { program, ..Self::default() }
    }
}

/// `usinage/usinage.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct UsinagePart {
    file: String,
    depends: std::collections::BTreeMap<String, String>,
}

/// `projet/projet.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ProjetPart {
    units: String,
    safe_z: f64,
}

impl Default for ProjetPart {
    fn default() -> Self {
        Self { units: "mm".into(), safe_z: Project::default().safe_z }
    }
}

/// `projet/brut.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct BrutPart {
    stock: Stock,
    clamps: Vec<Clamp>,
}

/// `projet/parcours.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ParcoursPart {
    toolpaths: Vec<Toolpath>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<PathTool>,
    #[serde(skip_serializing_if = "Grid::is_default")]
    grid: Grid,
}

impl ParcoursPart {
    /// La plus ancienne version qui dit tout : les projets sans pont, ni grille, ni profondeur de
    /// départ restent lisibles par les versions précédentes.
    fn version(&self) -> u64 {
        if !self.grid.placed.is_empty() {
            return PARCOURS_PLACES_VERSION;
        }
        if !self.grid.removed.is_empty() {
            return PARCOURS_CASES_VERSION;
        }
        if self.toolpaths.iter().any(Toolpath::has_strategy) {
            return PARCOURS_FINITION_VERSION;
        }
        if self.toolpaths.iter().any(|t| t.start_depth != 0.0) || regroup(&self.toolpaths) != self.toolpaths {
            return PARCOURS_ORDRE_VERSION;
        }
        let plain = self.grid.is_default() && self.toolpaths.iter().all(|t| !t.tabs.enabled);
        if plain { PART_VERSION } else { PARCOURS_PONTS_VERSION }
    }
}

/// Parcours rassemblés par outil, dans l'ordre de première utilisation : c'est ainsi que les
/// versions 1 et 2 étaient usinées, quel que soit l'ordre de la liste.
fn regroup(v: &[Toolpath]) -> Vec<Toolpath> {
    let mut out: Vec<Toolpath> = Vec::with_capacity(v.len());
    for t in v {
        let at = out.iter().rposition(|o| o.tool.same(&t.tool)).map_or(out.len(), |i| i + 1);
        out.insert(at, t.clone());
    }
    out
}

/// Version la plus récente que l'on sait lire, selon le type de la partie.
fn known_version(kind: &str) -> u64 {
    if kind == "mkc.parcours" { PARCOURS_PLACES_VERSION } else { PART_VERSION }
}

/// `dessin/contours.json` : ce que CadCraft ne garde pas.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ContoursPart {
    comments: std::collections::BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fond: Option<Fond>,
}

/// Image de fond à décalquer (t282) : posée sous le dessin, jamais usinée ni exportée.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fond {
    /// Coin bas gauche de l'image et largeur réelle (mm, repère du dessin).
    pub x: f64,
    pub y: f64,
    pub width: f64,
    /// Opacité, de 0 à 1.
    pub opacity: f64,
    /// Montrée ou cachée.
    pub visible: bool,
}

impl Default for Fond {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, width: 100.0, opacity: 0.5, visible: true }
    }
}

/// Image de fond rangée dans le projet.
pub const FOND_PART: &str = "dessin/fond";

fn json_part<T: Serialize>(path: &str, kind: &str, v: &T) -> Result<Part, String> {
    json_part_version(path, kind, PART_VERSION, v)
}

fn json_part_version<T: Serialize>(path: &str, kind: &str, version: u64, v: &T) -> Result<Part, String> {
    let bytes = serde_json::to_vec_pretty(v).map_err(|e| format!("{path} : {e}"))?;
    Ok(Part::new(path, kind, version.into(), bytes))
}

impl MkcFile {
    /// Vrai si le fichier lu était au format 1 (converti en mémoire).
    pub fn migrated(&self) -> bool {
        self.source_format == 1
    }

    /// Parties du format 2 pour ce projet (les parties conservées gardent la priorité sur un
    /// chemin identique : une partie trop récente n'est jamais écrasée).
    pub fn parts(&self) -> Result<Vec<Part>, String> {
        let p = &self.project;
        let parcours = ParcoursPart { toolpaths: p.toolpaths.clone(), tools: p.tools.clone(), grid: p.grid.clone() };
        let mut parts = vec![
            json_part(PROJET_PART, "mkc.projet", &ProjetPart { units: "mm".into(), safe_z: p.safe_z })?,
            json_part(MACHINE_PART, "mkc.machine", &p.machine)?,
            json_part(BRUT_PART, "mkc.brut", &BrutPart { stock: p.stock.clone(), clamps: p.clamps.clone() })?,
            json_part_version(PARCOURS_PART, "mkc.parcours", parcours.version(), &parcours)?,
        ];
        if !p.comments.is_empty() || p.fond.is_some() {
            parts.push(json_part(CONTOURS_PART, "mkc.contours", &ContoursPart { comments: p.comments.clone(), fond: p.fond.clone() })?);
        }
        if let Some((kind, bytes)) = &self.fond {
            parts.push(Part::new(FOND_PART, kind, serde_json::Value::Null, bytes.clone()));
        }
        if let Some((name, bytes)) = &self.drawing {
            let ext = if name.to_ascii_lowercase().ends_with(".dwg") { "dwg" } else { "dxf" };
            parts.push(Part::new(&format!("dessin/dessin.{ext}"), &format!("cadcraft.{ext}"), CADCRAFT_VERSION.into(), bytes.clone()));
        }
        if let Some(bytes) = &self.model {
            parts.push(Part::new(MODELE_PART, "solidcraft.sc", SOLIDCRAFT_VERSION.into(), bytes.clone()));
        }
        if let Some(bytes) = &self.piece {
            parts.push(Part::new(PIECE_PART, "model/step", serde_json::Value::Null, bytes.clone()));
        }
        if let Some(g) = &self.gcode {
            let depends = if g.depends.is_empty() {
                parts.iter().filter(|p| GCODE_DEPENDS.contains(&p.entry.path.as_str())).map(|p| (p.entry.path.clone(), p.entry.sha256.clone())).collect()
            } else {
                g.depends.clone()
            };
            parts.push(json_part(USINAGE_PART, "mkc.usinage", &UsinagePart { file: GCODE_PART.into(), depends })?);
            parts.push(Part::new(GCODE_PART, "text/x-gcode", serde_json::Value::Null, g.program.clone()));
        }
        parts.retain(|g| !self.extra.iter().any(|x| x.entry.path == g.entry.path));
        parts.extend(self.extra.iter().cloned());
        Ok(parts)
    }

    /// Archive au format 2.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        archive::write_archive(&self.parts()?, concat!("MakerCraft ", env!("CARGO_PKG_VERSION")))
    }

    /// Lit un `.mkc` au format 2, ou au format 1 (converti en mémoire, voir [`MkcFile::migrated`]).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if is_v2(bytes) { Self::from_v2(bytes) } else { Self::from_v1(bytes) }
    }

    fn from_v2(bytes: &[u8]) -> Result<Self, String> {
        let entries = archive::read_entries(bytes)?;
        let get = |name: &str| entries.iter().find(|(n, _)| n == name).map(|(_, b)| b.as_slice());
        let man = get(archive::MANIFEST_ENTRY).ok_or("manifest.json absent : projet abîmé")?;
        let man: Manifest = serde_json::from_slice(man).map_err(|e| format!("manifest.json : {e}"))?;
        if man.format != "makercraft" {
            return Err(format!("manifest.json : format « {} » inconnu", man.format));
        }
        if man.format_version > FORMAT_VERSION {
            return Err(format!("projet écrit par une version plus récente de MakerCraft (format {})", man.format_version));
        }
        let mut f = Self { source_format: 2, ..Self::default() };
        let mut known = BTreeSetLike::default();
        let mut usinage: Option<UsinagePart> = None;
        let mut program: Option<Vec<u8>> = None;
        for e in &man.parts {
            archive::check_name(&e.path)?;
            known.0.push(e.path.clone());
            let Some(b) = get(&e.path) else {
                if e.path == PROJET_PART {
                    return Err(format!("{PROJET_PART} absent : ce n'est pas un projet MakerCraft complet"));
                }
                f.warnings.push(format!("partie manquante : {}", e.path));
                continue;
            };
            if sha256_hex(b) != e.sha256 || b.len() as u64 != e.size {
                if e.path == PROJET_PART {
                    return Err(format!("{PROJET_PART} abîmé (empreinte fausse) : ouverture impossible"));
                }
                f.warnings.push(format!("partie abîmée, ignorée : {}", e.path));
                continue;
            }
            let part = Part { entry: e.clone(), bytes: b.to_vec() };
            let ours = e.kind.starts_with("mkc.");
            if ours && part.int_version() > known_version(&e.kind) {
                f.warnings.push(format!("{} : enregistré avec une version plus récente de MakerCraft, gardé tel quel", e.path));
                f.extra.push(part);
                continue;
            }
            if e.kind == "mkc.usinage" {
                match serde_json::from_slice::<UsinagePart>(&part.bytes) {
                    Ok(u) => usinage = Some(u),
                    Err(err) => f.warnings.push(format!("{} : {err}, G-code du projet ignoré", e.path)),
                }
                continue;
            }
            if e.path == GCODE_PART {
                program = Some(part.bytes);
                continue;
            }
            if let Err(err) = f.load_part(&part) {
                if e.path == PROJET_PART {
                    return Err(err);
                }
                f.warnings.push(format!("{err} : partie gardée telle quelle"));
                f.extra.push(part);
            }
        }
        if let (Some(u), Some(program)) = (usinage, program) {
            let current = |path: &str| man.parts.iter().find(|p| p.path == path).map(|p| p.sha256.clone());
            let stale = u.depends.iter().any(|(path, sha)| current(path).as_ref() != Some(sha))
                || GCODE_DEPENDS.iter().any(|d| current(d).is_some() && !u.depends.contains_key(*d));
            f.gcode = Some(Gcode { program, depends: u.depends, stale });
        }
        for (n, _) in &entries {
            if n != archive::MIMETYPE_ENTRY && n != archive::MANIFEST_ENTRY && !known.0.contains(n) {
                f.warnings.push(format!("entrée hors manifeste, ignorée : {n}"));
            }
        }
        Ok(f)
    }

    /// Range une partie connue dans le projet ; une partie de type inconnu va dans `extra`.
    fn load_part(&mut self, part: &Part) -> Result<(), String> {
        let path = part.entry.path.as_str();
        let b = part.bytes.as_slice();
        let bad = |e: serde_json::Error| format!("{path} : {e}");
        match part.entry.kind.as_str() {
            "mkc.projet" => {
                let v: ProjetPart = serde_json::from_slice(b).map_err(bad)?;
                self.project.safe_z = v.safe_z;
            }
            "mkc.machine" => self.project.machine = serde_json::from_slice(b).map_err(bad)?,
            "mkc.brut" => {
                let v: BrutPart = serde_json::from_slice(b).map_err(bad)?;
                self.project.stock = v.stock;
                self.project.clamps = v.clamps;
            }
            "mkc.parcours" => {
                let v: ParcoursPart = serde_json::from_slice(b).map_err(bad)?;
                self.project.toolpaths = if part.int_version() < PARCOURS_ORDRE_VERSION { regroup(&v.toolpaths) } else { v.toolpaths };
                self.project.tools = v.tools;
                self.project.grid = v.grid;
            }
            "mkc.contours" => {
                let v = serde_json::from_slice::<ContoursPart>(b).map_err(bad)?;
                self.project.comments = v.comments;
                self.project.fond = v.fond;
            }
            "image/png" | "image/jpeg" if path == FOND_PART => self.fond = Some((part.entry.kind.clone(), b.to_vec())),
            "cadcraft.dxf" | "cadcraft.dwg" => {
                let name = if part.entry.kind.ends_with("dwg") { "dessin.dwg" } else { "dessin.dxf" };
                self.drawing = Some((name.to_owned(), b.to_vec()));
            }
            "solidcraft.sc" => self.model = Some(b.to_vec()),
            "model/step" if path == PIECE_PART => self.piece = Some(b.to_vec()),
            _ => self.extra.push(part.clone()),
        }
        Ok(())
    }

    fn from_v1(bytes: &[u8]) -> Result<Self, String> {
        let mut a = zip::ZipArchive::new(Cursor::new(bytes)).map_err(zerr)?;
        let read = |a: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str| -> Result<Option<Vec<u8>>, String> {
            match a.by_name(name) {
                Ok(f) => {
                    let mut v = Vec::new();
                    let n = f.take(archive::MAX_PART + 1).read_to_end(&mut v).map_err(zerr)? as u64;
                    if n > archive::MAX_PART {
                        return Err(format!("archive .mkc : partie trop grosse « {name} »"));
                    }
                    Ok(Some(v))
                }
                Err(zip::result::ZipError::FileNotFound) => Ok(None),
                Err(e) => Err(zerr(e)),
            }
        };
        let json = read(&mut a, PROJECT_ENTRY)?.ok_or_else(|| format!("{PROJECT_ENTRY} absent : ce n'est pas un projet MakerCraft"))?;
        let mut project: Project = serde_json::from_slice(&json).map_err(|e| format!("{PROJECT_ENTRY} : {e}"))?;
        if project.format > FORMAT {
            return Err(format!("projet écrit par une version plus récente de MakerCraft (format {})", project.format));
        }
        project.toolpaths = regroup(&project.toolpaths);
        let mut drawing = None;
        for name in ["dessin.dwg", "dessin.dxf"] {
            if let Some(b) = read(&mut a, name)? {
                drawing = Some((name.to_owned(), b));
                break;
            }
        }
        let model = read(&mut a, MODEL_ENTRY)?;
        Ok(Self { project, drawing, model, source_format: 1, ..Self::default() })
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
        Self::from_bytes(&bytes)
    }

    /// Enregistrement sûr : fichier temporaire à côté, relecture et vérification du manifeste,
    /// puis remplacement par renommage (disques synchronisés par Nextcloud, Leviia, Nuage).
    ///
    /// Si le fichier remplacé est au format 1, il est d'abord copié en `nom.mkc.v1` (une seule
    /// fois, une copie existante n'est jamais écrasée).
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let bytes = self.to_bytes()?;
        if let Some(backup) = v1_backup_path(path)
            && !backup.exists()
        {
            std::fs::copy(path, &backup).map_err(|e| format!("copie de l'ancien projet {} : {e}", backup.display()))?;
        }
        let tmp = path.with_extension("mkc.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| format!("{} : {e}", tmp.display()))?;
        let check = std::fs::read(&tmp).map_err(|e| format!("{} : {e}", tmp.display())).and_then(|b| Self::from_bytes(&b));
        match check {
            Ok(back) if back.warnings.is_empty() => {}
            Ok(back) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("relecture du projet : {}", back.warnings.join(" ; ")));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("relecture du projet : {e}"));
            }
        }
        std::fs::rename(&tmp, path).map_err(|e| format!("{} : {e}", path.display()))
    }
}

/// Copie à faire avant de remplacer `path` : `nom.mkc.v1` si le fichier existant est au format 1.
pub fn v1_backup_path(path: &Path) -> Option<std::path::PathBuf> {
    let bytes = std::fs::read(path).ok()?;
    if is_v2(&bytes) {
        return None;
    }
    let mut a = zip::ZipArchive::new(Cursor::new(&bytes)).ok()?;
    a.by_name(PROJECT_ENTRY).ok()?;
    let mut name = path.file_name()?.to_os_string();
    name.push(".v1");
    Some(path.with_file_name(name))
}

/// Chemins listés par le manifeste.
#[derive(Default)]
struct BTreeSetLike(Vec<String>);

/// Extension accessible par commande.
pub struct MkcExtension;

impl Extension for MkcExtension {
    fn id(&self) -> &'static str {
        "mkc"
    }

    fn label(&self) -> &'static str {
        "Projets MakerCraft (.mkc)"
    }

    fn register(&self, r: &mut Registry) -> Result<(), ExtError> {
        r.add_command(CommandSpec { id: "mkc.info", label: "Contenu d'un projet MakerCraft", menu: "Projet", run: info })
    }
}

fn info(p: &Value) -> Result<Value, ExtError> {
    let path = p.get("path").and_then(Value::as_str).ok_or_else(|| ExtError::BadParams("attendu {\"path\": \"projet.mkc\"}".into()))?;
    let f = MkcFile::read(Path::new(path)).map_err(ExtError::Failed)?;
    Ok(json!({
        "machine": f.project.machine.name,
        "stock": f.project.stock.size,
        "clamps": f.project.clamps.len(),
        "toolpaths": f.project.toolpaths.iter().map(|t| json!({ "name": t.name, "kind": t.kind.label(), "layers": t.layers, "tool": t.tool.name })).collect::<Vec<_>>(),
        "drawing": f.drawing.as_ref().map(|d| d.0.clone()),
        "model": f.model.is_some(),
        "format": f.source_format,
        "gcode": f.gcode.as_ref().map(|g| if g.stale { "périmé" } else { "à jour" }),
        "warnings": f.warnings,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn sample() -> MkcFile {
        let mut project = Project::default();
        project.clamps.push(Clamp { name: "B1".into(), x: -10.0, ..Clamp::default() });
        project.toolpaths.push(Toolpath { name: "Découpe".into(), layers: vec!["Contour 1".into()], ..Toolpath::default() });
        project.comments.insert("Contour 1".into(), "à poncer".into());
        MkcFile { project, drawing: Some(("dessin.dxf".into(), b"0\nEOF\n".to_vec())), model: Some(b"{}".to_vec()), ..MkcFile::default() }
    }

    fn bytes_of(f: &MkcFile) -> Vec<u8> {
        match f.to_bytes() {
            Ok(b) => b,
            Err(e) => panic!("{e}"),
        }
    }

    fn open(b: &[u8]) -> MkcFile {
        match MkcFile::from_bytes(b) {
            Ok(f) => f,
            Err(e) => panic!("{e}"),
        }
    }

    /// Réécrit une archive en remplaçant le contenu d'entrées (sans toucher au manifeste).
    type Change<'a> = &'a dyn Fn(&str, Vec<u8>) -> Option<Vec<u8>>;

    fn rezip(b: &[u8], change: Change<'_>, add: &[(&str, &[u8])]) -> Vec<u8> {
        let Ok(entries) = archive::read_entries(b) else { panic!("lecture") };
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (n, v) in entries {
            if let Some(v) = change(&n, v)
                && (z.start_file(n.as_str(), o).is_err() || z.write_all(&v).is_err())
            {
                panic!("écriture");
            }
        }
        for (n, v) in add {
            if z.start_file(*n, o).is_err() || z.write_all(v).is_err() {
                panic!("écriture");
            }
        }
        match z.finish() {
            Ok(c) => c.into_inner(),
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn stock_on_table_and_nine_zero_points() {
        let s = Stock { size: [100.0, 50.0, 10.0], table_anchor: XyOrigin::Centre, table_offset: [5.0, -2.0], xy_origin: XyOrigin::ArriereDroit, ..Stock::default() };
        assert_eq!(s.on_table([300.0, 180.0, 45.0]), [105.0, 63.0]);
        assert_eq!(s.corner_from_zero(), [-100.0, -50.0]);
        assert_eq!(XyOrigin::AvantGauche.fraction(), (0.0, 0.0));
        assert_eq!(XyOrigin::MilieuDroit.fraction(), (1.0, 0.5));
        // les anciens projets (« AvantGauche », « Centre ») se relisent
        let old: Stock = serde_json::from_str(r#"{"size":[10,10,1],"xy_origin":"Centre"}"#).unwrap_or_default();
        assert_eq!((old.xy_origin, old.table_anchor, old.grain), (XyOrigin::Centre, XyOrigin::AvantGauche, Grain::Aucun));
    }

    #[test]
    fn round_trip_keeps_everything() {
        let f = sample();
        let back = open(&bytes_of(&f));
        assert_eq!(back.source_format, 2);
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.project, f.project);
        assert_eq!(back.drawing, f.drawing);
        assert_eq!(back.model, f.model);
    }

    #[test]
    fn placed_copies_raise_the_part_version_and_turn_around_a_point() {
        let mut f = sample();
        f.project.grid.placed = vec![Placed { x: 50.0, y: 0.0, angle: 0.0 }, Placed { x: 0.0, y: 40.0, angle: 90.0 }];
        let parts = f.parts().unwrap_or_else(|e| panic!("{e}"));
        assert!(parts.iter().any(|p| p.entry.path == PARCOURS_PART && p.int_version() == PARCOURS_PLACES_VERSION));
        let back = open(&bytes_of(&f));
        assert_eq!((back.project.grid.placed.len(), back.project.grid.count()), (2, 3));
        assert_eq!(back.project, f.project);
        // demi-tour autour du centre d'une pièce de 10 x 4 posée en 50, 0
        let p = Placed { x: 50.0, y: 0.0, angle: 0.0 }.turned(180.0, [55.0, 2.0]);
        let q = p.apply([0.0, 0.0]);
        assert!((p.angle - 180.0).abs() < 1e-9 && (q[0] - 60.0).abs() < 1e-9 && (q[1] - 4.0).abs() < 1e-9, "{p:?} {q:?}");
    }

    #[test]
    fn tabs_and_grid_raise_the_part_version() {
        let version = |f: &MkcFile| {
            let parts = f.parts().unwrap_or_else(|e| panic!("{e}"));
            parts.iter().find(|p| p.entry.path == PARCOURS_PART).map(|p| (p.int_version(), String::from_utf8_lossy(&p.bytes).into_owned()))
        };
        let mut f = sample();
        // sans pont ni grille : rien de nouveau dans le fichier
        assert!(version(&f).is_some_and(|(v, t)| v == 1 && !t.contains("tabs") && !t.contains("grid")));
        f.project.toolpaths[0].tabs = TabSettings { enabled: true, points: Some(vec![[1.5, 2.0]]), ..TabSettings::default() };
        f.project.grid = Grid { columns: 3, rows: 2, gap: Some(6.0), piece_by_piece: true, ..Grid::default() };
        assert!(version(&f).is_some_and(|(v, _)| v == 2));
        let back = open(&bytes_of(&f));
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.project, f.project);
        // une copie retirée : les versions qui l'usineraient refusent la partie
        f.project.grid.toggle(2, 1);
        assert_eq!(f.project.grid.count(), 5);
        assert!(version(&f).is_some_and(|(v, _)| v == PARCOURS_CASES_VERSION));
        assert_eq!(open(&bytes_of(&f)).project, f.project);
        f.project.grid.toggle(2, 1);
        // finitions : une version plus ancienne usinerait autre chose, elle ne doit pas les ouvrir
        f.project.toolpaths[0].climb = true;
        f.project.toolpaths[0].raster = Some(45.0);
        f.project.toolpaths[0].finish = FinishSettings { side_stock: 0.3, side: true, side_feed: Some(400.0), ..FinishSettings::default() };
        assert!(version(&f).is_some_and(|(v, _)| v == PARCOURS_FINITION_VERSION));
        assert_eq!(open(&bytes_of(&f)).project, f.project);
    }

    #[test]
    fn pecks_get_shorter_and_the_tip_goes_through() {
        let d = DrillSettings { decrease: 1.0, min_peck: 0.5, ..DrillSettings::default() };
        assert_eq!(d.levels(0.0, 7.0, 3.0), [3.0, 5.0, 6.0, 6.5, 7.0]);
        assert_eq!(DrillSettings::default().levels(0.0, 7.0, 3.0), [3.0, 6.0, 7.0]);
        assert_eq!(d.levels(0.0, 2.0, 3.0), [2.0]);
        let mut t = Toolpath { kind: PathKind::Percage, tool: PathTool { kind: "drill".into(), diameter: 4.0, angle: 90.0, ..PathTool::default() }, ..Toolpath::default() };
        assert_eq!(t.tip(), 0.0);
        t.drill.tip_through = true;
        assert!((t.tip() - 2.0).abs() < 1e-9);
        t.tool.kind = "flat".into();
        assert_eq!(t.tip(), 0.0);
    }

    #[test]
    fn a_corner_goes_through_every_relief() {
        let mut r = ReliefSettings { kind: ReliefKind::Diagonal, ..Default::default() };
        let p = [10.0, 5.0];
        let seen: Vec<ReliefKind> = (0..4).map(|_| r.next(p)).collect();
        assert_eq!(seen, [ReliefKind::Horizontal, ReliefKind::Vertical, ReliefKind::Aucun, ReliefKind::Diagonal]);
        // revenu au réglage commun : rien à retenir
        assert!(r.corners.is_empty());
        r.next(p);
        assert_eq!((r.at([10.01, 5.0]), r.at([0.0, 0.0])), (ReliefKind::Horizontal, ReliefKind::Diagonal));
    }

    #[test]
    fn mimetype_first_and_readable_by_a_plain_zip_reader() {
        let b = bytes_of(&sample());
        assert!(is_v2(&b));
        assert_eq!(&b[30..38], b"mimetype");
        let Ok(mut a) = zip::ZipArchive::new(Cursor::new(&b)) else { panic!("zip") };
        let Ok(first) = a.by_index(0) else { panic!("entrée 0") };
        assert!(matches!(first.name().as_deref(), Ok("mimetype")));
        assert_eq!(first.compression(), zip::CompressionMethod::Stored);
        drop(first);
        let Ok(m) = a.by_name("manifest.json") else { panic!("manifeste") };
        drop(m);
        assert!(a.by_name("dessin/dessin.dxf").is_ok());
        assert!(a.by_name("projet/projet.json").is_ok());
    }

    #[test]
    fn unknown_part_is_kept_on_save() {
        let mut f = sample();
        f.extra.push(Part::new("classe/eleve.json", "mkc.classe", 1.into(), br#"{"nom":"A"}"#.to_vec()));
        f.extra.push(Part::new("projet/outils.json", "mkc.outils", 7.into(), b"{}".to_vec()));
        let back = open(&bytes_of(&f));
        assert_eq!(back.extra.len(), 2);
        assert!(back.warnings.iter().any(|w| w.contains("projet/outils.json")));
        let again = open(&bytes_of(&back));
        assert_eq!(again.extra, back.extra);
    }

    #[test]
    fn the_background_image_and_its_place_travel_with_the_project() {
        let mut f = MkcFile { fond: Some(("image/png".into(), vec![0x89, b'P', b'N', b'G'])), ..MkcFile::default() };
        f.project.fond = Some(Fond { x: 5.0, y: 6.0, width: 80.0, opacity: 0.3, visible: true });
        let back = open(&bytes_of(&f));
        assert_eq!((back.fond, back.project.fond), (f.fond, f.project.fond));
        assert!(back.extra.is_empty() && back.warnings.is_empty());
    }

    #[test]
    fn the_imported_step_piece_travels_with_the_project() {
        let f = MkcFile { piece: Some(b"ISO-10303-21;".to_vec()), ..MkcFile::default() };
        let back = open(&bytes_of(&f));
        assert_eq!(back.piece, f.piece);
        assert!(back.extra.is_empty() && back.warnings.is_empty());
    }

    #[test]
    fn damaged_or_missing_parts_are_detected() {
        let b = bytes_of(&sample());
        let tampered = rezip(&b, &|n, v| Some(if n == PARCOURS_PART { b"{}".to_vec() } else { v }), &[]);
        let f = open(&tampered);
        assert!(f.warnings.iter().any(|w| w.contains("abîmée") && w.contains(PARCOURS_PART)));
        assert!(f.project.toolpaths.is_empty());
        let broken = rezip(&b, &|n, v| Some(if n == PROJET_PART { b"{}".to_vec() } else { v }), &[]);
        assert!(MkcFile::from_bytes(&broken).is_err());
        let missing = rezip(&b, &|n, v| (n != PROJET_PART).then_some(v), &[]);
        assert!(MkcFile::from_bytes(&missing).is_err());
        let stray = rezip(&b, &|_, v| Some(v), &[("notes.txt", b"x")]);
        assert!(open(&stray).warnings.iter().any(|w| w.contains("notes.txt")));
    }

    #[test]
    fn dangerous_paths_are_refused() {
        for bad in ["../x", "/abs", "a/../b", "c:\\x", "a//b", "a\\b"] {
            assert!(archive::check_name(bad).is_err(), "{bad}");
        }
        assert!(archive::check_name("medias/photo-1.jpg").is_ok());
        let b = bytes_of(&sample());
        let evil = rezip(&b, &|_, v| Some(v), &[("../evil.txt", b"x")]);
        assert!(MkcFile::from_bytes(&evil).is_err());
    }

    #[test]
    fn old_keyring_project_opens_and_converts() {
        let old = include_bytes!("../tests/data/porte-cles-v1.mkc");
        assert!(!is_v2(old));
        let f = open(old);
        assert!(f.migrated());
        assert!(f.drawing.as_ref().is_some_and(|(n, b)| n == "dessin.dxf" && !b.is_empty()));
        assert!(!f.project.toolpaths.is_empty());
        let v2 = open(&bytes_of(&f));
        assert_eq!(v2.source_format, 2);
        assert_eq!(v2.project, f.project);
        assert_eq!(v2.drawing, f.drawing);
    }

    #[test]
    fn rejects_foreign_zip_and_newer_format() {
        let Ok(mut bytes) = MkcFile::default().to_bytes() else { panic!("écriture") };
        assert!(MkcFile::from_bytes(&bytes).is_ok());
        bytes.truncate(10);
        assert!(MkcFile::from_bytes(&bytes).is_err());
        let foreign = rezip(&bytes_of(&sample()), &|n, v| (n != "mimetype").then_some(v), &[]);
        assert!(MkcFile::from_bytes(&foreign).is_err());
        let newer = br#"{"format":2}"#;
        let old_newer = {
            let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
            if z.start_file(PROJECT_ENTRY, zip::write::SimpleFileOptions::default()).is_err() || z.write_all(newer).is_err() {
                panic!("écriture");
            }
            match z.finish() {
                Ok(c) => c.into_inner(),
                Err(e) => panic!("{e}"),
            }
        };
        assert!(MkcFile::from_bytes(&old_newer).is_err());
    }

    #[test]
    fn safe_write_replaces_the_file() {
        let d = std::env::temp_dir().join(format!("mc-mkc-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("projet.mkc");
        let f = sample();
        assert!(f.write(&p).is_ok());
        assert!(f.write(&p).is_ok());
        assert!(!d.join("projet.mkc.tmp").exists());
        assert_eq!(open(&std::fs::read(&p).unwrap_or_default()).project, f.project);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn kept_gcode_goes_stale_when_toolpaths_change() {
        let mut f = sample();
        f.gcode = Some(Gcode::fresh(b"G0 X0\n".to_vec()));
        let back = open(&bytes_of(&f));
        let Some(g) = back.gcode.clone() else { panic!("G-code perdu") };
        assert!(!g.stale);
        assert_eq!(g.program, b"G0 X0\n");
        // relu puis réenregistré sans le refaire : toujours à jour
        assert!(open(&bytes_of(&back)).gcode.is_some_and(|g| !g.stale));
        // parcours modifié, G-code gardé tel quel : périmé
        let mut changed = back;
        changed.project.toolpaths[0].depth = 9.0;
        assert!(open(&bytes_of(&changed)).gcode.is_some_and(|g| g.stale));
        // sans G-code : aucune partie usinage/
        let none = bytes_of(&sample());
        let Ok(entries) = archive::read_entries(&none) else { panic!("lecture") };
        assert!(!entries.iter().any(|(n, _)| n.starts_with("usinage/")));
    }

    #[test]
    fn saving_over_an_old_project_keeps_a_copy() {
        let d = std::env::temp_dir().join(format!("mc-mkc-v1-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("porte-cles.mkc");
        let old = include_bytes!("../tests/data/porte-cles-v1.mkc");
        assert!(std::fs::write(&p, old).is_ok());
        let f = open(old);
        assert!(f.write(&p).is_ok());
        let backup = d.join("porte-cles.mkc.v1");
        assert_eq!(std::fs::read(&backup).unwrap_or_default(), old.to_vec());
        assert!(is_v2(&std::fs::read(&p).unwrap_or_default()));
        // second enregistrement : la copie reste celle du format 1
        assert!(f.write(&p).is_ok());
        assert_eq!(std::fs::read(&backup).unwrap_or_default(), old.to_vec());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn clearance_rises_above_clamps() {
        let mut p = Project::default();
        assert!((p.clearance() - 5.0).abs() < 1e-9);
        p.clamps.push(Clamp { height: 12.0, ..Clamp::default() });
        assert!((p.clearance() - 14.0).abs() < 1e-9);
    }

    #[test]
    fn start_depth_order_and_tools_survive() {
        let outil = |n: u32, d: f64| PathTool { name: format!("F{d}"), diameter: d, number: Some(n), collet: Some(d), ..PathTool::default() };
        let mut f = MkcFile::default();
        let p = |name: &str, t: &PathTool| Toolpath { name: name.into(), tool: t.clone(), ..Toolpath::default() };
        let (a, b) = (outil(3, 3.0), outil(7, 1.0));
        f.project.tools = vec![a.clone(), b.clone()];
        f.project.toolpaths = vec![p("1", &a), p("2", &a), p("3", &b)];
        let version = |f: &MkcFile| f.parts().unwrap_or_else(|e| panic!("{e}")).iter().find(|p| p.entry.path == PARCOURS_PART).map(Part::int_version);
        assert_eq!(version(&f), Some(PART_VERSION));
        // un outil repris plus tard, puis une profondeur de départ : les anciennes versions n'en
        // feraient pas la même pièce
        f.project.toolpaths.push(p("4", &a));
        assert_eq!(version(&f), Some(PARCOURS_ORDRE_VERSION));
        f.project.toolpaths.pop();
        f.project.toolpaths[2].start_depth = 1.0;
        assert_eq!(version(&f), Some(PARCOURS_ORDRE_VERSION));
        f.project.toolpaths.push(p("4", &a));
        let back = MkcFile::from_bytes(&f.to_bytes().unwrap_or_else(|e| panic!("{e}"))).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back.project, f.project);
    }

    #[test]
    fn old_projects_keep_the_order_they_were_machined_in() {
        let t = |name: &str, d: f64| Toolpath { name: name.into(), tool: PathTool { diameter: d, ..PathTool::default() }, ..Toolpath::default() };
        let names: Vec<String> = regroup(&[t("a", 3.0), t("b", 1.0), t("c", 3.0)]).into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["a", "c", "b"]);
    }

    #[test]
    fn two_store_numbers_are_two_tools() {
        let a = PathTool { number: Some(1), ..PathTool::default() };
        assert!(a.same(&PathTool::default()));
        assert!(!a.same(&PathTool { number: Some(2), ..PathTool::default() }));
        assert!(!a.same(&PathTool { diameter: 1.0, ..a.clone() }));
    }
}
