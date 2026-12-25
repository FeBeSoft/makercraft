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

use makercraft_langue::{t, tf};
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
/// Relief à usiner (t200).
pub const RELIEF_PART: &str = "modele/relief.bin";
/// G-code gardé dans le projet (t150) et sa fiche (parties dont il dépend).
pub const GCODE_PART: &str = "usinage/programme.nc";
pub const USINAGE_PART: &str = "usinage/usinage.json";
/// Parties dont dépend le G-code : s'il en change une, il est « périmé ».
const GCODE_DEPENDS: [&str; 6] = [MACHINE_PART, BRUT_PART, PARCOURS_PART, RELIEF_PART, "dessin/dessin.dxf", "dessin/dessin.dwg"];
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
/// Version de `parcours.json` avec des arrêts entre parcours ou plusieurs montages : une version
/// plus ancienne enchaînerait sans attendre le changement de bridage.
pub const PARCOURS_MONTAGE_VERSION: u64 = 7;
/// Version de `parcours.json` avec un texte différent par copie ou un tampon d'incrustation : une
/// version plus ancienne graverait le même texte partout, ou plongerait d'un coup dans le tampon.
pub const PARCOURS_SERIE_VERSION: u64 = 8;
/// Relief 3D et outils de forme : une version qui les ignore usinerait autre chose.
pub const PARCOURS_RELIEF_VERSION: u64 = 9;
/// Pièces d'autres projets posées sur la plaque : une version qui les ignore les oublierait.
pub const PARCOURS_EXTERNES_VERSION: u64 = 10;
/// Version de `brut.json` avec des cales, un retournement, plusieurs montages ou des zones rondes.
pub const BRUT_MONTAGE_VERSION: u64 = 2;
/// Versions des natifs écrits (à garder en accord avec le Cargo.toml du dépôt).
pub const CADCRAFT_VERSION: &str = "0.22.1";
pub const SOLIDCRAFT_VERSION: &str = "0.68.0";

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
    /// Plaque martyre posée sur la table (t032).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub martyr: Option<Martyr>,
    /// Zones fixes de la table que l'outil ne traverse jamais (vis du martyr...), repérées depuis
    /// le coin avant gauche de la course ; hauteur au-dessus du martyr (t275).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<Clamp>,
    /// Sabot ou brosse d'aspiration monté : longueur d'outil libre sous la brosse (mm, t263).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sabot: Option<f64>,
}

impl Default for MachineSetup {
    fn default() -> Self {
        Self {
            tooldb_id: String::new(),
            name: t!("CNC 3018 Pro").into(),
            travel: [300.0, 180.0, 45.0],
            controller: t!("Grbl 1.1").into(),
            martyr: None,
            zones: Vec::new(),
            sabot: None,
        }
    }
}

/// Plaque martyre : planche sacrifiée entre la table et le brut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Martyr {
    /// Coin avant gauche sur la table et dimensions X, Y, épaisseur (mm).
    pub at: [f64; 2],
    pub size: [f64; 3],
    pub material: String,
    /// Trous de fixation percés d'avance, en grille (vis du brut, inserts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grille: Option<GrilleTrous>,
}

/// Trous lamés en grille, repérés depuis le coin avant gauche du martyr.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GrilleTrous {
    /// Premier trou, pas entre deux trous (mm), nombre en X et en Y.
    pub premier: [f64; 2],
    pub pas: f64,
    pub nombre: [u32; 2],
    /// Diamètre et profondeur du lamage, diamètre du perçage (mm).
    pub lamage: [f64; 2],
    pub percage: f64,
}

impl GrilleTrous {
    pub fn centres(&self) -> impl Iterator<Item = [f64; 2]> + '_ {
        let [nx, ny] = self.nombre.map(|n| n.min(60));
        (0..ny).flat_map(move |j| (0..nx).map(move |i| [self.premier[0] + f64::from(i) * self.pas, self.premier[1] + f64::from(j) * self.pas]))
    }
}

impl Default for Martyr {
    fn default() -> Self {
        Self { at: [0.0; 2], size: [300.0, 180.0, 8.0], material: "MDF".into(), grille: None }
    }
}

impl Martyr {
    /// Un martyr qui couvre toute la table.
    pub fn full(travel: [f64; 3]) -> Self {
        Self { size: [travel[0], travel[1], 8.0], ..Self::default() }
    }

