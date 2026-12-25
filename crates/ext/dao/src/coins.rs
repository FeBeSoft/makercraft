//! Coins d'une polyligne fermée : lire le rayon ou le chanfrein qu'ils portent, et les refaire à une
//! autre cote sans redessiner la forme. Un rectangle se reconnaît même tourné ; les autres formes
//! gardent leurs coins vifs, seuls les coins déjà arrondis changent.

use makercraft_langue::{t, tf};
use crate::sketch::cgeom::{PolyVertex, Vec2};

/// Ce que portent les coins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Taille {
    Droit,
    Arrondi(f64),
    /// Longueurs enlevées le long du côté en X, puis du côté en Y (dans le repère du rectangle).
    Chanfrein(f64, f64),
}

/// Forme à coins vifs d'une polyligne, et ce que portent ses coins.
#[derive(Debug, Clone, PartialEq)]
pub struct Coins {
    vifs: Vec<Vec2>,
    /// Coins concernés par `taille`.
    coupes: Vec<bool>,
    pub taille: Taille,
    pub rectangle: bool,
}

/// Longueur de côté gardée entre deux coins : à zéro, la forme ne se relirait plus.
const RESTE: f64 = 1e-3;

fn moins(a: Vec2, b: Vec2) -> (f64, f64) {
    (a.x - b.x, a.y - b.y)
}

fn dir(a: Vec2, b: Vec2) -> Option<(f64, f64)> {
    let (x, y) = moins(b, a);
    let l = x.hypot(y);
    (l > 1e-9).then(|| (x / l, y / l))
}

fn long(a: Vec2, b: Vec2) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn croix(u: (f64, f64), v: (f64, f64)) -> f64 {
    u.0 * v.1 - u.1 * v.0
}

fn scal(u: (f64, f64), v: (f64, f64)) -> f64 {
    u.0 * v.0 + u.1 * v.1
}

/// Croisement de la droite (p, u) et de la droite (q, v).
fn croisement(p: Vec2, u: (f64, f64), q: Vec2, v: (f64, f64)) -> Option<Vec2> {
    let d = croix(u, v);
    if d.abs() < 1e-6 {
        return None;
    }
    let t = croix(moins(q, p), v) / d;
    Some(Vec2::new(p.x + u.0 * t, p.y + u.1 * t))
}

fn est_rectangle(v: &[Vec2]) -> bool {
    v.len() == 4 && (0..4).all(|i| matches!((dir(v[i], v[(i + 1) % 4]), dir(v[(i + 1) % 4], v[(i + 2) % 4])), (Some(a), Some(b)) if scal(a, b).abs() < 1e-6))
}

/// Lit les coins d'une polyligne fermée ; `None` si elle n'a ni rectangle ni coins arrondis pareils.
pub fn lire(sommets: &[PolyVertex]) -> Option<Coins> {
    // points doublés retirés
    let n = sommets.len();
    let v: Vec<PolyVertex> = (0..n).filter(|&i| long(sommets[i].p, sommets[(i + 1) % n].p) > 1e-9).map(|i| sommets[i]).collect();
    let n = v.len();
    if n < 3 {
        return None;
    }
    let p = |i: usize| v[i % n].p;
    let b = |i: usize| v[i % n].bulge;
    if (0..n).all(|i| b(i).abs() < 1e-9) {
        let pts: Vec<Vec2> = v.iter().map(|x| x.p).collect();
        if est_rectangle(&pts) {
            return Some(Coins { vifs: pts, coupes: vec![true; 4], taille: Taille::Droit, rectangle: true });
        }
        return chanfreine(&pts);
    }
    let (mut vifs, mut coupes, mut rayon) = (Vec::new(), Vec::new(), None::<f64>);
    for i in 0..n {
        if b(i).abs() < 1e-9 {
            // fin d'arc : le coin est déjà posé
            if b(i + n - 1).abs() < 1e-9 {
                vifs.push(p(i));
                coupes.push(false);
            }
            continue;
        }
        // un arc entre deux droites qui lui sont tangentes
        if b(i + n - 1).abs() > 1e-9 || b(i + 1).abs() > 1e-9 {
            return None;
        }
        let (u, w) = (dir(p(i + n - 1), p(i))?, dir(p(i + 1), p(i + 2))?);
        let corde = dir(p(i), p(i + 1))?;
        let demi = 2.0 * b(i).atan();
        let depart = (corde.0 * demi.cos() + corde.1 * demi.sin(), corde.1 * demi.cos() - corde.0 * demi.sin());
        let arrivee = (corde.0 * demi.cos() - corde.1 * demi.sin(), corde.1 * demi.cos() + corde.0 * demi.sin());
        if scal(u, depart) < 1.0 - 1e-6 || scal(w, arrivee) < 1.0 - 1e-6 {
            return None;
        }
        let r = long(p(i), p(i + 1)) / (2.0 * demi.abs().sin());
        if rayon.is_some_and(|k| (k - r).abs() > 1e-3) {
            return None;
        }
        rayon.get_or_insert(r);
        let x = croisement(p(i), u, p(i + 1), w)?;
        // demi-tour ou plus : le coin tomberait derrière l'arc
        if scal(moins(x, p(i)), u) <= 0.0 {
            return None;
        }
        vifs.push(x);
        coupes.push(true);
    }
    let rectangle = est_rectangle(&vifs);
    Some(Coins { vifs, coupes, taille: Taille::Arrondi(rayon?), rectangle })
}

