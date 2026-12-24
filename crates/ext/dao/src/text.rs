//! Textes à usiner : polices à trait unique (un seul passage de fraise ou de laser) et polices
//! TrueType du poste (contours fermés), écrits droit, sur un cercle ou le long d'un tracé.
//!
//! Le résultat est un ensemble de tracés ordinaires, posés sur un contour du dessin : ils se
//! gravent, se vident en poche ou se détourent comme le reste. Les polices à trait unique sont
//! lues telles quelles dans leurs fichiers SVG (`fonts/`, licences dans `fonts/LICENCES.txt`).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use makercraft_langue::{n, t, tf};
use cadcraft_fonts::{TextFont, shape_line, ttf};
use geo::{Area, BooleanOps, LineString, MultiPolygon, Polygon, Simplify};
use makercraft_geom::Vec2;

/// Écart toléré entre la courbe et ses segments (mm).
const FLAT: f64 = 0.005;
/// Segments par courbe de Bézier à la lecture d'une police SVG, réduits ensuite à `FLAT` près.
const BEZIER: u32 = 24;
/// Caractères au plus.
pub const MAX_CHARS: usize = 400;

/// Polices à trait unique fournies : nom affiché et fichier.
const STROKE: [(&str, &str); 12] = [
    (n!("Relief (bâton)"), include_str!("../fonts/ReliefSingleLine-Regular.svg")),
    ("Hershey Sans", include_str!("../fonts/HersheySans1.svg")),
    ("Hershey Script", include_str!("../fonts/HersheyScript1smooth.svg")),
    (n!("EMS Allure (anglaise)"), include_str!("../fonts/EMS_Allure_Smooth.svg")),
    ("EMS Readability", include_str!("../fonts/EMSReadability.svg")),
    (n!("EMS Casual Hand (manuscrite)"), include_str!("../fonts/EMSCasualHand.svg")),
    ("EMS Tech", include_str!("../fonts/EMSTech.svg")),
    (n!("EMS Osmotron (carrée)"), include_str!("../fonts/EMSOsmotron.svg")),
    (n!("EMS Delight (fantaisie)"), include_str!("../fonts/EMSDelight.svg")),
    (n!("EMS Pancakes (ronde)"), include_str!("../fonts/EMSPancakes.svg")),
    (n!("Hershey Serif (deux traits)"), include_str!("../fonts/HersheySerifMed.svg")),
    (n!("Hershey Gothique"), include_str!("../fonts/HersheyGothEnglish.svg")),
];

/// Polices pochoir fournies : l'intérieur des lettres reste attaché, rien ne tombe à la découpe.
const STENCIL: [(&str, &[u8]); 4] = [
    ("Allerta Stencil", include_bytes!("../fonts/AllertaStencil-Regular.ttf")),
    ("Saira Stencil One", include_bytes!("../fonts/SairaStencilOne-Regular.ttf")),
    ("Black Ops One", include_bytes!("../fonts/BlackOpsOne-Regular.ttf")),
    ("Stardos Stencil", include_bytes!("../fonts/StardosStencil-Regular.ttf")),
];

/// Noms des polices pochoir.
pub fn stencil_fonts() -> impl Iterator<Item = &'static str> {
    STENCIL.iter().map(|f| f.0)
}

/// Noms des polices à trait unique.
pub fn stroke_fonts() -> impl Iterator<Item = &'static str> {
    STROKE.iter().map(|f| f.0)
}

/// Polices du poste, par nom de fichier (`arial.ttf`).
pub fn system_fonts() -> Vec<String> {
    let mut v: Vec<String> = ttf::installed().into_iter().map(|f| f.name).filter(|n| n.contains('.')).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v.dedup();
    v
}

