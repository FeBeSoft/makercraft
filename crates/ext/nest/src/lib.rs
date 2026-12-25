//! Imbrication : range des pièces de forme quelconque sur une plaque, au plus serré.
//!
//! Le calcul est celui de Sparrow (Jeroen Gardeyn, MIT) sur le moteur de collision jagua-rs
//! (MPL-2.0), liés tels quels. Sparrow range sur une bande de hauteur fixe et la raccourcit :
//! la hauteur est celle de la plaque (Y), la longueur obtenue (X) dit si tout tient.
//!
//! Sûreté : chaque rangement rendu est recontrôlé ici, en double précision et sur les contours
//! d'origine. Un rangement qui ne respecte pas l'écart ou le bord est refusé.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use makercraft_langue::{t, tf};
use geo::{BoundingRect, Coord, Distance, Euclidean, LineString, Polygon, Validation};
use jagua_rs::Instant;
use jagua_rs::io::ext_repr::{ExtItem, ExtOrientation, ExtRotation, ExtSPolygon, ExtShape};
use jagua_rs::io::import::Importer;
use jagua_rs::probs::spp::entities::SPSolution;
use jagua_rs::probs::spp::io::ext_repr::{ExtItem as ExtDemand, ExtSPInstance};
use jagua_rs::probs::spp::io::{export, import_instance};
use makercraft_geom::Vec2;
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;
use sparrow::config::DEFAULT_SPARROW_CONFIG;
use sparrow::util::listener::{ReportType, SolutionListener};
use sparrow::util::terminator::Terminator;

/// Pièces au plus sur une plaque.
pub const MAX_PIECES: u32 = 500;

/// Marge de calcul ajoutée à l'écart (mm) : arrondis du moteur, courbes découpées en segments.
const SLACK: f64 = 0.04;

/// Rotations permises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Turn {
    /// Les pièces gardent leur sens.
    None,
    /// Demi-tour seulement : le fil du bois reste dans le même sens.
    Half,
    #[default]
    Quarter,
    Free,
}

impl Turn {
    fn angles(self) -> &'static [f64] {
        match self {
            Self::None => &[0.0],
            Self::Half => &[0.0, 180.0],
            Self::Quarter | Self::Free => &[0.0, 90.0, 180.0, 270.0],
        }
    }

    fn rotation(self) -> ExtRotation {
        if self == Self::Free { ExtRotation::Continuous {} } else { ExtRotation::Discrete { angles: self.angles().iter().map(|a| *a as f32).collect() } }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Contour extérieur, fermé (dernier point non répété).
    pub outline: Vec<Vec2>,
    pub quantity: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Plaque : largeur (X) et profondeur (Y), en mm.
    pub sheet: [f64; 2],
    /// Écart entre deux pièces, et entre une pièce et le bord.
    pub gap: f64,
    pub margin: f64,
    pub turn: Turn,
    /// Durée du calcul.
    pub time: Duration,
}

/// Place d'un exemplaire : tourner de `angle` degrés autour de l'origine, puis déplacer de `shift`.
/// L'origine de la plaque est son coin avant gauche.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub part: usize,
    pub angle: f64,
    pub shift: Vec2,
}

impl Placement {
    pub fn apply(&self, p: Vec2) -> Vec2 {
        let (s, c) = self.angle.to_radians().sin_cos();
        Vec2::new(p.x * c - p.y * s + self.shift.x, p.x * s + p.y * c + self.shift.y)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub placements: Vec<Placement>,
    /// Longueur de plaque nécessaire (X), bords compris.
    pub length: f64,
    /// Tout tient sur la plaque.
    pub fits: bool,
    /// Part de la surface occupée, sur la longueur utilisée (0 à 1).
    pub density: f64,
}

/// Suivi d'un calcul en tâche de fond : demande d'arrêt et meilleur rangement trouvé.
#[derive(Debug, Default)]
pub struct Progress {
    stop: AtomicBool,
    best: Mutex<Option<Plan>>,
}

impl Progress {
    /// Arrête le calcul, qui rend ce qu'il a trouvé.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn best(&self) -> Option<Plan> {
        self.best.lock().ok().and_then(|b| b.clone())
    }
}

