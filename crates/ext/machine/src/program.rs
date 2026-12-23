//! Lecture d'un programme G-code avant l'envoi : lignes à envoyer et notes de pause.
//!
//! Les commentaires ne sont pas envoyés à Grbl. Celui qui précède une pause programmée (`M0`,
//! `M1`) est gardé à part pour être affiché quand la machine s'arrête (rappel de pince, outil à
//! monter...).

use crate::protocol::prepare_line;

/// Programme prêt à envoyer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgramText {
    /// Lignes envoyées au contrôleur, telles qu'écrites dans le fichier.
    pub lines: Vec<String>,
    /// (index dans `lines` d'un `M0`/`M1`, commentaire qui le précède).
    pub notes: Vec<(usize, String)>,
    /// Matière du brut notée en tête (`Matiere : mdf`), vide si le fichier ne la dit pas.
    pub material: String,
}

impl ProgramText {
    pub fn parse(text: &str) -> Self {
        let mut p = Self::default();
        let mut pending: Vec<String> = Vec::new();
        for raw in text.lines() {
            let comment = comment_of(raw);
            if p.material.is_empty()
                && let Some(m) = comment.as_deref().and_then(|c| c.strip_prefix("Matiere : "))
            {
                m.trim().clone_into(&mut p.material);
            }
            match prepare_line(raw) {
                Some(clean) if !clean.trim().is_empty() => {
                    if let Some(c) = comment {
                        pending.push(c);
                    }
                    if is_pause(&clean) && !pending.is_empty() {
                        p.notes.push((p.lines.len(), pending.join(" - ")));
                    }
                    pending.clear();
                    p.lines.push(raw.to_owned());
                }
                _ => {
                    match (comment, pending.last_mut()) {
                        // suite d'un commentaire coupé par l'atelier CNC
                        (Some(c), Some(d)) if c.starts_with(".. ") => d.push_str(&c[2..]),
                        (Some(c), _) => pending.push(c),
                        (None, _) => {}
                    }
                }
            }
        }
        p
    }

    /// Note de la dernière pause déjà envoyée (`sent` lignes parties vers la machine).
    pub fn note_before(&self, sent: usize) -> Option<&str> {
        self.notes.iter().rev().find(|(i, _)| *i < sent).map(|(_, s)| s.as_str())
    }

    /// Part de chaque outil dans la coupe des `upto` premières lignes : nombre de mouvements
    /// d'usinage (`G1`, `G2`, `G3` avec un axe) faits avec chaque `T` actif, ramené à 1.
    /// L'outil 0 regroupe les mouvements faits avant tout `T`. Sert à répartir le temps d'un
    /// programme entre ses outils pour le journal de coupe.
    pub fn tool_shares(&self, upto: usize) -> Vec<(u32, f64)> {
        let mut tool = 0u32;
        let mut modal = 0u32;
        let mut counts: Vec<(u32, u32)> = Vec::new();
        for raw in self.lines.iter().take(upto) {
            let Some(clean) = prepare_line(raw) else { continue };
            let mut axis = false;
            for (letter, value) in words(&clean) {
                match letter {
                    'T' if value >= 0.0 && value.fract() == 0.0 => tool = value as u32,
                    'G' if value.fract() == 0.0 && value <= 3.0 => modal = value as u32,
                    'X' | 'Y' | 'Z' | 'I' | 'J' => axis = true,
                    _ => {}
                }
            }
            if axis && modal >= 1 {
                match counts.iter_mut().find(|(t, _)| *t == tool) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((tool, 1)),
                }
            }
        }
        let total: u32 = counts.iter().map(|(_, n)| n).sum();
        if total == 0 {
            return Vec::new();
        }
        counts.into_iter().map(|(t, n)| (t, f64::from(n) / f64::from(total))).collect()
    }
}

