//! Ponts d'attache : de petits morceaux de matière laissés au fond d'une découpe pour que la
//! pièce ne se détache pas pendant l'usinage.
//!
//! Un pont est un intervalle du trajet de l'outil. Sur les passes qui descendent sous le dessus
//! des ponts, l'outil remonte à l'entrée de l'intervalle, le traverse à cette hauteur, puis
//! replonge. L'intervalle est allongé du rayon de l'outil de chaque côté, pour que la largeur
//! demandée soit celle de la matière qui reste vraiment.

use makercraft_geom::{Vec2, Vec3};

use crate::Pen;
use crate::ops::Cut;

/// Réglages des ponts d'une découpe.
#[derive(Debug, Clone, PartialEq)]
pub struct Tabs {
    /// Largeur de matière laissée (mm).
    pub width: f64,
    /// Profondeur du dessus des ponts (mm, positive, depuis le dessus du brut).
    pub top_depth: f64,
    /// Espacement visé en placement automatique (mm).
    pub spacing: f64,
    /// Nombre voulu par contour ; `None` : déduit de l'espacement.
    pub count: Option<usize>,
    /// Positions choisies à la main (points du dessin) ; `None` : placement automatique.
    pub manual: Option<Vec<Vec2>>,
}

impl Tabs {
    /// Demi-longueur du trajet où l'outil reste relevé.
    pub fn half(&self, tool_radius: f64) -> f64 {
        self.width / 2.0 + tool_radius
    }
}

/// Angle (radians) sous lequel deux segments qui se suivent comptent comme une même droite.
const STRAIGHT: f64 = 0.0088;

/// Boucle fermée mesurée : abscisse curviligne de chaque sommet.
#[derive(Debug, Clone, PartialEq)]
pub struct Ring {
    pub pts: Vec<Vec2>,
    /// Abscisse du sommet `i` ; la dernière valeur (un élément de plus) est le périmètre.
    at: Vec<f64>,
}

impl Ring {
    pub fn new(pts: Vec<Vec2>) -> Self {
        let mut at = vec![0.0];
        let mut s = 0.0;
        for i in 0..pts.len() {
            s += (pts[(i + 1) % pts.len()] - pts[i]).length();
            at.push(s);
        }
        Self { pts, at }
    }

    pub fn length(&self) -> f64 {
        self.at.last().copied().unwrap_or(0.0)
    }

    fn next(&self, i: usize) -> Vec2 {
        self.pts[(i + 1) % self.pts.len()]
    }

    /// Point à l'abscisse `s` (ramenée sur la boucle).
    pub fn point(&self, s: f64) -> Vec2 {
        let Some(&first) = self.pts.first() else { return Vec2::ZERO };
        let l = self.length();
        if l <= 1e-9 {
            return first;
        }
        let s = s.rem_euclid(l);
        let i = self.at.partition_point(|a| *a <= s).saturating_sub(1).min(self.pts.len() - 1);
        let d = self.at[i + 1] - self.at[i];
        let t = if d > 1e-12 { ((s - self.at[i]) / d).clamp(0.0, 1.0) } else { 0.0 };
        self.pts[i] + (self.next(i) - self.pts[i]) * t
    }

    /// Point de la boucle le plus proche de `p` : (abscisse, distance).
    pub fn nearest(&self, p: Vec2) -> (f64, f64) {
        let mut best = (0.0, f64::INFINITY);
        for i in 0..self.pts.len() {
            let (a, b) = (self.pts[i], self.next(i));
            let ab = b - a;
            let len2 = ab.dot(ab);
            let t = if len2 > 1e-18 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let d = (a + ab * t - p).length();
            if d < best.1 {
                best = (self.at[i] + t * len2.sqrt(), d);
            }
        }
        best
    }