    /// Les quatre vis FHC M6 (fraisure de 13,5 mm) à `bords` des côtés en X et en Y, en zones fixes
    /// de la table. Sur la 3018 : 15 et 22,5 mm, l'axe des rainures (entraxes 270 et 135 mm).
    /// Leur tête est noyée : hauteur nulle, elles ne gênent qu'une passe qui entre dans le martyr.
    pub fn screws(&self, [mx, my]: [f64; 2]) -> Vec<Clamp> {
        let (x, y) = (self.at[0], self.at[1]);
        let (w, h) = (self.size[0], self.size[1]);
        [(mx, my), (w - mx, my), (w - mx, h - my), (mx, h - my)]
            .iter()
            .enumerate()
            .map(|(i, (dx, dy))| Clamp::screw(&tf!("Vis M6 du martyr {}", i + 1), x + dx, y + dy, 13.5, 0.0))
            .collect()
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
    pub const ALL: [Self; 9] = [
        Self::ArriereGauche,
        Self::ArriereMilieu,
        Self::ArriereDroit,
        Self::MilieuGauche,
        Self::Centre,
        Self::MilieuDroit,
        Self::AvantGauche,
        Self::AvantMilieu,
        Self::AvantDroit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ArriereGauche => t!("coin arrière gauche"),
            Self::ArriereMilieu => t!("milieu du bord arrière"),
            Self::ArriereDroit => t!("coin arrière droit"),
            Self::MilieuGauche => t!("milieu du bord gauche"),
            Self::Centre => t!("centre"),
            Self::MilieuDroit => t!("milieu du bord droit"),
            Self::AvantGauche => t!("coin avant gauche"),
            Self::AvantMilieu => t!("milieu du bord avant"),
            Self::AvantDroit => t!("coin avant droit"),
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
            Self::Aucun => t!("pas de fil (panneau, plastique, métal)"),
            Self::X => t!("fil le long de X"),
            Self::Y => t!("fil le long de Y"),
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
            Self::Dessus => t!("dessus du brut"),
            Self::Dessous => t!("dessous du brut (martyr)"),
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
    /// Cales sous le brut : hauteur entre le martyr (ou la table) et le dessous du brut (mm, t269).
    #[serde(skip_serializing_if = "is_zero")]
    pub shims: f64,
    /// Bandes de double face sous le brut (t038) : aucune zone interdite, ponts conseillés.
    #[serde(skip_serializing_if = "is_false")]
    pub tape: bool,
    /// Pièce retournée pour ce montage (t192) : le dessin est lu en miroir.
    #[serde(skip_serializing_if = "Flip::is_none")]
    pub flip: Flip,
}

/// Retournement du brut entre deux montages (t192).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Flip {
    #[default]
    Aucun,
    /// Autour d'un axe parallèle à X : l'avant passe à l'arrière.
    X,
    /// Autour d'un axe parallèle à Y : la gauche passe à droite.
    Y,
}

impl Flip {
    pub const ALL: [Self; 3] = [Self::Aucun, Self::X, Self::Y];

    pub fn label(self) -> &'static str {
        match self {
            Self::Aucun => t!("Pièce non retournée"),
            Self::X => t!("Retournée d'avant en arrière (axe X)"),
            Self::Y => t!("Retournée de gauche à droite (axe Y)"),
        }
    }

    #[allow(clippy::trivially_copy_pass_by_ref)] // signature demandée par serde
    pub fn is_none(&self) -> bool {
        *self == Self::Aucun
    }
}

impl Default for Stock {
    fn default() -> Self {
        Self {
            size: [200.0, 150.0, 10.0],
            material: String::new(),
            xy_origin: XyOrigin::AvantGauche,
            z_origin: ZOrigin::Dessus,
            table_anchor: XyOrigin::AvantGauche,
            table_offset: [0.0; 2],
            grain: Grain::Aucun,
            shims: 0.0,
            tape: false,
            flip: Flip::Aucun,
        }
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

/// Ce qui tient le brut, ou ce que l'outil ne doit pas toucher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ClampKind {
    #[default]
    Bride,
    /// Bride en T du kit de quatre, serrée dans une rainure de la table.
    BrideT,
    /// Vis à travers le brut, dans le martyr.
    Vis,
    /// Mors d'étau.
    Mors,
    /// Butée contre laquelle on pousse le brut.
    Butee,
    /// Zone réservée dessinée à la main.
    Zone,
}

impl ClampKind {
    pub const ALL: [Self; 6] = [Self::Bride, Self::BrideT, Self::Vis, Self::Mors, Self::Butee, Self::Zone];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bride => t!("Bride plate"),
            Self::BrideT => t!("Bride en T"),
            Self::Vis => t!("Vis dans le martyr"),
            Self::Mors => t!("Mors d'étau"),
            Self::Butee => t!("Butée"),
            Self::Zone => t!("Zone interdite"),
        }
    }
}

/// Tête d'une vis de bridage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScrewHead {
    /// Posée sur le brut : elle dépasse de sa hauteur.
    #[default]
    Depasse,
    /// Cylindrique (CHC), noyée dans un lamage.
    Lamee,
    /// Conique (FHC), noyée dans une fraisure.
    Fraisee,
}

impl ScrewHead {
    pub const ALL: [Self; 3] = [Self::Lamee, Self::Fraisee, Self::Depasse];

    pub fn label(self) -> &'static str {
        match self {
            Self::Depasse => t!("Tête apparente"),
            Self::Lamee => t!("Lamée (CHC)"),
            Self::Fraisee => t!("Fraisée (FHC)"),
        }
    }

    /// Diamètre de tête d'une vis `m` (3 à 6) : ISO 4762 pour la CHC, ISO 10642 pour la FHC.
    pub fn diameter(self, m: u32) -> f64 {
        match (self, m) {
            (Self::Fraisee, 3) => 6.72,
            (Self::Fraisee, 4) => 8.96,
            (Self::Fraisee, 5) => 11.2,
            (Self::Fraisee, _) => 13.44,
            (_, 3) => 5.5,
            (_, 4) => 7.0,
            (_, 5) => 8.5,
            _ => 10.0,
        }
    }

    #[allow(clippy::trivially_copy_pass_by_ref)] // signature demandée par serde
    fn is_plain(&self) -> bool {
        *self == Self::Depasse
    }
}

