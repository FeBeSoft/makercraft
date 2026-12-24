//! Opérations d'usinage 2.5D.
//!
//! Décalages d'outil avec la crate `geo` (MIT/Apache) : `Buffer` pour élargir un contour,
//! soustraction (`BooleanOps`) d'une bande autour du bord pour le rétrécir.

use makercraft_langue::{t, tf};
use geo::algorithm::buffer::Buffer;
use geo::{BooleanOps, Coord, LineString, MultiLineString, MultiPolygon, Polygon};
use makercraft_c2d::Contour;
use makercraft_geom::{Vec2, Vec3};

use crate::leads::{Entry, Lead, Way, choose, enter_pocket, follow_levels};
use crate::reliefs::relieve;
use crate::tabs::{Ring, Tabbed, Tabs, auto_places, counted_places, gap};
use crate::{Heights, Pen, Step, depth_levels};

/// Région du plan, trous compris.
pub type Region = MultiPolygon<f64>;

/// Région rectangulaire entre deux coins opposés.
pub fn rectangle(a: Vec2, b: Vec2) -> Region {
    ring_region(&[a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)])
}

/// Réglages communs d'une opération.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    /// Rayon de l'outil (mm).
    pub tool_radius: f64,
    /// Profondeurs (positives) : départ, fin, pas.
    pub start_depth: f64,
    pub end_depth: f64,
    pub stepdown: f64,
    /// Avance et plongée (mm/min).
    pub feed: f64,
    pub plunge: f64,
    /// Avalant (climb) au lieu de l'opposition.
    pub climb: bool,
    /// Surépaisseur laissée contre le contour (mm), sans effet sur le trait.
    pub leave: f64,
}

/// Façon de vider une poche.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Clearing {
    /// Anneaux parallèles au bord, du centre vers le bord.
    Rings,
    /// Lignes parallèles en aller-retour à `angle` degrés, puis le tour du bord.
    Raster { angle: f64 },
}

/// Où passer par rapport au trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Outside,
    Inside,
    OnLine,
}

// ------------------------------------------------------------------ géométrie

fn ring_area(r: &[Vec2]) -> f64 {
    let n = r.len();
    if n < 3 {
        return 0.0;
    }
    (0..n).map(|i| r[i].cross(r[(i + 1) % n])).sum::<f64>() / 2.0
}

fn to_ls(r: &[Vec2]) -> LineString<f64> {
    let mut pts: Vec<Coord<f64>> = r.iter().map(|p| Coord { x: p.x, y: p.y }).collect();
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    LineString::new(pts)
}

fn from_ls(ls: &LineString<f64>) -> Vec<Vec2> {
    let mut v: Vec<Vec2> = ls.0.iter().map(|c| Vec2::new(c.x, c.y)).collect();
    if v.len() > 1 && v.first().zip(v.last()).is_some_and(|(a, b)| (*a - *b).length() < 1e-9) {
        v.pop();
    }
    v
}

/// Toutes les boucles (extérieurs et trous) d'une région.
pub(crate) fn rings(mp: &MultiPolygon<f64>) -> Vec<Vec<Vec2>> {
    let mut out = Vec::new();
    for p in &mp.0 {
        out.push(from_ls(p.exterior()));
        out.extend(p.interiors().iter().map(from_ls));
    }
    out.retain(|r| r.len() >= 3 && ring_area(r).abs() > 1e-6);
    out
}

/// Boucles d'une région, dans le sens qui met la matière du bon côté : un îlot se contourne à
/// l'inverse du bord.
fn walls(mp: &MultiPolygon<f64>, climb: bool) -> Vec<Vec<Vec2>> {
    let mut out = Vec::new();
    for p in &mp.0 {
        out.push(oriented(from_ls(p.exterior()), climb));
        out.extend(p.interiors().iter().map(|r| oriented(from_ls(r), !climb)));
    }
    out.retain(|r| r.len() >= 3 && ring_area(r).abs() > 1e-6);
    out
}

/// Rétrécit une région de `d` (vide si l'outil n'y passe pas).
pub fn inset(region: &MultiPolygon<f64>, d: f64) -> MultiPolygon<f64> {
    if d <= 1e-9 {
        return region.clone();
    }
    let mut lines = Vec::new();
    for p in &region.0 {
        lines.push(p.exterior().clone());
        lines.extend(p.interiors().iter().cloned());
    }
    let band = MultiLineString::new(lines).buffer(d);
    region.difference(&band)
}

/// Morceaux d'une forme plus étroits que la fraise de rayon `r` : elle ne peut pas y entrer. Les
/// arrondis qu'elle laisse dans les angles droits sont trop petits pour compter.
pub fn too_narrow(region: &Region, r: f64) -> Vec<Vec<Vec2>> {
    let kept = inset(region, r);
    let reached = if kept.0.is_empty() { kept } else { kept.buffer(r * 1.001) };
    region.difference(&reached).0.iter().map(|p| from_ls(p.exterior())).filter(|c| ring_area(c).abs() > 0.6 * r * r).collect()
}

/// Ce qu'une fraise de rayon `big` n'a pas pu atteindre, élargi pour qu'une fraise de rayon `small`
/// le vide sans laisser de bord : la reprise d'une poche.
pub fn rest(region: &Region, big: f64, small: f64) -> Region {
    let reached = inset(region, big);
    if reached.0.is_empty() {
        return region.clone();
    }
    // les arcs calculés laissent des copeaux de quelques microns le long des bords
    let left = inset(&region.difference(&reached.buffer(big)), 0.02);
    if left.0.is_empty() {
        return left;
    }
    region.intersection(&left.buffer(2.0 * small + 0.1))
}

/// Empreinte d'une plaque `size` (coin en 0, 0) avec `play` de jeu tout autour, dégagée aux quatre
/// coins pour une fraise de rayon `r` : une plaque à angles vifs y entre (t268).
pub fn nest(size: [f64; 2], play: f64, r: f64) -> Region {
    let (a, b) = (Vec2::new(-play, -play), Vec2::new(size[0] + play, size[1] + play));
    let k = r * std::f64::consts::FRAC_1_SQRT_2;
    let mut out = rectangle(a, b);
    for c in [Vec2::new(a.x + k, a.y + k), Vec2::new(b.x - k, a.y + k), Vec2::new(b.x - k, b.y - k), Vec2::new(a.x + k, b.y - k)] {
        let disc =
            (0..48).map(|i| std::f64::consts::TAU * f64::from(i) / 48.0).map(|t| c + Vec2::new(t.cos(), t.sin()) * (r * 1.01)).collect::<Vec<_>>();
        out = out.union(&MultiPolygon::new(vec![Polygon::new(to_ls(&disc), vec![])]));
    }
    out
}

/// Élargit un contour fermé de `d`.
pub fn outset(ring: &[Vec2], d: f64) -> Vec<Vec<Vec2>> {
    let poly = Polygon::new(to_ls(ring), vec![]);
    let grown = poly.buffer(d);
    grown.0.iter().map(|p| from_ls(p.exterior())).filter(|r| r.len() >= 3).collect()
}

/// Incrustation à la fraise droite (t279) : deux pièces du même dessin qui s'emboîtent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Emboitage {
    /// Bords de l'empreinte, îlots compris.
    pub empreinte: Vec<Contour>,
    /// Tour de la pièce et ses ajours.
    pub piece: Vec<Contour>,
    pub ajours: Vec<Contour>,
    /// Tour élargi de l'épaulement.
    pub epaulement: Vec<Contour>,
    /// Morceaux du motif trop étroits pour la fraise, perdus dans les deux pièces.
    pub perdu: Vec<Contour>,
}

/// Arrondit tous les angles du motif au rayon `r` de la fraise, dedans comme dehors : les deux
/// pièces ont alors les mêmes coins. `jeu` se partage selon `sur_piece` ; `epaule` élargit le pied
/// de la pièce.
pub fn emboiter(motif: &[Contour], r: f64, jeu: f64, sur_piece: bool, epaule: f64) -> Emboitage {
    let mut e = Emboitage::default();
    let contour = |points: Vec<Vec2>| Contour { points, closed: true };
    // un cheveu de plus que la fraise : le calcul de son passage reste au large de l'angle
    let r = r * 1.01;
    for reg in regions(&motif.iter().collect::<Vec<_>>()) {
        let ouvert = inset(&reg, r);
        e.perdu.extend(too_narrow(&reg, r).into_iter().map(contour));
        if ouvert.0.is_empty() {
            continue;
        }
        let forme = inset(&ouvert.buffer(2.0 * r), r);
        let (creux, piece) = if sur_piece { (forme.clone(), inset(&forme, jeu)) } else { (forme.buffer(jeu.max(1e-6)), forme) };
        e.empreinte.extend(rings(&creux).into_iter().map(contour));
        for p in &piece.0 {
            let tour = from_ls(p.exterior());
            if epaule > 0.0 {
                e.epaulement.extend(outset(&tour, epaule).into_iter().map(contour));
            }
            e.piece.push(contour(tour));
            e.ajours.extend(p.interiors().iter().map(from_ls).filter(|r| ring_area(r).abs() > 1e-6).map(contour));
        }
    }
    e
}

