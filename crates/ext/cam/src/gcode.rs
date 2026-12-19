//! Écriture du G-code pour Grbl 1.1 / grblHAL.
//!
//! **ASCII strict** : Grbl 1.1 traite tout octet 0x80-0xFF comme une commande temps réel, même
//! dans un commentaire (0x94 = avance -1 %, 0xA0 = arrosage…). Les accents des commentaires sont
//! donc translittérés, et les parenthèses internes remplacées (Grbl n'imbrique pas les
//! commentaires). Arcs en `G2` / `G3` (centre I J) si le travail le demande, sinon en segments.

use makercraft_c2d::ToolKind;
use makercraft_geom::{Vec2, Vec3};

use crate::arcs::{self, Piece};
use crate::job::{Job, Park, ToolGroup, tool_label};
use crate::{Move, Step};

/// Texte → ASCII imprimable sûr pour un commentaire Grbl.
pub fn ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let r: &str = match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => "a",
            'À' | 'Â' | 'Ä' | 'Á' | 'Ã' | 'Å' => "A",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'É' | 'È' | 'Ê' | 'Ë' => "E",
            'î' | 'ï' | 'í' | 'ì' => "i",
            'Î' | 'Ï' | 'Í' | 'Ì' => "I",
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => "o",
            'Ô' | 'Ö' | 'Ó' | 'Ò' | 'Õ' => "O",
            'ù' | 'û' | 'ü' | 'ú' => "u",
            'Ù' | 'Û' | 'Ü' | 'Ú' => "U",
            'ç' => "c",
            'Ç' => "C",
            'œ' => "oe",
            'Œ' => "OE",
            'æ' => "ae",
            'ø' | 'Ø' => "D",
            '°' => " deg",
            '«' | '»' | '“' | '”' => "\"",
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

/// Longueur d'une ligne de commentaire, parenthèses comprises.
const LARGEUR: usize = 70;

/// Langue du G-code écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dialect {
    /// Grbl 1.1 / grblHAL : fins de ligne LF, pause `M0` aux changements d'outil.
    #[default]
    Grbl,
}

impl Dialect {
    /// Extension du fichier écrit.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Grbl => "nc",
        }
    }

    /// Nom court pour l'interface.
    pub fn label(self) -> &'static str {
        match self {
            Self::Grbl => "Grbl",
        }
    }
}

struct Writer {
    out: String,
    /// Position connue axe par axe (inconnue au démarrage du fichier).
    axes: [Option<f64>; 3],
    motion: u8,
    feed: Option<f64>,
    /// Décalage ajouté à chaque Z écrit (épaisseur du brut si Z0 sur le martyr).
    dz: f64,
}

impl Writer {
    fn with(_dialect: Dialect, job: &Job) -> Self {
        let dz = if job.z0_under { job.stock_size.2 } else { 0.0 };
        Self { out: String::new(), axes: [None; 3], motion: 255, feed: None, dz }
    }

    /// Z tel qu'écrit dans le fichier.
    fn z(&self, z: f64) -> String {
        num(z + self.dz)
    }

    /// Monte en Z seul (aucun déplacement XY tant que l'outil peut être dans la matière).
    fn rapid_z(&mut self, z: f64) {
        if self.axes[2].is_some_and(|o| num(o) == num(z)) {
            return;
        }
        let g = if self.motion == 0 { "" } else { "G0 " };
        self.line(&format!("{g}Z{}", self.z(z)));
        self.motion = 0;
        self.axes[2] = Some(z);
    }

    fn line(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push('\n');
    }