/// Zone de bridage : rectangle interdit à l'outil, avec la hauteur de la bride au-dessus du brut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clamp {
    pub name: String,
    #[serde(skip_serializing_if = "ClampKind::is_plain")]
    pub kind: ClampKind,
    /// Tête de la vis, si c'en est une.
    #[serde(skip_serializing_if = "ScrewHead::is_plain")]
    pub head: ScrewHead,
    /// Zone ronde (tête de vis) : le disque inscrit dans le rectangle.
    #[serde(skip_serializing_if = "is_false")]
    pub round: bool,
    /// Jeu gardé tout autour (mm).
    #[serde(skip_serializing_if = "is_zero")]
    pub margin: f64,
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
        Self { name: t!("Bride").into(), kind: ClampKind::Bride, head: ScrewHead::Depasse, round: false, margin: 0.0, x: 0.0, y: 0.0, w: 20.0, h: 20.0, height: 15.0 }
    }
}

impl ClampKind {
    #[allow(clippy::trivially_copy_pass_by_ref)] // signature demandée par serde
    fn is_plain(&self) -> bool {
        *self == Self::Bride
    }
}

impl Clamp {
    /// Tête de vis ronde de diamètre `d`, centrée en `x`, `y`, avec 2 mm de jeu.
    pub fn screw(name: &str, x: f64, y: f64, d: f64, height: f64) -> Self {
        Self { name: name.to_owned(), kind: ClampKind::Vis, head: ScrewHead::Depasse, round: true, margin: 2.0, x: x - d / 2.0, y: y - d / 2.0, w: d, h: d, height }
    }

    pub fn center(&self) -> [f64; 2] {
        [self.x + self.w / 2.0, self.y + self.h / 2.0]
    }

    fn is_extended(&self) -> bool {
        self.kind != ClampKind::Bride || self.round || self.margin != 0.0
    }
}

/// Arrêt demandé avant un parcours (t250) : la machine attend, on contrôle, on change le bridage
/// si besoin, puis on reprend. Le zéro pièce reste valable : la pièce ne bouge pas.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stop {
    /// Ce qu'il faut faire ou mesurer pendant l'arrêt.
    pub note: String,
    /// Brides à poser pendant l'arrêt (elles n'existent pas avant) et à retirer (plus rien après).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
}

/// Un montage de la pièce (t192) : comment le brut est posé et tenu. Le montage affiché vit dans
/// [`Project::stock`] et [`Project::clamps`] ; les autres attendent ici.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub name: String,
    /// Ce que l'opérateur fait pour passer à ce montage.
    pub note: String,
    pub stock: Stock,
    pub clamps: Vec<Clamp>,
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
    /// Usinage en 3D du relief du projet ([`Carte`]) : ébauche par niveaux ou finition en balayage.
    Relief3d,
}

impl PathKind {
    pub const ALL: [Self; 11] = [
        Self::ContourExterieur,
        Self::ContourInterieur,
        Self::SurLeTrait,
        Self::Poche,
        Self::Percage,
        Self::Gravure,
        Self::GravureV,
        Self::Chanfrein,
        Self::Texture,
        Self::Relief3d,
        Self::Surfacage,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::ContourExterieur => t!("Contour extérieur"),
            Self::ContourInterieur => t!("Contour intérieur"),
            Self::SurLeTrait => t!("Sur le trait"),
            Self::Poche => t!("Poche"),
            Self::Percage => t!("Perçage"),
            Self::Gravure => t!("Gravure"),
            Self::Surfacage => t!("Surfaçage"),
            Self::GravureV => t!("Gravure en V"),
            Self::Chanfrein => t!("Chanfrein"),
            Self::Texture => t!("Texture"),
            Self::Relief3d => t!("Relief 3D"),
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

/// Hauteurs partagées : un projet se copie souvent, elles sont lourdes et ne changent pas.
#[derive(Debug, Clone, Default)]
pub struct Hauteurs(pub std::sync::Arc<Vec<f32>>);

impl PartialEq for Hauteurs {
    fn eq(&self, o: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &o.0) || self.0 == o.0
    }
}

/// Relief à usiner : hauteurs en cases régulières, 0 au dessus du brut, négatives en dessous.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Carte {
    /// Coin avant gauche (mm, repère du dessin) et côté d'une case.
    pub origin: [f64; 2],
    pub step: f64,
    pub nx: usize,
    pub ny: usize,
    pub z: Hauteurs,
}

/// Une unité de [`Carte::octets`] : 5 microns, donc 160 mm de profondeur au plus.
const CARTE_UNITE: f64 = 0.005;
const CARTE_MAGIE: &[u8; 4] = b"MKR1";
/// Plus grand nombre de cases accepté : au-delà, le fichier est abîmé ou malveillant.
pub const CARTE_MAX: usize = 4_000_000;

impl Carte {
    /// Profondeur la plus grande (mm, positive).
    pub fn depth(&self) -> f64 {
        -f64::from(self.z.0.iter().copied().fold(0.0f32, f32::min))
    }