/// Regroupe des contours fermés en régions (règle pair-impair : un contour dans un autre est
/// un trou, un contour dans un trou est une île…).
pub fn regions(contours: &[&Contour]) -> Vec<MultiPolygon<f64>> {
    let closed: Vec<&Contour> = contours.iter().copied().filter(|c| c.closed && c.points.len() >= 3).collect();
    let depth_of = |i: usize| -> usize {
        let Some(&p) = closed[i].points.first() else { return 0 };
        closed.iter().enumerate().filter(|(j, o)| *j != i && o.signed_area().abs() > closed[i].signed_area().abs() && o.contains(p)).count()
    };
    let depths: Vec<usize> = (0..closed.len()).map(depth_of).collect();
    let mut polys: Vec<(usize, Polygon<f64>)> = Vec::new();
    for (i, c) in closed.iter().enumerate() {
        if depths[i].is_multiple_of(2) {
            polys.push((i, Polygon::new(to_ls(&c.points), vec![])));
        }
    }
    for (i, c) in closed.iter().enumerate() {
        if depths[i] % 2 == 1 {
            // le plus petit extérieur qui le contient
            let Some(&p) = c.points.first() else { continue };
            let owner = polys
                .iter_mut()
                .filter(|(j, _)| depths[*j] + 1 == depths[i] && closed[*j].contains(p))
                .min_by(|a, b| closed[a.0].signed_area().abs().total_cmp(&closed[b.0].signed_area().abs()));
            if let Some((_, poly)) = owner {
                poly.interiors_push(to_ls(&c.points));
            }
        }
    }
    polys.into_iter().map(|(_, p)| MultiPolygon::new(vec![p])).collect()
}

/// Oriente une boucle : sens trigonométrique si `ccw`, sinon horaire.
fn oriented(mut r: Vec<Vec2>, ccw: bool) -> Vec<Vec2> {
    if (ring_area(&r) > 0.0) != ccw {
        r.reverse();
    }
    r
}

/// Ordonne des éléments au plus proche voisin à partir de `start` (moins de déplacements à vide).
pub fn nearest_order<T>(items: Vec<T>, start: Vec2, key: impl Fn(&T) -> Vec2) -> Vec<T> {
    let mut rest: Vec<Option<T>> = items.into_iter().map(Some).collect();
    let mut out = Vec::with_capacity(rest.len());
    let mut here = start;
    while let Some((i, p)) = rest
        .iter()
        .enumerate()
        .filter_map(|(i, t)| t.as_ref().map(|t| (i, key(t))))
        .min_by(|a, b| (a.1 - here).length().total_cmp(&(b.1 - here).length()))
    {
        if let Some(t) = rest.get_mut(i).and_then(Option::take) {
            out.push(t);
        }
        here = p;
    }
    out
}

// ------------------------------------------------------------------ trajectoires

fn follow_ring(pen: &mut Pen, ring: &[Vec2], z: f64, cut: &Cut) {
    let Some(&start) = ring.first() else { return };
    pen.approach(start);
    pen.plunge(z, cut.plunge);
    for p in ring.iter().skip(1).chain(std::iter::once(&start)) {
        pen.feed(Vec3::new(p.x, p.y, z), cut.feed);
    }
}

fn follow_open(pen: &mut Pen, pts: &[Vec2], z: f64, cut: &Cut, reverse: bool) {
    let seq: Vec<Vec2> = if reverse { pts.iter().rev().copied().collect() } else { pts.to_vec() };
    let Some(&start) = seq.first() else { return };
    pen.approach(start);
    pen.plunge(z, cut.plunge);
    for p in seq.iter().skip(1) {
        pen.feed(Vec3::new(p.x, p.y, z), cut.feed);
    }
}

/// Un tracé de découpe : boucle de l'outil et ses ponts, ou tracé ouvert.
#[derive(Debug, Clone, PartialEq)]
enum Track {
    Open(Vec<Vec2>),
    Closed {
        /// Contour du dessin (pour y montrer les ponts).
        contour: Ring,
        ring: Ring,
        /// Ponts : (abscisse du milieu, demi-longueur où l'outil reste relevé).
        places: Vec<(f64, f64)>,
        /// Les `own` premiers sont ceux du parcours, les autres protègent les ponts des voisins.
        own: usize,
        /// Il y a de la chute d'un côté du trajet (faux sur le trait).
        waste: bool,
        way: Way,
    },
}

/// Fait commencer une boucle à l'abscisse `s`, ses ponts avec.
fn start_at(ring: &mut Ring, places: &mut [(f64, f64)], s: f64) {
    let l = ring.length();
    if l <= 1e-9 || s.abs() < 1e-9 {
        return;
    }
    *ring = ring.from(s);
    for p in places {
        p.0 = (p.0 - s).rem_euclid(l);
    }
}

/// Découpe préparée : trajets de l'outil et ponts, avant d'en tirer les mouvements.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfilePlan {
    tracks: Vec<Track>,
    cut: Cut,
    /// Profondeur du dessus des ponts (positive).
    top_depth: f64,
    lead: Lead,
}