struct Stop<'a> {
    progress: &'a Progress,
    until: Option<Instant>,
}

impl Terminator for Stop<'_> {
    fn kill(&self) -> bool {
        self.progress.stop.load(Ordering::Relaxed) || self.until.is_some_and(|t| Instant::now() > t)
    }

    fn new_timeout(&mut self, timeout: Duration) {
        self.until = Some(Instant::now() + timeout);
    }

    fn timeout_at(&self) -> Option<Instant> {
        self.until
    }
}

/// Garde chaque rangement sans collision plus court que le précédent.
struct Keep<'a> {
    job: &'a Job<'a>,
    progress: &'a Progress,
}

impl SolutionListener for Keep<'_> {
    fn report(&mut self, report: ReportType, solution: &SPSolution) {
        if !matches!(report, ReportType::ExplFeas | ReportType::CmprFeas | ReportType::Final) {
            return;
        }
        if let Ok(p) = self.job.plan(solution)
            && let Ok(mut b) = self.progress.best.lock()
            && b.as_ref().is_none_or(|o| p.length < o.length)
        {
            *b = Some(p);
        }
    }
}

struct Job<'a> {
    parts: &'a [Part],
    o: Options,
    /// Coin de l'encombrement de chaque pièce : le moteur calcule en simple précision, autour de 0.
    anchors: Vec<Vec2>,
    /// Écart demandé au moteur.
    sep: f64,
}

impl Job<'_> {
    /// Rangement du moteur, ramené à la plaque et contrôlé.
    fn plan(&self, s: &SPSolution) -> Result<Plan, String> {
        let e = export(s, *sparrow::EPOCH);
        // la bande garde la moitié de l'écart à ses bords
        let edge = self.o.margin - self.sep / 2.0;
        let mut placements = Vec::with_capacity(e.layout.placed_items.len());
        for i in &e.layout.placed_items {
            let part = usize::try_from(i.item_id).map_err(|e| e.to_string())?;
            let a = *self.anchors.get(part).ok_or(t!("pièce inconnue"))?;
            let raw = f64::from(i.transformation.rotation).rem_euclid(360.0);
            // angle exact, sans l'arrondi du moteur
            let angle = if self.o.turn == Turn::Free { raw } else { (raw / 90.0).round().rem_euclid(4.0) * 90.0 };
            let (x, y) = i.transformation.translation;
            let turned = Placement { part, angle, shift: Vec2::ZERO }.apply(a);
            placements.push(Placement { part, angle, shift: Vec2::new(f64::from(x) + edge, f64::from(y) + edge) - turned });
        }
        finish(self.parts, placements, &self.o)
    }
}

/// Rangement contrôlé, avec sa longueur.
fn finish(parts: &[Part], placements: Vec<Placement>, o: &Options) -> Result<Plan, String> {
    check(parts, &placements, o)?;
    let end = placements.iter().flat_map(|p| parts[p.part].outline.iter().map(|q| p.apply(*q).x)).fold(0.0, f64::max);
    let length = end + o.margin;
    let area: f64 = parts.iter().map(|p| area(&p.outline) * f64::from(p.quantity)).sum();
    Ok(Plan { placements, length, fits: length <= o.sheet[0] + 0.02, density: area / (length * o.sheet[1]).max(1e-9) })
}