    /// Parties droites d'au moins `min` mm : (début, fin), la fin pouvant dépasser le périmètre.
    fn straights(&self, min: f64) -> Vec<(f64, f64)> {
        let n = self.pts.len();
        if n < 3 {
            return Vec::new();
        }
        let dir = |i: usize| {
            let d = self.next(i % n) - self.pts[i % n];
            let l = d.length();
            (l > 1e-9).then(|| d * (1.0 / l))
        };
        let turns = |i: usize| match (dir(i + n - 1), dir(i)) {
            (Some(a), Some(b)) => a.cross(b).abs() > STRAIGHT || a.dot(b) < 0.0,
            _ => false,
        };
        // partir d'un coin : aucune partie droite n'est coupée par l'origine de la boucle
        let Some(first) = (0..n).find(|i| turns(*i)) else { return Vec::new() };
        let l = self.length();
        let mut out = Vec::new();
        let mut a = self.at[first];
        for k in 1..=n {
            let i = first + k;
            if k == n || turns(i % n) {
                let b = self.at[i % n] + if i >= n { l } else { 0.0 };
                if b - a >= min {
                    out.push((a, b));
                }
                a = b;
            }
        }
        out
    }

    /// Milieu de la plus longue partie droite.
    pub(crate) fn longest(&self) -> Option<f64> {
        self.straights(1e-3).into_iter().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))).map(|(a, b)| ((a + b) / 2.0).rem_euclid(self.length()))
    }

    /// Direction de l'avance juste après l'abscisse `s`.
    pub(crate) fn heading(&self, s: f64) -> Vec2 {
        self.direction(s + 1e-6)
    }

    /// Direction de l'avance juste avant l'abscisse `s`.
    pub(crate) fn heading_before(&self, s: f64) -> Vec2 {
        self.direction(s - 1e-6)
    }

    fn direction(&self, s: f64) -> Vec2 {
        let l = self.length();
        if l <= 1e-9 {
            return Vec2::new(1.0, 0.0);
        }
        let i = self.at.partition_point(|a| *a <= s.rem_euclid(l)).saturating_sub(1).min(self.pts.len() - 1);
        (self.next(i) - self.pts[i]) * (1.0 / (self.at[i + 1] - self.at[i]).max(1e-12))
    }

    /// Même boucle, commencée à l'abscisse `s`.
    pub(crate) fn from(&self, s: f64) -> Self {
        let n = self.pts.len();
        let s = s.rem_euclid(self.length().max(1e-9));
        let i = self.at.partition_point(|a| *a <= s).saturating_sub(1).min(n - 1);
        let mut pts = vec![self.point(s)];
        for k in 1..=n {
            let p = self.pts[(i + k) % n];
            if pts.last().is_none_or(|q| (*q - p).length() > 1e-9) {
                pts.push(p);
            }
        }
        if pts.len() > 1 && (pts[pts.len() - 1] - pts[0]).length() < 1e-9 {
            pts.pop();
        }
        Self::new(pts)
    }
}

/// Deux trajets à moins de cela l'un de l'autre n'en font qu'un (mm).
const SAME: f64 = 0.02;

impl Ring {
    /// Parties de la boucle qui suivent `other` décalée de `o` : (début, fin), dans le désordre.
    pub fn shared(&self, other: &Self, o: Vec2) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for i in 0..self.pts.len() {
            let a = self.pts[i];
            let len = self.at[i + 1] - self.at[i];
            if len < 1e-9 {
                continue;
            }
            let u = (self.next(i) - a) * (1.0 / len);
            for j in 0..other.pts.len() {
                let (c, d) = (other.pts[j] + o - a, other.next(j) + o - a);
                // abscisse le long de `u`, écart en travers
                let (c, d) = ((c.dot(u), u.cross(c)), (d.dot(u), u.cross(d)));
                let (c, d) = if c.0 <= d.0 { (c, d) } else { (d, c) };
                let (lo, hi) = (c.0.max(0.0), d.0.min(len));
                if hi - lo < 1e-6 {
                    continue;
                }
                let across = |t: f64| c.1 + (d.1 - c.1) * (t - c.0) / (d.0 - c.0);
                if across(lo).abs() <= SAME && across(hi).abs() <= SAME {
                    out.push((self.at[i] + lo, self.at[i] + hi));
                }
            }
        }
        out
    }
}

