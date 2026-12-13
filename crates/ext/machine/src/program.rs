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
}

impl ProgramText {
    pub fn parse(text: &str) -> Self {
        let mut p = Self::default();
        let mut pending: Vec<String> = Vec::new();
        for raw in text.lines() {
            let comment = comment_of(raw);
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

/// Mots d'une ligne G-code nettoyée : lettre et valeur (`G1 X-2.5` donne G 1, X -2.5).
fn words(clean: &str) -> Vec<(char, f64)> {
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
        let p = ProgramText::parse("G21\n(fin outil 1)\nG0 Z10\n(CHANGEMENT D'OUTIL)\n(Changer outil T2 : fraise plate 3.175 - pince ER11 3.175)\nM0\nG1 X1 F100\nM30\n");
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