/// Où reprendre un programme arrêté (t074).
#[derive(Debug, Clone, PartialEq)]
pub struct Resume {
    pub text: ProgramText,
    /// Outil qui doit être monté (0 : le programme ne le dit pas).
    pub tool: u32,
    pub position: [f64; 3],
    pub spindle: f64,
}

impl ProgramText {
    /// Début du trajet en cours à la ligne `line` : le dernier `G0` écrit à cette ligne ou avant.
    /// On y revient sans marquer la pièce.
    pub fn restart_line(&self, line: usize) -> usize {
        (0..self.lines.len().min(line + 1))
            .rev()
            .find(|i| prepare_line(&self.lines[*i]).is_some_and(|l| words(&l).contains(&('G', 0.0))))
            .unwrap_or(0)
    }

    /// Le programme à partir de la ligne `line`, précédé de ce qu'il faut pour y arriver : unités,
    /// remontée au plus haut Z du début, broche en marche, position, puis descente à l'avance.
    pub fn resume(&self, line: usize) -> Result<Resume, String> {
        if line >= self.lines.len() {
            return Err("cette ligne n'existe pas".to_owned());
        }
        let (mut motion, mut unit, mut plane, mut wcs) = (0.0, 21.0, 17.0, None);
        let (mut feed, mut speed, mut spin, mut tool) = (None, 0.0, 5.0, None);
        let mut pos = [None::<f64>; 3];
        let mut top = f64::NEG_INFINITY;
        for clean in self.lines.iter().take(line).filter_map(|l| prepare_line(l)) {
            let w = words(&clean);
            let machine = w.contains(&('G', 53.0));
            for (letter, v) in w {
                match letter {
                    'G' if v <= 3.0 && v.fract() == 0.0 => motion = v,
                    'G' if v == 20.0 || v == 21.0 => unit = v,
                    'G' if (17.0..=19.0).contains(&v) => plane = v,
                    'G' if (54.0..=59.0).contains(&v) => wcs = Some(v),
                    'G' if v == 91.0 => return Err("programme en coordonnées relatives (G91) : reprise impossible".to_owned()),
                    'G' if v == 92.0 || v == 10.0 => return Err("le programme déplace son zéro : reprise impossible".to_owned()),
                    'M' if (3.0..=5.0).contains(&v) => spin = v,
                    'S' => speed = v,
                    'F' => feed = Some(v),
                    'T' => tool = Some(v),
                    'X' if !machine => pos[0] = Some(v),
                    'Y' if !machine => pos[1] = Some(v),
                    'Z' if !machine => {
                        pos[2] = Some(v);
                        top = top.max(v);
                    }
                    _ => {}
                }
            }
        }
        let [Some(x), Some(y), Some(z)] = pos else {
            return Err("position inconnue à cette ligne : démarrer au début".to_owned());
        };
        let n = |v: f64| format!("{}", (v * 10_000.0).round() / 10_000.0);
        let mut out = vec![format!("G{unit} G90 G{plane} G94")];
        out.extend(wcs.map(|w| format!("G{w}")));
        out.extend(tool.map(|t| format!("T{t}")));
        out.push(format!("G0 Z{}", n(top)));
        if spin < 5.0 && speed > 0.0 {
            out.push(format!("M{spin} S{}", n(speed)));
            out.push("G4 P3".to_owned());
        }
        out.push(format!("G0 X{} Y{}", n(x), n(y)));
        if z < top {
            // descente au tiers de l'avance : la matière peut être restée
            out.push(format!("G1 Z{} F{}", n(z), n((feed.unwrap_or(150.0) / 3.0).max(10.0))));
        }
        if let Some(f) = feed {
            out.push(format!("F{}", n(f)));
        }
        let ajout = out.len();
        for (k, l) in self.lines.iter().enumerate().skip(line) {
            // la première ligne qui bouge doit dire comment : la descente a changé le mode
            let mut l = l.clone();
            if k == line
                && let Some(c) = prepare_line(&l)
            {
                let w = words(&c);
                let bouge = w.iter().any(|(a, _)| matches!(a, 'X' | 'Y' | 'Z'));
                let mode = w.iter().any(|(a, v)| *a == 'G' && *v <= 3.0 && v.fract() == 0.0);
                if !mode {
                    l = if bouge { format!("G{motion} {c}") } else { c };
                }
                if !mode && !bouge && motion < 2.0 {
                    out.push(format!("G{motion}"));
                }
            }
            out.push(l);
        }
        let decale = out.len() - (self.lines.len() - line);
        debug_assert!(decale >= ajout);
        let notes = self.notes.iter().filter(|(i, _)| *i >= line).map(|(i, s)| (i - line + decale, s.clone())).collect();
        Ok(Resume {
            text: Self { lines: out, notes, material: self.material.clone() },
            tool: tool.unwrap_or(0.0) as u32,
            position: [x, y, z],
            spindle: if spin < 5.0 { speed } else { 0.0 },
        })
    }