    pub fn size(&self) -> [f64; 2] {
        [self.nx as f64 * self.step, self.ny as f64 * self.step]
    }

    /// Contenu de la partie `modele/relief.bin`.
    pub fn octets(&self) -> Vec<u8> {
        let mut b = CARTE_MAGIE.to_vec();
        b.extend((self.nx as u32).to_le_bytes());
        b.extend((self.ny as u32).to_le_bytes());
        [self.step, self.origin[0], self.origin[1]].iter().for_each(|v| b.extend(v.to_le_bytes()));
        for z in self.z.0.iter() {
            let v = (f64::from(*z) / CARTE_UNITE).round().clamp(f64::from(i16::MIN), 0.0) as i16;
            b.extend(v.to_le_bytes());
        }
        b
    }

    pub fn lire(b: &[u8]) -> Result<Self, String> {
        let abime = || t!("relief abîmé").to_owned();
        let n = |i: usize| b.get(i..i + 4).and_then(|s| s.try_into().ok()).map(|s| u32::from_le_bytes(s) as usize).ok_or_else(abime);
        let f = |i: usize| b.get(i..i + 8).and_then(|s| s.try_into().ok()).map(f64::from_le_bytes).filter(|v| v.is_finite()).ok_or_else(abime);
        let (nx, ny, step) = (n(4)?, n(8)?, f(12)?);
        let cases = nx.checked_mul(ny).filter(|c| (1..=CARTE_MAX).contains(c)).ok_or_else(abime)?;
        if !b.starts_with(CARTE_MAGIE) || step <= 0.0 || b.len() != 36 + 2 * cases {
            return Err(abime());
        }
        let z = b[36..].as_chunks::<2>().0.iter().map(|c| (f64::from(i16::from_le_bytes([c[0], c[1]])) * CARTE_UNITE) as f32).collect();
        Ok(Self { origin: [f(20)?, f(28)?], step, nx, ny, z: Hauteurs(std::sync::Arc::new(z)) })
    }
}

/// Réglages d'un parcours [`PathKind::Relief3d`]. L'angle du balayage est dans `raster`, l'écart
/// entre deux lignes dans `stepover`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CarveSettings {
    /// Finition en balayage ; sinon ébauche par niveaux.
    pub finish: bool,
    /// Matière laissée par l'ébauche (mm).
    pub stock: f64,
}

impl Default for CarveSettings {
    fn default() -> Self {
        Self { finish: false, stock: 0.3 }
    }
}

impl CarveSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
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
    /// Diamètre de coupe réel, déduit d'une pièce mesurée (t271) ; absent : le diamètre nominal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured: Option<f64>,
    /// Outil de forme (genre « form ») : rayon et hauteur au-dessus de la pointe (mm), en montant.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub profile: Vec<[f64; 2]>,
}

/// De combien l'avance peut monter quand la fraise ne prend que `ae` mm de côté (t260) : sous la
/// moitié du diamètre, le copeau est plus mince que l'avance par dent. Borné à 2.
pub fn chip_thinning(diameter: f64, ae: f64) -> f64 {
    if ae <= 0.0 || diameter <= 0.0 || ae >= diameter / 2.0 {
        return 1.0;
    }
    (diameter / (2.0 * (ae * (diameter - ae)).sqrt())).clamp(1.0, 2.0)
}

impl PathTool {
    /// Rayon pris pour calculer les trajets. Un outil de forme se règle sur son bout : la pièce est
    /// à la cote au fond de la coupe, et la moulure mord au-dessus.
    pub fn cut_radius(&self) -> f64 {
        if let Some(r) = self.tip_radius() {
            return r;
        }
        self.measured.filter(|d| d.is_finite() && *d > 0.0).unwrap_or(self.diameter) / 2.0
    }

    /// Rayon du bout d'un outil de forme.
    pub fn tip_radius(&self) -> Option<f64> {
        if self.kind != "form" {
            return None;
        }
        self.profile.iter().take_while(|p| p[1] < 1e-3).map(|p| p[0]).reduce(f64::max)
    }

    /// Même outil à monter : même référence ou même nom, mêmes cotes, et pas deux numéros
    /// différents du magasin.
    pub fn same(&self, o: &Self) -> bool {
        let reference = (!self.id.is_empty() && self.id == o.id) || self.name == o.name;
        let numero = self.number.zip(o.number).is_none_or(|(a, b)| a == b);
        reference && numero && (self.diameter - o.diameter).abs() < 1e-9 && (self.angle - o.angle).abs() < 1e-9 && self.profile == o.profile
    }
}