/// Range les pièces en `rows` rangées imposées, sans les tourner : chaque exemplaire prend une
/// case de la taille de la plus grande pièce, de gauche à droite puis vers le fond.
pub fn in_rows(parts: &[Part], o: &Options, rows: u32) -> Result<Plan, String> {
    let count: u32 = parts.iter().map(|p| p.quantity).fold(0, u32::saturating_add);
    if count == 0 {
        return Err(t!("aucune pièce à ranger").to_owned());
    }
    if count > MAX_PIECES {
        return Err(tf!("{count} pièces : {MAX_PIECES} au plus"));
    }
    let valid = |v: f64| v.is_finite() && v >= 0.0;
    if rows == 0 || !(valid(o.gap) && valid(o.margin) && o.sheet.iter().all(|v| v.is_finite() && *v > 0.0)) {
        return Err(t!("plaque, écart, bord ou rangées invalides").to_owned());
    }
    let rows = rows.min(count);
    let cols = count.div_ceil(rows);
    let mut lows = Vec::with_capacity(parts.len());
    let mut cell = [0.0_f64; 2];
    for (i, p) in parts.iter().enumerate() {
        if p.outline.len() < 3 || area(&p.outline) < 1e-3 {
            return Err(tf!("pièce {} : contour sans surface", i + 1));
        }
        let (lo, hi) = p.outline.iter().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(l, h), q| (Vec2::new(l.x.min(q.x), l.y.min(q.y)), Vec2::new(h.x.max(q.x), h.y.max(q.y))));
        lows.push(lo);
        cell = [cell[0].max(hi.x - lo.x), cell[1].max(hi.y - lo.y)];
    }
    let depth = f64::from(rows) * cell[1] + f64::from(rows - 1) * o.gap + 2.0 * o.margin;
    if depth > o.sheet[1] + 0.02 {
        return Err(tf!("{rows} rangée(s) demandent {depth:.0} mm de profondeur, la plaque en fait {}", makercraft_langue::unites::pres(o.sheet[1], 0)));
    }
    let copies = parts.iter().enumerate().flat_map(|(i, p)| std::iter::repeat_n(i, p.quantity as usize));
    let placements = copies
        .enumerate()
        .map(|(k, part)| {
            let k = k as u32;
            let (c, r) = (f64::from(k % cols), f64::from(k / cols));
            let corner = Vec2::new(o.margin + c * (cell[0] + o.gap), o.margin + r * (cell[1] + o.gap));
            Placement { part, angle: 0.0, shift: corner - lows[part] }
        })
        .collect();
    finish(parts, placements, o)
}

fn area(p: &[Vec2]) -> f64 {
    p.iter().zip(p.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>().abs() / 2.0
}

fn polygon(points: impl Iterator<Item = Vec2>) -> Polygon<f64> {
    Polygon::new(LineString::from(points.map(|p| Coord { x: p.x, y: p.y }).collect::<Vec<_>>()), Vec::new())
}

/// Contrôle d'un rangement sur les contours d'origine : nombre de pièces, écart, bords (la
/// longueur n'est pas jugée ici).
fn check(parts: &[Part], placements: &[Placement], o: &Options) -> Result<(), String> {
    const TOL: f64 = 0.01;
    for (i, p) in parts.iter().enumerate() {
        if placements.iter().filter(|q| q.part == i).count() != p.quantity as usize {
            return Err(t!("il manque des pièces dans le rangement").to_owned());
        }
    }
    let v: Vec<Polygon<f64>> = placements.iter().map(|p| polygon(parts[p.part].outline.iter().map(|q| p.apply(*q)))).collect();
    let boxes: Vec<_> = v.iter().filter_map(BoundingRect::bounding_rect).collect();
    if boxes.len() != v.len() {
        return Err(t!("pièce vide").to_owned());
    }
    for (i, a) in boxes.iter().enumerate() {
        if a.min().x < o.margin - TOL || a.min().y < o.margin - TOL || a.max().y > o.sheet[1] - o.margin + TOL {
            return Err(t!("une pièce dépasse du bord").to_owned());
        }
        for (j, b) in boxes.iter().enumerate().skip(i + 1) {
            let apart = a.min().x - b.max().x > o.gap || b.min().x - a.max().x > o.gap || a.min().y - b.max().y > o.gap || b.min().y - a.max().y > o.gap;
            if !apart && Euclidean.distance(&v[i], &v[j]) < o.gap - TOL {
                return Err(t!("deux pièces trop proches").to_owned());
            }
        }
    }
    Ok(())
}

/// Plus petite hauteur (Y) d'une pièce parmi les rotations permises.
fn least_height(p: &Part, turn: Turn) -> f64 {
    let angles: Vec<f64> = if turn == Turn::Free { (0..180).map(f64::from).collect() } else { turn.angles().to_vec() };
    angles
        .into_iter()
        .map(|angle| {
            let t = Placement { part: 0, angle, shift: Vec2::ZERO };
            let (lo, hi) = p.outline.iter().map(|q| t.apply(*q).y).fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y), h.max(y)));
            hi - lo
        })
        .fold(f64::MAX, f64::min)
}

