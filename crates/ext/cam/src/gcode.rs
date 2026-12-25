//! Écriture du G-code pour Grbl 1.1 / grblHAL.
//!
//! **ASCII strict** : Grbl 1.1 traite tout octet 0x80-0xFF comme une commande temps réel, même
//! dans un commentaire (0x94 = avance -1 %, 0xA0 = arrosage…). Les accents des commentaires sont
//! donc translittérés, et les parenthèses internes remplacées (Grbl n'imbrique pas les
//! commentaires). Arcs en `G2` / `G3` (centre I J) si le travail le demande, sinon en segments.

use makercraft_langue::{t, tf, unites};
use makercraft_c2d::ToolKind;
use makercraft_geom::{Vec2, Vec3};

use crate::arcs::{self, Piece};
use crate::job::{Job, Park, ToolGroup, tool_label};
use crate::{Move, Step, ncp};
use serde::{Deserialize, Serialize};

/// Texte → ASCII imprimable sûr pour un commentaire Grbl.
pub fn ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let r: &str = match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'À' | 'Â' | 'Ä' | 'Á' | 'Ã' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
            'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
            'É' | 'È' | 'Ê' | 'Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => "E",
            'î' | 'ï' | 'í' | 'ì' | 'ī' | 'į' | 'ı' => "i",
            'Î' | 'Ï' | 'Í' | 'Ì' | 'Ī' | 'Į' | 'İ' => "I",
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'ō' | 'ő' => "o",
            'Ô' | 'Ö' | 'Ó' | 'Ò' | 'Õ' | 'Ō' | 'Ő' => "O",
            'ù' | 'û' | 'ü' | 'ú' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
            'Ù' | 'Û' | 'Ü' | 'Ú' | 'Ū' | 'Ů' | 'Ű' | 'Ų' => "U",
            'ç' | 'ć' | 'č' => "c",
            'Ç' | 'Ć' | 'Č' => "C",
            'œ' => "oe",
            'Œ' => "OE",
            'æ' => "ae",
            'ø' | 'Ø' => "D",
            'ñ' | 'ń' | 'ň' => "n",
            'Ñ' | 'Ń' | 'Ň' => "N",
            'ß' => "ss",
            'ś' | 'š' | 'ş' | 'ș' => "s",
            'Ś' | 'Š' | 'Ş' | 'Ș' => "S",
            'ź' | 'ż' | 'ž' => "z",
            'Ź' | 'Ż' | 'Ž' => "Z",
            'ł' => "l",
            'Ł' => "L",
            'ď' | 'đ' => "d",
            'Ď' | 'Đ' => "D",
            'ř' => "r",
            'Ř' => "R",
            'ť' | 'ţ' | 'ț' => "t",
            'Ť' | 'Ţ' | 'Ț' => "T",
            'ğ' => "g",
            'Ğ' => "G",
            'ý' | 'ÿ' => "y",
            'Ý' => "Y",
            '…' => "...",
            '°' => " deg",
            '«' | '»' | '“' | '”' | '„' => "\"",
            '‘' | '’' => "'",
            '–' | '—' => "-",
            '×' => "x",
            '(' | '[' => "[",
            ')' | ']' => "]",
            ';' => ",",
            c if c.is_ascii() && !c.is_ascii_control() => {
                out.push(c);
                continue;
            }
            c if c.is_whitespace() => " ",
            _ => "?",
        };
        out.push_str(r);
    }
    out
}

/// Nombre court : 3 décimales au plus, sans zéros inutiles ni « -0 ».
pub fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" { "0".to_owned() } else { s.to_owned() }
}

/// Nombre écrit en pouces : 5 décimales, un quart de micron.
fn num_in(mm: f64) -> String {
    let s = format!("{:.5}", mm / unites::POUCE);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_owned() } else { s.to_owned() }
}

/// Longueur d'une ligne de commentaire, parenthèses comprises.
const LARGEUR: usize = 70;

/// Langue du G-code écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Dialect {
    /// Grbl 1.1 / grblHAL : fins de ligne LF, pause `M0` aux changements d'outil.
    #[default]
    Grbl,
    /// ISO pour GPilote (Charly Robot), mode expérimental : fins de ligne CRLF (GPilote refuse
    /// le LF), `T.. M6` aux changements d'outil, arcs de moins de 180°, premier mouvement en X Y Z,
    /// pas de `G53` ni de `G94`. GPilote place son Z0 sur le martyr et y ajoute l'épaisseur de
    /// brut saisie : par défaut le fichier garde Z0 = dessus du brut (épaisseur à saisir dans
    /// GPilote) ; `z0_martyr` remonte tout le fichier de l'épaisseur du brut, pour une épaisseur
    /// saisie à 0.
    Charly { z0_martyr: bool },
    /// ISO réglé pour une autre commande numérique (t088).
    Iso(Iso),
    /// Fichier NCP des logiciels Isel, Remote et ProNC (t163, module `ncp`).
    Ncp,
}

/// Ce qui change d'une commande numérique ISO à l'autre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Iso {
    pub extension: Extension,
    /// Fins de ligne Windows.
    pub crlf: bool,
    /// Lignes numérotées de 10 en 10.
    pub numeros: bool,
    pub commentaires: bool,
    /// Arcs `G2` / `G3` (centre I J relatif) ; sinon des segments.
    pub arcs: bool,
    /// `T.. M6` aux changements d'outil ; sinon une pause `M0`.
    pub changeur: bool,
    /// Attente `G4 P` en millisecondes ; sinon en secondes.
    pub attente_ms: bool,
    /// Fin par `M30` ; sinon `M2`.
    pub m30: bool,
}

impl Default for Iso {
    fn default() -> Self {
        Self { extension: Extension::Nc, crlf: true, numeros: false, commentaires: true, arcs: true, changeur: true, attente_ms: false, m30: true }
    }
}

/// Extensions courantes des programmes ISO.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Extension {
    #[default]
    Nc,
    Ngc,
    Tap,
    Cnc,
    Iso,
    Ncd,
    Gcode,
    Txt,
}

