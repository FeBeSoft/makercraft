//! Usinage en 3D d'une carte de hauteurs (t200) : ébauche par niveaux, puis finition en balayage.
//!
//! La hauteur de la fraise en un point est la plus basse qui n'entame nulle part le relief, sous
//! toute la largeur de l'outil et avec sa vraie forme (droite, boule, en V, profil dessiné) : un
//! creux plus étroit que la fraise reste plein, il n'est jamais élargi.

use makercraft_c2d::{Contour, Tool};
use makercraft_geom::{Vec2, Vec3};

use crate::sim::profil;
use crate::{Heights, Move, Step};

/// Écart toléré quand des points alignés sont retirés (mm).
const TOL: f64 = 0.01;

/// Hauteurs en cases régulières, 0 au dessus du brut.
#[derive(Debug, Clone, Copy)]
pub struct Carte<'a> {
    pub origine: Vec2,
    pub pas: f64,
    pub nx: usize,
    pub ny: usize,
    pub z: &'a [f32],
    /// Brut (x0, y0, x1, y1) : hors de la carte, sa matière est à garder ; au-delà, le vide.
    pub brut: [f64; 4],
}

impl Carte<'_> {
    fn valide(&self) -> bool {
        self.pas > 0.0 && self.nx > 0 && self.ny > 0 && self.z.len() == self.nx * self.ny
    }

    fn coin(&self) -> Vec2 {
        Vec2::new(self.origine.x + self.nx as f64 * self.pas, self.origine.y + self.ny as f64 * self.pas)
    }

    /// Hauteur à la case (i, j), qui peut être hors de la carte.
    fn case(&self, i: i64, j: i64) -> f64 {
        if i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny {
            return self.z.get(j as usize * self.nx + i as usize).map_or(0.0, |z| f64::from(*z));
        }
        let (x, y) = (self.origine.x + (i as f64 + 0.5) * self.pas, self.origine.y + (j as f64 + 0.5) * self.pas);
        if x > self.brut[0] && y > self.brut[1] && x < self.brut[2] && y < self.brut[3] { 0.0 } else { f64::NEG_INFINITY }
    }

    /// Hauteur la plus basse de la pointe en `p`.
    fn pointe(&self, outil: &Tool, p: Vec2) -> f64 {
        let r = (outil.diameter / 2.0).max(0.05);
        let at = |v: f64, o: f64| ((v - o) / self.pas).floor() as i64;
        let mut z = f64::NEG_INFINITY;
        for j in at(p.y - r, self.origine.y)..=at(p.y + r, self.origine.y) {
            let dy = self.origine.y + (j as f64 + 0.5) * self.pas - p.y;
            for i in at(p.x - r, self.origine.x)..=at(p.x + r, self.origine.x) {
                let dx = self.origine.x + (i as f64 + 0.5) * self.pas - p.x;
                let d = (dx * dx + dy * dy).sqrt();
                if d > r {
                    continue;
                }
                let h = self.case(i, j);
                if h > z {
                    z = z.max(h - profil(outil, r, d));
                }
            }
        }
        z
    }
}

/// Réglages communs aux deux passes.
#[derive(Debug, Clone, Copy)]
pub struct Reglage {
    /// Écart entre deux lignes, passe en profondeur, profondeur la plus grande (mm).
    pub ecart: f64,
    pub passe: f64,
    pub profondeur: f64,
    /// Direction des lignes (degrés).
    pub angle: f64,
    pub avance: f64,
    pub plongee: f64,
    /// Matière laissée (mm) ; 0 pour une finition.
    pub reste: f64,
    pub finition: bool,
}

/// Une ligne de balayage : positions et hauteur de la fraise, `None` hors de la zone à usiner.
type Ligne = Vec<Option<Vec3>>;

