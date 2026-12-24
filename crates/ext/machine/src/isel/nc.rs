//! Lecture d'un fichier G-code (.nc) produit par MakerCraft pour Grbl, et traduction en trames de
//! l'IMC4 : l'IMC4 ne comprend pas le G-code, il ne connaît que des déplacements relatifs en
//! impulsions (`@0A`), des sorties (`@0B`) et des octets d'arrêt.
//!
//! - G0 et G1 deviennent des `@0A` ; G2 et G3 sont découpés en segments (écart à l'arc 0,01 mm) ;
//! - F en mm/min devient une vitesse de trajectoire en impulsions par seconde ;
//! - M3 et M4 allument la broche (`@0B2,1` sur la CPM 2018), M5 l'arrête ;
//! - M0, M1 et M6 marquent une pause (l'opérateur relance), G4 une attente côté PC ;
//! - G53 (coordonnées machine) est permis sur un G0 ou un G1, comme dans Grbl ;
//! - tout ce qui est propre à Grbl (`$`, G10, G28, G38, G92...) est refusé : rien n'est envoyé.
//!
//! Les cibles sont absolues : chaque pas est recalculé depuis la position machine attendue, donc
//! l'arrondi des impulsions par mm (décimales permises) ne s'accumule pas.
//!
//! Un mouvement qui combine XY et Z est coupé en deux (hypothèse prudente tant que l'interpolation
//! 3D de l'IMC4 n'est pas vérifiée) : en descente, XY d'abord puis Z ; en montée, Z d'abord. L'outil
//! ne passe donc jamais plus bas que les deux extrémités.

use makercraft_langue::{t, tf};
use std::fmt;
use std::time::Duration;

use super::axes::IselMachine;
use super::protocol::{Axis, Command};

/// Écart maxi entre un arc et ses segments, en mm.
const ARC_TOLERANCE: f64 = 0.01;
/// Segments au plus par arc complet (garde-fou).
const ARC_MAX_SEGMENTS: usize = 2000;

/// Un pas du programme traduit.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Déplacement relatif ; `duration` estimée à la vitesse demandée, sans rampe.
    Move { pulses: [i32; 3], speed: u32, rapid: bool, line: usize, duration: Duration },
    Spindle { on: bool, line: usize },
    /// Pause demandée par le programme (M0, M1, M6) : `message` reprend le commentaire qui précède.
    Pause { line: usize, message: String },
    /// Attente sur place (G4), gérée par le PC.
    Dwell { duration: Duration, line: usize },
}

impl Step {
    pub fn line(&self) -> usize {
        match self {
            Step::Move { line, .. } | Step::Spindle { line, .. } | Step::Pause { line, .. } | Step::Dwell { line, .. } => *line,
        }
    }

    /// Trame Isel à envoyer, s'il y en a une.
    pub fn command(&self, machine: &IselMachine) -> Option<Command> {
        match self {
            Step::Move { pulses, speed, .. } => Some(Command::MoveRel { pulses: *pulses, speed: *speed }),
            Step::Spindle { on, .. } => {
                let s = machine.spindle;
                Some(Command::WriteOutput { port: s.port, value: if *on { s.on } else { s.off } })
            }
            Step::Pause { .. } | Step::Dwell { .. } => None,
        }
    }
}

/// Où est la machine au départ, et où est l'origine pièce, en impulsions du compteur `@0P`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Position de départ (lue par `@0P`).
    pub start: [i32; 3],
    /// Origine pièce (X0 Y0 Z0 du G-code) dans le même compteur.
    pub origin: [i32; 3],
    /// Zéro machine dans le même compteur, s'il est connu : permet G53 et le contrôle des courses.
    pub machine_zero: Option<[i32; 3]>,
}

impl Placement {
    /// Compteur remis à zéro sur l'origine pièce (`@0n7`), zéro machine inconnu.
    pub fn at_origin(start: [i32; 3]) -> Self {
        Self { start, origin: [0; 3], machine_zero: None }
    }
}

/// Erreur bloquante, avec sa ligne (comptée depuis 1).
#[derive(Clone, Debug, PartialEq)]
pub struct NcError {
    pub line: usize,
    pub text: String,
}

impl fmt::Display for NcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", tf!("ligne {} : {}", self.line, self.text))
    }
}