impl Extension {
    pub const TOUTES: [Self; 8] = [Self::Nc, Self::Ngc, Self::Tap, Self::Cnc, Self::Iso, Self::Ncd, Self::Gcode, Self::Txt];

    pub fn texte(self) -> &'static str {
        match self {
            Self::Nc => "nc",
            Self::Ngc => "ngc",
            Self::Tap => "tap",
            Self::Cnc => "cnc",
            Self::Iso => "iso",
            Self::Ncd => "ncd",
            Self::Gcode => "gcode",
            Self::Txt => "txt",
        }
    }
}

impl Dialect {
    /// Extension du fichier écrit.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Grbl => "nc",
            Self::Charly { .. } => "iso",
            Self::Iso(i) => i.extension.texte(),
            Self::Ncp => "ncp",
        }
    }

    /// Nom court pour l'interface.
    pub fn label(self) -> &'static str {
        match self {
            Self::Grbl => "Grbl",
            Self::Charly { .. } => t!("Charly / GPilote (expérimental)"),
            Self::Iso(_) => t!("ISO réglable"),
            Self::Ncp => t!("Isel NCP (Remote, ProNC)"),
        }
    }

    /// Pour GPilote ?
    pub fn charly(self) -> bool {
        matches!(self, Self::Charly { .. })
    }

    /// La machine demande l'outil elle-même (`T.. M6`), sans pause `M0` ?
    pub fn changeur(self) -> bool {
        self.charly() || matches!(self, Self::Iso(Iso { changeur: true, .. }))
    }

    fn iso(self) -> Option<Iso> {
        if let Self::Iso(i) = self { Some(i) } else { None }
    }
}

/// Balayage d'un arc (radians, dans ]0, 2π]) de `start` à `end` autour de `center`.
fn sweep(start: Vec2, end: Vec2, center: Vec2, ccw: bool) -> f64 {
    let a0 = (start.y - center.y).atan2(start.x - center.x);
    let a1 = (end.y - center.y).atan2(end.x - center.x);
    let mut d = if ccw { a1 - a0 } else { a0 - a1 };
    while d <= 1e-9 {
        d += std::f64::consts::TAU;
    }
    while d > std::f64::consts::TAU + 1e-9 {
        d -= std::f64::consts::TAU;
    }
    d
}

/// Plus grand balayage écrit d'un seul arc pour GPilote (« G2 / G3 de moins de 180° »).
const CHARLY_MAX_SWEEP_DEG: f64 = 179.0;

struct Writer {
    out: String,
    /// Position connue axe par axe (inconnue au démarrage du fichier).
    axes: [Option<f64>; 3],
    motion: u8,
    feed: Option<f64>,
    dialect: Dialect,
    /// Décalage ajouté à chaque Z écrit (épaisseur du brut si Z0 sur le martyr).
    dz: f64,
    /// Longueurs et avances en pouces (`G20`).
    pouces: bool,
    /// Dernier numéro de ligne écrit.
    n: usize,
}

impl Writer {
    fn with(dialect: Dialect, job: &Job) -> Self {
        let martyr = job.z0_under || matches!(dialect, Dialect::Charly { z0_martyr: true });
        let martyr_up = if martyr { job.stock_size.2 } else { 0.0 };
        let dz = martyr_up + job.trial.lift();
        Self { out: String::new(), axes: [None; 3], motion: 255, feed: None, dialect, dz, pouces: en_pouces(job, dialect), n: 0 }
    }

    /// Longueur (mm) ou avance (mm/min) dans l'unité du fichier.
    fn num(&self, v: f64) -> String {
        if self.pouces { num_in(v) } else { num(v) }
    }

    /// Z tel qu'écrit dans le fichier.
    fn z(&self, z: f64) -> String {
        self.num(z + self.dz)
    }

    /// Monte en Z seul (aucun déplacement XY tant que l'outil peut être dans la matière).
    fn rapid_z(&mut self, z: f64) {
        if self.axes[2].is_some_and(|o| self.num(o) == self.num(z)) {
            return;
        }
        let g = if self.motion == 0 { "" } else { "G0 " };
        self.line(&format!("{g}Z{}", self.z(z)));
        self.motion = 0;
        self.axes[2] = Some(z);
    }

    fn line(&mut self, s: &str) {
        let iso = self.dialect.iso();
        if iso.is_some_and(|i| i.numeros) {
            self.n += 10;
            self.out.push_str(&format!("N{} ", self.n));
        }
        self.out.push_str(s);
        self.out.push_str(if self.dialect.charly() || iso.is_some_and(|i| i.crlf) { "\r\n" } else { "\n" });
    }

    /// Commentaire, coupé entre deux mots au-delà de [`LARGEUR`] caractères ; la suite commence
    /// par « .. », que l'atelier Machines recolle.
    fn comment(&mut self, s: &str) {
        if self.dialect.iso().is_some_and(|i| !i.commentaires) {
            return;
        }
        let c = ascii(s);
        let mut l = String::new();
        for mot in c.split_whitespace() {
            if !l.is_empty() && l.len() + mot.len() + 3 > LARGEUR {
                self.line(&format!("({l})"));
                l = "..".to_owned();
            }
            if !l.is_empty() {
                l.push(' ');
            }
            l.push_str(mot);
        }
        self.line(&format!("({l})"));
    }

    fn mv(&mut self, m: &Move) {
        let (code, p, f) = match m {
            Move::Rapid(p) => (0u8, *p, None),
            Move::Feed(p, f) => (1u8, *p, Some(*f)),
        };
        let mut words = Vec::new();
        for (i, (axis, v)) in [('X', p.x), ('Y', p.y), ('Z', p.z)].into_iter().enumerate() {
            if self.axes[i].is_none_or(|o| self.num(o) != self.num(v)) {
                words.push(format!("{axis}{}", if i == 2 { self.z(v) } else { self.num(v) }));
            }
            self.axes[i] = Some(v);
        }
        if words.is_empty() {
            return; // rien ne bouge : rien à écrire, le mode modal reste inchangé
        }
        if let Some(f) = f
            && self.feed.is_none_or(|o| (o - f).abs() > 1e-6)
        {
            words.push(format!("F{}", self.num(f.max(1.0))));
            self.feed = Some(f);
        }
        if self.motion != code {
            words.insert(0, format!("G{code}"));
            self.motion = code;
        }
        self.line(&words.join(" "));
    }