/// Lignes de balayage ; `arret` interrompt un calcul devenu inutile.
fn lignes(c: &Carte, zone: &[Contour], outil: &Tool, r: &Reglage, arret: &(dyn Fn() -> bool + Sync)) -> Vec<Ligne> {
    let (s, co) = r.angle.to_radians().sin_cos();
    let (u, v) = (Vec2::new(co, s), Vec2::new(-s, co));
    let (a, b) = (c.origine, c.coin());
    let coins = [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)];
    let etendue = |d: Vec2| {
        let t = coins.map(|p| p.x * d.x + p.y * d.y);
        (t.iter().copied().fold(f64::INFINITY, f64::min), t.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    };
    let ((u0, u1), (v0, v1)) = (etendue(u), etendue(v));
    // un point par case, sans descendre sous le dixième de millimètre
    let pas = c.pas.max(0.1);
    let nu = ((u1 - u0) / pas).ceil().clamp(1.0, 20_000.0) as usize;
    let nv = ((v1 - v0) / r.ecart.max(0.02)).ceil().clamp(1.0, 20_000.0) as usize;
    let ligne = |k: usize| -> Ligne {
        if arret() {
            return Vec::new();
        }
        let q = v0 + (v1 - v0) * k as f64 / nv as f64;
        (0..=nu)
            .map(|i| {
                let t = u0 + (u1 - u0) * i as f64 / nu as f64;
                let p = Vec2::new(u.x * t + v.x * q, u.y * t + v.y * q);
                let dedans = p.x >= a.x - 1e-6 && p.y >= a.y - 1e-6 && p.x <= b.x + 1e-6 && p.y <= b.y + 1e-6;
                if !dedans || !(zone.is_empty() || contient(zone, p)) {
                    return None;
                }
                Some(Vec3::new(p.x, p.y, (c.pointe(outil, p) + r.reste).clamp(-r.profondeur, 0.0)))
            })
            .collect()
    };
    let fils = std::thread::available_parallelism().map_or(1, std::num::NonZero::get).min(nv + 1);
    let part = (nv + 1).div_ceil(fils);
    std::thread::scope(|s| {
        let ligne = &ligne;
        let v: Vec<_> = (0..fils).map(|f| s.spawn(move || (f * part..((f + 1) * part).min(nv + 1)).map(ligne).collect::<Vec<_>>())).collect();
        v.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

/// Point dans un nombre impair de contours fermés.
fn contient(zone: &[Contour], p: Vec2) -> bool {
    let mut dedans = false;
    for c in zone.iter().filter(|c| c.closed) {
        let mut a = c.points.last().copied().unwrap_or_default();
        for b in &c.points {
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                dedans = !dedans;
            }
            a = *b;
        }
    }
    dedans
}

/// Trajets pour creuser la carte. Vide si le calcul a été arrêté.
pub fn usiner(h: Heights, c: &Carte, zone: &[Contour], outil: &Tool, r: &Reglage, arret: &(dyn Fn() -> bool + Sync)) -> Vec<Step> {
    if !c.valide() || r.profondeur <= 0.0 {
        return Vec::new();
    }
    let lignes = lignes(c, zone, outil, r, arret);
    if arret() {
        return Vec::new();
    }
    let mut out = Trajets { h, r, steps: Vec::new(), pos: None };
    if r.finition {
        out.niveau(&lignes, 0.0, -r.profondeur);
        out.finir();
        return out.steps;
    }
    let passe = r.passe.max(0.05);
    let fond = lignes.iter().flatten().flatten().map(|p| p.z).fold(0.0, f64::min);
    // passes égales : la dernière ne se réduit pas à un copeau
    let n = (-fond / passe - 1e-6).ceil().max(0.0) as usize;
    for k in 1..=n {
        if arret() {
            return Vec::new();
        }
        out.niveau(&lignes, fond * (k - 1) as f64 / n as f64, fond * k as f64 / n as f64);
    }
    out.finir();
    out.steps
}

struct Trajets<'a> {
    h: Heights,
    r: &'a Reglage,
    steps: Vec<Step>,
    pos: Option<Vec3>,
}

impl Trajets<'_> {
    fn feed(&mut self, p: Vec3) {
        // une descente raide se fait à l'avance de plongée
        let raide = self.pos.is_some_and(|a| a.z - p.z > Vec2::new(a.x - p.x, a.y - p.y).length());
        self.steps.push(Step::Move(Move::Feed(p, if raide { self.r.plongee } else { self.r.avance })));
        self.pos = Some(p);
    }

    fn rapide(&mut self, p: Vec3) {
        self.steps.push(Step::Move(Move::Rapid(p)));
        self.pos = Some(p);
    }

    fn finir(&mut self) {
        if let Some(p) = self.pos {
            self.rapide(Vec3::new(p.x, p.y, self.h.safe_z));
        }
    }

    /// Une couche : ce qui est entre `haut` et `bas`, ligne après ligne, en aller et retour.
    fn niveau(&mut self, lignes: &[Ligne], haut: f64, bas: f64) {
        // morceaux à couper de chaque ligne : (ligne, premier, dernier)
        let coupe = |p: &Option<Vec3>| p.is_some_and(|p| p.z < haut - 0.005);
        let mut reste: Vec<Vec<(usize, usize)>> = lignes
            .iter()
            .map(|l| {
                let mut v = Vec::new();
                let mut i = 0;
                while i < l.len() {
                    if coupe(&l[i]) {
                        let d = i;
                        while i < l.len() && coupe(&l[i]) {
                            i += 1;
                        }
                        // un point de plus de chaque côté : la passe rejoint la matière gardée
                        let a = if d > 0 && l[d - 1].is_some() { d - 1 } else { d };
                        let b = if i < l.len() && l[i].is_some() { i } else { i - 1 };
                        v.push((a, b));
                    }
                    i += 1;
                }
                v
            })
            .collect();
        let en = |k: usize, i: usize| lignes[k][i].map(|p| Vec3::new(p.x, p.y, p.z.max(bas).min(0.0)));
        let mut depart = 0;
        while depart < reste.len() {
            if reste[depart].is_empty() {
                depart += 1;
                continue;
            }
            // un îlot : on descend de ligne en ligne tant que la suivante continue le morceau
            let (mut k, mut m, mut sens) = (depart, reste[depart].remove(0), true);
            let mut avant: Option<usize> = None;
            loop {
                let (d, f) = if sens { (m.0, m.1) } else { (m.1, m.0) };
                if let Some(p) = en(k, d) {
                    // hauteur à respecter entre le bout de la ligne d'avant et ce départ ; un trou
                    // dans la zone oblige à remonter
                    let sous =
                        avant.and_then(|g| (g.min(d)..=g.max(d)).try_fold(f64::NEG_INFINITY, |z, i| Some(z.max(en(k - 1, i)?.z).max(en(k, i)?.z))));
                    if !sous.is_some_and(|z| self.glisser(p, z)) {
                        self.aborder(p);
                    }
                }
                let pts: Vec<Vec3> =
                    if sens { (m.0..=m.1).filter_map(|i| en(k, i)).collect() } else { (m.0..=m.1).rev().filter_map(|i| en(k, i)).collect() };
                for p in simplifier(&pts).into_iter().skip(1) {
                    self.feed(p);
                }
                let Some(suivante) = reste.get_mut(k + 1) else { break };
                let Some(j) = suivante.iter().position(|(a, b)| *a <= m.1 && *b >= m.0) else { break };
                let n = suivante.remove(j);
                // on repart du bout le plus proche
                sens = f.abs_diff(n.0) <= f.abs_diff(n.1);
                (k, m, avant) = (k + 1, n, Some(f));
            }
        }
    }

    /// Passe d'une ligne à la suivante sans remonter, au-dessus de tout ce que les deux lignes ont
    /// entre les deux bouts. Faux si c'est trop loin.
    fn glisser(&mut self, p: Vec3, sous: f64) -> bool {
        let Some(a) = self.pos.filter(|a| Vec2::new(a.x - p.x, a.y - p.y).length() < 2.5 * self.r.ecart.max(0.1)) else { return false };
        let z = a.z.max(p.z).max(sous);
        if z > a.z + 1e-6 {
            self.feed(Vec3::new(a.x, a.y, z));
        }
        self.feed(Vec3::new(p.x, p.y, z));
        if z > p.z + 1e-6 {
            self.feed(p);
        }
        true
    }

    /// Va au début d'un morceau par le haut, et plonge.
    fn aborder(&mut self, p: Vec3) {
        let z = match self.pos {
            Some(a) => {
                self.rapide(Vec3::new(a.x, a.y, self.h.travel_z));
                self.h.travel_z
            }
            None => self.h.safe_z,
        };
        self.rapide(Vec3::new(p.x, p.y, z));
        self.rapide(Vec3::new(p.x, p.y, self.h.clear_z));
        self.steps.push(Step::Move(Move::Feed(p, self.r.plongee)));
        self.pos = Some(p);
    }
}