/// Programme prêt à envoyer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IselProgram {
    pub steps: Vec<Step>,
    /// Remarques non bloquantes (avance plafonnée, arrosage ignoré...).
    pub notes: Vec<String>,
    /// Mouvements XY+Z coupés en deux.
    pub split_moves: usize,
    /// Encombrement en mm dans le repère pièce : min, max.
    pub bounds: Option<([f64; 3], [f64; 3])>,
}

impl IselProgram {
    pub fn moves(&self) -> usize {
        self.steps.iter().filter(|s| matches!(s, Step::Move { .. })).count()
    }

    /// Durée estimée (mouvements à vitesse constante et attentes ; pauses non comptées).
    pub fn duration(&self) -> Duration {
        self.steps
            .iter()
            .map(|s| match s {
                Step::Move { duration, .. } | Step::Dwell { duration, .. } => *duration,
                _ => Duration::ZERO,
            })
            .sum()
    }
}

/// Mouvement modal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Motion {
    Rapid,
    Linear,
    ArcCw,
    ArcCcw,
}

struct Translator<'a> {
    m: &'a IselMachine,
    place: Placement,
    /// position attendue, en impulsions du compteur
    pulses: [i32; 3],
    /// position attendue, en mm pièce
    work: [f64; 3],
    absolute: bool,
    inches: bool,
    motion: Motion,
    feed_mm_min: Option<f64>,
    spindle: bool,
    last_comment: String,
    out: IselProgram,
    errors: Vec<NcError>,
    feed_capped: bool,
    ended: bool,
}

/// Traduit un programme G-code. Au moindre mot non pris en charge, rien n'est traduit : la liste
/// des erreurs dit quoi corriger.
pub fn translate(text: &str, machine: &IselMachine, place: Placement) -> Result<IselProgram, Vec<NcError>> {
    let problems = machine.problems();
    if !problems.is_empty() {
        return Err(problems.into_iter().map(|text| NcError { line: 0, text }).collect());
    }
    let work = Axis::ALL.map(|a| machine.to_mm(a, place.start[a.index()] - place.origin[a.index()]));
    let mut t = Translator {
        m: machine,
        place,
        pulses: place.start,
        work,
        absolute: true,
        inches: false,
        motion: Motion::Rapid,
        feed_mm_min: None,
        spindle: false,
        last_comment: String::new(),
        out: IselProgram::default(),
        errors: Vec::new(),
        feed_capped: false,
        ended: false,
    };
    for (i, raw) in text.lines().enumerate() {
        if t.ended {
            break;
        }
        t.line(i + 1, raw);
    }
    if t.spindle {
        // un programme qui se termine broche en marche : arrêtée par sécurité
        t.out.steps.push(Step::Spindle { on: false, line: text.lines().count() });
        t.out.notes.push(t!("broche encore en marche en fin de programme : arrêt ajouté").to_owned());
    }
    if t.errors.is_empty() { Ok(t.out) } else { Err(t.errors) }
}

/// Mot G-code : lettre et nombre.
struct Word {
    letter: char,
    value: f64,
}

/// Retire les commentaires ; renvoie le code et le dernier commentaire lu.
fn strip_comments(raw: &str) -> (String, Option<String>) {
    let mut code = String::new();
    let mut comment = None;
    let mut depth = 0;
    let mut current = String::new();
    for c in raw.chars() {
        match c {
            ';' if depth == 0 => {
                comment = Some(raw.split_once(';').map(|(_, r)| r.trim().to_owned()).unwrap_or_default());
                break;
            }
            '(' => {
                depth += 1;
                current.clear();
            }
            ')' if depth > 0 => {
                depth -= 1;
                comment = Some(current.trim().to_owned());
            }
            _ if depth > 0 => current.push(c),
            _ => code.push(c),
        }
    }
    (code, comment.filter(|c| !c.is_empty()))
}