impl ProfilePlan {
    /// Prépare la découpe. Chaque contour fermé est usiné du côté demandé (toutes les passes en
    /// profondeur avant de passer au suivant) ; les contours ouverts sont suivis sur le trait.
    /// En opposition, l'extérieur se parcourt dans le sens trigonométrique, l'intérieur en horaire.
    pub fn new(items: &[(&Contour, Side)], cut: &Cut, tabs: Option<&Tabs>, warnings: &mut Vec<String>) -> Self {
        let mut tracks = Vec::new();
        let (mut open, mut untied, mut small) = (0usize, 0usize, 0usize);
        // chaque pont placé à la main va au contour le plus proche
        let contours: Vec<Option<Ring>> = items.iter().map(|(c, _)| (c.closed && c.points.len() >= 3).then(|| Ring::new(c.points.clone()))).collect();
        let mut manual: Vec<Vec<Vec2>> = vec![Vec::new(); items.len()];
        let mut lost = 0usize;
        for p in tabs.and_then(|t| t.manual.as_deref()).unwrap_or_default() {
            let best = contours.iter().enumerate().filter_map(|(i, r)| r.as_ref().map(|r| (i, r.nearest(*p).1))).min_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((i, d)) if d <= MANUAL_REACH => manual[i].push(*p),
                _ => lost += 1,
            }
        }
        for (((c, side), contour), manual) in items.iter().zip(contours).zip(manual) {
            let Some(contour) = contour else {
                open += 1;
                tracks.push(Track::Open(c.points.clone()));
                continue;
            };
            let paths: Vec<Vec<Vec2>> = match side {
                Side::OnLine => vec![c.points.clone()],
                Side::Outside => outset(&c.points, cut.tool_radius + cut.leave),
                Side::Inside => rings(&inset(&ring_region(&c.points), cut.tool_radius + cut.leave)),
            };
            if paths.is_empty() {
                warnings.push(tf!("contour de {:.1} mm trop petit pour l'outil : ignoré", c.length()));
                continue;
            }
            let ccw = matches!(side, Side::Outside | Side::OnLine) != cut.climb;
            let first = tracks.len();
            for path in paths {
                tracks.push(Track::Closed {
                    contour: contour.clone(),
                    ring: Ring::new(oriented(path, ccw)),
                    places: Vec::new(),
                    own: 0,
                    waste: *side != Side::OnLine,
                    way: Way::default(),
                });
            }
            let Some(t) = tabs else { continue };
            let half = t.half(cut.tool_radius);
            if t.manual.is_some() {
                if manual.is_empty() {
                    untied += 1;
                }
                for p in manual {
                    let best = tracks[first..]
                        .iter_mut()
                        .filter_map(|k| if let Track::Closed { ring, places, own, .. } = k { Some((ring.nearest(p), places, own)) } else { None })
                        .min_by(|a, b| a.0.1.total_cmp(&b.0.1));
                    if let Some(((s, _), places, own)) = best {
                        places.push((s, half));
                        *own += 1;
                    }
                }
                continue;
            }
            for k in &mut tracks[first..] {
                let Track::Closed { ring, places, own, .. } = k else { continue };
                // trou entièrement réduit en copeaux : pas de chute à retenir
                if *side == Side::Inside && inset(&ring_region(&ring.pts), cut.tool_radius).0.is_empty() {
                    continue;
                }
                *places = t
                    .count
                    .map_or_else(|| auto_places(ring, half, t.spacing), |n| counted_places(ring, half, n))
                    .into_iter()
                    .map(|s| (s, half))
                    .collect();
                *own = places.len();
                if places.is_empty() {
                    small += 1;
                }
            }
        }
        if tabs.is_some() {
            for (n, what) in [
                (open, t!("tracé(s) ouvert(s) : pas de pont dessus")),
                (untied, t!("contour(s) sans pont : la pièce sera libre à la dernière passe")),
                (small, t!("contour(s) trop petit(s) pour un pont : la pièce sera libre à la dernière passe")),
                (lost, t!("pont(s) loin de tout contour (dessin modifié ?) : ignoré(s)")),
            ] {
                if n > 0 {
                    warnings.push(format!("{n} {what}"));
                }
            }
        }
        Self { tracks, cut: *cut, top_depth: tabs.map_or(f64::INFINITY, |t| t.top_depth.max(0.0)), lead: Lead::default() }
    }

    /// Ponts du parcours : (point sur le contour du dessin, point sur le trajet de l'outil).
    pub fn tabs(&self) -> Vec<(Vec2, Vec2)> {
        let mut out = Vec::new();
        for t in &self.tracks {
            if let Track::Closed { contour, ring, places, own, .. } = t {
                for (s, _) in places.iter().take(*own) {
                    let q = ring.point(*s);
                    out.push((contour.point(contour.nearest(q).0), q));
                }
            }
        }
        out
    }

    /// Profondeur du dessus des ponts (infinie sans pont).
    pub fn top_depth(&self) -> f64 {
        self.top_depth
    }

    /// Protège les ponts d'autres découpes (copies voisines, autre parcours) : là où l'outil
    /// passerait dans la matière d'un pont de milieu `points`, il se relève aussi. `other_radius` :
    /// rayon de l'outil qui a fait ces ponts. Renvoie le nombre de passages relevés.
    pub fn guard(&mut self, points: &[Vec2], width: f64, other_radius: f64, top_depth: f64) -> usize {
        let half = width / 2.0 + self.cut.tool_radius;
        let reach = self.cut.tool_radius + other_radius - 1e-3;
        let mut added = 0;
        for t in &mut self.tracks {
            let Track::Closed { ring, places, .. } = t else { continue };
            for p in points {
                let (s, d) = ring.nearest(*p);
                if d < reach && !places.iter().any(|(c, h)| gap(*c, s, ring.length()) < 1e-3 && *h >= half - 1e-9) {
                    places.push((s, half));
                    added += 1;
                }
            }
        }
        if added > 0 {
            self.top_depth = self.top_depth.min(top_depth.max(0.0));
        }
        added
    }

    /// Choisit le départ de chaque contour, son entrée et sa sortie, une fois tous les ponts
    /// placés. `keep` : contours à ne pas entamer (la pièce et ses voisines).
    pub fn lead(&mut self, lead: &Lead, keep: &[Contour], warnings: &mut Vec<String>) {
        self.lead = lead.clone();
        self.relieve();
        if lead.is_plain() {
            return;
        }
        let cut = self.cut;
        let reach = cut.tool_radius - 0.02;
        let keep: Vec<(Vec2, Vec2, Ring)> = keep
            .iter()
            .filter(|c| c.closed && c.points.len() >= 3)
            .map(|c| {
                let (lo, hi) = c
                    .points
                    .iter()
                    .fold((c.points[0], c.points[0]), |(a, b), p| (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y))));
                (lo, hi, Ring::new(c.points.clone()))
            })
            .collect();
        let room = |p: Vec2| {
            keep.iter()
                .all(|(lo, hi, r)| p.x < lo.x - reach || p.y < lo.y - reach || p.x > hi.x + reach || p.y > hi.y + reach || r.nearest(p).1 >= reach)
        };
        let mut tight = 0usize;
        for t in &mut self.tracks {
            let Track::Closed { contour, ring, places, waste, way, .. } = t else { continue };
            let wanted = lead
                .starts
                .iter()
                .map(|p| (*p, contour.nearest(*p).1))
                .filter(|(_, d)| *d <= MANUAL_REACH)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(p, _)| ring.nearest(p).0);
            let (s, w) = choose(ring, lead, &cut, wanted, places, *waste, &room);
            tight += usize::from(*waste && w.entry != lead.entry);
            start_at(ring, places, s);
            *way = w;
        }
        if tight > 0 {
            warnings.push(tf!("{tight} contour(s) sans place pour l'arc d'entrée : descente en rampe le long du contour"));
        }
    }

    /// Ajoute les dégagements d'angle aux boucles ; les ponts restent à leur place.
    fn relieve(&mut self) {
        let reach = self.cut.tool_radius + self.cut.leave;
        for t in &mut self.tracks {
            let Track::Closed { ring, places, waste: true, .. } = t else { continue };
            let mut pts = ring.pts.clone();
            if relieve(&mut pts, &self.lead.corners, reach) > 0 {
                let new = Ring::new(pts);
                for p in places {
                    p.0 = new.nearest(ring.point(p.0)).0;
                }
                *ring = new;
            }
        }
    }

    /// Finition : mêmes départs que l'ébauche `first`, dans la saignée qu'elle a ouverte.
    /// `side` : les flancs seuls, déjà dégagés sur toute la hauteur.
    pub fn lead_like(&mut self, first: &Self, side: bool) {
        self.lead = first.lead.clone();
        self.relieve();
        if self.lead.is_plain() {
            return;
        }
        let reach = (first.cut.leave - self.cut.leave).abs() + 0.5;
        for t in &mut self.tracks {
            let Track::Closed { ring, places, way, .. } = t else { continue };
            let same = first
                .tracks
                .iter()
                .filter_map(|f| if let Track::Closed { ring: r, way, .. } = f { Some((ring.nearest(r.point(0.0)), *way)) } else { None })
                .min_by(|a, b| a.0.1.total_cmp(&b.0.1));
            let Some(((s, _), w)) = same.filter(|((_, d), _)| *d <= reach) else { continue };
            start_at(ring, places, s);
            let entry = match w.entry {
                Entry::Arc | Entry::Helix if side => Entry::Arc,
                _ if side => Entry::Plunge,
                e => e,
            };
            *way = Way { entry, ..w };
        }
    }

    /// Points de départ des contours fermés, ramenés sur le dessin.
    pub fn starts(&self) -> Vec<Vec2> {
        self.tracks
            .iter()
            .filter_map(|t| if let Track::Closed { contour, ring, .. } = t { Some(contour.point(contour.nearest(ring.point(0.0)).0)) } else { None })
            .collect()
    }

    /// Mouvements de la découpe.
    pub fn steps(&self, h: Heights, warnings: &mut Vec<String>) -> Vec<Step> {
        self.steps_beside(h, &[], warnings)
    }

    /// Mouvements d'une copie de la découpe quand celles décalées de `done` sont déjà faites : là où
    /// les deux trajets se confondent, la saignée existe, l'outil n'y repasse pas.
    pub fn steps_beside(&self, h: Heights, done: &[Vec2], warnings: &mut Vec<String>) -> Vec<Step> {
        let cut_before: Vec<(&Ring, Vec2)> = self
            .tracks
            .iter()
            .filter_map(|t| if let Track::Closed { ring, .. } = t { Some(ring) } else { None })
            .flat_map(|r| done.iter().map(move |o| (r, *o)))
            .collect();
        let mut pen = Pen::new(h);
        let cut = &self.cut;
        let levels = depth_levels(cut.start_depth, cut.end_depth, cut.stepdown);
        for t in &self.tracks {
            match t {
                Track::Open(points) => {
                    for (k, d) in levels.iter().enumerate() {
                        follow_open(&mut pen, points, -d, cut, k % 2 == 1);
                    }
                }
                Track::Closed { ring, places, way, .. } => {
                    let tabbed = Tabbed::new(ring, places).unwrap_or_else(|| {
                        warnings.push(t!("ponts trop nombreux : ils couvrent tout un contour, qui sera découpé sans pont").to_owned());
                        Tabbed::plain(ring)
                    });
                    let whole = |p: &[(f64, f64)]| p.len() == 1 && p[0].0 <= 1e-6 && p[0].1 >= ring.length() - 1e-6;
                    for part in tabbed.parts(&cut_before, cut) {
                        // trajet partagé avec une voisine : on n'en fait qu'un morceau, sans arc
                        if !self.lead.is_plain() && whole(&part) && (tabbed.ring().point(0.0) - ring.point(0.0)).length() < 1e-6 {
                            follow_levels(&mut pen, &tabbed, &levels, -self.top_depth, cut, &self.lead, *way);
                            continue;
                        }
                        for d in &levels {
                            for p in &part {
                                tabbed.follow_part(&mut pen, *p, -d, -self.top_depth, cut);
                            }
                        }
                    }
                }
            }
        }
        pen.lift();
        pen.steps
    }
}