/// Points alignés retirés, dans l'espace (Douglas et Peucker, sans récursion).
fn simplifier(v: &[Vec3]) -> Vec<Vec3> {
    if v.len() < 3 {
        return v.to_vec();
    }
    let mut garde = vec![false; v.len()];
    (garde[0], garde[v.len() - 1]) = (true, true);
    let mut pile = vec![(0, v.len() - 1)];
    while let Some((a, b)) = pile.pop() {
        let d = v[b] - v[a];
        let l2 = (d.x * d.x + d.y * d.y + d.z * d.z).max(1e-12);
        let loin = (a + 1..b)
            .map(|i| {
                let q = v[i] - v[a];
                let t = ((q.x * d.x + q.y * d.y + q.z * d.z) / l2).clamp(0.0, 1.0);
                (i, (q - d * t).length())
            })
            .max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, e)) = loin
            && e > TOL
        {
            garde[i] = true;
            pile.extend([(a, i), (i, b)]);
        }
    }
    v.iter().zip(garde).filter(|(_, g)| *g).map(|(p, _)| *p).collect()
}

#[cfg(test)]
mod tests {
    use makercraft_c2d::ToolKind;

    use super::*;
    use crate::Operation;
    use crate::job::{Job, Park, ToolGroup, Trial};
    use crate::sim::Simulation;