impl Default for PathTool {
    fn default() -> Self {
        Self {
            id: String::new(),
            // un nom enregistré reste en mm
            name: makercraft_langue::unites::avec(false, || t!("Fraise droite 3,175 mm")).into(),
            kind: "flat".into(),
            diameter: 3.175,
            angle: 0.0,
            flutes: 2,
            measured: None,
            number: None,
            collet: None,
            shank: None,
            profile: Vec::new(),
        }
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
    /// Trou étagé (t308) : diamètre et profondeur de chaque étage au-dessus du trou.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Counterbore>,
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
            steps: Vec::new(),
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
    /// Plusieurs diamètres dans le même axe (t308).
    Etage,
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
pub const METRIC_THREADS: [(f64, f64, f64); 8] =
    [(2.0, 0.4, 1.6), (2.5, 0.45, 2.05), (3.0, 0.5, 2.5), (4.0, 0.7, 3.3), (5.0, 0.8, 4.2), (6.0, 1.0, 5.0), (8.0, 1.25, 6.8), (10.0, 1.5, 8.5)];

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
            Self::Plongee => t!("Plongée droite"),
            Self::Arc => t!("Arc tangent"),
            Self::Helice => t!("Hélice"),
            Self::Rampe => t!("Rampe"),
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
            Self::Auto => t!("Pièce dehors, trous dedans"),
            Self::Piece => t!("Tour d'une pièce"),
            Self::Trou => t!("Bord d'un trou"),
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
            Self::Aucun => t!("Aucun"),
            Self::Diagonal => "À 45°",
            Self::Horizontal => t!("Horizontal"),
            Self::Vertical => t!("Vertical"),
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
    /// Textes qui changent d'une copie à l'autre (t151).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<SerieTexte>,
    /// Pièces d'autres projets `.mkc` posées sur la plaque (t401).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub externes: Vec<Externe>,
}

/// Une pièce d'un autre projet `.mkc` : le fichier est relu à chaque calcul, rien n'en est recopié.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Externe {
    /// Chemin du fichier ; s'il n'y est plus, il est cherché à côté du projet.
    pub fichier: String,
    /// Place de chaque exemplaire.
    pub places: Vec<Placed>,
}

/// Texte différent sur chaque copie : un modèle avec des champs `!!nom!!`, et une ligne de valeurs
/// par copie. Le calque du dessin porte le texte de la première.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SerieTexte {
    pub layer: String,
    pub text: String,
    /// Genre et nom de la police (« trait:EMS Tech », « pochoir:... », « poste:arial.ttf »).
    pub font: String,
    pub height: f64,
    pub spacing: f64,
    /// Alignement : -1 à gauche, 0 centré, 1 à droite.
    pub align: i32,
    pub support: SupportTexte,
    pub center: [f64; 2],
    pub lift: f64,
    pub fields: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Rang, dans la liste, du texte porté par le dessin (plaques suivantes).
    pub first: usize,
}

/// Ligne sur laquelle un texte est écrit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportTexte {
    Droit { angle: f64 },
    Cercle { rayon: f64, bas: bool },
    Trace { points: Vec<[f64; 2]>, ferme: bool, retourne: bool },
}

impl Default for SupportTexte {
    fn default() -> Self {
        Self::Droit { angle: 0.0 }
    }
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
        Self { columns: 1, rows: 1, gap: None, piece_by_piece: false, removed: Vec::new(), placed: Vec::new(), series: Vec::new(), externes: Vec::new() }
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
    /// Tampon d'une incrustation en V : la matière est encore là au-dessus de la profondeur de
    /// départ, elle s'enlève par passes.
    #[serde(skip_serializing_if = "is_false")]
    pub plug: bool,
    #[serde(skip_serializing_if = "ChamferSettings::is_default")]
    pub chamfer: ChamferSettings,
    #[serde(skip_serializing_if = "TextureSettings::is_default")]
    pub texture: TextureSettings,
    #[serde(skip_serializing_if = "CarveSettings::is_default")]
    pub carve: CarveSettings,
    /// Débord d'un surfaçage autour du brut (mm) ; absent : [`OVERHANG`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overhang: Option<f64>,
    /// Parcours liés : un trou fait par deux outils (la fraisure à la fraise conique, puis le
    /// perçage) porte le même numéro sur ses deux parcours, réglés ensemble dans l'assistant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<u32>,
    /// Arrêt avant ce parcours (t250).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<Stop>,
    /// Rang du montage où il s'usine (t192) ; 0 : le premier.
    #[serde(skip_serializing_if = "is_first")]
    pub setup: usize,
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
fn is_first(v: &usize) -> bool {
    *v == 0
}

#[allow(clippy::trivially_copy_pass_by_ref)] // signature demandée par serde
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for Toolpath {
    fn default() -> Self {
        Self {
            name: t!("Parcours").into(),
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
            plug: false,
            chamfer: ChamferSettings::default(),
            texture: TextureSettings::default(),
            carve: CarveSettings::default(),
            overhang: None,
            link: None,
            stop: None,
            setup: 0,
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
    /// Ordre des contours dans l'arbre, réglé à la souris (t285) ; un contour absent vient à la fin.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// Placement de l'image de fond (l'image elle-même est dans [`MkcFile::fond`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fond: Option<Fond>,
    /// Profondeur permise dans le martyr sous le brut (mm, t251) ; 0 : ne pas l'entamer.
    pub into_martyr: f64,
    /// Montages (t192), vide tant qu'il n'y en a qu'un ; `setup` : rang de celui affiché.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub setups: Vec<Setup>,
    #[serde(skip_serializing_if = "is_first")]
    pub setup: usize,
    /// Relief à usiner, rangé dans sa propre partie de l'archive.
    #[serde(skip)]
    pub relief: Option<Carte>,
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
            order: Vec::new(),
            fond: None,
            into_martyr: 0.5,
            setups: Vec::new(),
            setup: 0,
            relief: None,
        }
    }
}

impl Project {
    /// Hauteur de dégagement réelle : au-dessus des brides les plus hautes.
    pub fn clearance(&self) -> f64 {
        self.clamps.iter().map(|c| c.height + 2.0).fold(self.safe_z, f64::max)
    }