    /// Trajet à profondeur constante : droites et arcs.
    fn run(&mut self, pts: &[Vec2], z: f64, f: f64) {
        let (Some(x), Some(y)) = (self.axes[0], self.axes[1]) else { return };
        for piece in arcs::fit(Vec2::new(x, y), pts) {
            match piece {
                Piece::Line(p) => self.mv(&Move::Feed(Vec3::new(p.x, p.y, z), f)),
                Piece::Arc { end, center, ccw } => self.arc(end, center, ccw, z, f),
            }
        }
    }

    /// Trajet à profondeur constante en petits segments, allégés à `tol` près.
    fn segments(&mut self, pts: &[Vec2], z: f64, f: f64, tol: f64) {
        let (Some(x), Some(y)) = (self.axes[0], self.axes[1]) else { return };
        for p in arcs::alleger(Vec2::new(x, y), pts, tol) {
            self.mv(&Move::Feed(Vec3::new(p.x, p.y, z), f));
        }
    }

    fn arc(&mut self, end: Vec2, center: Vec2, ccw: bool, z: f64, f: f64) {
        let (Some(x), Some(y)) = (self.axes[0], self.axes[1]) else { return };
        // extrémités confondues une fois arrondies : Grbl ferait un tour complet
        if (end - Vec2::new(x, y)).length() < 0.01 {
            self.mv(&Move::Feed(Vec3::new(end.x, end.y, z), f));
            return;
        }
        // GPilote : un arc de 180° ou plus est écrit en deux moitiés
        if self.dialect.charly() {
            let start = Vec2::new(x, y);
            let d = sweep(start, end, center, ccw);
            if d.to_degrees() > CHARLY_MAX_SWEEP_DEG {
                let a0 = (start.y - center.y).atan2(start.x - center.x);
                let a = if ccw { a0 + d / 2.0 } else { a0 - d / 2.0 };
                let r = (start - center).length();
                let mid = Vec2::new(center.x + r * a.cos(), center.y + r * a.sin());
                self.arc(mid, center, ccw, z, f);
                self.arc(end, center, ccw, z, f);
                return;
            }
        }
        // I et J partent de la position écrite, arrondie au micron (à 0.00001 pouce en G20)
        let pas = if self.pouces { unites::POUCE / 1e5 } else { 1e-3 };
        let round = |v: f64| (v / pas).round() * pas;
        let code = if ccw { 3 } else { 2 };
        let g = if self.motion == code { String::new() } else { format!("G{code} ") };
        let mut s = format!("{g}X{} Y{} I{} J{}", self.num(end.x), self.num(end.y), self.num(center.x - round(x)), self.num(center.y - round(y)));
        if self.feed.is_none_or(|o| (o - f).abs() > 1e-6) {
            s.push_str(&format!(" F{}", self.num(f.max(1.0))));
            self.feed = Some(f);
        }
        self.line(&s);
        self.motion = code;
        self.axes = [Some(end.x), Some(end.y), self.axes[2]];
    }
}

/// Le fichier est-il en pouces ? GPilote et NCP n'ont que le métrique.
fn en_pouces(job: &Job, dialect: Dialect) -> bool {
    job.pouces && matches!(dialect, Dialect::Grbl | Dialect::Iso(_))
}

fn header(w: &mut Writer, job: &Job, what: &str) {
    let (sx, sy, sz) = job.stock_size;
    w.comment(&format!("MakerCraft - {}", job.title));
    w.comment(what);
    let (x, y) = job.stock_corner;
    let zero = if x.abs() < 1e-9 && y.abs() < 1e-9 {
        t!("coin avant gauche").to_owned()
    } else if (x + sx / 2.0).abs() < 1e-9 && (y + sy / 2.0).abs() < 1e-9 {
        t!("CENTRE du brut").to_owned()
    } else {
        tf!("a {} {} du coin avant gauche", w.num(-x), w.num(-y))
    };
    let martyr = job.z0_under || matches!(w.dialect, Dialect::Charly { z0_martyr: true });
    let z0 = if martyr { t!("dessus du MARTYR") } else { t!("dessus du brut") };
    match job.trial {
        crate::job::Trial::None => {}
        crate::job::Trial::Dry(d) => w.comment(&tf!("PASSAGE A VIDE : broche arretee, tout le programme releve de {} mm", num(d))),
        crate::job::Trial::Foam(d) => w.comment(&tf!("ESSAI DANS UNE MOUSSE de {} mm posee sur le brut : garder le zero Z du brut", num(d))),
    }
    w.comment(&tf!("Brut {} x {} x {} mm - X0 Y0 = {zero}, Z0 = {z0}", num(sx), num(sy), num(sz)));
    if !job.machine.is_empty() {
        w.comment(&tf!("Machine du projet : {}", job.machine));
    }
    if !job.material.is_empty() {
        w.comment(&format!("Matiere : {}", job.material));
    }
    if w.dialect.charly() {
        w.comment(t!("ISO pour GPilote [Charly Robot] - mode experimental, sans garantie"));
        if martyr {
            w.comment(t!("Dans GPilote : saisir une epaisseur de brut de 0"));
        } else {
            w.comment(&tf!("Dans GPilote : saisir une epaisseur de brut de {} mm", num(sz)));
        }
        w.comment(t!("Unites : mm"));
        w.line("G90");
    } else {
        w.line("G90 G94 G17");
        w.line(if w.pouces { "G20" } else { "G21" });
    }
}

/// Premier point XY d'un groupe (GPilote veut un premier mouvement en X Y Z).
fn first_xy(g: &ToolGroup) -> Option<Vec2> {
    g.ops.iter().flat_map(|o| o.steps.iter()).find_map(|s| match s {
        Step::Move(m) => {
            let p = m.target();
            Some(Vec2::new(p.x, p.y))
        }
        Step::Comment(_) => None,
    })
}