/// Un pont posé à la main plus loin que cela de tout contour est ignoré (mm).
const MANUAL_REACH: f64 = 5.0;

fn ring_region(r: &[Vec2]) -> MultiPolygon<f64> {
    MultiPolygon::new(vec![Polygon::new(to_ls(r), vec![])])
}

/// Découpe de contours sans pont (voir [`ProfilePlan`]).
pub fn profile(h: Heights, items: &[(&Contour, Side)], cut: &Cut, warnings: &mut Vec<String>) -> Vec<Step> {
    ProfilePlan::new(items, cut, None, warnings).steps(h, warnings)
}

/// Le segment `a`-`b` reste-t-il dans la région, sans couper de bord ? Longer un bord est permis.
fn stays_inside(rings: &[Vec<Vec2>], a: Vec2, b: Vec2) -> bool {
    let d = b - a;
    if d.length() < 1e-9 {
        return true;
    }
    let mid = a + d * 0.5;
    let (mut inside, mut on_edge) = (false, false);
    for r in rings {
        for i in 0..r.len() {
            let (p, q) = (r[i], r[(i + 1) % r.len()]);
            if (p.y > mid.y) != (q.y > mid.y) && mid.x < p.x + (mid.y - p.y) / (q.y - p.y) * (q.x - p.x) {
                inside = !inside;
            }
            let e = q - p;
            let l = e.length();
            if l > 1e-12 {
                let along = (mid - p).dot(e) / l;
                on_edge |= (-1e-6..=l + 1e-6).contains(&along) && (mid - p).cross(e).abs() / l < 1e-6;
            }
            let det = d.cross(e);
            if det.abs() > 1e-9 * d.length() * l {
                let (t, u) = ((p - a).cross(e) / det, (p - a).cross(d) / det);
                if (1e-6..=1.0 - 1e-6).contains(&t) && (0.0..=1.0).contains(&u) {
                    return false;
                }
            }
        }
    }
    inside || on_edge
}

/// Lignes parallèles qui couvrent une région, enchaînées en aller-retour : chaque chaîne se suit
/// sans relever l'outil ni quitter la région.
pub(crate) fn raster(region: &MultiPolygon<f64>, step: f64, angle: f64) -> Vec<Vec<Vec2>> {
    let (s, c) = angle.to_radians().sin_cos();
    let turn = |p: Vec2| Vec2::new(p.x * c + p.y * s, p.y * c - p.x * s);
    let back = |p: Vec2| Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c);
    let rs: Vec<Vec<Vec2>> = rings(region).into_iter().map(|r| r.into_iter().map(turn).collect()).collect();
    let ys = || rs.iter().flatten().map(|p| p.y);
    let (lo, hi) = (ys().fold(f64::INFINITY, f64::min), ys().fold(f64::NEG_INFINITY, f64::max));
    if hi <= lo || step <= 1e-3 {
        return Vec::new();
    }
    let n = ((hi - lo) / step).ceil().clamp(1.0, 20_000.0) as usize;
    let pitch = (hi - lo) / n as f64;
    let mut chains: Vec<(usize, Vec<Vec2>)> = Vec::new();
    for k in 0..n {
        let y = lo + (k as f64 + 0.5) * pitch;
        let mut xs: Vec<f64> = Vec::new();
        for r in &rs {
            for i in 0..r.len() {
                let (p, q) = (r[i], r[(i + 1) % r.len()]);
                if (p.y > y) != (q.y > y) {
                    xs.push(p.x + (y - p.y) / (q.y - p.y) * (q.x - p.x));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for w in xs.as_chunks::<2>().0 {
            let (a, b) = (Vec2::new(w[0], y), Vec2::new(w[1], y));
            // suite d'une chaîne arrêtée à la ligne d'avant, par le bout le plus proche
            let next = chains.iter_mut().filter(|(l, _)| *l + 1 == k).find_map(|(l, pts)| {
                let end = *pts.last()?;
                let (a, b) = if (a - end).length() <= (b - end).length() { (a, b) } else { (b, a) };
                stays_inside(&rs, end, a).then_some((l, pts, a, b))
            });
            match next {
                Some((l, pts, a, b)) => {
                    pts.extend([a, b]);
                    *l = k;
                }
                None => chains.push((k, vec![a, b])),
            }
        }
    }
    chains.into_iter().map(|(_, pts)| pts.into_iter().map(back).collect()).collect()
}

/// Le point est-il dans la région délimitée par `rings`, à deux centièmes près au bord ?
pub(crate) fn contains(rings: &[Vec<Vec2>], p: Vec2) -> bool {
    let mut inside = false;
    for r in rings {
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
            let e = b - a;
            let t = ((p - a).dot(e) / e.dot(e).max(1e-18)).clamp(0.0, 1.0);
            if (a + e * t - p).length() < 0.02 {
                return true;
            }
        }
    }
    inside
}

/// Finition des flancs d'une poche : un tour du bord et des îlots, à la cote. `cleared` : le milieu
/// est déjà vidé, l'outil peut y descendre droit.
pub fn pocket_walls(h: Heights, regions: &[MultiPolygon<f64>], cut: &Cut, lead: &Lead, cleared: bool) -> Vec<Step> {
    let mut pen = Pen::new(h);
    let levels = depth_levels(cut.start_depth, cut.end_depth, cut.stepdown);
    let lead = match lead.entry {
        Entry::Plunge => lead.clone(),
        _ if cleared => Lead { entry: Entry::Arc, ..lead.clone() },
        e => Lead { entry: if e == Entry::Arc { Entry::Helix } else { e }, ..lead.clone() },
    };
    for region in regions {
        let area = inset(region, cut.tool_radius + cut.leave);
        let edges = rings(&area);
        for mut r in walls(&area, cut.climb) {
            relieve(&mut r, &lead.corners, cut.tool_radius + cut.leave);
            if lead.is_plain() {
                for d in &levels {
                    follow_ring(&mut pen, &r, -d, cut);
                }
                continue;
            }
            let ring = Ring::new(r);
            let wanted = lead
                .starts
                .iter()
                .map(|p| ring.nearest(*p))
                .filter(|(_, d)| *d <= MANUAL_REACH + cut.tool_radius)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|x| x.0);
            let (s, way) = choose(&ring, &lead, cut, wanted, &[], true, &|p| contains(&edges, p));
            follow_levels(&mut pen, &Tabbed::plain(&ring.from(s)), &levels, f64::NEG_INFINITY, cut, &lead, way);
        }
    }
    pen.lift();
    pen.steps
}

/// Vide une poche passage après passage, sans relever l'outil quand il peut aller tout droit d'un
/// passage au suivant.
struct Clear<'a> {
    edges: Vec<Vec<Vec2>>,
    cut: &'a Cut,
    lead: &'a Lead,
    /// Descentes faites tout droit faute de place.
    straight: usize,
}

impl Clear<'_> {
    /// Suit `path` à la profondeur `d` ; `above` : profondeur déjà atteinte, vidée si `cleared`.
    fn follow(&mut self, pen: &mut Pen, path: &[Vec2], (above, d, cleared): (f64, f64, bool)) {
        let Some(&p) = path.first() else { return };
        let here = pen.position().filter(|q| (q.z + d).abs() < 1e-6);
        match here {
            Some(q) if stays_inside(&self.edges, q.xy(), p) => pen.feed(Vec3::new(p.x, p.y, -d), self.cut.feed),
            _ => {
                let edges = &self.edges;
                if !enter_pocket(pen, path, (above, d, cleared), self.cut, self.lead, &|p| contains(edges, p)) {
                    self.straight += 1;
                }
            }
        }
        for p in &path[1..] {
            pen.feed(Vec3::new(p.x, p.y, -d), self.cut.feed);
        }
    }

    /// Tour complet, commencé au plus près de l'outil s'il est déjà à la profondeur.
    fn around(&mut self, pen: &mut Pen, ring: &[Vec2], z: (f64, f64, bool)) {
        let near = pen.position().filter(|q| (q.z + z.1).abs() < 1e-6).map(|q| q.xy());
        let k = near.and_then(|q| (0..ring.len()).min_by(|a, b| (ring[*a] - q).length().total_cmp(&(ring[*b] - q).length()))).unwrap_or(0);
        let path: Vec<Vec2> = (0..=ring.len()).map(|i| ring[(k + i) % ring.len()]).collect();
        self.follow(pen, &path, z);
    }
}