    /// Nombre de montages (au moins un).
    pub fn setup_count(&self) -> usize {
        self.setups.len().max(1)
    }

    /// Range le montage affiché avec les autres ; crée le premier s'il n'y en avait pas.
    pub fn keep_setup(&mut self) {
        if self.setups.is_empty() {
            self.setups.push(Setup { name: t!("Montage 1").into(), ..Setup::default() });
            self.setup = 0;
        }
        self.setup = self.setup.min(self.setups.len() - 1);
        let s = &mut self.setups[self.setup];
        s.stock.clone_from(&self.stock);
        s.clamps.clone_from(&self.clamps);
    }

    /// Affiche le montage `i`.
    pub fn show_setup(&mut self, i: usize) {
        if i == self.setup || i >= self.setups.len() {
            return;
        }
        self.keep_setup();
        self.setup = i;
        self.stock.clone_from(&self.setups[i].stock);
        self.clamps.clone_from(&self.setups[i].clamps);
    }

    /// Ajoute un montage, copie du montage affiché, et l'affiche.
    pub fn add_setup(&mut self) {
        self.keep_setup();
        let n = self.setups.len() + 1;
        self.setups.push(Setup { name: tf!("Montage {n}"), note: String::new(), stock: self.stock.clone(), clamps: Vec::new() });
        self.show_setup(n - 1);
    }

    /// Retire le montage affiché : ses parcours passent au premier.
    pub fn remove_setup(&mut self) {
        if self.setups.len() < 2 {
            return;
        }
        let i = self.setup;
        self.setups.remove(i);
        for t in &mut self.toolpaths {
            t.setup = match t.setup {
                s if s == i => 0,
                s if s > i => s - 1,
                s => s,
            };
        }
        self.setup = i.saturating_sub(1);
        self.stock.clone_from(&self.setups[self.setup].stock);
        self.clamps.clone_from(&self.setups[self.setup].clamps);
        if self.setups.len() == 1 {
            self.setups.clear();
        }
    }