/// Arrêt entre deux parcours : montée, broche coupée, outil dégagé, consigne, attente. Le zéro
/// pièce ne change pas.
fn stop(w: &mut Writer, job: &Job, g: &ToolGroup, what: &str) {
    let safe = job.heights.safe_z;
    w.rapid_z(safe);
    w.line("M5");
    let margin = if let Park::Stock { margin } = job.park { margin } else { 10.0 };
    w.mv(&Move::Rapid(Vec3::new(job.stock_corner.0, job.stock_corner.1 + job.stock_size.1 + margin, safe)));
    // juste avant l'arrêt : l'atelier Machines affiche cette ligne pendant la pause
    w.comment(&tf!("Controle : {what}"));
    if w.dialect.charly() {
        w.line(&format!("T{} M6", g.tool.number));
        (w.axes, w.motion) = ([None; 3], 255);
        if let Some(p) = first_xy(g) {
            w.mv(&Move::Rapid(Vec3::new(p.x, p.y, safe)));
        }
    } else {
        w.line("M0");
        // tout a pu bouger pendant l'arrêt : remonter avant de repartir
        (w.axes[2], w.motion) = (None, 255);
        w.rapid_z(safe);
    }
}

fn group_body(w: &mut Writer, job: &Job, g: &ToolGroup) {
    let safe = job.heights.safe_z;
    match first_xy(g) {
        Some(p) if w.dialect.charly() && (w.axes[0].is_none() || w.axes[1].is_none()) => {
            w.mv(&Move::Rapid(Vec3::new(p.x, p.y, safe)));
        }
        _ => w.rapid_z(safe),
    }
    let mut rpm = None;
    for op in &g.ops {
        if let Some(s) = &op.stop {
            stop(w, job, g, s);
            rpm = None;
        }
        w.comment(&format!("--- {} : {} ---", op.kind, op.name));
        for warn in &op.warnings {
            w.comment(&tf!("ATTENTION : {warn}"));
        }
        if rpm != Some(op.rpm) && op.rpm > 0.0 && !job.trial.spindle_off() {
            w.line(&format!("M3 S{}", num(op.rpm)));
            if rpm.is_none() {
                w.line(if w.dialect.iso().is_some_and(|i| i.attente_ms) { "G4 P2000" } else { "G4 P2" });
            }
            rpm = Some(op.rpm);
        }
        let mut i = 0;
        while let Some(s) = op.steps.get(i) {
            i += 1;
            let m = match s {
                Step::Comment(c) => {
                    w.comment(c);
                    continue;
                }
                Step::Move(m) => m,
            };
            let arcs = job.arcs && w.dialect.iso().is_none_or(|i| i.arcs);
            if (arcs || job.finesse > 0.0)
                && let Move::Feed(p, f) = m
                && w.axes[0].is_some()
                && w.axes[1].is_some()
                && w.axes[2] == Some(p.z)
            {
                // tous les pas suivants à la même profondeur et à la même avance
                let mut pts = vec![Vec2::new(p.x, p.y)];
                while let Some(Step::Move(Move::Feed(q, g))) = op.steps.get(i)
                    && q.z == p.z
                    && g == f
                {
                    pts.push(Vec2::new(q.x, q.y));
                    i += 1;
                }
                if arcs {
                    w.run(&pts, p.z, *f);
                } else {
                    w.segments(&pts, p.z, *f, job.finesse);
                }
            } else {
                if let (Move::Rapid(p), a) = (m, job.approach)
                    && a > 0.0
                    && w.axes[2] == Some(p.z)
                    && !(w.axes[0] == Some(p.x) && w.axes[1] == Some(p.y))
                    && !(w.axes[0].is_some_and(|x| x <= p.x - a) && w.axes[1].is_some_and(|y| y <= p.y - a))
                {
                    w.mv(&Move::Rapid(Vec3::new(p.x - a, p.y - a, p.z)));
                }
                w.mv(m);
            }
        }
    }
    w.rapid_z(safe);
    w.line("M5");
}

/// Rappel de l'outil et de la pince ER11 à monter (texte de commentaire, translittéré à l'écriture).
pub fn tool_reminder(g: &ToolGroup) -> String {
    let t = &g.tool;
    let kind = match t.kind {
        ToolKind::Flat => t!("fraise plate").to_owned(),
        ToolKind::Ball => t!("fraise boule").to_owned(),
        ToolKind::VBit => tf!("fraise en V {} deg", num(t.angle)),
        ToolKind::Forme(_) => t!("outil de forme").to_owned(),
        ToolKind::Other(_) => t!("outil").to_owned(),
    };
    let holder = match (g.collet_mm, g.shank_mm) {
        (Some(c), _) => tf!("pince ER11 {}", cote(c)),
        (None, Some(s)) => tf!("queue {} mm", num(s)),
        (None, None) => t!("verifier la pince").to_owned(),
    };
    tf!("Changer outil T{} : {kind} {} - {holder}", t.number, cote(t.diameter))
}

/// Une cote dans l'unité du texte en cours, avec le point décimal du G-code.
fn cote(v: f64) -> String {
    unites::nombre(v).replace(',', ".")
}

/// Fin de programme : Z de sécurité d'abord, puis dégagement XY, puis `M2`.
fn ending(w: &mut Writer, job: &Job) {
    let safe = job.heights.safe_z;
    w.rapid_z(safe);
    // GPilote ne connaît pas G53 : dégagement derrière le brut
    let park = match job.park {
        Park::Machine { .. } if w.dialect.charly() => Park::default(),
        p => p,
    };
    match park {
        Park::Stock { margin } => w.mv(&Move::Rapid(Vec3::new(job.stock_corner.0, job.stock_corner.1 + job.stock_size.1 + margin, safe))),
        Park::Work { x, y } => w.mv(&Move::Rapid(Vec3::new(x, y, safe))),
        Park::Machine { x, y } => {
            w.comment(t!("Degagement en coordonnees machine [prise d'origine faite]"));
            w.line(&format!("G53 G0 X{} Y{}", w.num(x), w.num(y)));
            w.motion = 0;
            w.axes[0] = None;
            w.axes[1] = None;
        }
    }
    w.line(if w.dialect.iso().is_some_and(|i| i.m30) { "M30" } else { "M2" });
}