/// Poche : vide l'intérieur des régions par passages espacés de `stepover`, en laissant `cut.leave`
/// contre le bord. `lead` : façon de descendre ; sans lui, l'outil se relève et plonge droit à
/// chaque tour.
#[allow(clippy::too_many_arguments)]
pub fn pocket(
    h: Heights,
    regions: &[MultiPolygon<f64>],
    cut: &Cut,
    stepover: f64,
    clearing: Clearing,
    lead: Option<&Lead>,
    warnings: &mut Vec<String>,
) -> Vec<Step> {
    let mut pen = Pen::new(h);
    let levels = depth_levels(cut.start_depth, cut.end_depth, cut.stepdown);
    let step = if stepover > 1e-3 { stepover.min(cut.tool_radius * 2.0) } else { cut.tool_radius };
    let (mut too_small, mut straight) = (0usize, 0usize);
    for region in regions {
        let area = inset(region, cut.tool_radius + cut.leave);
        let mut outer = walls(&area, cut.climb);
        if outer.is_empty() {
            too_small += 1;
            continue;
        }
        for r in &mut outer {
            relieve(r, lead.map_or(&[], |l| l.corners.as_slice()), cut.tool_radius + cut.leave);
        }
        // passages d'une passe, dans l'ordre : lignes puis tours
        let mut lines: Vec<Vec<Vec2>> = Vec::new();
        let mut turns: Vec<Vec<Vec2>> = Vec::new();
        if let Clearing::Raster { angle } = clearing {
            lines = raster(&area, step, angle);
            turns = outer;
        } else {
            let mut layers = vec![outer];
            for k in 1..=2000 {
                let r = walls(&inset(region, cut.tool_radius + cut.leave + f64::from(k) * step), cut.climb);
                if r.is_empty() {
                    break;
                }
                layers.push(r);
            }
            turns.extend(layers.into_iter().rev().flatten());
        }
        if let Some(lead) = lead {
            let mut c = Clear { edges: rings(&area), cut, lead, straight: 0 };
            let mut above = cut.start_depth.max(0.0);
            for (k, d) in levels.iter().enumerate() {
                for l in &lines {
                    c.follow(&mut pen, l, (above, *d, k > 0));
                }
                for r in &turns {
                    c.around(&mut pen, r, (above, *d, k > 0));
                }
                above = *d;
            }
            straight += usize::from(c.straight > 0);
        } else {
            for d in &levels {
                for l in &lines {
                    follow_open(&mut pen, l, -d, cut, false);
                }
                for r in &turns {
                    follow_ring(&mut pen, r, -d, cut);
                }
            }
        }
        pen.lift();
    }
    if too_small > 0 {
        warnings.push(tf!("{too_small} poche(s) plus étroite(s) que l'outil (avec la surépaisseur) : ignorée(s)"));
    }
    if straight > 0 {
        warnings.push(tf!("{straight} poche(s) trop petite(s) pour descendre en pente : plongée droite"));
    }
    pen.lift();
    pen.steps
}

/// Perçage en plongée à chaque point, avec débourrage tous les `peck` mm (0 = d'une traite).
/// `start` : profondeur déjà creusée ; l'outil y descend quand même en plongée lente.
pub fn drill(h: Heights, points: &[Vec2], start: f64, depth: f64, peck: f64, plunge: f64) -> Vec<Step> {
    let levels = if peck > 1e-3 { depth_levels(start.max(0.0), depth, peck) } else { vec![depth] };
    drill_levels(h, points, &levels, Retreat::Clear { above: 0.5 }, plunge)
}

/// Ce que fait le foret entre deux pénétrations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Retreat {
    /// Débourrage : il sort du trou, puis redescend vite à `above` mm du fond.
    Clear { above: f64 },
    /// Brise-copeaux : il recule de `back` mm sur place.
    Break { back: f64 },
}

/// Perçage par pénétrations successives jusqu'aux profondeurs `levels` (positives).
pub fn drill_levels(h: Heights, points: &[Vec2], levels: &[f64], retreat: Retreat, plunge: f64) -> Vec<Step> {
    let mut pen = Pen::new(h);
    for &p in points {
        pen.approach(p);
        let mut done: Option<f64> = None;
        for &next in levels {
            match (done, retreat) {
                (Some(d), Retreat::Clear { above }) => {
                    pen.up_to(h.clear_z);
                    pen.rapid_down_to(-(d - above.max(0.0)).max(0.0));
                }
                (Some(d), Retreat::Break { back }) => pen.up_to((back.max(0.0) - d).min(h.clear_z)),
                (None, _) => {}
            }
            pen.plunge(-next, plunge);
            done = Some(next);
        }
        pen.up_to(h.clear_z);
    }
    pen.lift();
    pen.steps
}

/// Surfaçage : dresse une région entière en lignes à `angle` degrés, sans tour de bord. Le centre
/// de l'outil va jusqu'aux bords de la région.
pub fn surface(h: Heights, region: &Region, cut: &Cut, stepover: f64, angle: f64) -> Vec<Step> {
    let mut pen = Pen::new(h);
    let lines = raster(region, stepover.clamp(0.05, (cut.tool_radius * 2.0).max(0.05)), angle);
    for (k, d) in depth_levels(cut.start_depth, cut.end_depth, cut.stepdown).iter().enumerate() {
        // une passe sur deux repart de là où la précédente a fini
        for l in &lines {
            follow_open(&mut pen, l, -d, cut, k % 2 == 1 && lines.len() == 1);
        }
    }
    pen.lift();
    pen.steps
}