fn parse_words(code: &str) -> Result<Vec<Word>, String> {
    let s: String = code.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
    let mut words = Vec::new();
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if !c.is_ascii_alphabetic() {
            return Err(tf!("caractère inattendu « {c} »"));
        }
        let start = i + c.len_utf8();
        let mut end = start;
        while let Some(&(j, d)) = chars.peek() {
            if d.is_ascii_digit() || d == '.' || d == '-' || d == '+' {
                end = j + d.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        let num = s.get(start..end).unwrap_or("");
        let value: f64 = num.parse().map_err(|_| tf!("nombre illisible après {c} : « {num} »"))?;
        if !value.is_finite() {
            return Err(tf!("nombre invalide après {c}"));
        }
        words.push(Word { letter: c, value });
    }
    Ok(words)
}

/// Codes G lus mais sans effet pour l'IMC4.
const G_IGNORED: [f64; 9] = [17.0, 40.0, 49.0, 54.0, 61.0, 64.0, 80.0, 91.1, 94.0];

impl Translator<'_> {
    fn err(&mut self, line: usize, text: impl Into<String>) {
        self.errors.push(NcError { line, text: text.into() });
    }

    fn note_once(&mut self, text: String) {
        if !self.out.notes.contains(&text) {
            self.out.notes.push(text);
        }
    }

    fn line(&mut self, n: usize, raw: &str) {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "%" {
            return;
        }
        if trimmed.starts_with('$') {
            self.err(n, tf!("commande propre à Grbl « {trimmed} », sans équivalent sur l'IMC4"));
            return;
        }
        let (code, comment) = strip_comments(trimmed);
        if let Some(c) = comment {
            self.last_comment = c;
        }
        let words = match parse_words(&code) {
            Ok(w) => w,
            Err(e) => {
                self.err(n, e);
                return;
            }
        };
        if words.is_empty() {
            return;
        }
        let mut target: [Option<f64>; 3] = [None; 3];
        let (mut i, mut j, mut r, mut p) = (None, None, None, None);
        let mut machine_coords = false;
        let mut dwell = false;
        let mut motion_word = false;
        let mut m_codes = Vec::new();
        for w in &words {
            match w.letter {
                'G' => match w.value {
                    0.0 => (self.motion, motion_word) = (Motion::Rapid, true),
                    1.0 => (self.motion, motion_word) = (Motion::Linear, true),
                    2.0 => (self.motion, motion_word) = (Motion::ArcCw, true),
                    3.0 => (self.motion, motion_word) = (Motion::ArcCcw, true),
                    4.0 => dwell = true,
                    20.0 => self.inches = true,
                    21.0 => self.inches = false,
                    53.0 => machine_coords = true,
                    90.0 => self.absolute = true,
                    91.0 => self.absolute = false,
                    v if G_IGNORED.contains(&v) => {}
                    v => {
                        let why = match v {
                            10.0 | 92.0 => t!("décalage d'origine propre à Grbl : faire l'origine pièce sur la machine (@0n)"),
                            28.0 | 30.0 => t!("retour à une position enregistrée dans Grbl"),
                            38.2..=38.5 => t!("palpage, non géré par l'IMC4"),
                            18.0 | 19.0 => t!("arc hors du plan XY"),
                            93.0 | 95.0 => t!("mode d'avance non géré"),
                            _ => t!("code G non pris en charge"),
                        };
                        self.err(n, format!("G{} : {why}", fmt_code(v)));
                    }
                },
                'M' => m_codes.push(w.value),
                'X' => target[0] = Some(w.value),
                'Y' => target[1] = Some(w.value),
                'Z' => target[2] = Some(w.value),
                'I' => i = Some(w.value),
                'J' => j = Some(w.value),
                'R' => r = Some(w.value),
                'P' => p = Some(w.value),
                'F' => {
                    if w.value <= 0.0 {
                        self.err(n, t!("avance F nulle ou négative"));
                    } else {
                        self.feed_mm_min = Some(if self.inches { w.value * 25.4 } else { w.value });
                    }
                }
                'S' | 'N' | 'T' => {}
                'K' => self.err(n, t!("K : arc hors du plan XY")),
                c => self.err(n, tf!("mot {c} non pris en charge")),
            }
        }
        // M avant les mouvements de la ligne, sauf M5 et les fins (après), comme Grbl
        for &m in &m_codes {
            match m {
                3.0 | 4.0 => {
                    self.spindle = true;
                    self.out.steps.push(Step::Spindle { on: true, line: n });
                }
                0.0 | 1.0 | 6.0 => {
                    let message = std::mem::take(&mut self.last_comment);
                    self.out.steps.push(Step::Pause { line: n, message });
                }
                5.0 | 2.0 | 30.0 => {}
                7.0..=9.0 => self.note_once(t!("arrosage (M7, M8, M9) ignoré : pas de sortie arrosage réglée").to_owned()),
                v => self.err(n, tf!("M{} non pris en charge", fmt_code(v))),
            }
        }
        if dwell {
            match p {
                Some(s) if s >= 0.0 => self.out.steps.push(Step::Dwell { duration: Duration::from_secs_f64(s), line: n }),
                _ => self.err(n, t!("G4 sans durée P (secondes)")),
            }
        } else if target.iter().any(Option::is_some) || (motion_word && (i.is_some() || j.is_some())) {
            self.motion_to(n, target, i, j, r, machine_coords);
        } else if machine_coords {
            self.err(n, t!("G53 sans coordonnées"));
        }
        for &m in &m_codes {
            if m == 5.0 {
                self.spindle = false;
                self.out.steps.push(Step::Spindle { on: false, line: n });
            }
            if m == 2.0 || m == 30.0 {
                self.ended = true;
            }
        }
    }

    fn mm(&self, v: f64) -> f64 {
        if self.inches { v * 25.4 } else { v }
    }

    fn motion_to(&mut self, n: usize, target: [Option<f64>; 3], i: Option<f64>, j: Option<f64>, r: Option<f64>, machine_coords: bool) {
        if machine_coords {
            let Some(zero) = self.place.machine_zero else {
                self.err(n, t!("G53 : zéro machine inconnu (donner la position de l'origine pièce en coordonnées machine)"));
                return;
            };
            if !matches!(self.motion, Motion::Rapid | Motion::Linear) {
                self.err(n, t!("G53 ne va qu'avec G0 ou G1"));
                return;
            }
            // cible en mm machine, ramenée au repère pièce
            let mut end = self.work;
            for a in Axis::ALL {
                if let Some(v) = target[a.index()] {
                    let pulses = zero[a.index()] + self.m.to_pulses(a, self.mm(v));
                    end[a.index()] = self.m.to_mm(a, pulses - self.place.origin[a.index()]);
                }
            }
            self.linear(n, end);
            return;
        }
        let mut end = self.work;
        for k in 0..3 {
            if let Some(v) = target[k] {
                end[k] = if self.absolute { self.mm(v) } else { self.work[k] + self.mm(v) };
            }
        }
        match self.motion {
            Motion::Rapid | Motion::Linear => self.linear(n, end),
            Motion::ArcCw | Motion::ArcCcw => self.arc(n, end, i.map(|v| self.mm(v)), j.map(|v| self.mm(v)), r.map(|v| self.mm(v))),
        }
    }

    /// Vitesse en mm/s du mouvement courant, `None` si G1 sans avance connue.
    fn speed_mm_s(&mut self, n: usize) -> Option<f64> {
        if self.motion == Motion::Rapid {
            return Some(self.m.rapid_mm_s);
        }
        let Some(f) = self.feed_mm_min else {
            self.err(n, t!("avance F inconnue avant ce mouvement"));
            return None;
        };
        let v = f / 60.0;
        if v > self.m.max_feed_mm_s + 1e-9 {
            if !self.feed_capped {
                self.feed_capped = true;
                self.out.notes.push(tf!(
                    "avance plafonnée à {} mm/min (réglage de la machine), {} mm/min demandés ligne {n}",
                    fmt_code(self.m.max_feed_mm_s * 60.0),
                    fmt_code(f)
                ));
            }
            return Some(self.m.max_feed_mm_s);
        }
        Some(v)
    }

    fn linear(&mut self, n: usize, end: [f64; 3]) {
        let Some(v) = self.speed_mm_s(n) else { return };
        let start = self.work;
        let xy = (end[0] - start[0]).abs() > 1e-12 || (end[1] - start[1]).abs() > 1e-12;
        let z = (end[2] - start[2]).abs() > 1e-12;
        if xy && z {
            self.out.split_moves += 1;
            let mid = if end[2] < start[2] { [end[0], end[1], start[2]] } else { [start[0], start[1], end[2]] };
            self.segment(n, mid, v);
            self.segment(n, end, v);
        } else {
            self.segment(n, end, v);
        }
    }

    /// Un `@0A` vers `end` (mm pièce), à `v` mm/s sur la trajectoire.
    fn segment(&mut self, n: usize, end: [f64; 3], v: f64) {
        let mut target = [0i32; 3];
        for a in Axis::ALL {
            target[a.index()] = self.place.origin[a.index()] + self.m.to_pulses(a, end[a.index()]);
        }
        if let Some(zero) = self.place.machine_zero {
            let machine_mm = Axis::ALL.map(|a| self.m.to_mm(a, target[a.index()] - zero[a.index()]));
            if let Some((a, at, lo, hi)) = self.m.out_of_travel(machine_mm) {
                self.err(n, tf!("{} {} mm (machine) hors course ({} à {} mm)", a.name(), fmt_code(at), fmt_code(lo), fmt_code(hi)));
                return;
            }
        }
        let pulses = [0, 1, 2].map(|i: usize| target[i] - self.pulses[i]);
        let mm = ((end[0] - self.work[0]).powi(2) + (end[1] - self.work[1]).powi(2) + (end[2] - self.work[2]).powi(2)).sqrt();
        self.work = end;
        self.grow_bounds(end);
        if pulses == [0; 3] {
            return;
        }
        self.pulses = target;
        let speed = self.m.speed_pulses(pulses, mm, v);
        let longest = pulses.iter().map(|p| p.unsigned_abs()).max().unwrap_or(0);
        let norm = pulses.iter().map(|p| f64::from(*p).powi(2)).sum::<f64>().sqrt();
        let duration = Duration::from_secs_f64(norm.max(f64::from(longest)) / f64::from(speed));
        self.out.steps.push(Step::Move { pulses, speed, rapid: self.motion == Motion::Rapid, line: n, duration });
    }

    fn grow_bounds(&mut self, p: [f64; 3]) {
        let b = self.out.bounds.get_or_insert((p, p));
        for ((lo, hi), v) in b.0.iter_mut().zip(b.1.iter_mut()).zip(p) {
            *lo = lo.min(v);
            *hi = hi.max(v);
        }
    }

    fn arc(&mut self, n: usize, end: [f64; 3], i: Option<f64>, j: Option<f64>, r: Option<f64>) {
        let start = self.work;
        let cw = self.motion == Motion::ArcCw;
        let (cx, cy) = match (i, j, r) {
            (None, None, Some(r)) => match center_from_radius(start, end, r, cw) {
                Some(c) => c,
                None => {
                    self.err(n, t!("arc R impossible (extrémités trop éloignées pour ce rayon)"));
                    return;
                }
            },
            (None, None, None) => {
                self.err(n, t!("arc sans centre (I, J) ni rayon (R)"));
                return;
            }
            _ => (start[0] + i.unwrap_or(0.0), start[1] + j.unwrap_or(0.0)),
        };
        let rad = ((start[0] - cx).powi(2) + (start[1] - cy).powi(2)).sqrt();
        let rad_end = ((end[0] - cx).powi(2) + (end[1] - cy).powi(2)).sqrt();
        if rad < 1e-6 || (rad - rad_end).abs() > 0.005 + rad * 1e-4 {
            self.err(n, tf!("arc incohérent (rayon {:.4} au départ, {:.4} à l'arrivée)", rad, rad_end));
            return;
        }
        let a0 = (start[1] - cy).atan2(start[0] - cx);
        let a1 = (end[1] - cy).atan2(end[0] - cx);
        let tau = std::f64::consts::TAU;
        let mut sweep = if cw { a0 - a1 } else { a1 - a0 };
        if sweep <= 1e-9 {
            sweep += tau;
        }
        let step = if rad > ARC_TOLERANCE { 2.0 * (1.0 - ARC_TOLERANCE / rad).acos() } else { tau / 8.0 };
        let count = ((sweep / step).ceil() as usize).clamp(1, ARC_MAX_SEGMENTS);
        for k in 1..=count {
            let t = k as f64 / count as f64;
            let a = if cw { a0 - sweep * t } else { a0 + sweep * t };
            let p = if k == count { end } else { [cx + rad * a.cos(), cy + rad * a.sin(), start[2] + (end[2] - start[2]) * t] };
            // les segments suivent le mouvement linéaire (coupe XY+Z comprise)
            let saved = self.motion;
            self.motion = Motion::Linear;
            self.linear(n, p);
            self.motion = saved;
        }
    }
}