#[derive(Debug, Clone, PartialEq)]
pub enum Font {
    /// Rang dans `stroke_fonts`.
    Stroke(usize),
    /// Rang dans `stencil_fonts`.
    Stencil(usize),
    /// Police du poste, par nom de fichier.
    System(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// Sur quoi le texte est posé.
#[derive(Debug, Clone, PartialEq)]
pub enum Support {
    /// Ligne droite, tournée de cet angle (degrés).
    Line(f64),
    /// Cercle de ce rayon, autour du point de placement : texte en haut, ou en bas et lisible de
    /// face.
    Circle { radius: f64, bottom: bool },
    /// Tracé du dessin ; `flip` écrit de l'autre côté, dans l'autre sens.
    Path { points: Vec<Vec2>, closed: bool, flip: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextSpec {
    pub text: String,
    pub font: Font,
    /// Hauteur des capitales (mm).
    pub height: f64,
    /// Espace ajouté entre deux lettres (mm, négatif pour les serrer).
    pub spacing: f64,
    pub align: Align,
    pub support: Support,
    /// Milieu du texte, ou centre du cercle.
    pub center: Vec2,
    /// Décalage du texte par rapport au tracé ou au cercle (mm).
    pub lift: f64,
}

/// Un tracé du texte.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub points: Vec<Vec2>,
    pub closed: bool,
}

/// Une lettre posée : ses tracés, et le milieu de sa largeur sur la ligne de base.
struct Glyph {
    mid: f64,
    strokes: Vec<Vec<Vec2>>,
    closed: bool,
}

struct Line {
    glyphs: Vec<Glyph>,
    width: f64,
}

/// Le texte en tracés usinables, et les caractères que la police n'a pas.
pub fn trace(s: &TextSpec) -> Result<(Vec<Stroke>, String), String> {
    if s.text.trim().is_empty() {
        return Err(t!("texte vide").into());
    }
    if s.text.chars().count() > MAX_CHARS {
        return Err(tf!("{MAX_CHARS} caractères au plus"));
    }
    if !(s.height >= 0.5 && s.height <= 2000.0 && s.spacing.is_finite() && s.lift.is_finite() && s.center.is_finite()) {
        return Err(t!("hauteur entre 0,5 et 2000 mm attendue").into());
    }
    let lines: Vec<&str> = s.text.lines().map(str::trim_end).collect();
    if lines.len() > 1 && !matches!(s.support, Support::Line(_)) {
        return Err(t!("une seule ligne de texte sur une courbe").into());
    }
    let mut missing = String::new();
    let laid: Vec<Line> = match &s.font {
        Font::Stroke(i) => {
            let f = stroke_font(*i).ok_or(t!("police inconnue"))?;
            lines.iter().map(|l| f.lay(l, s.height, s.spacing, &mut missing)).collect()
        }
        Font::Stencil(_) | Font::System(_) => {
            let face = match &s.font {
                Font::System(n) => ttf::find(n).ok_or_else(|| tf!("police « {n} » introuvable"))?,
                Font::Stencil(i) => STENCIL.get(*i).and_then(|f| ttf::Face::new(Arc::new(f.1.to_vec()), 0)).ok_or(t!("police inconnue"))?,
                Font::Stroke(_) => return Err(t!("police inconnue").into()),
            };
            for c in s.text.chars().filter(|c| !c.is_whitespace() && !face.has_glyph(*c)) {
                if !missing.contains(c) {
                    missing.push(c);
                }
            }
            let font = TextFont::Outline(face);
            lines.iter().map(|l| system_line(&font, l, s.height, s.spacing)).collect()
        }
    };
    let track = Track::new(s)?;
    let widest = laid.iter().map(|l| l.width).fold(0.0, f64::max);
    if let Some(len) = track.length()
        && widest > len + 1e-6
    {
        return Err(tf!("le texte ({widest:.1} mm) est plus long que son tracé ({len:.1} mm)"));
    }
    let pitch = s.height * 1.7;
    // milieu du bloc : entre le haut de la première ligne et la dernière ligne de base
    let first = (pitch * (laid.len().saturating_sub(1)) as f64 - s.height) / 2.0;
    let mut open = Vec::new();
    let mut shapes: Vec<MultiPolygon<f64>> = Vec::new();
    for (i, l) in laid.iter().enumerate() {
        let x0 = match s.align {
            Align::Left => -widest / 2.0,
            Align::Center => -l.width / 2.0,
            Align::Right => widest / 2.0 - l.width,
        };
        let y0 = first - pitch * i as f64;
        for g in &l.glyphs {
            let placed: Vec<Vec<Vec2>> = g.strokes.iter().map(|v| v.iter().map(|p| track.place(x0 + g.mid, p.x - g.mid, p.y, y0, widest)).collect()).collect();
            if g.closed {
                shapes.push(filled(&placed));
            } else {
                open.extend(placed);
            }
        }
    }
    let mut out: Vec<Stroke> = open
        .iter()
        .map(|v| line(v).simplify(FLAT))
        .filter(|l| l.0.len() > 1)
        .map(|l| {
            let mut points = ring(&l);
            let closed = points.len() > 3 && points.first().zip(points.last()).is_some_and(|(a, b)| (*a - *b).length() < 1e-6);
            if closed {
                points.pop();
            }
            Stroke { points, closed }
        })
        .collect();
    // les lettres qui se touchent (écritures liées) ne font qu'une forme
    let all = shapes.into_iter().fold(MultiPolygon::new(Vec::new()), |a, b| a.union(&b));
    for p in all.simplify(FLAT) {
        for r in std::iter::once(p.exterior()).chain(p.interiors()) {
            let mut points = ring(r);
            points.pop();
            if points.len() > 2 && Polygon::new(r.clone(), Vec::new()).unsigned_area() > 1e-3 {
                out.push(Stroke { points, closed: true });
            }
        }
    }
    if out.is_empty() {
        return Err(t!("rien à tracer : la police n'a pas ces caractères").into());
    }
    Ok((out, missing))
}

fn line(v: &[Vec2]) -> LineString<f64> {
    v.iter().map(|p| (p.x, p.y)).collect()
}

fn ring(l: &LineString<f64>) -> Vec<Vec2> {
    l.0.iter().map(|c| Vec2::new(c.x, c.y)).collect()
}

/// Surface d'une lettre : les contours tournent dans un sens pour la matière, dans l'autre pour
/// les trous (règle des polices TrueType, qui admet des contours qui se chevauchent).
fn filled(contours: &[Vec<Vec2>]) -> MultiPolygon<f64> {
    let mut v: Vec<Polygon<f64>> = contours.iter().filter(|c| c.len() > 2).map(|c| Polygon::new(line(c), Vec::new())).collect();
    v.sort_by(|a, b| b.unsigned_area().total_cmp(&a.unsigned_area()));
    let Some(sign) = v.first().map(|p| p.signed_area().signum()) else { return MultiPolygon::new(Vec::new()) };
    v.into_iter().fold(MultiPolygon::new(Vec::new()), |acc, p| {
        let solid = p.signed_area().signum() == sign;
        if solid { acc.union(&p) } else { acc.difference(&p) }
    })
}

/// Ligne sur laquelle le texte avance.
enum Track {
    Line { center: Vec2, u: Vec2 },
    Circle { center: Vec2, radius: f64, bottom: bool },
    Path { points: Vec<Vec2>, len: f64, align: Align, closed: bool, lift: f64 },
}

impl Track {
    fn new(s: &TextSpec) -> Result<Self, String> {
        Ok(match &s.support {
            Support::Line(deg) => {
                let (y, x) = deg.to_radians().sin_cos();
                Self::Line { center: s.center, u: Vec2::new(x, y) }
            }
            Support::Circle { radius, bottom } => {
                // en bas, le haut des lettres regarde le centre : la ligne de base recule
                let r = if *bottom { radius + s.lift + s.height } else { radius + s.lift };
                if !(r > s.height * 0.5 && r.is_finite()) {
                    return Err(t!("rayon trop petit pour cette hauteur de texte").into());
                }
                Self::Circle { center: s.center, radius: r, bottom: *bottom }
            }
            Support::Path { points, closed, flip } => {
                let mut v = points.clone();
                v.dedup_by(|a, b| (*a - *b).length() < 1e-9);
                if *closed && let Some(p) = v.first().copied() {
                    v.push(p);
                }
                if *flip {
                    v.reverse();
                }
                let len: f64 = v.windows(2).map(|w| (w[1] - w[0]).length()).sum();
                if v.len() < 2 || len < 1e-6 {
                    return Err(t!("choisir un tracé à suivre").into());
                }
                Self::Path { points: v, len, align: s.align, closed: *closed, lift: s.lift }
            }
        })
    }

    /// Longueur offerte au texte (aucune limite sur une ligne droite).
    fn length(&self) -> Option<f64> {
        match self {
            Self::Line { .. } => None,
            Self::Circle { radius, .. } => Some(std::f64::consts::TAU * radius),
            Self::Path { len, .. } => Some(*len),
        }
    }

    /// Place un point d'une lettre : `mid` est le milieu de la lettre (0 : milieu du texte), `dx`
    /// et `y` le point dans la lettre, qui reste droite sur la tangente.
    fn place(&self, mid: f64, dx: f64, y: f64, y0: f64, width: f64) -> Vec2 {
        let on = |o: Vec2, u: Vec2, y: f64| Vec2::new(o.x + u.x * dx - u.y * y, o.y + u.y * dx + u.x * y);
        match self {
            Self::Line { center, u } => {
                let o = Vec2::new(center.x + u.x * mid, center.y + u.y * mid);
                on(o, *u, y + y0)
            }
            Self::Circle { center, radius, bottom } => {
                let a = mid / radius;
                let (sin, cos) = a.sin_cos();
                if *bottom {
                    on(Vec2::new(center.x + radius * sin, center.y - radius * cos), Vec2::new(cos, sin), y)
                } else {
                    on(Vec2::new(center.x + radius * sin, center.y + radius * cos), Vec2::new(cos, -sin), y)
                }
            }
            Self::Path { points, len, align, closed, lift } => {
                let start = match align {
                    Align::Left => width / 2.0,
                    Align::Center => len / 2.0,
                    Align::Right => len - width / 2.0,
                };
                let mut at = start + mid;
                if *closed {
                    at = at.rem_euclid(*len);
                }
                let (o, u) = along(points, at);
                on(o, u, y + lift)
            }
        }
    }
}

/// Point et direction d'une polyligne à la distance `at` de son début.
fn along(v: &[Vec2], at: f64) -> (Vec2, Vec2) {
    let mut left = at.max(0.0);
    let mut last = (v[0], Vec2::new(1.0, 0.0));
    for w in v.windows(2) {
        let d = w[1] - w[0];
        let l = d.length();
        if l < 1e-12 {
            continue;
        }
        let u = Vec2::new(d.x / l, d.y / l);
        if left <= l {
            return (Vec2::new(w[0].x + u.x * left, w[0].y + u.y * left), u);
        }
        left -= l;
        last = (w[1], u);
    }
    last
}

/// Ligne dans une police du poste.
fn system_line(font: &TextFont, s: &str, height: f64, spacing: f64) -> Line {
    // « %% » est un code de contrôle des textes de dessin : chaque lettre est composée à part
    let mut x = 0.0;
    let mut glyphs = Vec::new();
    for c in s.chars() {
        let sh = shape_line(font, c.encode_utf8(&mut [0; 4]), height, 1.0, 0.0);
        let mid = x + sh.width / 2.0;
        let shift = |v: &Vec<cadcraft_geom::Vec2>| v.iter().map(|p| Vec2::new(p.x + x, p.y)).collect::<Vec<_>>();
        for g in &sh.glyphs {
            glyphs.push(Glyph { mid, strokes: g.iter().map(shift).collect(), closed: true });
        }
        if !sh.strokes.is_empty() {
            glyphs.push(Glyph { mid, strokes: sh.strokes.iter().map(shift).collect(), closed: false });
        }
        x += sh.width + spacing;
    }
    Line { glyphs, width: (x - spacing).max(0.0) }
}

/// Police à trait unique lue dans son fichier SVG.
struct StrokeFont {
    glyphs: HashMap<char, (f64, Vec<Vec<Vec2>>)>,
    /// Hauteur des capitales, en unités de la police.
    cap: f64,
    space: f64,
}

fn stroke_font(i: usize) -> Option<&'static StrokeFont> {
    static CACHE: [OnceLock<StrokeFont>; STROKE.len()] = [const { OnceLock::new() }; STROKE.len()];
    let (_, svg) = STROKE.get(i)?;
    Some(CACHE.get(i)?.get_or_init(|| StrokeFont::read(svg)))
}

impl StrokeFont {
    fn read(svg: &str) -> Self {
        let mut glyphs = HashMap::new();
        for g in svg.split("<glyph").skip(1) {
            let Some(tag) = g.find('>').map(|e| &g[..e]) else { continue };
            let Some(c) = attribute(tag, "unicode").and_then(one_char) else { continue };
            let adv = attribute(tag, "horiz-adv-x").and_then(|v| v.parse().ok()).unwrap_or(500.0);
            glyphs.entry(c).or_insert_with(|| (adv, attribute(tag, "d").map(svg_path).unwrap_or_default()));
        }
        let top = |c: char| glyphs.get(&c).map(|g| g.1.iter().flatten().map(|p| p.y).fold(0.0, f64::max)).filter(|h| *h > 0.0);
        let cap = top('H').or_else(|| top('A')).unwrap_or(700.0);
        let space = glyphs.get(&' ').map_or(cap * 0.5, |g| g.0);
        Self { glyphs, cap, space }
    }

    fn glyph(&self, c: char) -> Option<&(f64, Vec<Vec<Vec2>>)> {
        let other = match c {
            '’' | '‘' => '\'',
            '“' | '”' => '"',
            '–' | '—' | '\u{2011}' => '-',
            '\u{a0}' | '\u{202f}' => ' ',
            _ => c,
        };
        self.glyphs.get(&c).or_else(|| self.glyphs.get(&other))
    }

    fn lay(&self, s: &str, height: f64, spacing: f64, missing: &mut String) -> Line {
        let k = height / self.cap;
        // ligatures absentes des polices à trait unique
        let s = [('œ', "oe"), ('Œ', "OE"), ('æ', "ae"), ('Æ', "AE")].iter().fold(s.to_owned(), |t, (c, r)| if self.glyphs.contains_key(c) { t } else { t.replace(*c, r) });
        let mut x = 0.0;
        let mut glyphs = Vec::new();
        for c in s.chars() {
            let adv = match self.glyph(c) {
                Some((adv, strokes)) => {
                    let strokes: Vec<Vec<Vec2>> = strokes.iter().map(|v| v.iter().map(|p| Vec2::new(x + p.x * k, p.y * k)).collect()).collect();
                    if !strokes.is_empty() {
                        glyphs.push(Glyph { mid: x + adv * k / 2.0, strokes, closed: false });
                    }
                    *adv
                }
                None => {
                    if !c.is_whitespace() && !missing.contains(c) {
                        missing.push(c);
                    }
                    self.space
                }
            };
            x += adv * k + spacing;
        }
        Line { glyphs, width: (x - spacing).max(0.0) }
    }
}

/// Valeur d'un attribut XML, entre guillemets doubles.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name).map(|i| i + from) {
        let rest = &tag[i + name.len()..];
        if tag[..i].ends_with(char::is_whitespace)
            && let Some(v) = rest.strip_prefix("=\"")
        {
            return v.split('"').next();
        }
        from = i + name.len();
    }
    None
}