    const N: usize = 120;
    const PAS: f64 = 0.25;

    fn outil(kind: ToolKind, diameter: f64) -> Tool {
        Tool { number: 1, name: "f".into(), kind, diameter, angle: 0.0 }
    }

    /// Dôme de 5 mm au milieu d'un creux de 5 mm, dans un brut de 30 x 30.
    fn dome() -> Vec<f32> {
        (0..N * N)
            .map(|k| {
                let p = |i: usize| (i as f64 + 0.5) * PAS - 15.0;
                let d2 = p(k % N).powi(2) + p(k / N).powi(2);
                (-5.0 + 5.0 * (1.0 - d2 / 100.0).max(0.0).sqrt()) as f32
            })
            .collect()
    }

    fn carte(z: &[f32]) -> Carte<'_> {
        Carte { origine: Vec2::ZERO, pas: PAS, nx: N, ny: N, z, brut: [0.0, 0.0, 30.0, 30.0] }
    }

    fn reglage(finition: bool, ecart: f64) -> Reglage {
        Reglage { ecart, passe: 1.5, profondeur: 5.0, angle: 0.0, avance: 800.0, plongee: 200.0, reste: if finition { 0.0 } else { 0.4 }, finition }
    }

    fn job(groups: Vec<(Tool, Vec<Step>)>) -> Job {
        Job {
            title: "relief".into(),
            stock_size: (30.0, 30.0, 8.0),
            stock_corner: (0.0, 0.0),
            machine: String::new(),
            heights: Heights::new(5.0, 1.0),
            groups: groups.into_iter().map(|(t, steps)| ToolGroup::new(t, vec![Operation { steps, ..Operation::default() }])).collect(),
            design: vec![],
            warnings: vec![],
            park: Park::default(),
            arcs: false,
            pouces: false,
            approach: 0.0,
            finesse: 0.0,
            z0_under: false,
            trial: Trial::default(),
            material: String::new(),
        }
    }

    #[test]
    fn a_dome_comes_out_of_the_block_without_a_gouge() {
        let z = dome();
        let c = carte(&z);
        let h = Heights::new(5.0, 1.0);
        let (plate, boule) = (outil(ToolKind::Flat, 3.0), outil(ToolKind::Ball, 3.0));
        let a = usiner(h, &c, &[], &plate, &reglage(false, 1.2), &|| false);
        let b = usiner(h, &c, &[], &boule, &Reglage { angle: 90.0, ..reglage(true, 0.3) }, &|| false);
        let mesure = |g: Vec<(Tool, Vec<Step>)>| {
            let mut s = Simulation::new(&job(g));
            s.avancer(usize::MAX, usize::MAX);
            let (mut trop, mut reste) = (0.0f64, 0.0f64);
            // loin du pied du dôme, où la boule ne peut pas entrer
            for j in 4..N - 4 {
                for i in 4..N - 4 {
                    let p = Vec2::new((i as f64 + 0.5) * PAS, (j as f64 + 0.5) * PAS);
                    let e = s.matiere.hauteur(p).unwrap_or(0.0) - f64::from(z[j * N + i]);
                    trop = trop.min(e);
                    let d = (p - Vec2::new(15.0, 15.0)).length();
                    if !(8.0..13.0).contains(&d) {
                        reste = reste.max(e);
                    }
                }
            }
            (trop, reste)
        };
        let (trop, reste) = mesure(vec![(plate.clone(), a.clone())]);
        assert!(trop > -0.02 && reste < 2.2, "ébauche : {trop} {reste}");
        let (trop, reste) = mesure(vec![(plate, a.clone()), (boule, b.clone())]);
        assert!(trop > -0.25 && reste < 0.2, "finition : {trop} {reste}");
        // rien ne se déplace en rapide sous le dessus du brut
        for s in a.iter().chain(&b) {
            if let Step::Move(Move::Rapid(p)) = s {
                assert!(p.z >= 1.0 - 1e-9, "{p:?}");
            }
        }
        assert!(a.len() < 6000 && b.len() < 30_000, "{} {}", a.len(), b.len());
    }

    #[test]
    fn the_zone_and_the_stock_around_are_respected() {
        let z = vec![-2.0f32; N * N];
        let mut c = carte(&z);
        // le brut déborde de la carte de 10 mm : cette matière reste
        c.brut = [-10.0, -10.0, 40.0, 40.0];
        let t = outil(ToolKind::Flat, 4.0);
        let r = Reglage { reste: 0.0, ..reglage(false, 1.5) };
        let dehors = |s: &[Step]| {
            s.iter()
                .filter_map(|s| if let Step::Move(Move::Feed(p, _)) = s { Some(*p) } else { None })
                .filter(|p| p.z < -0.01 && (p.x < 1.9 || p.y < 1.9 || p.x > 28.1 || p.y > 28.1))
                .count()
        };
        let s = usiner(Heights::new(5.0, 1.0), &c, &[], &t, &r, &|| false);
        assert!(!s.is_empty());
        assert_eq!(dehors(&s), 0);
        let carre = Contour { points: [(5.0, 5.0), (12.0, 5.0), (12.0, 12.0), (5.0, 12.0)].map(|(x, y)| Vec2::new(x, y)).to_vec(), closed: true };
        let s = usiner(Heights::new(5.0, 1.0), &c, &[carre], &t, &r, &|| false);
        assert!(s.iter().all(|s| if let Step::Move(m) = s {
            let p = m.target();
            (4.9..=12.1).contains(&p.x) && (4.9..=12.1).contains(&p.y)
        } else {
            true
        }));
        assert!(usiner(Heights::new(5.0, 1.0), &c, &[], &t, &r, &|| true).is_empty());
    }
}