/// Range `parts` sur la plaque. Bloque pendant `o.time` au plus, à appeler hors de l'interface ;
/// `progress` donne le meilleur rangement en cours de route et permet d'arrêter.
pub fn nest(parts: &[Part], o: &Options, progress: &Progress) -> Result<Plan, String> {
    let count: u32 = parts.iter().map(|p| p.quantity).fold(0, u32::saturating_add);
    if count == 0 {
        return Err(t!("aucune pièce à ranger").to_owned());
    }
    if count > MAX_PIECES {
        return Err(tf!("{count} pièces : {MAX_PIECES} au plus"));
    }
    let valid = |v: f64| v.is_finite() && v >= 0.0;
    if !(valid(o.gap) && valid(o.margin) && o.sheet.iter().all(|v| v.is_finite() && *v > 0.0)) {
        return Err(t!("plaque, écart ou bord invalide").to_owned());
    }
    let sep = o.gap + SLACK;
    let free = o.sheet[1] - 2.0 * o.margin;
    let mut anchors = Vec::with_capacity(parts.len());
    let mut items = Vec::with_capacity(parts.len());
    for (i, p) in parts.iter().enumerate() {
        if p.outline.len() < 3 || area(&p.outline) < 1e-3 || !polygon(p.outline.iter().copied()).is_valid() {
            return Err(tf!("pièce {} : contour qui se croise ou sans surface", i + 1));
        }
        if least_height(p, o.turn) + SLACK > free {
            return Err(tf!("pièce {} : trop grande pour la plaque avec ce bord et ces rotations", i + 1));
        }
        let a = p.outline.iter().fold(Vec2::new(f64::MAX, f64::MAX), |a, q| Vec2::new(a.x.min(q.x), a.y.min(q.y)));
        anchors.push(a);
        let shape = ExtShape::SimplePolygon(ExtSPolygon(p.outline.iter().map(|q| ((q.x - a.x) as f32, (q.y - a.y) as f32)).collect()));
        let orientation = ExtOrientation { rotation: o.turn.rotation(), reflection_axes: Vec::new() };
        items.push(ExtDemand { base: ExtItem { id: i as u64, orientation, shape, min_quality: None }, demand: u64::from(p.quantity) });
    }
    let job = Job { parts, o: *o, anchors, sep };
    let instance = |turn: Turn| {
        let c = DEFAULT_SPARROW_CONFIG;
        let mut items = items.clone();
        for i in &mut items {
            i.base.orientation.rotation = turn.rotation();
        }
        let input = ExtSPInstance { name: "MakerCraft".to_owned(), min_item_separation: sep as f32, items, strip_height: (free + sep) as f32 };
        let importer = Importer::new(c.cde_config, c.poly_simpl_tolerance, c.narrow_concavity_cutoff_ratio);
        import_instance(&importer, &input).map_err(|e| tf!("pièces refusées par le moteur : {e}"))
    };
    let start = Instant::now();
    let mut error = String::new();
    for (seed, turn) in tries(parts, o) {
        let left = o.time.saturating_sub(start.elapsed());
        if seed > 1 && (left < o.time / 20 || progress.stop.load(Ordering::Relaxed)) {
            break;
        }
        let mut c = DEFAULT_SPARROW_CONFIG;
        c.expl_cfg.time_limit = left.mul_f64(0.8);
        c.cmpr_cfg.time_limit = left.mul_f64(0.2);
        let instance = instance(turn)?;
        // le moteur calcule en simple précision et s'arrête net sur certains cas limites, surtout en
        // rotations libres : on repart d'un autre tirage, sans perdre ce qui est déjà trouvé
        let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut stop = Stop { progress, until: None };
            let mut keep = Keep { job: &job, progress };
            sparrow::optimizer::optimize(instance, Xoshiro256PlusPlus::seed_from_u64(seed), &mut keep, &mut stop, &c.expl_cfg, &c.cmpr_cfg, None)
        }));
        let last = match end {
            Ok(Ok(s)) => job.plan(&s).map_err(|e| tf!("rangement refusé au contrôle : {e}")),
            Ok(Err(e)) if e.to_string().contains("initial placement") => Err(t!("une pièce tient trop juste sur la plaque : réduire la marge au bord ou l'écart").to_owned()),
            Ok(Err(e)) => Err(tf!("pas de rangement trouvé : {e}")),
            Err(_) => {
                error = t!("le calcul a buté sur ces formes ; essayer les quarts de tour, un écart un peu différent ou des rangées imposées").to_owned();
                continue;
            }
        };
        // le meilleur rangement contrôlé, même si le dernier ne l'est pas
        return match (progress.best(), last) {
            (Some(b), Ok(l)) => Ok(if l.length < b.length { l } else { b }),
            (Some(p), Err(_)) | (None, Ok(p)) => Ok(p),
            (None, Err(e)) => Err(e),
        };
    }
    progress.best().ok_or(error)
}