/// Rectangle dont les quatre coins portent le même chanfrein.
fn chanfreine(v: &[Vec2]) -> Option<Coins> {
    if v.len() != 8 {
        return None;
    }
    let essai = |s: usize| -> Option<(Coins, f64, bool)> {
        // grands côtés : s, s + 2, s + 4, s + 6 ; le coin k est entre les grands côtés k et k + 1
        let q = |i: usize| v[(s + i) % 8];
        let (mut vifs, mut tailles, mut cotes) = (Vec::new(), Vec::new(), 0.0);
        for k in 0..4 {
            let (a, b) = (dir(q(2 * k), q(2 * k + 1))?, dir(q(2 * k + 2), q(2 * k + 3))?);
            let x = croisement(q(2 * k), a, q(2 * k + 2), b)?;
            let (avant, apres) = (scal(moins(x, q(2 * k + 1)), a), scal(moins(q(2 * k + 2), x), b));
            if avant <= 0.0 || apres <= 0.0 {
                return None;
            }
            tailles.push(if a.0.abs() >= a.1.abs() { (avant, apres) } else { (apres, avant) });
            vifs.push(x);
            cotes += long(q(2 * k), q(2 * k + 1));
        }
        let (x, y) = tailles[0];
        let pareil = |a: f64, b: f64| (a - b).abs() < 1e-3;
        // chanfreins en miroir, ou qui tournent autour du rectangle
        if !tailles.iter().all(|t| (pareil(t.0, x) && pareil(t.1, y)) || (pareil(t.0, y) && pareil(t.1, x))) || !est_rectangle(&vifs) {
            return None;
        }
        let u = dir(vifs[0], vifs[1])?;
        let droit = u.0.abs() < 1e-6 || u.1.abs() < 1e-6;
        Some((Coins { vifs, coupes: vec![true; 4], taille: Taille::Chanfrein(x, y), rectangle: true }, cotes, droit))
    };
    // un octogone se lit de deux façons : côtés d'aplomb d'abord, puis les plus longs
    let (a, b) = (essai(0), essai(1));
    match (a, b) {
        (Some(a), Some(b)) => Some(if (b.2, b.1) > (a.2, a.1) { b.0 } else { a.0 }),
        (a, b) => a.or(b).map(|x| x.0),
    }
}

impl Coins {
    /// Longueurs enlevées au côté qui arrive au coin `i` et à celui qui en part.
    fn retraits(&self, i: usize, t: Taille) -> (f64, f64) {
        let n = self.vifs.len();
        let (a, b, c) = (self.vifs[(i + n - 1) % n], self.vifs[i], self.vifs[(i + 1) % n]);
        let (Some(u), Some(w)) = (dir(a, b), dir(b, c)) else { return (0.0, 0.0) };
        match t {
            _ if !self.coupes[i] => (0.0, 0.0),
            Taille::Droit => (0.0, 0.0),
            Taille::Arrondi(r) => {
                let l = r * (croix(u, w).atan2(scal(u, w)).abs() / 2.0).tan();
                (l, l)
            }
            Taille::Chanfrein(x, y) => if u.0.abs() >= u.1.abs() { (x, y) } else { (y, x) },
        }
    }