    /// Rotation de broche (`S`) de chaque outil, la dernière demandée avec lui ; un outil sans `S`
    /// n'y figure pas.
    pub fn tool_speeds(&self) -> Vec<(u32, f64)> {
        let mut tool = 0u32;
        let mut out: Vec<(u32, f64)> = Vec::new();
        for clean in self.lines.iter().filter_map(|l| prepare_line(l)) {
            let mut speed = None;
            for (letter, value) in words(&clean) {
                match letter {
                    'T' if value >= 0.0 && value.fract() == 0.0 => tool = value as u32,
                    'S' if value > 0.0 => speed = Some(value),
                    _ => {}
                }
            }
            if let Some(s) = speed {
                out.retain(|(t, _)| *t != tool);
                out.push((tool, s));
            }
        }
        out
    }
}

/// Mots d'une ligne G-code nettoyée : lettre et valeur (`G1 X-2.5` donne G 1, X -2.5).
pub(crate) fn words(clean: &str) -> Vec<(char, f64)> {
    let up = clean.to_ascii_uppercase();
    let mut out = Vec::new();
    let mut chars = up.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_alphabetic() {
            continue;
        }
        let mut num = String::new();
        while let Some(&d) = chars.peek() {
            if d.is_ascii_digit() || d == '.' || d == '-' || d == '+' || d == ' ' {
                if d != ' ' {
                    num.push(d);
                }
                chars.next();
            } else {
                break;
            }
        }
        if let Ok(v) = num.parse::<f64>() {
            out.push((c, v));
        }
    }
    out
}

/// Texte des commentaires d'une ligne (`( ... )` et `; ...`), sans les délimiteurs.
fn comment_of(raw: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(a) = rest.find('(') {
        let after = &rest[a + 1..];
        let Some(b) = after.find(')') else { break };
        out.push(after[..b].trim().to_owned());
        rest = &after[b + 1..];
    }
    if let Some(s) = rest.find(';') {
        out.push(rest[s + 1..].trim().to_owned());
    }
    out.retain(|s| !s.is_empty());
    if out.is_empty() { None } else { Some(out.join(" ")) }
}