/// Gravure sur le trait (passes successives en profondeur).
pub fn engrave(h: Heights, contours: &[&Contour], cut: &Cut) -> Vec<Step> {
    let mut pen = Pen::new(h);
    let levels = depth_levels(cut.start_depth, cut.end_depth, cut.stepdown);
    for c in contours {
        for (k, d) in levels.iter().enumerate() {
            if c.closed {
                follow_ring(&mut pen, &c.points, -d, cut);
            } else {
                follow_open(&mut pen, &c.points, -d, cut, k % 2 == 1);
            }
        }
    }
    pen.lift();
    pen.steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Move;

    fn pocket(h: Heights, regions: &[MultiPolygon<f64>], cut: &Cut, stepover: f64, clearing: Clearing, warnings: &mut Vec<String>) -> Vec<Step> {
        super::pocket(h, regions, cut, stepover, clearing, None, warnings)
    }

    const H: Heights = Heights { safe_z: 10.0, clear_z: 1.0, travel_z: 10.0 };

    fn square(x0: f64, y0: f64, s: f64) -> Contour {
        Contour { points: vec![Vec2::new(x0, y0), Vec2::new(x0 + s, y0), Vec2::new(x0 + s, y0 + s), Vec2::new(x0, y0 + s)], closed: true }
    }

    fn circle(c: Vec2, r: f64) -> Contour {
        Contour {
            points: (0..72).map(|i| c + Vec2::new((i as f64 * 5f64.to_radians()).cos(), (i as f64 * 5f64.to_radians()).sin()) * r).collect(),
            closed: true,
        }
    }

    fn cut(r: f64, end: f64, step: f64) -> Cut {
        Cut { tool_radius: r, start_depth: 0.0, end_depth: end, stepdown: step, feed: 800.0, plunge: 300.0, climb: false, leave: 0.0 }
    }

    fn feeds(steps: &[Step]) -> Vec<Vec3> {
        steps.iter().filter_map(|s| if let Step::Move(Move::Feed(p, _)) = s { Some(*p) } else { None }).collect()
    }

    #[test]
    fn outside_profile_keeps_tool_radius_from_the_part() {
        let sq = square(0.0, 0.0, 20.0);
        let mut w = Vec::new();
        let steps = profile(H, &[(&sq, Side::Outside)], &cut(1.5, 6.0, 3.0), &mut w);
        let f = feeds(&steps);
        assert!(w.is_empty());
        // aucun point à moins du rayon de l'outil du carré, tous à ~1,5 mm
        for p in f.iter().filter(|p| p.z < 0.0) {
            let dx = (-p.x).max(p.x - 20.0).max(0.0);
            let dy = (-p.y).max(p.y - 20.0).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt();
            assert!((dist - 1.5).abs() < 0.05, "point {p:?} à {dist} mm");
        }
        assert!(f.iter().any(|p| p.z == -3.0) && f.iter().any(|p| p.z == -6.0));
        assert!(matches!(steps.last(), Some(Step::Move(Move::Rapid(p))) if p.z == 10.0));
    }

    fn tabs(manual: Option<Vec<Vec2>>) -> Tabs {
        Tabs { width: 4.0, top_depth: 4.0, spacing: 50.0, count: None, manual }
    }

    /// Vrai si l'outil (rayon `r`) descend sous `z` en enlevant de la matière au point `p`.
    fn cuts_at(steps: &[Step], p: Vec2, r: f64, z: f64) -> bool {
        let mut pos: Option<Vec3> = None;
        steps.iter().any(|s| {
            let Step::Move(m) = s else { return false };
            let (q, from) = (m.target(), pos.replace(m.target()));
            let Some(a) = from else { return false };
            (0..=200).any(|i| {
                let c = a + (q - a) * (f64::from(i) / 200.0);
                c.z < z - 1e-6 && (c.xy() - p).length() < r - 1e-6
            })
        })
    }

    #[test]
    fn tabs_leave_the_asked_width_of_material() {
        let sq = square(0.0, 0.0, 40.0);
        let mut w = Vec::new();
        let plan = ProfilePlan::new(&[(&sq, Side::Outside)], &cut(1.5, 6.0, 2.0), Some(&tabs(Some(vec![Vec2::new(20.0, 0.0)]))), &mut w);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(plan.tabs().len(), 1);
        assert!((plan.tabs()[0].0 - Vec2::new(20.0, 0.0)).length() < 1e-6);
        let steps = plan.steps(H, &mut w);
        // 4 mm de matière intacts dans le trait de coupe, sous le dessus du pont
        for x in [18.0, 20.0, 22.0] {
            assert!(!cuts_at(&steps, Vec2::new(x, -1.5), 1.5, -4.0), "matière enlevée à x = {x}");
        }
        assert!(cuts_at(&steps, Vec2::new(17.5, -1.5), 1.5, -4.0) && cuts_at(&steps, Vec2::new(22.5, -1.5), 1.5, -4.0));
        assert!(cuts_at(&steps, Vec2::new(20.0, -1.5), 1.5, -3.9));
        assert!(cuts_at(&steps, Vec2::new(20.0, 41.5), 1.5, -5.9));
    }

    #[test]
    fn tabs_are_placed_or_explained() {
        let (sq, tiny, hole) = (square(0.0, 0.0, 40.0), square(80.0, 0.0, 0.5), circle(Vec2::new(20.0, 20.0), 2.5));
        let mut w = Vec::new();
        let plan = ProfilePlan::new(&[(&sq, Side::Outside)], &cut(1.5, 6.0, 2.0), Some(&tabs(None)), &mut w);
        assert_eq!(plan.tabs().len(), 4);
        assert!(w.is_empty(), "{w:?}");
        let _ = ProfilePlan::new(&[(&tiny, Side::Outside)], &cut(0.5, 6.0, 2.0), Some(&tabs(None)), &mut w);
        assert!(w.iter().any(|m| m.contains("trop petit")), "{w:?}");
        // trou réduit en copeaux : ni pont ni remarque
        w.clear();
        let p = ProfilePlan::new(&[(&hole, Side::Inside)], &cut(1.5, 6.0, 2.0), Some(&tabs(None)), &mut w);
        assert!(p.tabs().is_empty() && w.is_empty(), "{w:?}");
        // pont loin de tout, contour laissé sans pont
        let p = ProfilePlan::new(&[(&sq, Side::Outside)], &cut(1.5, 6.0, 2.0), Some(&tabs(Some(vec![Vec2::new(200.0, 0.0)]))), &mut w);
        assert!(p.tabs().is_empty());
        assert_eq!(w.len(), 2, "{w:?}");
    }

    #[test]
    fn a_neighbour_cut_spares_the_tab() {
        let (a, b) = (square(0.0, 0.0, 40.0), square(43.0, 0.0, 40.0));
        let mut w = Vec::new();
        let c = cut(1.5, 6.0, 2.0);
        let pa = ProfilePlan::new(&[(&a, Side::Outside)], &c, Some(&tabs(Some(vec![Vec2::new(40.0, 10.0)]))), &mut w);
        let mut pb = ProfilePlan::new(&[(&b, Side::Outside)], &c, None, &mut w);
        let mid = Vec2::new(41.5, 10.0);
        assert!(cuts_at(&pb.steps(H, &mut w), mid, 1.5, -4.0));
        let pts: Vec<Vec2> = pa.tabs().into_iter().map(|t| t.1).collect();
        assert_eq!(pb.guard(&pts, 4.0, 1.5, pa.top_depth()), 1);
        assert!(!cuts_at(&pb.steps(H, &mut w), mid, 1.5, -4.0));
        assert!(pb.tabs().is_empty());
        assert_eq!(pb.guard(&pts, 4.0, 1.5, pa.top_depth()), 0);
    }

    #[test]
    fn inside_profile_and_orientation() {
        let sq = square(0.0, 0.0, 20.0);
        let mut w = Vec::new();
        let f = feeds(&profile(H, &[(&sq, Side::Inside)], &cut(1.5, 1.0, 1.0), &mut w));
        assert!(f.iter().all(|p| p.x >= 1.49 && p.x <= 18.51 && p.y >= 1.49 && p.y <= 18.51));
        let ring: Vec<Vec2> = f.iter().filter(|p| p.z < 0.0).map(|p| p.xy()).collect();
        assert!(ring_area(&ring) < 0.0, "intérieur en opposition = horaire");
    }

    #[test]
    fn pocket_clears_a_counterbore() {
        // lamage du projet OSB : cercle R3,25, fraise Ø3,175, surépaisseur 0,5
        let c = circle(Vec2::new(16.0, 18.0), 3.25);
        let regs = regions(&[&c]);
        let mut w = Vec::new();
        let f = feeds(&pocket(H, &regs, &Cut { leave: 0.5, ..cut(1.5875, 3.5, 2.54) }, 1.587, Clearing::Rings, &mut w));
        assert!(w.is_empty(), "{w:?}");
        let max_r = f.iter().map(|p| (p.xy() - Vec2::new(16.0, 18.0)).length()).fold(0.0, f64::max);
        assert!((max_r - (3.25 - 1.5875 - 0.5)).abs() < 0.05, "anneau à {max_r}");
        assert!(f.iter().any(|p| p.z == -2.54) && f.iter().any(|p| p.z == -3.5));
        // trop petit
        let tiny = circle(Vec2::new(0.0, 0.0), 1.0);
        let mut w = Vec::new();
        assert!(feeds(&pocket(H, &regions(&[&tiny]), &cut(1.5875, 1.0, 1.0), 1.0, Clearing::Rings, &mut w)).is_empty());
        assert_eq!(w.len(), 1);
    }

    /// Toute la poche est vidée, sans toucher le bord ni l'îlot, quel que soit l'angle.
    #[test]
    fn raster_pocket_clears_everything_and_spares_the_island() {
        let (outer, island) = (square(0.0, 0.0, 30.0), square(12.0, 12.0, 6.0));
        let regs = regions(&[&outer, &island]);
        for angle in [0.0, 30.0, 45.0, 90.0] {
            let mut w = Vec::new();
            let steps = pocket(H, &regs, &cut(1.5, 1.0, 1.0), 1.5, Clearing::Raster { angle }, &mut w);
            assert!(w.is_empty(), "{w:?}");
            // une reprise (deux points à Z10) de part et d'autre de l'îlot et à ses coins, pas à
            // chacune des 18 lignes et plus
            let lifts = steps.iter().filter(|s| matches!(s, Step::Move(Move::Rapid(p)) if p.z == 10.0)).count();
            assert!(lifts <= 20, "{lifts} remontées à {angle} degrés");
            for p in [
                Vec2::new(0.1, 15.0),
                Vec2::new(15.0, 29.9),
                Vec2::new(11.9, 15.0),
                Vec2::new(5.0, 5.0),
                Vec2::new(25.0, 13.0),
                Vec2::new(15.0, 18.1),
            ] {
                assert!(cuts_at(&steps, p, 1.5, 0.0), "matière restée en {p:?} à {angle} degrés");
            }
            for p in [
                Vec2::new(-0.02, 15.0),
                Vec2::new(15.0, 30.02),
                Vec2::new(12.02, 15.0),
                Vec2::new(17.98, 15.0),
                Vec2::new(15.0, 12.02),
                Vec2::new(15.0, 15.0),
            ] {
                assert!(!cuts_at(&steps, p, 1.5, 0.0), "bord entamé en {p:?} à {angle} degrés");
            }
        }
    }

    #[test]
    fn climb_turns_the_other_way_around_islands() {
        let (outer, island) = (square(0.0, 0.0, 30.0), square(12.0, 12.0, 6.0));
        let regs = regions(&[&outer, &island]);
        let sides = |climb: bool| {
            let w = walls(&inset(&regs[0], 1.5), climb);
            w.iter().map(|r| ring_area(r) > 0.0).collect::<Vec<_>>()
        };
        assert_eq!(sides(false), [false, true]);
        assert_eq!(sides(true), [true, false]);
        assert_eq!(feeds(&pocket_walls(H, &regs, &cut(1.5, 4.0, 4.0), &Lead::default(), true)).iter().filter(|p| p.z < 0.0 && p.z > -4.0).count(), 0);
    }

    #[test]
    fn the_small_tool_only_cleans_what_the_big_one_left() {
        // carré de 40 vidé en Ø 10 : il reste les quatre coins
        let c = square(0.0, 0.0, 40.0);
        let r = rest(&regions(&[&c])[0], 5.0, 1.0);
        assert_eq!(r.0.len(), 4);
        let s = pocket(H, &[r], &cut(1.0, 1.0, 1.0), 0.8, Clearing::Rings, &mut Vec::new());
        let p = feeds(&s);
        assert!(!p.is_empty());
        for q in &p {
            assert!((q.x - 20.0).abs() > 8.0 && (q.y - 20.0).abs() > 8.0, "milieu repris : {q:?}");
            assert!(q.x > 0.99 && q.x < 39.01 && q.y > 0.99 && q.y < 39.01, "hors de la poche : {q:?}");
        }
        // toute la matière laissée est couverte, sauf l'arrondi de la petite fraise
        for k in 1..40 {
            let t = f64::from(k) * 0.05;
            let m = Vec2::new(0.4 + t * 0.7, 0.4 + t * 0.7);
            if (m - Vec2::new(5.0, 5.0)).length() > 5.0 {
                assert!(p.windows(2).any(|w| Ring::new(vec![w[0].xy(), w[1].xy()]).nearest(m).1 < 1.01), "{m:?} oublié");
            }
        }
        // rien à reprendre dans un disque, tout à faire là où la grosse fraise n'entre pas
        assert!(rest(&regions(&[&circle(Vec2::ZERO, 20.0)])[0], 5.0, 1.0).0.is_empty());
        let slot = regions(&[&square(0.0, 0.0, 6.0)]);
        assert_eq!(rest(&slot[0], 5.0, 1.0), slot[0]);
    }

    #[test]
    fn a_plug_and_its_socket_share_their_corners() {
        // un L et son ajour : angles rentrants et sortants des deux côtés
        let l = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (20.0, 20.0), (20.0, 40.0), (0.0, 40.0)];
        let l = Contour { points: l.iter().map(|p| Vec2::new(p.0, p.1)).collect(), closed: true };
        let e = emboiter(&[l, square(5.0, 5.0, 8.0)], 1.5, 0.1, true, 1.0);
        assert_eq!((e.empreinte.len(), e.piece.len(), e.ajours.len(), e.epaulement.len(), e.perdu.len()), (2, 1, 1, 1, 0));
        // le coin est arrondi au rayon de la fraise, le creux de l'angle rentrant aussi
        let pres = |c: &Contour, x: f64, y: f64| c.points.iter().map(|p| (*p - Vec2::new(x, y)).length()).fold(f64::MAX, f64::min);
        let attendu = 1.515 * (std::f64::consts::SQRT_2 - 1.0);
        for (x, y) in [(0.0, 0.0), (20.0, 20.0)] {
            assert!((pres(&e.empreinte[0], x, y) - attendu).abs() < 0.03, "{} {attendu}", pres(&e.empreinte[0], x, y));
        }
        // jeu régulier de 0,1 mm entre les deux bords
        let bord = |p: Vec2| {
            let v = &e.empreinte[0].points;
            (0..v.len())
                .map(|i| {
                    let (a, b) = (v[i], v[(i + 1) % v.len()]);
                    let t = ((p - a).dot(b - a) / (b - a).dot(b - a).max(1e-12)).clamp(0.0, 1.0);
                    (p - (a + (b - a) * t)).length()
                })
                .fold(f64::MAX, f64::min)
        };
        assert!(e.piece[0].points.iter().all(|p| (bord(*p) - 0.1).abs() < 0.01));
        // un trait de 2 mm ne passe pas avec une fraise de 3
        let fin = Contour { points: [(0.0, 0.0), (30.0, 0.0), (30.0, 2.0), (0.0, 2.0)].iter().map(|p| Vec2::new(p.0, p.1)).collect(), closed: true };
        let e = emboiter(&[fin], 1.5, 0.1, true, 0.0);
        assert!(e.piece.is_empty() && e.perdu.len() == 1);
    }

    #[test]
    fn regions_make_holes() {
        let outer = square(0.0, 0.0, 30.0);
        let hole = square(10.0, 10.0, 10.0);
        let r = regions(&[&outer, &hole]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0[0].interiors().len(), 1);
    }

    #[test]
    fn nearest_neighbour_order() {
        let pts = vec![Vec2::new(10.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(5.0, 0.0)];
        assert_eq!(nearest_order(pts, Vec2::ZERO, |p| *p), vec![Vec2::new(1.0, 0.0), Vec2::new(5.0, 0.0), Vec2::new(10.0, 0.0)]);
        assert!(nearest_order(Vec::<Vec2>::new(), Vec2::ZERO, |p| *p).is_empty());
    }

    fn lead(entry: Entry) -> Lead {
        Lead { entry, exit: entry != Entry::Ramp, overlap: 2.0, ..Lead::default() }
    }

    /// Écart le plus court entre le centre de l'outil et un contour, sous le dessus du brut.
    fn closest(steps: &[Step], c: &Contour) -> f64 {
        let r = Ring::new(c.points.clone());
        feeds(steps).iter().filter(|p| p.z < 0.0).map(|p| r.nearest(p.xy()).1).fold(f64::INFINITY, f64::min)
    }

    /// Plus longue descente sur place en avance, sous le dessus du brut. Le demi-millimètre au-dessus
    /// du fond de la passe d'avant, déjà vide, en fait partie.
    fn straight_down(steps: &[Step]) -> f64 {
        let mut last: Option<Vec3> = None;
        let mut worst = 0.0f64;
        for s in steps {
            let Step::Move(m) = s else { continue };
            let p = m.target();
            if let (Some(q), Move::Feed(..)) = (last, m)
                && (p.xy() - q.xy()).length() < 1e-6
            {
                worst = worst.max(q.z.min(0.0) - p.z);
            }
            last = Some(p);
        }
        worst
    }

    #[test]
    fn leads_stay_in_the_waste_and_the_cut_is_complete() {
        let c = square(0.0, 0.0, 40.0);
        for side in [Side::Outside, Side::Inside] {
            for climb in [false, true] {
                for entry in [Entry::Arc, Entry::Helix, Entry::Ramp] {
                    let k = Cut { climb, ..cut(1.5, 6.0, 2.0) };
                    let mut w = Vec::new();
                    let mut plan = ProfilePlan::new(&[(&c, side)], &k, None, &mut w);
                    plan.lead(&lead(entry), std::slice::from_ref(&c), &mut w);
                    assert!(w.is_empty(), "{w:?}");
                    let s = plan.steps(H, &mut w);
                    let d = closest(&s, &c);
                    assert!((d - 1.5).abs() < 0.03, "{side:?} {entry:?} : {d}");
                    if entry != Entry::Arc {
                        assert!(straight_down(&s) < 0.5 + 1e-6, "{side:?} {entry:?} : {}", straight_down(&s));
                    }
                    // tout le tour est au fond
                    let o = if side == Side::Outside { -1.5 } else { 1.5 };
                    for p in [Vec2::new(20.0, o), Vec2::new(40.0 - o, 20.0), Vec2::new(5.0, 40.0 - o), Vec2::new(o, 33.0), Vec2::new(o, 7.0)] {
                        assert!(cuts_at(&s, p, 0.2, -5.99), "{side:?} {climb} {entry:?} : {p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn no_arc_where_a_neighbour_stands() {
        // deux pièces à un diamètre d'outil : l'arc n'a sa place que des autres côtés
        let (a, b) = (square(0.0, 0.0, 40.0), square(43.0, 0.0, 40.0));
        let keep = [a.clone(), b.clone()];
        let mut w = Vec::new();
        let mut l = lead(Entry::Helix);
        l.starts = vec![Vec2::new(40.0, 20.0)];
        let mut plan = ProfilePlan::new(&[(&a, Side::Outside)], &cut(1.5, 6.0, 2.0), None, &mut w);
        plan.lead(&l, &keep, &mut w);
        let s = plan.steps(H, &mut w);
        assert!(w.is_empty(), "{w:?}");
        assert!(closest(&s, &b) > 1.47, "{}", closest(&s, &b));
        // entourée de partout : rampe le long du contour, et on le dit
        let around = [square(-3.0, -3.0, 46.0), a.clone()];
        plan.lead(&l, &around, &mut w);
        assert_eq!(w.len(), 1);
        let s = plan.steps(H, &mut w);
        assert!(straight_down(&s) < 0.5 + 1e-6);
        assert!(around.iter().all(|c| closest(&s, c) > 1.47));
    }

    #[test]
    fn the_start_is_chosen_and_tabs_stay_whole() {
        let c = square(0.0, 0.0, 60.0);
        let t = Tabs { width: 5.0, top_depth: 4.0, spacing: 200.0, count: None, manual: Some(vec![Vec2::new(30.0, 0.0), Vec2::new(30.0, 60.0)]) };
        for entry in [Entry::Plunge, Entry::Arc, Entry::Helix, Entry::Ramp] {
            let mut w = Vec::new();
            let mut plan = ProfilePlan::new(&[(&c, Side::Outside)], &cut(1.5, 6.0, 2.0), Some(&t), &mut w);
            plan.lead(&Lead { starts: vec![Vec2::new(60.0, 12.0)], ..lead(entry) }, std::slice::from_ref(&c), &mut w);
            let start = plan.starts()[0];
            assert!((start - Vec2::new(60.0, 12.0)).length() < 0.01, "{start:?}");
            let s = plan.steps(H, &mut w);
            assert!(w.is_empty(), "{w:?}");
            assert_eq!(plan.tabs().len(), 2);
            for p in plan.tabs() {
                assert!(!cuts_at(&s, p.1, 2.45 + 1.5, -4.01), "{entry:?} : pont entamé");
                assert!(cuts_at(&s, p.1, 0.2, -3.99), "{entry:?} : pont trop haut");
            }
            assert!(cuts_at(&s, Vec2::new(61.5, 45.0), 0.2, -5.99));
        }
        // début au milieu d'un pont : à côté
        let mut w = Vec::new();
        let mut plan = ProfilePlan::new(&[(&c, Side::Outside)], &cut(1.5, 6.0, 2.0), Some(&t), &mut w);
        plan.lead(&Lead { starts: vec![Vec2::new(30.0, 0.0)], ..lead(Entry::Arc) }, std::slice::from_ref(&c), &mut w);
        let d = (plan.starts()[0] - Vec2::new(30.0, 0.0)).length();
        assert!((4.0..12.0).contains(&d), "{d}");
    }

    #[test]
    fn finishing_enters_through_the_roughing_lead() {
        let c = square(0.0, 0.0, 40.0);
        let mut w = Vec::new();
        let mut rough = ProfilePlan::new(&[(&c, Side::Outside)], &Cut { leave: 0.3, ..cut(1.5, 6.0, 2.0) }, None, &mut w);
        rough.lead(&lead(Entry::Helix), std::slice::from_ref(&c), &mut w);
        let mut side = ProfilePlan::new(&[(&c, Side::Outside)], &cut(1.5, 6.0, 6.0), None, &mut w);
        side.lead_like(&rough, true);
        let opened = feeds(&rough.steps(H, &mut w));
        let s = side.steps(H, &mut w);
        assert!((closest(&s, &c) - 1.5).abs() < 0.03);
        // l'outil de finition reste à moins de la surépaisseur du passage de l'ébauche
        for p in feeds(&s).iter().filter(|p| p.z < 0.0) {
            let d = opened.windows(2).filter(|v| v[1].z < 0.0).map(|v| {
                let e = v[1].xy() - v[0].xy();
                let t = ((p.xy() - v[0].xy()).dot(e) / e.dot(e).max(1e-12)).clamp(0.0, 1.0);
                (v[0].xy() + e * t - p.xy()).length()
            });
            assert!(d.fold(f64::INFINITY, f64::min) < 0.45, "{p:?}");
        }
    }

    #[test]
    fn pockets_are_entered_gently_and_fully_cleared() {
        let (c, island) = (square(0.0, 0.0, 30.0), square(12.0, 12.0, 6.0));
        let regs = regions(&[&c, &island]);
        for clearing in [Clearing::Rings, Clearing::Raster { angle: 0.0 }] {
            let count = |s: &[Step]| s.iter().filter(|s| matches!(s, Step::Move(Move::Rapid(p)) if p.z == 10.0)).count();
            let mut w = Vec::new();
            let before = super::pocket(H, &regs, &cut(1.5, 4.0, 2.0), 1.5, clearing, None, &mut w);
            for entry in [Entry::Helix, Entry::Ramp, Entry::Plunge] {
                let s = super::pocket(H, &regs, &cut(1.5, 4.0, 2.0), 1.5, clearing, Some(&lead(entry)), &mut w);
                assert!(w.is_empty(), "{w:?}");
                assert!(closest(&s, &c) > 1.47 && closest(&s, &island) > 1.47, "{entry:?}");
                assert!(count(&s) <= count(&before), "{entry:?} : {} remontées au lieu de {}", count(&s), count(&before));
                if entry != Entry::Plunge {
                    assert!(straight_down(&s) < 0.5 + 1e-6, "{entry:?}");
                }
                for x in 0..=10 {
                    for y in 0..=10 {
                        let p = Vec2::new(1.0 + 2.8 * f64::from(x), 1.0 + 2.8 * f64::from(y));
                        let in_island = (11.0..=19.0).contains(&p.x) && (11.0..=19.0).contains(&p.y);
                        assert!(in_island || cuts_at(&s, p, 1.5, -3.99), "{clearing:?} {entry:?} : {p:?}");
                    }
                }
            }
            let s = pocket_walls(H, &regs, &cut(1.5, 4.0, 4.0), &lead(Entry::Helix), true);
            assert!(closest(&s, &c) > 1.47 && closest(&s, &island) > 1.47);
        }
    }

    #[test]
    fn chips_are_broken_without_leaving_the_hole() {
        let levels = [3.0, 5.0, 6.0];
        let rapids = |r: Retreat| {
            drill_levels(H, &[Vec2::new(5.0, 5.0)], &levels, r, 300.0)
                .iter()
                .filter_map(|s| if let Step::Move(Move::Rapid(p)) = s { Some(p.z) } else { None })
                .collect::<Vec<_>>()
        };
        assert_eq!(rapids(Retreat::Break { back: 0.5 }), [10.0, 1.0, -2.5, -4.5, 1.0, 10.0]);
        assert_eq!(rapids(Retreat::Clear { above: 0.5 }), [10.0, 1.0, 1.0, -2.5, 1.0, -4.5, 1.0, 10.0]);
    }

    #[test]
    fn low_travel_only_between_two_cuts_of_the_same_operation() {
        let h = Heights { travel_z: 2.0, ..H };
        let z: Vec<f64> = drill_levels(h, &[Vec2::ZERO, Vec2::new(9.0, 0.0)], &[1.0], Retreat::Clear { above: 0.5 }, 300.0)
            .iter()
            .filter_map(|s| if let Step::Move(m) = s { Some(m.target().z) } else { None })
            .collect();
        assert_eq!(z, [10.0, 1.0, -1.0, 1.0, 2.0, 2.0, 1.0, -1.0, 1.0, 10.0]);
    }

    #[test]
    fn facing_covers_the_whole_board() {
        // planche de 60 x 40, zone débordant de 5 mm, fraise de 6
        let zone = rectangle(Vec2::new(-2.0, -2.0), Vec2::new(62.0, 42.0));
        for angle in [0.0, 90.0] {
            let s = surface(H, &zone, &cut(3.0, 1.0, 0.5), 4.0, angle);
            for p in [Vec2::new(0.0, 0.0), Vec2::new(60.0, 40.0), Vec2::new(30.0, 20.0), Vec2::new(0.0, 40.0), Vec2::new(60.0, 0.0)] {
                assert!(cuts_at(&s, p, 3.0, -0.9), "{p:?} à {angle}");
            }
            // une seule entrée : l'outil ne se relève pas entre les deux passes
            assert_eq!(s.iter().filter(|s| matches!(s, Step::Move(Move::Rapid(_)))).count(), 3);
        }
    }

    #[test]
    fn drilling_with_pecks() {
        let f = feeds(&drill(H, &[Vec2::new(5.0, 5.0)], 0.0, 9.1, 3.0, 300.0));
        let bottoms: Vec<f64> = f.iter().map(|p| p.z).filter(|z| *z < -0.6).collect();
        assert!(bottoms.contains(&-3.0) && bottoms.contains(&-6.0) && bottoms.contains(&-9.1), "{bottoms:?}");
        let one = feeds(&drill(H, &[Vec2::new(5.0, 5.0)], 0.0, 9.1, 0.0, 300.0));
        assert_eq!(one.len(), 1);
    }
}