/// Le caractère d'un attribut `unicode` ; aucun pour une ligature.
fn one_char(s: &str) -> Option<char> {
    if let Some(code) = s.strip_prefix("&#").and_then(|s| s.strip_suffix(';')) {
        let n = match code.strip_prefix(['x', 'X']) {
            Some(h) => u32::from_str_radix(h, 16).ok()?,
            None => code.parse().ok()?,
        };
        return char::from_u32(n);
    }
    match s {
        "&amp;" => Some('&'),
        "&lt;" => Some('<'),
        "&gt;" => Some('>'),
        "&quot;" => Some('"'),
        "&apos;" => Some('\''),
        _ => {
            let mut c = s.chars();
            c.next().filter(|_| c.next().is_none())
        }
    }
}

/// Nombres et lettres d'un chemin SVG.
enum Token {
    Cmd(char),
    Num(f64),
}

fn tokens(d: &str) -> Vec<Token> {
    let b = d.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic() {
            out.push(Token::Cmd(char::from(c)));
            i += 1;
        } else if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.') {
            let start = i;
            let (mut dot, mut exp) = (c == b'.', false);
            i += 1;
            while i < b.len() {
                match b[i] {
                    b'0'..=b'9' => {}
                    b'.' if !dot && !exp => dot = true,
                    b'e' | b'E' if !exp => exp = true,
                    b'-' | b'+' if matches!(b[i - 1], b'e' | b'E') => {}
                    _ => break,
                }
                i += 1;
            }
            if let Some(v) = d.get(start..i).and_then(|s| s.parse().ok()) {
                out.push(Token::Num(v));
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Chemin SVG en polylignes (commandes M, L, H, V, C, S et Z, absolues ou relatives).
fn svg_path(d: &str) -> Vec<Vec<Vec2>> {
    let mut out: Vec<Vec<Vec2>> = Vec::new();
    let mut cur: Vec<Vec2> = Vec::new();
    let (mut p, mut start, mut ctrl) = (Vec2::new(0.0, 0.0), Vec2::new(0.0, 0.0), None::<Vec2>);
    let mut cmd = ' ';
    let mut args: Vec<f64> = Vec::new();
    for t in tokens(d) {
        match t {
            Token::Cmd(c) => {
                cmd = c;
                args.clear();
                if matches!(c, 'z' | 'Z') {
                    if !cur.is_empty() {
                        cur.push(start);
                    }
                    p = start;
                    ctrl = None;
                }
                continue;
            }
            Token::Num(v) => args.push(v),
        }
        let need = match cmd.to_ascii_uppercase() {
            'H' | 'V' => 1,
            'S' => 4,
            'C' => 6,
            'M' | 'L' => 2,
            _ => {
                args.clear();
                continue;
            }
        };
        if args.len() < need {
            continue;
        }
        let o = if cmd.is_ascii_lowercase() { p } else { Vec2::new(0.0, 0.0) };
        let at = |i: usize| Vec2::new(o.x + args[i], o.y + args[i + 1]);
        match cmd.to_ascii_uppercase() {
            'M' => {
                if cur.len() > 1 {
                    out.push(std::mem::take(&mut cur));
                }
                cur.clear();
                p = at(0);
                start = p;
                cur.push(p);
                ctrl = None;
                // les points suivants sont des segments
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'C' | 'S' => {
                let smooth = cmd.eq_ignore_ascii_case(&'S');
                let (c1, c2, e) = if smooth { (ctrl.map_or(p, |c| Vec2::new(2.0 * p.x - c.x, 2.0 * p.y - c.y)), at(0), at(2)) } else { (at(0), at(2), at(4)) };
                for i in 1..=BEZIER {
                    let t = f64::from(i) / f64::from(BEZIER);
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    cur.push(Vec2::new(a * p.x + b * c1.x + c * c2.x + d * e.x, a * p.y + b * c1.y + c * c2.y + d * e.y));
                }
                p = e;
                ctrl = Some(c2);
            }
            c => {
                p = match c {
                    'H' => Vec2::new(o.x + args[0], p.y),
                    'V' => Vec2::new(p.x, o.y + args[0]),
                    _ => at(0),
                };
                cur.push(p);
                ctrl = None;
            }
        }
        args.clear();
    }
    if cur.len() > 1 {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(text: &str, font: Font) -> TextSpec {
        TextSpec { text: text.into(), font, height: 10.0, spacing: 0.0, align: Align::Center, support: Support::Line(0.0), center: Vec2::new(50.0, 20.0), lift: 0.0 }
    }

    fn run(s: &TextSpec) -> Vec<Stroke> {
        trace(s).unwrap_or_else(|e| panic!("{e}")).0
    }

    fn bounds(v: &[Stroke]) -> [f64; 4] {
        v.iter().flat_map(|s| &s.points).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)])
    }

    #[test]
    fn every_stroke_font_writes_french_at_the_asked_height() {
        for (i, (name, _)) in STROKE.iter().enumerate() {
            let (v, missing) = trace(&spec("Éàçùêïœ Zoé n. 1", Font::Stroke(i))).unwrap_or_else(|e| panic!("{i} {e}"));
            assert!(missing.is_empty(), "{} : {missing}", name);
            assert!(v.len() > 12, "{}", name);
            let b = bounds(&run(&spec("H", Font::Stroke(i))));
            assert!((b[3] - 25.0).abs() < 0.02, "{} {b:?}", name);
        }
    }

    #[test]
    fn stencil_letters_have_no_loose_centre() {
        for (i, (name, _)) in STENCIL.iter().enumerate() {
            let (_, missing) = trace(&spec("Éàçùêï Zoé n. 1", Font::Stencil(i))).unwrap_or_else(|e| panic!("{name} {e}"));
            assert!(missing.is_empty(), "{name} : {missing}");
            for c in "ABDOPQR04689abdegopq".chars() {
                let v = run(&spec(&c.to_string(), Font::Stencil(i)));
                let inside = |p: &Vec2, q: &Stroke| geo::Contains::contains(&Polygon::new(line(&q.points), Vec::new()), &geo::Point::new(p.x, p.y));
                for (k, s) in v.iter().enumerate() {
                    assert!(!v.iter().enumerate().any(|(j, q)| j != k && inside(&s.points[0], q)), "{name} : {c}");
                }
            }
            let b = bounds(&run(&spec("H", Font::Stencil(i))));
            assert!((b[3] - 25.0).abs() < 0.3, "{name} {b:?}");
        }
    }

    #[test]
    fn lines_are_centred_and_turned() {
        let b = bounds(&run(&spec("HH\nH", Font::Stroke(0))));
        assert!(((b[1] + b[3]) / 2.0 - 20.0).abs() < 0.02 && (b[3] - b[1] - 27.0).abs() < 0.02, "{b:?}");
        let mut s = spec("HHHH", Font::Stroke(0));
        s.support = Support::Line(90.0);
        let b = bounds(&run(&s));
        assert!(b[3] - b[1] > 25.0 && (b[2] - b[0] - 10.0).abs() < 0.02, "{b:?}");
    }

    #[test]
    fn text_follows_a_circle() {
        let c = Vec2::new(0.0, 0.0);
        for bottom in [false, true] {
            let mut s = spec("HHHHHHHHHHHH", Font::Stroke(0));
            (s.center, s.support) = (c, Support::Circle { radius: 40.0, bottom });
            let v = run(&s);
            for p in v.iter().flat_map(|s| &s.points) {
                assert!(p.length() > 39.9 && p.length() < 51.0, "{p:?}");
            }
            let b = bounds(&v);
            assert!(if bottom { b[1] < -49.0 } else { b[3] > 49.0 }, "{b:?}");
        }
        // trop long pour le tour
        let mut s = spec(&"H".repeat(60), Font::Stroke(0));
        s.support = Support::Circle { radius: 40.0, bottom: false };
        assert!(trace(&s).is_err());
    }

    #[test]
    fn text_follows_a_path_on_either_side() {
        let path = vec![Vec2::new(0.0, 0.0), Vec2::new(60.0, 0.0), Vec2::new(120.0, 0.0)];
        for flip in [false, true] {
            let mut s = spec("HHH", Font::Stroke(0));
            s.support = Support::Path { points: path.clone(), closed: false, flip };
            s.lift = 1.0;
            let b = bounds(&run(&s));
            assert!((if flip { -b[1] } else { b[3] } - 11.0).abs() < 0.02, "{b:?}");
            assert!(((b[0] + b[2]) / 2.0 - 60.0).abs() < 1.0, "{b:?}");
        }
    }

    #[test]
    fn letter_spacing_and_bad_values() {
        let w = |sp: f64| {
            let mut s = spec("HHH", Font::Stroke(1));
            s.spacing = sp;
            let b = bounds(&run(&s));
            b[2] - b[0]
        };
        assert!((w(2.0) - w(0.0) - 4.0).abs() < 0.02);
        assert!(trace(&spec("  ", Font::Stroke(0))).is_err());
        assert!(trace(&spec("a", Font::Stroke(99))).is_err());
        assert!(trace(&spec("a", Font::System("absente.ttf".into()))).is_err());
    }

    #[test]
    fn overlapping_and_nested_outlines_are_filled() {
        let sq = |x: f64, y: f64, r: f64, ccw: bool| {
            let mut v = vec![Vec2::new(x - r, y - r), Vec2::new(x + r, y - r), Vec2::new(x + r, y + r), Vec2::new(x - r, y + r)];
            if !ccw {
                v.reverse();
            }
            v
        };
        // anneau avec un îlot au milieu, puis deux contours de même sens qui se chevauchent
        assert!((filled(&[sq(0.0, 0.0, 1.0, true), sq(0.0, 0.0, 5.0, true), sq(0.0, 0.0, 3.0, false)]).unsigned_area() - 68.0).abs() < 1e-3);
        assert!((filled(&[sq(0.0, 0.0, 1.0, false), sq(1.0, 0.0, 1.0, false)]).unsigned_area() - 6.0).abs() < 1e-3);
    }

    #[test]
    fn a_system_font_gives_closed_outlines() {
        // sans objet sur un poste sans polices
        let Some(n) = system_fonts().into_iter().find(|n| n.eq_ignore_ascii_case("arial.ttf")) else { return };
        let v = run(&spec("Oé", Font::System(n)));
        // O et son trou, e et son trou, accent
        assert_eq!(v.len(), 5);
        assert!(v.iter().all(|s| s.closed && s.points.len() > 3));
    }
}