/// Centre d'un arc donné par son rayon (R négatif : plus d'un demi-tour, comme Grbl).
fn center_from_radius(s: [f64; 3], e: [f64; 3], r: f64, cw: bool) -> Option<(f64, f64)> {
    let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
    let d = (dx * dx + dy * dy).sqrt();
    if d < 1e-9 || d > 2.0 * r.abs() + 1e-6 {
        return None;
    }
    let h = (r * r - d * d / 4.0).max(0.0).sqrt();
    let (mx, my) = (s[0] + dx / 2.0, s[1] + dy / 2.0);
    // côté du centre : à droite de la corde pour CW avec R positif
    let mut k = if cw { -h / d } else { h / d };
    if r < 0.0 {
        k = -k;
    }
    Some((mx - k * dy, my + k * dx))
}

fn fmt_code(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpm() -> IselMachine {
        IselMachine::cpm_2018()
    }

    fn ok(text: &str, place: Placement) -> IselProgram {
        match translate(text, &cpm(), place) {
            Ok(p) => p,
            Err(e) => panic!("{e:?}"),
        }
    }

    fn moves(p: &IselProgram) -> Vec<([i32; 3], u32)> {
        p.steps
            .iter()
            .filter_map(|s| match s {
                Step::Move { pulses, speed, .. } => Some((*pulses, *speed)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn programme_de_la_fao() {
        // sortie type de crates/ext/cam (gcode.rs) : en-tête, broche, attente, passes, fin
        let nc = "(MakerCraft)\nG90 G94 G17\nG21\nG0 Z10\nM3 S10000\nG4 P2\nX5 Y5\nZ1\nG1 Z-2 F300\nX15 F800\nY9\nG0 Z10\nM5\nX0 Y0\nM2\nG0 X99\n";
        let p = ok(nc, Placement::at_origin([0; 3]));
        let m = moves(&p);
        // Z en premier, à 15 mm/s (rapides) : 1500 imp/s
        assert_eq!(m.first(), Some(&([0, 0, 1000], 1500)));
        // X5 Y5 : Y inversé sur la CPM
        assert_eq!(m.get(1), Some(&([500, -500, 0], 1500)));
        // G1 Z-2 F300 : 5 mm/s, 500 imp/s
        assert_eq!(m.get(3), Some(&([0, 0, -300], 500)));
        // X15 F800 : 800 mm/min = 13,33 mm/s
        assert_eq!(m.get(4), Some(&([1000, 0, 0], 1333)));
        assert_eq!(m.get(5), Some(&([0, -400, 0], 1333)));
        // rien après M2
        assert_eq!(m.len(), 8);
        assert!(p.steps.contains(&Step::Spindle { on: true, line: 5 }));
        assert!(p.steps.contains(&Step::Dwell { duration: Duration::from_secs(2), line: 6 }));
        assert!(p.steps.contains(&Step::Spindle { on: false, line: 13 }));
        // retour à l'origine : la somme des pas ramène le compteur à X0 Y0, Z10
        let sum = m.iter().fold([0i32; 3], |a, (d, _)| [a[0] + d[0], a[1] + d[1], a[2] + d[2]]);
        assert_eq!(sum, [0, 0, 1000]);
        assert_eq!(p.bounds, Some(([0.0, 0.0, -2.0], [15.0, 9.0, 10.0])));
    }

    #[test]
    fn broche_sur_la_sortie_2() {
        let p = ok("M3 S12000\nM5\n", Placement::at_origin([0; 3]));
        let frames: Vec<String> =
            p.steps.iter().filter_map(|s| s.command(&cpm())).filter_map(|c| c.encode().ok()).map(|f| super::super::protocol::printable(&f)).collect();
        assert_eq!(frames, ["@0B2,1<0D>", "@0B2,0<0D>"]);
    }

    #[test]
    fn pause_et_commentaire() {
        let p = ok("(changer pour la fraise de 3 mm)\nM0\n", Placement::at_origin([0; 3]));
        assert_eq!(p.steps, [Step::Pause { line: 2, message: "changer pour la fraise de 3 mm".to_owned() }]);
    }

    #[test]
    fn depart_ailleurs_que_l_origine() {
        // départ à X10 Y-5 Z20 (compteur), origine pièce au compteur 0 : G0 X0 Y0 revient de -1000, +500
        let start = [1000, 500, 2000];
        let p = ok("G0 X0 Y0\n", Placement::at_origin(start));
        assert_eq!(moves(&p), [([-1000, -500, 0], 1500)]);
    }

    #[test]
    fn incremental_et_pouces() {
        let p = ok("G91\nG0 X1 Y1\nG0 X1\nG20\nG0 X1\n", Placement::at_origin([0; 3]));
        assert_eq!(moves(&p).iter().map(|m| m.0).collect::<Vec<_>>(), [[100, -100, 0], [100, 0, 0], [2540, 0, 0]]);
    }

    #[test]
    fn impulsions_decimales_sans_derive() {
        let mut m = cpm();
        m.axes[0].pulses_per_mm = 99.5;
        let mut nc = String::from("G1 F600\n");
        for k in 1..=2000 {
            nc.push_str(&format!("X{}\n", f64::from(k) * 0.1));
        }
        let p = match translate(&nc, &m, Placement::at_origin([0; 3])) {
            Ok(p) => p,
            Err(e) => panic!("{e:?}"),
        };
        let total: i32 = moves(&p).iter().map(|m| m.0[0]).sum();
        assert_eq!(total, 19_900);
    }

    #[test]
    fn rampe_coupee_prudemment() {
        // descente en rampe : XY d'abord à Z de départ, puis Z ; montée : Z d'abord
        let p = ok("G1 F600\nX10 Z-1\nX0 Z0\n", Placement::at_origin([0; 3]));
        assert_eq!(moves(&p).iter().map(|m| m.0).collect::<Vec<_>>(), [[1000, 0, 0], [0, 0, -100], [0, 0, 100], [-1000, 0, 0]]);
        assert_eq!(p.split_moves, 2);
    }

    #[test]
    fn arc_decoupe() {
        // demi-cercle de rayon 10 en sens anti-horaire, centre (10,0) : de (0,0) à (20,0)
        let p = ok("G1 F600\nG3 X20 Y0 I10 J0\n", Placement::at_origin([0; 3]));
        let m = moves(&p);
        assert!(m.len() > 20, "{} segments", m.len());
        let sum = m.iter().fold([0i32; 3], |a, (d, _)| [a[0] + d[0], a[1] + d[1], a[2] + d[2]]);
        assert_eq!(sum, [2000, 0, 0]);
        // sens anti-horaire depuis (0,0) autour de (10,0) : passe par Y négatif (Y machine positif, inversé)
        let mut y = 0;
        let mut lowest = 0;
        for (d, _) in &m {
            y += d[1];
            lowest = lowest.max(y);
        }
        assert_eq!(lowest, 1000);
        // forme R : même arrivée
        let p = ok("G1 F600\nG2 X20 Y0 R10\n", Placement::at_origin([0; 3]));
        let sum = moves(&p).iter().fold([0i32; 3], |a, (d, _)| [a[0] + d[0], a[1] + d[1], a[2] + d[2]]);
        assert_eq!(sum, [2000, 0, 0]);
    }

    #[test]
    fn commandes_grbl_refusees() {
        let e = match translate("$H\nG10 L20 P1 X0\nG28\nG38.2 Z-5\nG1 X5\n", &cpm(), Placement::at_origin([0; 3])) {
            Ok(_) => panic!("devait être refusé"),
            Err(e) => e,
        };
        let mut lines: Vec<usize> = e.iter().map(|e| e.line).collect();
        lines.dedup();
        assert_eq!(lines, [1, 2, 3, 4, 5]);
        assert!(e[0].text.contains("Grbl"));
        assert!(e.last().is_some_and(|e| e.text.contains("avance")));
    }

    #[test]
    fn g53_et_courses() {
        // origine pièce à X50 Y-50 Z-30 machine (compteur remis à zéro sur l'origine pièce)
        let zero = [-5000, -5000, 3000];
        let place = Placement { start: [0; 3], origin: [0; 3], machine_zero: Some(zero) };
        // parcage G53 en X0 Y0 machine (coin de l'origine machine)
        let p = ok("G0 Z5\nG53 G0 X0 Y0\n", place);
        assert_eq!(moves(&p).last().map(|m| m.0), Some([-5000, -5000, 0]));
        // X200 pièce = X250 machine : hors course
        let e = translate("G0 X200\n", &cpm(), place).err().unwrap_or_default();
        assert!(e.first().is_some_and(|e| e.text.contains("hors course")), "{e:?}");
        // sans zéro machine connu, G53 est refusé
        assert!(translate("G53 G0 X0\n", &cpm(), Placement::at_origin([0; 3])).is_err());
    }

    #[test]
    fn avance_plafonnee() {
        let p = ok("G1 X10 F3000\n", Placement::at_origin([0; 3]));
        assert_eq!(moves(&p), [([1000, 0, 0], 2000)]);
        assert!(p.notes.iter().any(|n| n.contains("plafonnée")));
    }

    #[test]
    fn broche_arretee_en_fin() {
        let p = ok("M3\nG0 X1\n", Placement::at_origin([0; 3]));
        assert!(matches!(p.steps.last(), Some(Step::Spindle { on: false, .. })));
    }
}