/// `true` si la ligne contient une pause programmée `M0` ou `M1`.
fn is_pause(clean: &str) -> bool {
    let up = clean.to_ascii_uppercase();
    let b = up.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'M' {
            let mut j = i + 1;
            while j < b.len() && b[j] == b' ' {
                j += 1;
            }
            let start = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let frac = j < b.len() && b[j] == b'.';
            if j > start && !frac && up[start..j].parse::<u32>().is_ok_and(|n| n <= 1) {
                return true;
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_of_tool_change() {
        let p = ProgramText::parse(
            "G21\n(fin outil 1)\nG0 Z10\n(CHANGEMENT D'OUTIL)\n(Changer outil T2 : fraise plate 3.175 - pince ER11 3.175)\nM0\nG1 X1 F100\nM30\n",
        );
        assert_eq!(p.lines.len(), 5);
        assert_eq!(p.notes.len(), 1);
        assert_eq!(p.notes[0].0, 2);
        assert_eq!(p.note_before(2), None);
        let n = p.note_before(3).unwrap_or_default();
        assert!(n.contains("pince ER11 3.175") && n.contains("CHANGEMENT"), "{n}");
        let p = ProgramText::parse("(monter T2 Plate)\n(.. 2 dents)\n(pince 3.175)\nM0\n");
        assert_eq!(p.notes, vec![(0, "monter T2 Plate 2 dents - pince 3.175".to_owned())]);
    }

    #[test]
    fn tool_shares_follow_the_active_tool() {
        let p = ProgramText::parse("G21 G90\nT1 M6\nG0 X0 Y0\nG1 Z-1 F100\nX10\nX20\nM0\nT2 M6\nG0 Z5\nG1 Z-1\nG2 X5 Y5 I2 J0\nM30\n");
        let s = p.tool_shares(p.lines.len());
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].0, 1);
        assert!((s[0].1 - 0.6).abs() < 1e-9, "{s:?}");
        assert_eq!(s[1].0, 2);
        // arrêt après les trois premiers mouvements d'usinage : tout pour T1
        assert_eq!(p.tool_shares(6), vec![(1, 1.0)]);
        // sans T : tout pour l'outil 0, et rien si aucun mouvement d'usinage
        assert_eq!(ProgramText::parse("G1 X1 F50\nY2\n").tool_shares(9), vec![(0, 1.0)]);
        assert!(ProgramText::parse("G0 X1\nM3 S1000\n").tool_shares(9).is_empty());
    }

    #[test]
    fn speeds_and_material_are_read() {
        let p = ProgramText::parse("(Matiere : bois_dur)\nT1 M6\nM3 S10000\nG1 X1 F100\nM5\nT2 M6 S8000\nM3\n");
        assert_eq!(p.material, "bois_dur");
        assert_eq!(p.tool_speeds(), vec![(1, 10_000.0), (2, 8000.0)]);
    }

    #[test]
    fn a_stopped_program_resumes_from_above() {
        let p = ProgramText::parse(
            "G21 G90\nT1\nG0 Z15\nM3 S9000\nG0 X0 Y0\nG1 Z-1 F150\nX10 F600\nX20\nG0 Z5\nX30\nG1 Z-1 F150\n(monter T2)\nM0\nM30\n",
        );
        assert_eq!(p.restart_line(7), 4);
        let r = p.resume(7).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.position, [10.0, 0.0, -1.0]);
        assert_eq!((r.tool, r.spindle), (1, 9000.0));
        assert_eq!(&r.text.lines[..9], ["G21 G90 G17 G94", "T1", "G0 Z15", "M3 S9000", "G4 P3", "G0 X10 Y0", "G1 Z-1 F200", "F600", "G1 X20"]);
        // la note du M0 suit sa ligne
        let (i, note) = &r.text.notes[0];
        assert_eq!((r.text.lines[*i].as_str(), note.as_str()), ("M0", "monter T2"));
        assert!(p.resume(2).is_err() && p.resume(99).is_err());
        assert!(ProgramText::parse("G91\nG0 X1 Y1 Z1\nX2\n").resume(2).is_err());
    }

    #[test]
    fn pause_detection() {
        assert!(is_pause("M0"));
        assert!(is_pause("M00"));
        assert!(is_pause("G0 Z5 M1"));
        assert!(!is_pause("M3 S1000"));
        assert!(!is_pause("M30"));
        assert!(!is_pause("M5"));
        assert!(!is_pause("M10"));
        let p = ProgramText::parse("M0 (pause seule)\n");
        assert_eq!(p.notes, vec![(0, "pause seule".to_owned())]);
    }
}