    /// Commentaire, coupé entre deux mots au-delà de [`LARGEUR`] caractères ; la suite commence
    /// par « .. », que l'atelier Machines recolle.
    fn comment(&mut self, s: &str) {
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
            if self.axes[i].is_none_or(|o| num(o) != num(v)) {
                words.push(format!("{axis}{}", if i == 2 { self.z(v) } else { num(v) }));
            }
            self.axes[i] = Some(v);
        }
        if words.is_empty() {
            return; // rien ne bouge : rien à écrire, le mode modal reste inchangé
        }
        if let Some(f) = f
            && self.feed.is_none_or(|o| (o - f).abs() > 1e-6)
        {
            words.push(format!("F{}", num(f.max(1.0))));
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

    fn arc(&mut self, end: Vec2, center: Vec2, ccw: bool, z: f64, f: f64) {
        let (Some(x), Some(y)) = (self.axes[0], self.axes[1]) else { return };
        // extrémités confondues une fois arrondies : Grbl ferait un tour complet
        if (end - Vec2::new(x, y)).length() < 0.01 {
            self.mv(&Move::Feed(Vec3::new(end.x, end.y, z), f));
            return;
        }
        // I et J partent de la position écrite, arrondie au micron
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        let code = if ccw { 3 } else { 2 };
        let g = if self.motion == code { String::new() } else { format!("G{code} ") };
        let mut s = format!("{g}X{} Y{} I{} J{}", num(end.x), num(end.y), num(center.x - round(x)), num(center.y - round(y)));
        if self.feed.is_none_or(|o| (o - f).abs() > 1e-6) {
            s.push_str(&format!(" F{}", num(f.max(1.0))));
            self.feed = Some(f);
        }
        self.line(&s);
        self.motion = code;
        self.axes = [Some(end.x), Some(end.y), self.axes[2]];
    }
}

fn header(w: &mut Writer, job: &Job, what: &str) {
    let (sx, sy, sz) = job.stock_size;
    w.comment(&format!("MakerCraft - {}", job.title));
    w.comment(what);
    let (x, y) = job.stock_corner;
    let zero = if x.abs() < 1e-9 && y.abs() < 1e-9 {
        "coin avant gauche".to_owned()
    } else if (x + sx / 2.0).abs() < 1e-9 && (y + sy / 2.0).abs() < 1e-9 {
        "CENTRE du brut".to_owned()
    } else {
        format!("a {} {} du coin avant gauche", num(-x), num(-y))
    };
    let z0 = if w.dz > 0.0 { "dessus du MARTYR" } else { "dessus du brut" };
    w.comment(&format!("Brut {} x {} x {} mm - X0 Y0 = {zero}, Z0 = {z0}", num(sx), num(sy), num(sz)));
    if !job.machine.is_empty() {
        w.comment(&format!("Machine du projet : {}", job.machine));
    }
    w.line("G90 G94 G17");
    w.line("G21");
}

fn group_body(w: &mut Writer, job: &Job, g: &ToolGroup) {
    let safe = job.heights.safe_z;
    w.rapid_z(safe);
    let mut rpm = None;
    for op in &g.ops {
        w.comment(&format!("--- {} : {} ---", op.kind, op.name));
        for warn in &op.warnings {
            w.comment(&format!("ATTENTION : {warn}"));
        }
        if rpm != Some(op.rpm) && op.rpm > 0.0 {
            w.line(&format!("M3 S{}", num(op.rpm)));
            if rpm.is_none() {
                w.line("G4 P2");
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
            if job.arcs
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
                w.run(&pts, p.z, *f);
            } else {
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
        ToolKind::Flat => "fraise plate".to_owned(),
        ToolKind::Ball => "fraise boule".to_owned(),
        ToolKind::VBit => format!("fraise en V {} deg", num(t.angle)),
        ToolKind::Other(_) => "outil".to_owned(),
    };
    let holder = match (g.collet_mm, g.shank_mm) {
        (Some(c), _) => format!("pince ER11 {}", num(c)),
        (None, Some(s)) => format!("queue {} mm", num(s)),
        (None, None) => "verifier la pince".to_owned(),
    };
    format!("Changer outil T{} : {kind} {} - {holder}", t.number, num(t.diameter))
}

/// Fin de programme : Z de sécurité d'abord, puis dégagement XY, puis `M2`.
fn ending(w: &mut Writer, job: &Job) {
    let safe = job.heights.safe_z;
    w.rapid_z(safe);
    match job.park {
        Park::Stock { margin } => w.mv(&Move::Rapid(Vec3::new(job.stock_corner.0, job.stock_corner.1 + job.stock_size.1 + margin, safe))),
        Park::Work { x, y } => w.mv(&Move::Rapid(Vec3::new(x, y, safe))),
        Park::Machine { x, y } => {
            w.comment("Degagement en coordonnees machine [prise d'origine faite]");
            w.line(&format!("G53 G0 X{} Y{}", num(x), num(y)));
            w.motion = 0;
            w.axes[0] = None;
            w.axes[1] = None;
        }
    }
    w.line("M2");
}

/// Un fichier pour un groupe d'outil (à lancer après avoir fait le zéro avec CET outil).
pub fn write_group(job: &Job, index: usize) -> Option<String> {
    write_group_as(job, index, Dialect::Grbl)
}

/// [`write_group`] dans la langue choisie.
pub fn write_group_as(job: &Job, index: usize, dialect: Dialect) -> Option<String> {
    let g = job.groups.get(index)?;
    let mut w = Writer::with(dialect, job);
    header(&mut w, job, &format!("Fichier {}/{} - outil {}", index + 1, job.groups.len(), tool_label(&g.tool)));
    w.comment(&tool_reminder(g));
    w.comment("Monter cet outil et faire le zero X Y Z avant de lancer");
    group_body(&mut w, job, g);
    ending(&mut w, job);
    Some(w.out)
}

/// Un seul fichier : pause (M0) à chaque changement d'outil.
pub fn write_all(job: &Job) -> String {
    write_all_as(job, Dialect::Grbl)
}

/// [`write_all`] dans la langue choisie.
pub fn write_all_as(job: &Job, dialect: Dialect) -> String {
    let mut w = Writer::with(dialect, job);
    header(&mut w, job, &format!("{} outil(s), pause M0 a chaque changement", job.groups.len()));
    for (i, g) in job.groups.iter().enumerate() {
        if i > 0 {
            w.rapid_z(job.heights.safe_z);
            w.mv(&Move::Rapid(Vec3::new(0.0, 0.0, job.heights.safe_z)));
            w.comment(&format!("CHANGEMENT D'OUTIL : monter {}, refaire le zero Z, puis reprendre", tool_label(&g.tool)));
            // juste avant M0 : l'atelier Machines affiche ce rappel pendant la pause
            w.comment(&tool_reminder(g));
            w.line("M0");
            // Z a pu être refait sur le brut : remonter avant tout déplacement en XY
            (w.axes[2], w.motion) = (None, 255);
        } else {
            w.comment(&format!("Outil : {}", tool_label(&g.tool)));
            w.comment(&tool_reminder(g));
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
        let op = Operation { name: "Cutout 1".into(), kind: "Découpe".into(), rpm: 10000.0, steps, warnings: vec!["à vérifier".into()] };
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
            z0_under: false,
        }
    }

    /// Zéro Z sous le brut (t036) : tout le fichier remonte de l'épaisseur du brut.
    #[test]
    fn z_zero_under_the_stock_lifts_every_z() {
        let premier = |s: &str| -> f64 {
            s.lines().find_map(|l| l.strip_prefix("G1 Z")).and_then(|r| r.split_whitespace().next()).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("pas de plongée : {s}"))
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
}