/// Un fichier pour un groupe d'outil (à lancer après avoir fait le zéro avec CET outil).
pub fn write_group(job: &Job, index: usize) -> Option<String> {
    write_group_as(job, index, Dialect::Grbl)
}

/// Contenu du fichier : tout le travail, ou le seul groupe d'outil `index`.
pub fn write_bytes(job: &Job, index: Option<usize>, dialect: Dialect) -> Option<Vec<u8>> {
    index.map_or_else(|| Some(write_all_as(job, dialect)), |i| write_group_as(job, i, dialect)).map(String::into_bytes)
}

/// [`write_group`] dans la langue choisie.
pub fn write_group_as(job: &Job, index: usize, dialect: Dialect) -> Option<String> {
    // les commentaires suivent l'unité du fichier, pas celle de l'écran
    unites::avec(en_pouces(job, dialect), || groupe(job, index, dialect))
}

fn groupe(job: &Job, index: usize, dialect: Dialect) -> Option<String> {
    let g = job.groups.get(index)?;
    if dialect == Dialect::Ncp {
        return Some(ncp::write(job, std::slice::from_ref(g)));
    }
    let mut w = Writer::with(dialect, job);
    header(&mut w, job, &tf!("Fichier {}/{} - outil {}", index + 1, job.groups.len(), tool_label(&g.tool)));
    w.comment(&tool_reminder(g));
    w.comment(t!("Monter cet outil et faire le zero X Y Z avant de lancer"));
    if dialect.changeur() {
        w.line(&format!("T{} M6", g.tool.number));
    }
    group_body(&mut w, job, g);
    ending(&mut w, job);
    Some(w.out)
}

/// Un seul fichier : pause (M0) à chaque changement d'outil.
pub fn write_all(job: &Job) -> String {
    write_all_as(job, Dialect::Grbl)
}

/// [`write_all`] dans la langue choisie : pour GPilote, `T.. M6` remplace la pause `M0`.
pub fn write_all_as(job: &Job, dialect: Dialect) -> String {
    unites::avec(en_pouces(job, dialect), || tout(job, dialect))
}