/// Essais successifs : tirage au sort et rotations. Les quarts de tour, plus sûrs à calculer, valent
/// aussi pour des rotations libres quand toutes les pièces y tiennent.
fn tries(parts: &[Part], o: &Options) -> Vec<(u64, Turn)> {
    let mut v: Vec<_> = (1..=4).map(|seed| (seed, o.turn)).collect();
    if o.turn == Turn::Free && parts.iter().all(|p| least_height(p, Turn::Quarter) + SLACK <= o.sheet[1] - 2.0 * o.margin) {
        v.push((5, Turn::Quarter));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(v: &[(f64, f64)], quantity: u32) -> Part {
        Part { outline: v.iter().map(|p| Vec2::new(p.0, p.1)).collect(), quantity }
    }

    fn opts(sheet: [f64; 2], turn: Turn) -> Options {
        Options { sheet, gap: 3.175, margin: 5.0, turn, time: Duration::from_secs(3) }
    }

    fn run(parts: &[Part], o: &Options) -> Plan {
        nest(parts, o, &Progress::default()).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn triangles_share_their_room() {
        // loin de l'origine : la place rendue vaut pour les points du dessin
        let t = part(&[(500.0, 300.0), (560.0, 300.0), (500.0, 360.0)], 8);
        let o = opts([300.0, 150.0], Turn::Quarter);
        let p = run(std::slice::from_ref(&t), &o);
        assert_eq!(p.placements.len(), 8);
        assert!(p.fits, "{}", p.length);
        // deux rangées de rectangles de 60 demanderaient 4 x 60 mm, plus les écarts
        assert!(p.length < 250.0, "{}", p.length);
        assert!(p.placements.iter().all(|q| q.angle % 90.0 == 0.0));
        assert!(check(&[t], &p.placements, &o).is_ok());
    }

    #[test]
    fn the_grain_is_kept() {
        let l = part(&[(0.0, 0.0), (80.0, 0.0), (80.0, 20.0), (20.0, 20.0), (20.0, 50.0), (0.0, 50.0)], 4);
        for (turn, allowed) in [(Turn::None, &[0.0][..]), (Turn::Half, &[0.0, 180.0][..])] {
            let p = run(std::slice::from_ref(&l), &opts([400.0, 130.0], turn));
            assert!(p.placements.iter().all(|q| allowed.contains(&q.angle)), "{turn:?} {:?}", p.placements);
        }
    }

    #[test]
    fn free_turns_are_checked_too() {
        let l = part(&[(0.0, 0.0), (70.0, 0.0), (70.0, 15.0), (15.0, 15.0), (15.0, 45.0), (0.0, 45.0)], 5);
        let s = part(&[(0.0, 0.0), (30.0, 0.0), (15.0, 26.0)], 3);
        let o = opts([400.0, 120.0], Turn::Free);
        let v = [l, s];
        let p = run(&v, &o);
        assert_eq!(p.placements.len(), 8);
        assert!(check(&v, &p.placements, &o).is_ok());
    }

    /// Cinq porte-clés à coins ronds sur 200 x 150 : le moteur s'arrêtait sur une erreur interne.
    #[test]
    fn free_turns_survive_the_engine_limits() {
        let coin = |cx: f64, cy: f64, a0: f64| (0..=8).map(move |i| (a0 + 90.0 * f64::from(i) / 8.0).to_radians()).map(move |a| (cx + 5.0 * a.cos(), cy + 5.0 * a.sin()));
        let v: Vec<_> = [(65.0, 5.0, -90.0), (65.0, 25.0, 0.0), (5.0, 25.0, 90.0), (5.0, 5.0, 180.0)].into_iter().flat_map(|(x, y, a)| coin(x, y, a)).collect();
        for quantity in [1, 2, 5] {
            let p = part(&v, quantity);
            let o = Options { margin: 3.175, ..opts([200.0, 150.0], Turn::Free) };
            let r = run(std::slice::from_ref(&p), &o);
            assert!(r.fits && check(&[p], &r.placements, &o).is_ok(), "{quantity}");
        }
    }

    #[test]
    fn what_does_not_fit_is_said() {
        let r = part(&[(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 50.0)], 6);
        let p = run(std::slice::from_ref(&r), &opts([100.0, 70.0], Turn::Quarter));
        assert!(!p.fits && p.length > 300.0, "{}", p.length);
        assert!(nest(&[r], &opts([100.0, 55.0], Turn::Quarter), &Progress::default()).is_err_and(|e| e.contains("trop grande")));
        let bow = part(&[(0.0, 0.0), (50.0, 50.0), (50.0, 0.0), (0.0, 50.0)], 1);
        assert!(nest(&[bow], &opts([100.0, 100.0], Turn::None), &Progress::default()).is_err());
    }

    #[test]
    fn rows_are_forced() {
        let r = part(&[(100.0, 100.0), (140.0, 100.0), (140.0, 130.0), (100.0, 130.0)], 5);
        let o = opts([300.0, 200.0], Turn::Quarter);
        let p = in_rows(std::slice::from_ref(&r), &o, 2).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.placements.len(), 5);
        let mut ys: Vec<i64> = p.placements.iter().map(|q| q.apply(r.outline[0]).y.round() as i64).collect();
        ys.sort_unstable();
        ys.dedup();
        assert_eq!(ys, [5, 38]);
        // 3 colonnes de 40 mm, 2 écarts, 2 bords
        assert!(p.fits && (p.length - (3.0 * 40.0 + 2.0 * 3.175 + 10.0)).abs() < 1e-6, "{}", p.length);
        // 3 rangées de 30 mm, 2 écarts et 2 bords : 106 mm
        assert!(in_rows(&[r], &opts([300.0, 100.0], Turn::Quarter), 3).is_err_and(|e| e.contains("profondeur")));
    }

    #[test]
    fn a_stopped_search_gives_what_it_has() {
        let r = part(&[(0.0, 0.0), (40.0, 0.0), (20.0, 30.0)], 12);
        let g = Progress::default();
        g.stop();
        let t = std::time::Instant::now();
        let p = nest(&[r], &Options { time: Duration::from_secs(60), ..opts([300.0, 200.0], Turn::Free) }, &g);
        assert!(p.is_ok_and(|p| p.placements.len() == 12) && t.elapsed() < Duration::from_secs(20));
    }
}