    /// Brides en place pendant le parcours de rang `i`, d'après les arrêts qui le précèdent : une
    /// bride posée plus tard n'est pas encore là, une bride retirée avant n'y est plus.
    pub fn clamps_at(&self, i: usize) -> Vec<&Clamp> {
        let stops = |r: std::ops::Range<usize>| {
            self.toolpaths.get(r).unwrap_or(&[]).iter().filter(|t| t.enabled && t.setup == self.setup).filter_map(|t| t.stop.as_ref())
        };
        let (before, after) = (i.saturating_add(1).min(self.toolpaths.len()), self.toolpaths.len());
        self.clamps
            .iter()
            .filter(|c| !stops(0..before).any(|s| s.remove.contains(&c.name)) && !stops(before..after).any(|s| s.add.contains(&c.name)))
            .collect()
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
    tf!("archive .mkc : {e}")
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
    #[serde(skip_serializing_if = "Option::is_none")]
    into_martyr: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    setups: Vec<Setup>,
    #[serde(skip_serializing_if = "is_first")]
    setup: usize,
}

impl BrutPart {
    /// Une version qui ignorerait les cales, le retournement ou les zones rondes contrôlerait mal
    /// le bridage : elle doit refuser la partie.
    fn version(&self) -> u64 {
        let s = &self.stock;
        let extended = s.shims != 0.0 || s.flip != Flip::Aucun || !self.setups.is_empty() || self.clamps.iter().any(Clamp::is_extended);
        if extended { BRUT_MONTAGE_VERSION } else { PART_VERSION }
    }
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
        if !self.grid.externes.is_empty() {
            return PARCOURS_EXTERNES_VERSION;
        }
        if self.toolpaths.iter().any(|t| t.kind == PathKind::Relief3d || t.tool.kind == "form") {
            return PARCOURS_RELIEF_VERSION;
        }
        if !self.grid.series.is_empty() || self.toolpaths.iter().any(|t| t.plug) {
            return PARCOURS_SERIE_VERSION;
        }
        if self.toolpaths.iter().any(|t| t.stop.is_some() || t.setup != 0) {
            return PARCOURS_MONTAGE_VERSION;
        }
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
    match kind {
        "mkc.parcours" => PARCOURS_EXTERNES_VERSION,
        "mkc.brut" => BRUT_MONTAGE_VERSION,
        _ => PART_VERSION,
    }
}

/// `dessin/contours.json` : ce que CadCraft ne garde pas.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ContoursPart {
    comments: std::collections::BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    order: Vec<String>,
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
        let mut p2 = p.clone();
        if !p2.setups.is_empty() {
            p2.keep_setup();
        }
        let brut =
            BrutPart { stock: p.stock.clone(), clamps: p.clamps.clone(), into_martyr: Some(p.into_martyr), setups: p2.setups, setup: p2.setup };
        let mut parts = vec![
            json_part(PROJET_PART, "mkc.projet", &ProjetPart { units: "mm".into(), safe_z: p.safe_z })?,
            json_part(MACHINE_PART, "mkc.machine", &p.machine)?,
            json_part_version(BRUT_PART, "mkc.brut", brut.version(), &brut)?,
            json_part_version(PARCOURS_PART, "mkc.parcours", parcours.version(), &parcours)?,
        ];
        if !p.comments.is_empty() || !p.order.is_empty() || p.fond.is_some() {
            parts.push(json_part(CONTOURS_PART, "mkc.contours", &ContoursPart { comments: p.comments.clone(), order: p.order.clone(), fond: p.fond.clone() })?);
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
            // une pièce STL (t283) est rangée au même endroit : elle se lit à son contenu
            let kind = if bytes.trim_ascii_start().starts_with(b"ISO-10303") { "model/step" } else { "model/stl" };
            parts.push(Part::new(PIECE_PART, kind, serde_json::Value::Null, bytes.clone()));
        }
        if let Some(r) = &p.relief {
            parts.push(Part::new(RELIEF_PART, "mkc.relief", serde_json::Value::Null, r.octets()));
        }
        if let Some(g) = &self.gcode {
            let depends = if g.depends.is_empty() {
                parts
                    .iter()
                    .filter(|p| GCODE_DEPENDS.contains(&p.entry.path.as_str()))
                    .map(|p| (p.entry.path.clone(), p.entry.sha256.clone()))
                    .collect()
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
        let man = get(archive::MANIFEST_ENTRY).ok_or(t!("manifest.json absent : projet abîmé"))?;
        let man: Manifest = serde_json::from_slice(man).map_err(|e| format!("manifest.json : {e}"))?;
        if man.format != "makercraft" {
            return Err(tf!("manifest.json : format « {} » inconnu", man.format));
        }
        if man.format_version > FORMAT_VERSION {
            return Err(tf!("projet écrit par une version plus récente de MakerCraft (format {})", man.format_version));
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
                    return Err(tf!("{PROJET_PART} absent : ce n'est pas un projet MakerCraft complet"));
                }
                f.warnings.push(tf!("partie manquante : {}", e.path));
                continue;
            };
            if sha256_hex(b) != e.sha256 || b.len() as u64 != e.size {
                if e.path == PROJET_PART {
                    return Err(tf!("{PROJET_PART} abîmé (empreinte fausse) : ouverture impossible"));
                }
                f.warnings.push(tf!("partie abîmée, ignorée : {}", e.path));
                continue;
            }
            let part = Part { entry: e.clone(), bytes: b.to_vec() };
            let ours = e.kind.starts_with("mkc.");
            if ours && part.int_version() > known_version(&e.kind) {
                f.warnings.push(tf!("{} : enregistré avec une version plus récente de MakerCraft, gardé tel quel", e.path));
                f.extra.push(part);
                continue;
            }
            if e.kind == "mkc.usinage" {
                match serde_json::from_slice::<UsinagePart>(&part.bytes) {
                    Ok(u) => usinage = Some(u),
                    Err(err) => f.warnings.push(tf!("{} : {err}, G-code du projet ignoré", e.path)),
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
                f.warnings.push(tf!("{err} : partie gardée telle quelle"));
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
                f.warnings.push(tf!("entrée hors manifeste, ignorée : {n}"));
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
                self.project.setup = if v.setups.is_empty() { 0 } else { v.setup.min(v.setups.len() - 1) };
                self.project.setups = v.setups;
                if let Some(e) = v.into_martyr {
                    self.project.into_martyr = e;
                }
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
                self.project.order = v.order;
                self.project.fond = v.fond;
            }
            "image/png" | "image/jpeg" if path == FOND_PART => self.fond = Some((part.entry.kind.clone(), b.to_vec())),
            "cadcraft.dxf" | "cadcraft.dwg" => {
                let name = if part.entry.kind.ends_with("dwg") { "dessin.dwg" } else { "dessin.dxf" };
                self.drawing = Some((name.to_owned(), b.to_vec()));
            }
            "solidcraft.sc" => self.model = Some(b.to_vec()),
            "model/step" | "model/stl" if path == PIECE_PART => self.piece = Some(b.to_vec()),
            "mkc.relief" => self.project.relief = Some(Carte::lire(b)?),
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
                        return Err(tf!("archive .mkc : partie trop grosse « {name} »"));
                    }
                    Ok(Some(v))
                }
                Err(zip::result::ZipError::FileNotFound) => Ok(None),
                Err(e) => Err(zerr(e)),
            }
        };
        let json = read(&mut a, PROJECT_ENTRY)?.ok_or_else(|| tf!("{PROJECT_ENTRY} absent : ce n'est pas un projet MakerCraft"))?;
        let mut project: Project = serde_json::from_slice(&json).map_err(|e| format!("{PROJECT_ENTRY} : {e}"))?;
        if project.format > FORMAT {
            return Err(tf!("projet écrit par une version plus récente de MakerCraft (format {})", project.format));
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
            std::fs::copy(path, &backup).map_err(|e| tf!("copie de l'ancien projet {} : {e}", backup.display()))?;
        }
        let tmp = path.with_extension("mkc.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| format!("{} : {e}", tmp.display()))?;
        let check = std::fs::read(&tmp).map_err(|e| format!("{} : {e}", tmp.display())).and_then(|b| Self::from_bytes(&b));
        match check {
            Ok(back) if back.warnings.is_empty() => {}
            Ok(back) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(tf!("relecture du projet : {}", back.warnings.join(" ; ")));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(tf!("relecture du projet : {e}"));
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
        t!("Projets MakerCraft (.mkc)")
    }

    fn register(&self, r: &mut Registry) -> Result<(), ExtError> {
        r.add_command(CommandSpec { id: "mkc.info", label: t!("Contenu d'un projet MakerCraft"), menu: t!("Projet"), run: info })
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
        project.order = vec!["Contour 2".into(), "Contour 1".into()];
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
        let s = Stock {
            size: [100.0, 50.0, 10.0],
            table_anchor: XyOrigin::Centre,
            table_offset: [5.0, -2.0],
            xy_origin: XyOrigin::ArriereDroit,
            ..Stock::default()
        };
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

    /// Martyr, zones, montages et arrêts (lots 4 et 9) : gardés, et les anciens projets se lisent.
    #[test]
    fn tables_setups_and_stops_survive_a_round_trip() {
        let mut f = sample();
        let p = &mut f.project;
        p.machine.martyr = Some(Martyr::default());
        p.machine.zones = Martyr::default().screws([15.0, 22.5]);
        p.machine.sabot = Some(8.0);
        p.stock.tape = true;
        p.into_martyr = 0.3;
        p.toolpaths[0].stop = Some(Stop { note: "mesurer".into(), remove: vec!["B1".into()], ..Stop::default() });
        p.add_setup();
        p.stock.flip = Flip::X;
        p.keep_setup();
        let back = open(&bytes_of(&f));
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.project, f.project);
        assert_eq!(back.project.machine.zones.len(), 4);
        // un projet simple garde les versions que les versions d'avant savent lire
        let simple = open(&bytes_of(&sample()));
        assert_eq!(simple.project.setup_count(), 1);
    }

    #[test]
    fn clamps_come_and_go_with_the_stops() {
        let mut p = Project {
            clamps: vec![Clamp { name: "A".into(), ..Clamp::default() }, Clamp { name: "B".into(), ..Clamp::default() }],
            ..Project::default()
        };
        p.toolpaths = (0..3).map(|i| Toolpath { name: format!("P{i}"), enabled: true, ..Toolpath::default() }).collect();
        p.toolpaths[1].stop = Some(Stop { add: vec!["B".into()], remove: vec!["A".into()], ..Stop::default() });
        let noms = |i| p.clamps_at(i).iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
        assert_eq!((noms(0), noms(1), noms(2)), (vec!["A"], vec!["B"], vec!["B"]));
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
        // un texte par copie
        let mut g = f.clone();
        g.project.grid.series.push(SerieTexte { layer: "Texte".into(), text: "!!nom!!".into(), fields: vec!["nom".into()], rows: vec![vec!["Zoé".into()]], ..SerieTexte::default() });
        let v = g.parts().unwrap_or_else(|e| panic!("{e}"));
        assert!(v.iter().any(|p| p.entry.path == PARCOURS_PART && p.int_version() == PARCOURS_SERIE_VERSION));
        assert_eq!(open(&bytes_of(&g)).project, g.project);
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
        let mut t = Toolpath {
            kind: PathKind::Percage,
            tool: PathTool { kind: "drill".into(), diameter: 4.0, angle: 90.0, ..PathTool::default() },
            ..Toolpath::default()
        };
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
    fn a_relief_travels_with_the_project() {
        let z = Hauteurs(std::sync::Arc::new(vec![0.0, -1.0, -2.5, -0.005, 0.0, -10.0]));
        let carte = Carte { origin: [5.0, -3.0], step: 0.5, nx: 3, ny: 2, z };
        assert_eq!((carte.depth(), carte.size()), (10.0, [1.5, 1.0]));
        let mut f = MkcFile::default();
        f.project.relief = Some(carte.clone());
        f.project.toolpaths = vec![Toolpath { kind: PathKind::Relief3d, carve: CarveSettings { finish: true, stock: 0.0 }, ..Toolpath::default() }];
        let back = open(&bytes_of(&f));
        assert_eq!((&back.project, back.warnings.len()), (&f.project, 0));
        let b = carte.octets();
        assert!(Carte::lire(&b[..b.len() - 1]).is_err() && Carte::lire(b"MKR1").is_err());
        let mut geant = b;
        geant[4..12].fill(0xFF);
        assert!(Carte::lire(&geant).is_err());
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

    #[test]
    fn thin_side_passes_allow_a_faster_feed() {
        assert!((chip_thinning(6.0, 3.0) - 1.0).abs() < 1e-9);
        assert!((chip_thinning(6.0, 0.6) - 1.0 / 0.6).abs() < 1e-9);
        assert!((chip_thinning(6.0, 0.01) - 2.0).abs() < 1e-9);
        assert!((chip_thinning(6.0, 0.0) - 1.0).abs() < 1e-9);
        let t = PathTool { diameter: 3.0, measured: Some(2.94), ..PathTool::default() };
        assert!((t.cut_radius() - 1.47).abs() < 1e-9);
    }
}