fn tout(job: &Job, dialect: Dialect) -> String {
    if dialect == Dialect::Ncp {
        return ncp::write(job, &job.groups);
    }
    let mut w = Writer::with(dialect, job);
    let change = if dialect.changeur() { "T M6" } else { "pause M0" };
    header(&mut w, job, &tf!("{} outil(s), {change} a chaque changement", job.groups.len()));
    for (i, g) in job.groups.iter().enumerate() {
        if i > 0 {
            w.rapid_z(job.heights.safe_z);
            w.mv(&Move::Rapid(Vec3::new(0.0, 0.0, job.heights.safe_z)));
            w.comment(&tf!("CHANGEMENT D'OUTIL : monter {}, refaire le zero Z, puis reprendre", tool_label(&g.tool)));
            // juste avant M0 : l'atelier Machines affiche ce rappel pendant la pause
            w.comment(&tool_reminder(g));
            if dialect.changeur() {
                w.line(&format!("T{} M6", g.tool.number));
                // GPilote : la reprise repart d'un mouvement en X Y Z
                (w.axes, w.motion) = ([None; 3], 255);
            } else {
                w.line("M0");
                // Z a pu être refait sur le brut : remonter avant tout déplacement en XY
                (w.axes[2], w.motion) = (None, 255);
            }
        } else {
            w.comment(&tf!("Outil : {}", tool_label(&g.tool)));
            w.comment(&tool_reminder(g));
            if dialect.changeur() {
                w.line(&format!("T{} M6", g.tool.number));
            }
        }
        group_body(&mut w, job, g);
    }
    ending(&mut w, job);
    w.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Heights, Operation};
    use makercraft_c2d::{Tool, ToolKind};

    #[test]
    fn ascii_is_safe_for_grbl() {
        let s = ascii("Outil 2 - Fraise plate (Découpe + Perçage) — Ø3,175 à 30°");
        assert!(s.bytes().all(|b| b.is_ascii() && b >= 0x20), "{s}");
        assert!(!s.contains('(') && !s.contains(')'));
        assert_eq!(ascii("é—à"), "e-a");
        assert_eq!(ascii("“Größe” łódź ñ"), "\"Grosse\" lodz n");
    }

    #[test]
    fn numbers() {
        assert_eq!(num(10.0), "10");
        assert_eq!(num(-2.54), "-2.54");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(1.23456), "1.235");
    }

    fn job() -> Job {
        let tool = Tool { number: 102, name: "Fraise (Découpe)".into(), kind: ToolKind::Flat, diameter: 3.175, angle: 0.0 };
        let steps = vec![
            Step::Move(Move::Rapid(Vec3::new(5.0, 5.0, 10.0))),
            Step::Move(Move::Rapid(Vec3::new(5.0, 5.0, 1.0))),
            Step::Move(Move::Feed(Vec3::new(5.0, 5.0, -2.0), 300.0)),
            Step::Move(Move::Feed(Vec3::new(15.0, 5.0, -2.0), 800.0)),
            Step::Move(Move::Feed(Vec3::new(15.0, 9.0, -2.0), 800.0)),
            Step::Move(Move::Rapid(Vec3::new(15.0, 9.0, 10.0))),
        ];
        let op = Operation {
            name: "Cutout 1".into(),
            kind: "Découpe".into(),
            rpm: 10000.0,
            steps,
            warnings: vec!["à vérifier".into()],
            ..Operation::default()
        };
        Job {
            title: "Planche — essai".into(),
            stock_size: (290.0, 170.0, 9.0),
            stock_corner: (0.0, 0.0),
            machine: "Shapeoko 3".into(),
            heights: Heights::new(10.0, 1.0),
            groups: vec![ToolGroup::new(tool.clone(), vec![op.clone()]), ToolGroup::new(Tool { number: 2, ..tool }, vec![op])],
            design: vec![],
            warnings: vec![],
            park: Park::default(),
            arcs: false,
            pouces: false,
            approach: 0.0,
            finesse: 0.0,
            z0_under: false,
            trial: crate::job::Trial::default(),
            material: String::new(),
        }
    }

    /// Sortie réglée (t088) : numéros, fins de ligne, changeur, arcs refusés, M30.
    #[test]
    fn a_tuned_iso_output_follows_its_settings() {
        let i = Iso { numeros: true, commentaires: false, arcs: false, attente_ms: true, ..Iso::default() };
        let t = write_all_as(&Job { arcs: true, ..job() }, Dialect::Iso(i));
        assert!(t.lines().all(|l| l.starts_with('N')) && !t.contains('('), "{t}");
        assert!(t.starts_with("N10 G90 G94 G17\r\nN20 G21\r\n"), "{t}");
        assert_eq!((t.matches("M6").count(), t.matches("M0\r").count(), t.matches("M30").count()), (2, 0, 1), "{t}");
        assert!(t.contains("G4 P2000") && !t.contains(" G2 ") && !t.contains(" G3 "), "{t}");
        // par défaut, rien ne change pour Grbl
        assert_eq!(write_all_as(&job(), Dialect::Grbl), write_all(&job()));
    }

    /// Lit un programme : positions et avances en mm, arcs compris (centre absolu).
    fn relu(t: &str) -> Vec<[f64; 6]> {
        let (mut p, mut k, mut out) = ([0.0; 4], 1.0, Vec::new());
        for l in t.lines().filter(|l| !l.starts_with('(')) {
            let v = |a: char| l.split(' ').find_map(|m| m.strip_prefix(a)).and_then(|n| n.parse::<f64>().ok());
            k = match v('G') {
                Some(20.0) => 25.4,
                Some(21.0) => 1.0,
                _ => k,
            };
            let c = ['I', 'J'].map(|a| v(a).map_or(0.0, |x| x * k));
            let c = if l.contains('I') { [p[0] + c[0], p[1] + c[1]] } else { [0.0; 2] };
            for (i, a) in ['X', 'Y', 'Z', 'F'].into_iter().enumerate() {
                p[i] = v(a).map_or(p[i], |x| x * k);
            }
            out.push([p[0], p[1], p[2], p[3], c[0], c[1]]);
        }
        out
    }

    /// G20 (t195) : le même trajet qu'en G21, à deux microns près ; NCP et GPilote restent en mm.
    #[test]
    fn inches_draw_the_same_path_as_millimetres() {
        let rond = |i: u32| {
            let a = f64::from(i) * 0.05;
            Step::Move(Move::Feed(Vec3::new(60.0 + 17.3 * a.cos(), 40.0 + 17.3 * a.sin(), -2.0), 777.0))
        };
        let mut mm = Job { arcs: true, stock_corner: (-12.7, -5.0), ..job() };
        mm.groups[0].ops[0].steps.push(Step::Move(Move::Rapid(Vec3::new(77.3, 40.0, 1.0))));
        mm.groups[0].ops[0].steps.push(Step::Move(Move::Feed(Vec3::new(77.3, 40.0, -2.0), 200.0)));
        mm.groups[0].ops[0].steps.extend((1..100).map(rond));
        let po = Job { pouces: true, ..mm.clone() };
        for d in [Dialect::Grbl, Dialect::Iso(Iso::default())] {
            let (a, b) = (write_all_as(&mm, d), write_all_as(&po, d));
            assert!(a.contains("G21") && !a.contains("G20") && b.contains("G20") && !b.contains("G21"), "{b}");
            assert!(b.contains(" I") && b.contains("0.125") && !b.contains(" mm"), "{b}");
            let (a, b) = (relu(&a), relu(&b));
            assert_eq!(a.len(), b.len());
            for (x, y) in a.iter().zip(&b) {
                assert!(x.iter().zip(y).all(|(x, y)| (x - y).abs() < 0.002), "{x:?} {y:?}");
            }
        }
        for d in [Dialect::Ncp, Dialect::Charly { z0_martyr: false }] {
            assert_eq!(write_all_as(&mm, d), write_all_as(&po, d));
        }
        assert_eq!((num_in(3.175), num_in(-0.00001), num_in(1.0)), ("0.125".into(), "0".into(), "0.03937".into()));
        // l'écran en pouces ne change pas un fichier en mm
        assert_eq!(unites::avec(true, || write_all(&mm)), write_all(&mm));
    }

    /// NCP des logiciels Isel (t163) : micromètres, µm/s, outil levé avant tout déplacement.
    #[test]
    fn an_isel_ncp_file_is_in_micrometres() {
        let t = write_all_as(&job(), Dialect::Ncp);
        let l: Vec<&str> = t.lines().filter(|l| !l.starts_with(';')).collect();
        assert_eq!(
            l[..11],
            [
                "IMF_PBL makercraft",
                "FASTABS Z10000",
                "SPINDLE CW RPM10000",
                "WAIT 2000",
                "FASTABS X5000 Y5000",
                "FASTABS Z1000",
                "VEL 5000",
                "MOVEABS Z-2000",
                "VEL 13333",
                "MOVEABS X15000",
                "MOVEABS Y9000"
            ],
            "{t}"
        );
        assert_eq!(l.iter().filter(|x| **x == "HALT").count(), 1);
        assert!(t.contains("HALT\r\nFASTABS Z10000\r\n") && t.ends_with("PROGEND\r\n") && t.is_ascii(), "{t}");
        let mut j = job();
        j.trial = crate::job::Trial::Dry(20.0);
        let t = write_all_as(&j, Dialect::Ncp);
        assert!(!t.contains("SPINDLE CW") && !t.contains("Z-"), "{t}");
    }

    /// Jeu des vis (t257) : la plongée se fait toujours en arrivant de l'avant gauche.
    #[test]
    fn plunges_are_approached_from_the_same_side() {
        let mut j = job();
        assert!(!write_all(&j).contains("X4 Y4"));
        j.approach = 1.0;
        let g = write_all(&j);
        assert!(g.contains("X4 Y4\nX5 Y5\nZ1\n"), "{g}");
    }

    /// Zéro Z sous le brut (t036) : tout le fichier remonte de l'épaisseur du brut.
    #[test]
    fn z_zero_under_the_stock_lifts_every_z() {
        let premier = |s: &str| -> f64 {
            s.lines()
                .find_map(|l| l.strip_prefix("G1 Z"))
                .and_then(|r| r.split_whitespace().next())
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| panic!("pas de plongée : {s}"))
        };
        let mut j = job();
        let dessus = write_all(&j);
        j.z0_under = true;
        let dessous = write_all(&j);
        assert!((premier(&dessous) - premier(&dessus) - 9.0).abs() < 1e-9, "{dessous}");
        // la ligne d'en-tête est coupée à la longueur des commentaires
        assert!(dessous.replace(")\n(.. ", " ").contains("Z0 = dessus du MARTYR"), "{dessous}");
    }

    /// Cercle de 8 mm de rayon en 72 segments : deux demi-tours, dont les rayons relus tombent
    /// juste (Grbl refuse un arc dont les deux rayons diffèrent : erreur 33).
    #[test]
    fn circles_are_written_as_arcs() {
        let mut j = job();
        let at = |i: i32| {
            let a = f64::from(i * 5).to_radians();
            Vec3::new(20.0 + 8.0 * a.cos(), 30.0 + 8.0 * a.sin(), -2.0)
        };
        let up = Vec3::new(28.0, 30.0, 1.0);
        let mut steps = vec![Step::Move(Move::Rapid(up)), Step::Move(Move::Feed(at(0), 300.0))];
        steps.extend((1..=72).map(|i| Step::Move(Move::Feed(at(i), 800.0))));
        j.groups[0].ops[0].steps = steps;
        let Some(seg) = write_group(&j, 0) else { panic!("groupe absent") };
        assert!(!seg.contains("G3"));
        j.arcs = true;
        let Some(g) = write_group(&j, 0) else { panic!("groupe absent") };
        assert!(g.contains("G1 Z-2 F300\nG3 X12 Y30 I-8 J0 F800\nX28 Y30 I8 J0\nG0 Z10\n"), "{g}");
    }

    #[test]
    fn group_file_is_minimal_and_ascii() {
        let Some(g) = write_group(&job(), 0) else { panic!("groupe absent") };
        assert!(g.bytes().all(|b| b.is_ascii()), "{g}");
        let lines: Vec<&str> = g.lines().filter(|l| !l.starts_with('(')).collect();
        assert_eq!(
            lines,
            ["G90 G94 G17", "G21", "G0 Z10", "M3 S10000", "G4 P2", "X5 Y5", "Z1", "G1 Z-2 F300", "X15 F800", "Y9", "G0 Z10", "M5", "X0 Y180", "M2"]
        );
    }

    #[test]
    fn long_comments_are_cut_between_words() {
        let mut j = job();
        j.groups[0].tool.name = "Plate 2 dents Ø3,175 (outil 2, découpe OSB et contreplaqué de bouleau)".into();
        let all = write_all(&j);
        assert!(all.lines().all(|l| l.len() <= LARGEUR), "{all}");
        assert!(all.contains("\n(.. "), "{all}");
        // rien ne se perd
        let recolle = all.replace(")\n(.. ", " ");
        assert!(recolle.contains("decoupe OSB et contreplaque de bouleau] - fraise droite D3.175 mm"), "{recolle}");
    }

    #[test]
    fn combined_file_pauses_between_tools() {
        let all = write_all(&job());
        assert_eq!(all.matches("M0\n").count(), 1);
        assert!(all.contains("CHANGEMENT D'OUTIL"));
        // l'outil remonte avant de se déplacer, le Z ayant pu être refait pendant la pause
        assert!(all.contains("\nM0\nG0 Z10\n"), "{all}");
        assert!(all.bytes().all(|b| b.is_ascii()));
    }

    /// Arrêt demandé avant un parcours (t250) : broche coupée, consigne, attente, puis la broche
    /// repart avant de redescendre.
    #[test]
    fn a_stop_waits_with_the_spindle_off() {
        let mut j = job();
        j.groups.truncate(1);
        let mut second = j.groups[0].ops[0].clone();
        second.stop = Some("mesurer la poche".into());
        j.groups[0].ops.push(second);
        let all = write_all(&j);
        assert!(all.contains("M5\nX0 Y180\n(Controle : mesurer la poche)\nM0\nG0 Z10\n"), "{all}");
        let apres = all.split("\nM0\n").nth(1).unwrap_or_default();
        let (m3, z) = (apres.find("M3 S10000"), apres.find("Z-2"));
        assert!(m3.is_some() && m3 < z, "{apres}");
    }

    /// Passage à vide (t073) : aucune broche, aucun Z dans la matière.
    #[test]
    fn a_dry_run_stays_above_the_stock() {
        let mut j = job();
        j.trial = crate::job::Trial::Dry(10.0);
        let all = write_all(&j);
        assert!(!all.contains("M3"), "{all}");
        assert!(all.contains("Z0 = dessus du"), "{all}");
        for l in all.lines().filter(|l| !l.starts_with('(')) {
            for m in l.split_whitespace().filter_map(|m| m.strip_prefix('Z')) {
                assert!(m.parse::<f64>().is_ok_and(|z| z >= 8.0), "{l}");
            }
        }
    }

    #[test]
    fn a_job_can_be_cut_down_to_some_paths() {
        let mut j = job();
        j.groups[1].ops[0].path = 1;
        assert_eq!(j.only(|p| p == 1).groups.len(), 1);
        assert_eq!(j.only(|_| true), j);
    }

    #[test]
    fn collet_reminder_just_before_m0() {
        let mut j = job();
        j.set_holders(|t| if t.number == 2 { (Some(3.175), None) } else { (None, Some(3.175)) });
        let all = write_all(&j);
        assert!(all.bytes().all(|b| b.is_ascii()), "{all}");
        let lines: Vec<&str> = all.lines().collect();
        let Some(i) = lines.iter().position(|l| *l == "M0") else { panic!("M0 absent") };
        assert_eq!(lines[i - 1], "(Changer outil T2 : fraise plate 3.175 - pince ER11 3.175)");
        assert!(all.contains("(Changer outil T102 : fraise plate 3.175 - queue 3.175 mm)"), "{all}");
        let Some(g) = write_group(&job(), 0) else { panic!("groupe absent") };
        assert!(g.contains("- verifier la pince)"), "{g}");
    }

    #[test]
    fn zero_at_the_centre_parks_behind_the_stock() {
        let mut j = job();
        j.stock_corner = (-145.0, -85.0);
        let all = write_all(&j);
        assert!(all.contains("X0 Y0 = CENTRE du brut"), "{all}");
        // 10 mm derrière le bord du fond, pas une demi-profondeur plus loin
        assert!(all.ends_with("X-145 Y95\nM2\n"), "{all}");
        assert!(write_all(&job()).contains("X0 Y0 = coin avant gauche"));
    }

    #[test]
    fn ending_lifts_z_then_parks() {
        let mut j = job();
        j.park = Park::Work { x: 20.0, y: 150.0 };
        let all = write_all(&j);
        let tail: Vec<&str> = all.lines().rev().take(4).collect();
        assert_eq!(tail, ["M2", "X20 Y150", "M5", "G0 Z10"]);
        j.park = Park::for_machine(true, Some((-5.0, -2.0)));
        let all = write_all(&j);
        let tail: Vec<&str> = all.lines().rev().filter(|l| !l.starts_with('(')).take(3).collect();
        assert_eq!(tail, ["M2", "G53 G0 X-5 Y-2", "M5"]);
        assert!(all.bytes().all(|b| b.is_ascii()));
        assert_eq!(Park::for_machine(false, Some((1.0, 1.0))), Park::default());
    }

    const CHARLY: Dialect = Dialect::Charly { z0_martyr: false };

    /// Lignes de code (sans commentaires) d'un fichier écrit en CRLF.
    fn code_lines(s: &str) -> Vec<&str> {
        s.split("\r\n").filter(|l| !l.is_empty() && !l.starts_with('(')).collect()
    }

    #[test]
    fn charly_file_is_crlf_with_tool_changes() {
        let mut j = job();
        j.park = Park::for_machine(true, Some((-5.0, -2.0)));
        let all = write_all_as(&j, CHARLY);
        assert!(all.bytes().all(|b| b.is_ascii()), "{all}");
        // aucune fin de ligne LF seule : GPilote refuse le fichier
        assert_eq!(all.matches('\n').count(), all.matches("\r\n").count(), "{all}");
        assert!(all.ends_with("M2\r\n"));
        let lines = code_lines(&all);
        assert_eq!(lines[0], "G90");
        assert_eq!(lines[1], "T102 M6");
        // premier mouvement en X Y Z
        assert_eq!(lines[2], "G0 X5 Y5 Z10");
        assert!(lines.contains(&"T2 M6"), "{lines:?}");
        for absent in ["M0", "G94", "G53", "G21", "G17"] {
            assert!(!lines.iter().any(|l| l.contains(absent)), "{absent} : {lines:?}");
        }
        // après le changement d'outil, la reprise repart aussi en X Y Z
        let Some(i) = lines.iter().position(|l| *l == "T2 M6") else { panic!("T2 M6 absent") };
        assert_eq!(lines[i + 1], "G0 X5 Y5 Z10", "{lines:?}");
        assert!(all.contains("saisir une epaisseur de brut de 9 mm"), "{all}");
        assert_eq!(CHARLY.extension(), "iso");
        assert_eq!(Dialect::default(), Dialect::Grbl);
    }

    #[test]
    fn charly_group_file_has_its_tool() {
        let Some(g) = write_group_as(&job(), 1, CHARLY) else { panic!("groupe absent") };
        let lines = code_lines(&g);
        assert_eq!(&lines[..3], ["G90", "T2 M6", "G0 X5 Y5 Z10"]);
        // le fichier Grbl ne change pas
        assert_eq!(write_group_as(&job(), 0, Dialect::Grbl), write_group(&job(), 0));
    }

    #[test]
    fn charly_z0_on_the_spoilboard_lifts_every_z() {
        let j = job();
        let all = write_all_as(&j, Dialect::Charly { z0_martyr: true });
        let lines = code_lines(&all);
        // brut de 9 mm : Z10 -> Z19, Z-2 -> Z7
        assert_eq!(lines[2], "G0 X5 Y5 Z19");
        assert!(lines.contains(&"G1 Z7 F300"), "{lines:?}");
        // commentaire d'en-tête coupé en deux lignes : on le recolle
        assert!(all.replace(")\r\n(.. ", " ").contains("Z0 = dessus du MARTYR"), "{all}");
        assert!(all.contains("saisir une epaisseur de brut de 0"));
        assert!(!lines.iter().any(|l| l.contains("Z-")), "{lines:?}");
    }

    #[test]
    fn charly_arcs_stay_under_180_degrees() {
        let mut j = job();
        j.arcs = true;
        let at = |i: i32| {
            let a = f64::from(i * 5).to_radians();
            Vec3::new(20.0 + 8.0 * a.cos(), 30.0 + 8.0 * a.sin(), -2.0)
        };
        let mut steps = vec![Step::Move(Move::Rapid(Vec3::new(28.0, 30.0, 1.0))), Step::Move(Move::Feed(at(0), 300.0))];
        steps.extend((1..=72).map(|i| Step::Move(Move::Feed(at(i), 800.0))));
        j.groups[0].ops[0].steps = steps;
        let Some(g) = write_group_as(&j, 0, CHARLY) else { panic!("groupe absent") };
        let lines = code_lines(&g);
        let arcs: Vec<&&str> = lines.iter().filter(|l| l.contains(" I")).collect();
        // deux demi-tours en Grbl, quatre quarts pour GPilote
        assert_eq!(arcs.len(), 4, "{lines:?}");
        assert!(lines.contains(&"G3 X20 Y38 I-8 J0 F800"), "{lines:?}");
        assert!(lines.contains(&"X12 Y30 I0 J-8"), "{lines:?}");
        assert!((sweep(Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::ZERO, true).to_degrees() - 180.0).abs() < 1e-9);
        assert!((sweep(Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0), Vec2::ZERO, false).to_degrees() - 90.0).abs() < 1e-9);
    }
}