    /// Plus grand multiple de `t` qui tient sur tous les côtés (1 : tient tout juste).
    fn place(&self, t: Taille) -> f64 {
        let n = self.vifs.len();
        (0..n)
            .map(|i| {
                let pris = self.retraits(i, t).1 + self.retraits((i + 1) % n, t).0;
                if pris > 1e-12 { (long(self.vifs[i], self.vifs[(i + 1) % n]) - RESTE) / pris } else { f64::INFINITY }
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Même forme, coins vifs déplacés en `vifs` : les arrondis et les chanfreins gardent leur cote,
    /// réduite seulement si elle ne tient plus. `None` si un rectangle n'en serait plus un.
    fn avec(&self, vifs: Vec<Vec2>) -> Option<Vec<PolyVertex>> {
        if self.rectangle && !est_rectangle(&vifs) {
            return None;
        }
        let c = Self { vifs, ..self.clone() };
        let k = c.place(self.taille).min(1.0);
        if k <= 0.0 {
            return None;
        }
        let k = if k < 1.0 { k * (1.0 - 1e-9) } else { 1.0 };
        let t = match self.taille {
            Taille::Droit => Taille::Droit,
            Taille::Arrondi(r) => Taille::Arrondi(r * k),
            Taille::Chanfrein(x, y) => Taille::Chanfrein(x * k, y * k),
        };
        c.sommets(t).ok()
    }

    /// Forme étirée ou agrandie par `f`, coins gardés (t384).
    pub fn etiree(&self, f: impl Fn(Vec2) -> Vec2) -> Option<Vec<PolyVertex>> {
        if self.taille == Taille::Droit {
            return None;
        }
        self.avec(self.vifs.iter().map(|p| f(*p)).collect())
    }

    /// Rectangle à coins arrondis ou chanfreinés dont on tire le point `q` jusqu'en `vers` : il
    /// reste un rectangle, le coin d'en face (ou le côté d'en face) ne bouge pas.
    pub fn tiree(&self, q: Vec2, vers: Vec2) -> Option<Vec<PolyVertex>> {
        if !self.rectangle || self.taille == Taille::Droit {
            return None;
        }
        let d = moins(vers, q);
        let bouge = |p: Vec2, v: (f64, f64), l: f64| Vec2::new(p.x + v.0 * l, p.y + v.1 * l);
        let v = &self.vifs;
        let mut out = v.clone();
        let milieu = |i: usize| Vec2::new((v[i].x + v[(i + 1) % 4].x) / 2.0, (v[i].y + v[(i + 1) % 4].y) / 2.0);
        if let Some(i) = (0..4).find(|i| long(milieu(*i), q) < 1e-6) {
            // milieu d'un côté : il avance droit devant lui
            let n = dir(v[(i + 3) % 4], v[i])?;
            if long(v[(i + 3) % 4], v[i]) + scal(d, n) <= RESTE {
                return None;
            }
            for k in [i, (i + 1) % 4] {
                out[k] = bouge(v[k], n, scal(d, n));
            }
        } else {
            let k = (0..4).min_by(|a, b| long(v[*a], q).total_cmp(&long(v[*b], q)))?;
            let (avant, face, apres) = ((k + 3) % 4, (k + 2) % 4, (k + 1) % 4);
            let coin = Vec2::new(v[k].x + d.0, v[k].y + d.1);
            let (a, b) = (dir(v[face], v[avant])?, dir(v[face], v[apres])?);
            let (la, lb) = (scal(moins(coin, v[face]), a), scal(moins(coin, v[face]), b));
            if la <= RESTE || lb <= RESTE {
                return None;
            }
            out[k] = coin;
            out[avant] = bouge(v[face], a, la);
            out[apres] = bouge(v[face], b, lb);
        }
        self.avec(out)
    }

    /// Petit côté de la forme à coins vifs.
    pub fn petit_cote(&self) -> f64 {
        let n = self.vifs.len();
        (0..n).map(|i| long(self.vifs[i], self.vifs[(i + 1) % n])).fold(f64::INFINITY, f64::min)
    }

    /// Sommets de la forme avec les coins `t` ; un message dit la plus grande cote possible.
    pub fn sommets(&self, t: Taille) -> Result<Vec<PolyVertex>, String> {
        let k = self.place(t);
        if k < 1.0 {
            // arrondi vers le bas, pour que la valeur annoncée passe
            let c = |v: f64| makercraft_langue::decimale(&((v * k * 100.0).floor() / 100.0).to_string());
            return Err(match t {
                Taille::Arrondi(r) => tf!("Rayon trop grand pour cette forme : {} mm au plus", c(r)),
                Taille::Chanfrein(x, y) => tf!("Chanfrein trop grand pour cette forme : {} x {} mm au plus", c(x), c(y)),
                Taille::Droit => t!("forme trop petite").into(),
            });
        }
        let n = self.vifs.len();
        let s = |p: Vec2, bulge: f64| PolyVertex { p, bulge, start_width: 0.0, end_width: 0.0 };
        let mut out = Vec::with_capacity(2 * n);
        for i in 0..n {
            let (a, b, c) = (self.vifs[(i + n - 1) % n], self.vifs[i], self.vifs[(i + 1) % n]);
            let (r0, r1) = self.retraits(i, t);
            let (Some(u), Some(w)) = (dir(a, b), dir(b, c)) else { continue };
            if r0 < 1e-9 && r1 < 1e-9 {
                out.push(s(b, 0.0));
                continue;
            }
            let bulge = if matches!(t, Taille::Arrondi(_)) { (croix(u, w).atan2(scal(u, w)) / 4.0).tan() } else { 0.0 };
            out.push(s(Vec2::new(b.x - u.0 * r0, b.y - u.1 * r0), bulge));
            out.push(s(Vec2::new(b.x + w.0 * r1, b.y + w.1 * r1), 0.0));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly(v: &[(f64, f64)]) -> Vec<PolyVertex> {
        v.iter().map(|&(x, y)| PolyVertex { p: Vec2::new(x, y), bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect()
    }

    fn lus(v: &[PolyVertex]) -> Coins {
        lire(v).unwrap_or_else(|| panic!("coins non reconnus : {v:?}"))
    }

    fn refaire(c: &Coins, t: Taille) -> Coins {
        lus(&c.sommets(t).unwrap_or_else(|e| panic!("{e}")))
    }

    fn proche(a: Taille, b: Taille) -> bool {
        let p = |x: f64, y: f64| (x - y).abs() < 1e-6;
        match (a, b) {
            (Taille::Droit, Taille::Droit) => true,
            (Taille::Arrondi(a), Taille::Arrondi(b)) => p(a, b),
            (Taille::Chanfrein(a, b), Taille::Chanfrein(c, d)) => p(a, c) && p(b, d),
            _ => false,
        }
    }

    #[test]
    fn a_rectangle_changes_corners_and_comes_back() {
        // dans les deux sens, et tourné de 20 degrés
        let (s, c) = 20f64.to_radians().sin_cos();
        let sens = [vec![(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)], vec![(0.0, 0.0), (0.0, 40.0), (60.0, 40.0), (60.0, 0.0)]];
        for v in sens {
            for tourne in [false, true] {
                let v: Vec<_> = v.iter().map(|&(x, y)| if tourne { (x * c - y * s, x * s + y * c) } else { (x, y) }).collect();
                let depart = lus(&poly(&v));
                assert!(depart.rectangle && depart.taille == Taille::Droit);
                let mut k = depart.clone();
                for t in [Taille::Arrondi(5.0), Taille::Arrondi(12.5), Taille::Chanfrein(4.0, 4.0), Taille::Chanfrein(10.0, 3.0), Taille::Droit] {
                    k = refaire(&k, t);
                    assert!(k.rectangle && proche(k.taille, t), "{:?} au lieu de {t:?}", k.taille);
                }
                assert!(k.vifs.iter().all(|p| depart.vifs.iter().any(|q| long(*p, *q) < 1e-6)), "{:?}", k.vifs);
            }
        }
    }

    #[test]
    fn a_resized_rectangle_keeps_its_corners() {
        let c = lus(&poly(&[(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)]));
        for t in [Taille::Arrondi(5.0), Taille::Chanfrein(6.0, 3.0)] {
            let c = refaire(&c, t);
            let relu = |v: Option<Vec<PolyVertex>>| lus(&v.unwrap_or_else(|| panic!("{t:?} : forme refusée")));
            let boite = |c: &Coins| c.vifs.iter().fold((0.0_f64, 0.0_f64), |m, p| (m.0.max(p.x), m.1.max(p.y)));
            // plus large d'un côté, puis agrandi
            for (sx, sy) in [(1.5, 1.0), (1.0, 0.5), (2.0, 2.0)] {
                let e = relu(c.etiree(|p| Vec2::new(p.x * sx, p.y * sy)));
                assert!(e.rectangle && proche(e.taille, t), "{:?} au lieu de {t:?}", e.taille);
                assert!((boite(&e).0 - 60.0 * sx).abs() < 1e-6 && (boite(&e).1 - 40.0 * sy).abs() < 1e-6);
            }
            // un sommet tiré, puis le milieu du côté droit
            let e = relu(c.tiree(Vec2::new(60.0, 35.0), Vec2::new(70.0, 45.0)));
            assert!(proche(e.taille, t) && (boite(&e).0 - 70.0).abs() < 1e-6 && (boite(&e).1 - 50.0).abs() < 1e-6, "{e:?}");
            let e = relu(c.tiree(Vec2::new(60.0, 20.0), Vec2::new(80.0, 33.0)));
            assert!(proche(e.taille, t) && (boite(&e).0 - 80.0).abs() < 1e-6 && (boite(&e).1 - 40.0).abs() < 1e-6, "{e:?}");
            assert!(c.tiree(Vec2::new(60.0, 20.0), Vec2::new(-5.0, 20.0)).is_none());
        }
        // trop étroit pour son rayon : le rayon est réduit, la forme reste un rectangle arrondi
        let c = refaire(&c, Taille::Arrondi(10.0));
        let e = lus(&c.etiree(|p| Vec2::new(p.x, p.y * 0.25)).unwrap_or_else(|| panic!("refusé")));
        assert!(matches!(e.taille, Taille::Arrondi(r) if r > 4.9 && r < 5.0), "{:?}", e.taille);
    }

    #[test]
    fn too_big_says_the_limit_and_the_limit_passes() {
        let c = lus(&poly(&[(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)]));
        let Err(e) = c.sommets(Taille::Arrondi(25.0)) else { panic!("refus attendu") };
        assert!(e.contains("19,99"), "{e}");
        assert!(proche(refaire(&c, Taille::Arrondi(19.99)).taille, Taille::Arrondi(19.99)));
        assert!(c.sommets(Taille::Chanfrein(35.0, 5.0)).is_err());
    }

    #[test]
    fn only_the_rounded_corners_of_a_free_shape_change() {
        // triangle rectangle dont un seul coin est arrondi
        let t = Coins { vifs: poly(&[(0.0, 0.0), (50.0, 0.0), (0.0, 40.0)]).iter().map(|v| v.p).collect(), coupes: vec![true, false, false], taille: Taille::Droit, rectangle: false };
        let c = refaire(&t, Taille::Arrondi(3.0));
        assert!(!c.rectangle && proche(c.taille, Taille::Arrondi(3.0)));
        let d = c.sommets(Taille::Arrondi(8.0)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(d.len(), 4);
        assert!(proche(lus(&d).taille, Taille::Arrondi(8.0)));
        // un oblong ou un triangle à coins vifs n'ont pas de coin réglable
        assert!(lire(&poly(&[(0.0, 0.0), (50.0, 0.0), (0.0, 40.0)])).is_none());
        let mut o = poly(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)]);
        (o[1].bulge, o[3].bulge) = (1.0, 1.0);
        assert!(lire(&o).is_none());
    }
}