/// Ce qui reste d'une boucle de longueur `l` une fois `done` retiré : des trajets d'un seul tenant,
/// en deux morceaux quand ils passent par l'origine. Une partie faite de moins de `min` mm ne vaut
/// pas une remontée : elle est repassée.
fn remaining(mut done: Vec<(f64, f64)>, l: f64, min: f64) -> Vec<Vec<(f64, f64)>> {
    const JOIN: f64 = 1e-3;
    done.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in done {
        match merged.last_mut() {
            Some(m) if a <= m.1 + JOIN => m.1 = m.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    // une partie à cheval sur l'origine compte pour sa longueur entière
    let wrap = match (merged.first(), merged.last()) {
        (Some(a), Some(b)) if merged.len() > 1 && a.0 <= JOIN && b.1 >= l - JOIN => a.1 - a.0 + b.1 - b.0,
        _ => 0.0,
    };
    let n = merged.len();
    let mut k = 0;
    merged.retain(|(a, b)| {
        k += 1;
        b - a >= min || ((k == 1 || k == n) && wrap >= min)
    });
    let mut free: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut at = 0.0;
    for (a, b) in merged.into_iter().chain(std::iter::once((l, l))) {
        if a - at > JOIN {
            free.push(vec![(at, a)]);
        }
        at = b;
    }
    let crosses = |f: &[Vec<(f64, f64)>]| f.len() > 1 && f[0][0].0 == 0.0 && f[f.len() - 1][0].1 == l;
    if crosses(&free)
        && let Some(last) = free.pop()
    {
        free[0].insert(0, last[0]);
    }
    free
}

/// Écart le plus court entre deux abscisses d'une boucle de longueur `l`.
pub(crate) fn gap(a: f64, b: f64, l: f64) -> f64 {
    let d = (a - b).rem_euclid(l);
    d.min(l - d)
}

/// Placement automatique : au moins deux ponts par boucle, au plus `spacing` mm entre deux, de
/// préférence sur les parties droites. Un seul sur une boucle trop courte pour deux, aucun si
/// elle est trop courte pour un pont.
pub fn auto_places(ring: &Ring, half: f64, spacing: f64) -> Vec<f64> {
    let l = ring.length();
    let need = half * 2.0;
    // au moins autant de coupe que de pont, sinon la pièce ne se détacherait jamais proprement
    let max = (l / (need * 1.5)).floor() as usize;
    if max == 0 {
        return Vec::new();
    }
    spread(ring, half, ((l / spacing.max(1.0)).ceil() as usize).max(2).min(max))
}

/// `n` ponts par boucle, au milieu des côtés droits : un par côté, puis un de plus sur les plus
/// longs. Une forme surtout courbe les reçoit à intervalles réguliers. Moins de `n` si la boucle
/// est trop courte.
pub fn counted_places(ring: &Ring, half: f64, n: usize) -> Vec<f64> {
    let l = ring.length();
    let need = half * 2.0;
    let n = n.min((l / (need * 1.5)).floor() as usize);
    if n == 0 {
        return Vec::new();
    }
    let runs = ring.straights(need);
    let even = spread(ring, half, n);
    let mut sides = vec![1usize; runs.len()];
    if runs.len() <= n {
        let share = |i: usize, sides: &[usize]| (runs[i].1 - runs[i].0) / (sides[i] + 1) as f64;
        while sides.iter().sum::<usize>() < n {
            let next = (0..runs.len()).filter(|i| share(*i, &sides) >= need * 1.5).max_by(|a, b| share(*a, &sides).total_cmp(&share(*b, &sides)));
            let Some(i) = next else { break };
            sides[i] += 1;
        }
    } else {
        // plus de côtés que de ponts : ceux où tombe la répartition régulière
        for (k, (a, b)) in sides.iter_mut().zip(&runs) {
            *k = even.iter().filter(|s| (**s >= *a && **s <= *b) || (**s + l >= *a && **s + l <= *b)).count();
        }
    }
    let mut mids: Vec<f64> = runs.iter().zip(&sides).flat_map(|((a, b), k)| (0..*k).map(move |j| a + (b - a) * (j as f64 + 0.5) / *k as f64)).map(|s| s.rem_euclid(l)).collect();
    mids.sort_by(f64::total_cmp);
    // un grand bout de contour sans pont (forme courbe) : la répartition régulière tient mieux
    let widest = mids.iter().enumerate().map(|(i, s)| mids.get(i + 1).map_or(mids[0] + l - s, |t| t - s)).fold(0.0, f64::max);
    if mids.len() == n && widest <= 1.8 * l / n as f64 + 1e-6 { mids } else { even }
}

/// `n` ponts (au moins un) à intervalles réguliers, décalés au besoin vers une partie droite.
fn spread(ring: &Ring, half: f64, n: usize) -> Vec<f64> {
    let l = ring.length();
    let need = half * 2.0;
    let step = l / n as f64;
    let runs = ring.straights(need);
    let place = |ideal: f64| -> (f64, f64) {
        let mut best: Option<(f64, f64)> = None;
        for &(a, b) in &runs {
            let (lo, hi) = (a + half, b - half);
            for t in [ideal, ideal + l] {
                let s = t.clamp(lo, hi.max(lo));
                let d = (s - t).abs();
                if best.is_none_or(|(_, e)| d < e) {
                    best = Some((s.rem_euclid(l), d));
                }
            }
        }
        match best {
            Some((s, d)) if d <= step * 0.3 => (s, d),
            // pas de partie droite à portée : le pont reste dans l'arrondi
            _ => (ideal.rem_euclid(l), step),
        }
    };
    let mut best: (f64, Vec<f64>) = (f64::INFINITY, Vec::new());
    const PHASES: usize = 24;
    for k in 0..PHASES {
        let phase = step * (k as f64 + 0.5) / PHASES as f64;
        let set: Vec<(f64, f64)> = (0..n).map(|i| place(phase + step * i as f64)).collect();
        let cost: f64 = set.iter().map(|x| x.1).sum();
        if cost < best.0 - 1e-6 {
            best = (cost, set.into_iter().map(|x| x.0).collect());
        }
    }
    best.1
}

/// Boucle prête à usiner : commencée hors des ponts, avec ses intervalles relevés dans l'ordre.
#[derive(Debug, Clone, PartialEq)]
pub struct Tabbed {
    ring: Ring,
    spans: Vec<(f64, f64)>,
}

impl Tabbed {
    /// Boucle sans pont.
    pub fn plain(ring: &Ring) -> Self {
        Self { ring: ring.clone(), spans: Vec::new() }
    }

    /// `places` : milieux et demi-longueurs des ponts. `None` s'ils couvrent toute la boucle.
    pub fn new(ring: &Ring, places: &[(f64, f64)]) -> Option<Self> {
        let l = ring.length();
        if places.is_empty() || l <= 1e-9 {
            return Some(Self::plain(ring));
        }
        let covered = |s: f64| places.iter().any(|(c, h)| gap(s, *c, l) < h - 1e-6);
        // départ d'origine s'il est libre, sinon à la sortie d'un pont
        let start = std::iter::once(0.0).chain(places.iter().map(|(c, h)| c + h)).find(|s| !covered(*s))?;
        let mut spans: Vec<(f64, f64)> = places
            .iter()
            .map(|(c, h)| {
                let a = (c - h - start).rem_euclid(l);
                // abscisse d'entrée arrondie juste avant l'origine : elle est à l'origine
                let a = if l - a < 1e-6 { 0.0 } else { a };
                (a, (a + 2.0 * h).min(l))
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for (a, b) in spans {
            match merged.last_mut() {
                Some(m) if a <= m.1 + 1e-6 => m.1 = m.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        Some(Self { ring: if start == 0.0 { ring.clone() } else { ring.from(start) }, spans: merged })
    }

    /// Trajets qui restent à faire quand les boucles `done` (avec leur décalage) sont déjà
    /// découpées par le même outil à la même profondeur.
    pub(crate) fn parts(&self, done: &[(&Ring, Vec2)], cut: &Cut) -> Vec<Vec<(f64, f64)>> {
        let shared = done.iter().flat_map(|(r, o)| self.ring.shared(r, *o)).collect();
        remaining(shared, self.ring.length(), cut.tool_radius * 4.0)
    }

    pub(crate) fn ring(&self) -> &Ring {
        &self.ring
    }

    /// Suit la boucle de l'abscisse `from` à `to`, qui peut dépasser un tour. L'outil descend de
    /// `z0` à `z1` sur les `run` premiers millimètres, à l'avance `slow` ; il passe au-dessus des
    /// ponts (`top`, négatif). Il est déjà au-dessus du point de départ.
    pub(crate) fn wind(&self, pen: &mut Pen, (from, to): (f64, f64), (z0, z1, run): (f64, f64, f64), (top, slow): (f64, f64), cut: &Cut) {
        let l = self.ring.length();
        if l <= 1e-9 || to <= from {
            return;
        }
        let height = |s: f64| if s - from < run { z0 + (z1 - z0) * (s - from) / run } else { z1 };
        let mut marks = vec![from, to];
        let laps = (from / l).floor() as i64..=(to / l).floor() as i64;
        for k in laps {
            let base = k as f64 * l;
            marks.extend(self.ring.at.iter().map(|a| a + base));
            marks.extend(self.spans.iter().flat_map(|s| [s.0 + base, s.1 + base]));
        }
        if run > 0.0 {
            marks.push(from + run);
            if z1 < top && z0 > top {
                marks.push(from + run * (top - z0) / (z1 - z0));
            }
        }
        marks.retain(|s| *s >= from && *s <= to);
        marks.sort_by(f64::total_cmp);
        marks.dedup_by(|a, b| *a - *b < 1e-7);
        for w in marks.windows(2) {
            let (a, b) = (w[0], w[1]);
            let mid = ((a + b) / 2.0).rem_euclid(l);
            let over = self.spans.iter().any(|s| s.0 < mid && mid < s.1);
            let z = |s: f64| if over { height(s).max(top) } else { height(s) };
            pen.plunge(z(a), cut.plunge);
            let p = self.ring.point(b);
            pen.feed(Vec3::new(p.x, p.y, z(b)), if a - from < run - 1e-7 { slow } else { cut.feed });
        }
    }

    /// Suit toute la boucle à `z` en passant au-dessus des ponts (`top`, négatif comme `z`).
    #[cfg(test)]
    fn follow(&self, pen: &mut Pen, z: f64, top: f64, cut: &Cut) {
        self.follow_part(pen, (0.0, self.ring.length()), z, top, cut);
    }

    /// Suit la boucle de l'abscisse `from` à l'abscisse `to`.
    pub(crate) fn follow_part(&self, pen: &mut Pen, (from, to): (f64, f64), z: f64, top: f64, cut: &Cut) {
        if self.ring.pts.is_empty() {
            return;
        }
        let lifted = z < top - 1e-6;
        pen.approach(self.ring.point(from));
        let mut level = z;
        if lifted && self.spans.iter().any(|s| s.0 <= from + 1e-6 && s.1 > from + 1e-6) {
            level = top;
        }
        pen.plunge(level, cut.plunge);
        // changements de hauteur à venir : (abscisse, nouvelle hauteur)
        let mut marks: Vec<(f64, f64)> = Vec::new();
        if lifted {
            for (a, b) in &self.spans {
                if *a > from + 1e-6 && *a < to - 1e-6 {
                    marks.push((*a, top));
                }
                if *b > from + 1e-6 && *b < to - 1e-6 {
                    marks.push((*b, z));
                }
            }
        }
        let mut next = marks.into_iter().peekable();
        for i in 0..self.ring.pts.len() {
            let end = self.ring.at[i + 1].min(to);
            if end <= from + 1e-9 {
                continue;
            }
            while let Some((s, h)) = next.next_if(|m| m.0 <= end) {
                let p = self.ring.point(s);
                pen.feed(Vec3::new(p.x, p.y, level), cut.feed);
                pen.plunge(h, cut.plunge);
                level = h;
            }
            let last = self.ring.at[i + 1] > to + 1e-9;
            let q = if last { self.ring.point(to) } else { self.ring.next(i) };
            pen.feed(Vec3::new(q.x, q.y, level), cut.feed);
            if last {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Heights, Move, Step};

    fn rect(w: f64, h: f64) -> Ring {
        Ring::new(vec![Vec2::ZERO, Vec2::new(w, 0.0), Vec2::new(w, h), Vec2::new(0.0, h)])
    }

    fn circle(r: f64) -> Ring {
        Ring::new((0..72).map(|i| (f64::from(i) * 5.0).to_radians()).map(|a| Vec2::new(r * a.cos(), r * a.sin())).collect())
    }

    const CUT: Cut = Cut { tool_radius: 1.5, start_depth: 0.0, end_depth: 5.0, stepdown: 2.0, feed: 800.0, plunge: 300.0, climb: false, leave: 0.0 };

    #[test]
    fn ring_measures() {
        let r = rect(40.0, 20.0);
        assert!((r.length() - 120.0).abs() < 1e-9);
        assert!((r.point(50.0) - Vec2::new(40.0, 10.0)).length() < 1e-9);
        assert!((r.point(-5.0) - Vec2::new(0.0, 5.0)).length() < 1e-9);
        let (s, d) = r.nearest(Vec2::new(20.0, -3.0));
        assert!((s - 20.0).abs() < 1e-9 && (d - 3.0).abs() < 1e-9);
        assert_eq!(r.straights(15.0).len(), 4);
        assert_eq!(r.straights(30.0).len(), 2);
        assert!(circle(10.0).straights(5.0).is_empty());
        let t = r.from(50.0);
        assert!((t.length() - 120.0).abs() < 1e-9);
        assert!((t.pts[0] - Vec2::new(40.0, 10.0)).length() < 1e-9);
    }

    #[test]
    fn automatic_places_prefer_straight_edges() {
        let r = rect(40.0, 20.0);
        let half = 3.5;
        for (spacing, n) in [(500.0, 2), (50.0, 3), (30.0, 4)] {
            let p = auto_places(&r, half, spacing);
            assert_eq!(p.len(), n, "{p:?}");
            for s in &p {
                let q = r.point(*s);
                let on_x = (q.y.abs() < 1e-6 || (q.y - 20.0).abs() < 1e-6) && q.x > half - 1e-6 && q.x < 40.0 - half + 1e-6;
                let on_y = (q.x.abs() < 1e-6 || (q.x - 40.0).abs() < 1e-6) && q.y > half - 1e-6 && q.y < 20.0 - half + 1e-6;
                assert!(on_x || on_y, "pont dans un angle : {q:?}");
            }
        }
        assert_eq!(auto_places(&circle(20.0), half, 50.0).len(), 3);
        // trop petit pour deux ponts, puis pour un seul
        assert_eq!(auto_places(&circle(2.5), half, 50.0).len(), 1);
        assert!(auto_places(&circle(1.0), half, 50.0).is_empty());
    }

    #[test]
    fn four_tabs_sit_in_the_middle_of_the_four_sides() {
        let r = rect(70.0, 20.0);
        let near = |v: &[f64], want: &[f64]| assert!(v.len() == want.len() && v.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6), "{v:?}");
        near(&counted_places(&r, 3.5, 4), &[35.0, 80.0, 125.0, 170.0]);
        // deux de plus : sur les grands côtés
        near(&counted_places(&r, 3.5, 6), &[17.5, 52.5, 80.0, 107.5, 142.5, 170.0]);
        assert_eq!(counted_places(&r, 3.5, 2).len(), 2);
        assert_eq!(counted_places(&circle(20.0), 3.5, 4).len(), 4);
        // demi-rond : le seul côté droit ne prend pas tous les ponts
        let half = Ring::new((0..=36).map(|i| (f64::from(i) * 5.0).to_radians()).map(|a| Vec2::new(30.0 * a.cos(), 30.0 * a.sin())).collect());
        let p = counted_places(&half, 3.5, 4);
        assert!(p.len() == 4 && p.iter().any(|s| half.point(*s).y > 15.0), "{p:?}");
        assert!(counted_places(&circle(1.0), 3.5, 4).is_empty());
    }

    /// Longueurs parcourues en avance sous `z`, et points bas rencontrés dans les ponts.
    fn run(t: &Tabbed, z: f64, top: f64) -> Vec<Step> {
        let mut pen = Pen::new(Heights { safe_z: 10.0, clear_z: 1.0, travel_z: 10.0 });
        t.follow(&mut pen, z, top, &CUT);
        pen.steps
    }

    fn low_length(steps: &[Step], z: f64) -> f64 {
        let mut pos: Option<Vec3> = None;
        let mut low = 0.0;
        for s in steps {
            let Step::Move(m) = s else { continue };
            let p = m.target();
            if let (Some(q), Move::Feed(..)) = (pos, m)
                && q.z <= z + 1e-6
                && p.z <= z + 1e-6
            {
                low += (p - q).length();
            }
            pos = Some(p);
        }
        low
    }

    #[test]
    fn the_tool_rises_over_tabs_only_below_their_top() {
        let r = rect(40.0, 20.0);
        // un pont sur l'origine de la boucle, un autre au milieu d'un bord
        let t = Tabbed::new(&r, &[(0.0, 3.5), (80.0, 3.5)]).unwrap_or_else(|| panic!("ponts"));
        let steps = run(&t, -5.0, -3.0);
        assert!((low_length(&steps, -5.0) - (120.0 - 14.0)).abs() < 1e-6, "{}", low_length(&steps, -5.0));
        for s in &steps {
            if let Step::Move(Move::Feed(p, _)) = s
                && p.z < -3.0 - 1e-6
            {
                let (at, _) = r.nearest(p.xy());
                for c in [0.0, 80.0] {
                    assert!(gap(at, c, 120.0) >= 3.5 - 1e-6, "outil trop bas dans un pont : {p:?}");
                }
            }
        }
        // passe au-dessus des ponts : boucle entière
        assert!((low_length(&run(&t, -2.0, -3.0), -2.0) - 120.0).abs() < 1e-6);
    }

    #[test]
    fn a_shared_edge_is_found_and_left_out() {
        let r = rect(40.0, 20.0);
        // même pièce juste à droite : le bord droit, de 40 à 60
        let s = r.shared(&r, Vec2::new(40.0, 0.0));
        assert_eq!(s.len(), 1, "{s:?}");
        assert!((s[0].0 - 40.0).abs() < 1e-9 && (s[0].1 - 60.0).abs() < 1e-9);
        assert!(r.shared(&r, Vec2::new(40.1, 0.0)).is_empty());
        let t = Tabbed::plain(&r);
        // ce qui reste passe par l'origine, d'un seul tenant
        assert_eq!(t.parts(&[(&r, Vec2::new(40.0, 0.0))], &CUT), [vec![(60.0, 120.0), (0.0, 40.0)]]);
        assert_eq!(t.parts(&[], &CUT), [vec![(0.0, 120.0)]]);
        let mut pen = Pen::new(Heights { safe_z: 10.0, clear_z: 1.0, travel_z: 10.0 });
        for p in [(60.0, 120.0), (0.0, 40.0)] {
            t.follow_part(&mut pen, p, -5.0, 0.0, &CUT);
        }
        assert!((low_length(&pen.steps, -5.0) - 100.0).abs() < 1e-6);
        assert_eq!(pen.steps.iter().filter(|s| matches!(s, Step::Move(Move::Rapid(_)))).count(), 2);
        // 3 mm communs ne valent pas une remontée
        assert_eq!(t.parts(&[(&r, Vec2::new(40.0, 17.0))], &CUT).len(), 1);
        assert_eq!(t.parts(&[(&r, Vec2::new(40.0, 17.0))], &CUT)[0], [(0.0, 120.0)]);
        // boucle déjà entièrement faite
        assert!(t.parts(&[(&r, Vec2::ZERO)], &CUT).is_empty());
    }

    #[test]
    fn overlapping_tabs_merge_and_full_cover_is_refused() {
        let r = rect(40.0, 20.0);
        let t = Tabbed::new(&r, &[(20.0, 3.5), (24.0, 3.5)]).unwrap_or_else(|| panic!("ponts"));
        assert_eq!(t.spans.len(), 1);
        assert!((low_length(&run(&t, -5.0, -3.0), -5.0) - (120.0 - 11.0)).abs() < 1e-6);
        assert!(Tabbed::new(&r, &[(0.0, 31.0), (60.0, 31.0)]).is_none());
        assert!(Tabbed::new(&r, &[]).is_some_and(|t| t.spans.is_empty()));
    }
}
