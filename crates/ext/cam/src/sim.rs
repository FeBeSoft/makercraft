//! Simulation de l'enlèvement de matière (t062) : le brut est une grille de hauteurs (une
//! colonne de matière par case), creusée par l'outil le long de chaque déplacement. Elle sert
//! aussi au rejeu bloc par bloc (t061), à la vue en coupe (t312) et au repérage des passes qui
//! ne coupent que du vide (t277).

use makercraft_langue::{t, tf};
use makercraft_c2d::{Tool, ToolKind};
use makercraft_geom::{Vec2, Vec3};

use crate::job::Job;
use crate::{Move, Step};

/// Nombre de cases au plus (le pas de la grille s'en déduit).
pub const CASES_MAX: usize = 360_000;
/// Volume (mm3) en dessous duquel un déplacement est compté « dans le vide ».
const VIDE: f64 = 1e-3;

/// Un bloc du programme, dans l'ordre d'exécution.
#[derive(Debug, Clone, PartialEq)]
pub struct Bloc {
    /// Rang du groupe d'outil et de l'opération dans le travail.
    pub groupe: usize,
    pub op: usize,
    pub depart: Vec3,
    pub mouvement: Move,
}

/// Tous les blocs d'un travail. Le premier part de la hauteur de sécurité au-dessus du zéro.
pub fn blocs(job: &Job) -> Vec<Bloc> {
    let mut v = Vec::new();
    let mut pos = Vec3::new(0.0, 0.0, job.heights.safe_z);
    for (gi, g) in job.groups.iter().enumerate() {
        for (oi, o) in g.ops.iter().enumerate() {
            for s in &o.steps {
                if let Step::Move(m) = s {
                    v.push(Bloc { groupe: gi, op: oi, depart: pos, mouvement: *m });
                    pos = m.target();
                }
            }
        }
    }
    v
}

/// Texte façon G-code d'un bloc (Z0 = dessus du brut).
pub fn texte(b: &Bloc) -> String {
    let p = b.mouvement.target();
    let n = crate::gcode::num;
    match b.mouvement {
        Move::Rapid(_) => format!("G0 X{} Y{} Z{}", n(p.x), n(p.y), n(p.z)),
        Move::Feed(_, f) => format!("G1 X{} Y{} Z{} F{}", n(p.x), n(p.y), n(p.z), n(f)),
    }
}

/// Écart de hauteur (mm) au-delà duquel deux passes ne sont plus au même niveau.
const NIVEAU: f64 = 0.03;
/// Portée, en cases, des distances notées autour du passage de l'outil.
const PORTEE: f64 = 3.2;

/// Où passe le flanc de l'outil près du centre d'une case : la paroi se dessine à sa vraie place
/// entre deux cases, au lieu de suivre la grille.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flanc {
    /// Case creusée : distance jusqu'au bord de la passe qui l'a creusée.
    pub dedans: f32,
    /// Case plus haute que ses voisines : distance jusqu'à la passe la plus proche.
    pub dehors: f32,
    niveau_dedans: f32,
    niveau_dehors: f32,
}

impl Flanc {
    const AUCUN: Self = Self { dedans: 0.0, dehors: f32::INFINITY, niveau_dedans: 0.0, niveau_dehors: 0.0 };
}

/// Brut en grille de hauteurs (Z0 = dessus, Z négatif dans la matière).
#[derive(Debug, Clone, PartialEq)]
pub struct Matiere {
    /// Coin avant gauche de la grille (repère du zéro pièce).
    pub origine: Vec2,
    pub pas: f64,
    pub nx: usize,
    pub ny: usize,
    /// Épaisseur du brut : le fond est à `-epaisseur`.
    pub epaisseur: f64,
    /// Hauteur de chaque case, rangée par lignes (Y croissant).
    pub z: Vec<f32>,
    /// Flancs de l'outil, une fiche par case.
    pub flancs: Vec<Flanc>,
}

/// Bilan d'une simulation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bilan {
    /// Volume enlevé par chaque bloc (mm3).
    pub volumes: Vec<f64>,
    /// Blocs rapides qui entament la matière (danger) : rangs dans la liste des blocs.
    pub rapides_dans_la_matiere: Vec<usize>,
}

impl Matiere {
    /// Brut du travail, pas de grille choisi pour rester sous [`CASES_MAX`] cases.
    pub fn new(job: &Job) -> Self {
        let (w, h, e) = job.stock_size;
        let (w, h) = (w.max(1.0), h.max(1.0));
        let pas = ((w * h) / CASES_MAX as f64).sqrt().max(0.05);
        let nx = ((w / pas).ceil() as usize).max(1);
        let ny = ((h / pas).ceil() as usize).max(1);
        Self { origine: Vec2::new(job.stock_corner.0, job.stock_corner.1), pas, nx, ny, epaisseur: e, z: vec![0.0; nx * ny], flancs: vec![Flanc::AUCUN; nx * ny] }
    }

    /// Centre de la case (i, j).
    pub fn centre(&self, i: usize, j: usize) -> Vec2 {
        Vec2::new(self.origine.x + (i as f64 + 0.5) * self.pas, self.origine.y + (j as f64 + 0.5) * self.pas)
    }

    /// Hauteur de matière sous le point `p`, `None` hors du brut.
    pub fn hauteur(&self, p: Vec2) -> Option<f64> {
        let i = ((p.x - self.origine.x) / self.pas).floor();
        let j = ((p.y - self.origine.y) / self.pas).floor();
        if i < 0.0 || j < 0.0 || i >= self.nx as f64 || j >= self.ny as f64 {
            return None;
        }
        self.z.get(j as usize * self.nx + i as usize).map(|z| f64::from(*z))
    }

    /// Creuse le passage de l'outil de `a` à `b` ; renvoie le volume enlevé (mm3).
    pub fn couper(&mut self, outil: &Tool, a: Vec3, b: Vec3) -> f64 {
        let r = (outil.diameter / 2.0).max(0.05);
        let d = Vec2::new(b.x - a.x, b.y - a.y);
        let l = d.length();
        // le passage est coupé en tronçons d'un rayon au plus : chaque tronçon ne parcourt que
        // les cases proches
        let n = ((l / r).ceil() as usize).max(1);
        let mut v = 0.0;
        for k in 0..n {
            let t0 = k as f64 / n as f64;
            let t1 = (k + 1) as f64 / n as f64;
            let p0 = a + (b - a) * t0;
            let p1 = a + (b - a) * t1;
            v += self.troncon(outil, r, p0, p1);
        }
        v
    }

    fn troncon(&mut self, outil: &Tool, r: f64, a: Vec3, b: Vec3) -> f64 {
        let bas = a.z.min(b.z);
        // hauteur du flanc au-dessus de la pointe ; hors de la matière, il ne laisse pas de paroi
        let flanc = profil(outil, r, r);
        let large = if bas + flanc < -1e-6 { r + PORTEE * self.pas } else { r };
        let (x0, x1) = (a.x.min(b.x) - large, a.x.max(b.x) + large);
        let (y0, y1) = (a.y.min(b.y) - large, a.y.max(b.y) + large);
        let i0 = (((x0 - self.origine.x) / self.pas).floor().max(0.0)) as usize;
        let j0 = (((y0 - self.origine.y) / self.pas).floor().max(0.0)) as usize;
        let i1 = (((x1 - self.origine.x) / self.pas).ceil().max(0.0) as usize).min(self.nx);
        let j1 = (((y1 - self.origine.y) / self.pas).ceil().max(0.0) as usize).min(self.ny);
        if i0 >= i1 || j0 >= j1 {
            return 0.0;
        }
        // rien à faire si toute la zone est déjà sous la pointe
        let d = Vec2::new(b.x - a.x, b.y - a.y);
        let l2 = d.x * d.x + d.y * d.y;
        let aire = self.pas * self.pas;
        let mut v = 0.0;
        for j in j0..j1 {
            for i in i0..i1 {
                let k = j * self.nx + i;
                let (Some(cell), Some(fl)) = (self.z.get_mut(k), self.flancs.get_mut(k)) else { continue };
                if f64::from(*cell) <= bas - 1e-9 && outil.kind == ToolKind::Flat {
                    continue;
                }
                let c = Vec2::new(self.origine.x + (i as f64 + 0.5) * self.pas, self.origine.y + (j as f64 + 0.5) * self.pas);
                let t = if l2 < 1e-12 { 0.0 } else { (((c.x - a.x) * d.x + (c.y - a.y) * d.y) / l2).clamp(0.0, 1.0) };
                let q = Vec2::new(a.x + d.x * t, a.y + d.y * t);
                let dist = (c - q).length();
                if dist > large {
                    continue;
                }
                let pointe = if l2 < 1e-12 { bas } else { a.z + (b.z - a.z) * t };
                let niveau = (pointe + flanc).max(-self.epaisseur);
                if dist > r {
                    if niveau < f64::from(*cell).min(0.0) - NIVEAU && dist - r < f64::from(fl.dehors) {
                        (fl.dehors, fl.niveau_dehors) = ((dist - r) as f32, niveau as f32);
                    }
                    continue;
                }
                if niveau < f64::from(fl.niveau_dedans) - NIVEAU {
                    (fl.dedans, fl.niveau_dedans) = ((r - dist) as f32, niveau as f32);
                } else if niveau < f64::from(fl.niveau_dedans) + NIVEAU {
                    fl.dedans = fl.dedans.max((r - dist) as f32);
                }
                let z = pointe + profil(outil, r, dist);
                if z < f64::from(*cell) {
                    let bas_brut = -self.epaisseur;
                    let neuf = z.max(bas_brut);
                    v += (f64::from(*cell) - neuf).max(0.0) * aire;
                    *cell = neuf as f32;
                    if f64::from(fl.niveau_dehors) > neuf - NIVEAU {
                        fl.dehors = f32::INFINITY;
                    }
                }
            }
        }
        v
    }

    /// L'outil, grossi de `marge` sur les côtés, passerait-il de `a` à `b` sans rien enlever ? Frotter
    /// le fond laissé par une passe à la même profondeur n'enlève rien (0,01 mm d'arrondi).
    fn libre(&self, outil: &Tool, marge: f64, a: Vec3, b: Vec3) -> bool {
        // une case à cheval sur le bord compte comme touchée
        let r = outil.diameter / 2.0 + marge + self.pas;
        let d = Vec2::new(b.x - a.x, b.y - a.y);
        let l2 = d.x * d.x + d.y * d.y;
        let borne = |v: f64, o: f64, n: usize| (((v - o) / self.pas).floor().max(0.0) as usize).min(n);
        let (i0, i1) = (borne(a.x.min(b.x) - r, self.origine.x, self.nx), borne(a.x.max(b.x) + r + self.pas, self.origine.x, self.nx));
        let (j0, j1) = (borne(a.y.min(b.y) - r, self.origine.y, self.ny), borne(a.y.max(b.y) + r + self.pas, self.origine.y, self.ny));
        for j in j0..j1 {
            for i in i0..i1 {
                let c = self.centre(i, j);
                let t = if l2 < 1e-12 { 0.0 } else { (((c.x - a.x) * d.x + (c.y - a.y) * d.y) / l2).clamp(0.0, 1.0) };
                let dist = (c - Vec2::new(a.x + d.x * t, a.y + d.y * t)).length();
                let pointe = if l2 < 1e-12 { a.z.min(b.z) } else { a.z + (b.z - a.z) * t };
                if dist <= r
                    && let Some(z) = self.z.get(j * self.nx + i)
                    && f64::from(*z) > pointe + profil(outil, r, (dist - marge).max(0.0)) + 0.01
                {
                    return false;
                }
            }
        }
        true
    }

    /// Profil de la matière le long d'une ligne : en X (à `y` donné) ou en Y (à `x` donné).
    /// Renvoie (position le long de la ligne, hauteur).
    pub fn coupe(&self, en_x: bool, a: f64) -> Vec<(f64, f64)> {
        if en_x {
            let j = ((a - self.origine.y) / self.pas).floor();
            if j < 0.0 || j >= self.ny as f64 {
                return Vec::new();
            }
            let j = j as usize;
            (0..self.nx).filter_map(|i| self.z.get(j * self.nx + i).map(|z| (self.origine.x + (i as f64 + 0.5) * self.pas, f64::from(*z)))).collect()
        } else {
            let i = ((a - self.origine.x) / self.pas).floor();
            if i < 0.0 || i >= self.nx as f64 {
                return Vec::new();
            }
            let i = i as usize;
            (0..self.ny).filter_map(|j| self.z.get(j * self.nx + i).map(|z| (self.origine.y + (j as f64 + 0.5) * self.pas, f64::from(*z)))).collect()
        }
    }

    /// Volume de matière enlevé en tout (mm3).
    pub fn enleve(&self) -> f64 {
        self.z.iter().map(|z| -f64::from(*z)).sum::<f64>() * self.pas * self.pas
    }
}

/// Passes dans le vide (t277) : là où une opération précédente du même travail a déjà tout enlevé,
/// avec `marge` mm de jeu sur les côtés, le trajet ne change pas mais se fait à l'avance `vite`. Les descentes
/// gardent la leur. Renvoie le travail et la longueur accélérée (mm).
pub fn accelerer(job: &Job, marge: f64, vite: f64) -> (Job, f64) {
    let mut m = Matiere::new(job);
    let mut j = job.clone();
    let mut pos = Vec3::new(0.0, 0.0, job.heights.safe_z);
    let mut gagne = 0.0;
    for g in &mut j.groups {
        for s in g.ops.iter_mut().flat_map(|o| &mut o.steps) {
            let Step::Move(mv) = s else { continue };
            let but = mv.target();
            if let Move::Feed(p, f) = mv
                && *f < vite
                && p.z >= pos.z - 1e-9
                && m.libre(&g.tool, marge, pos, *p)
            {
                *f = vite;
                gagne += (but - pos).length();
            }
            m.couper(&g.tool, pos, but);
            pos = but;
        }
    }
    (j, gagne)
}

/// Programme de contrôle du brut (t060) : broche arrêtée, l'outil fait le tour du brut à la
/// hauteur de sécurité (au-dessus des brides) avec une pause `M0` à chaque coin, pour vérifier
/// sur la machine que le brut est bien là où le projet l'attend. ASCII strict (Grbl).
///
/// `brides` : zones à contourner par l'extérieur `[x0, y0, x1, y1]`, dans le repère du programme ;
/// `course` : ce que la machine atteint, au même format. Une bride trop près de la fin de course
/// est survolée au lieu d'être contournée : la hauteur de sécurité passe au-dessus.
pub fn controle_brut(job: &Job, brides: &[[f64; 4]], course: [f64; 4]) -> String {
    use std::fmt::Write as _;
    let n = crate::gcode::num;
    let (w, h, e) = job.stock_size;
    let (x0, y0) = job.stock_corner;
    let dz = if job.z0_under { e } else { 0.0 };
    let z = job.heights.safe_z + dz;
    let mut s = String::new();
    let _ = writeln!(s, "{}", tf!("(MakerCraft - controle du brut, broche arretee)"));
    let _ = writeln!(s, "{}", tf!("(brut {} x {} x {} mm, tour a Z{})", n(w), n(h), n(e), n(z)));
    let _ = writeln!(s, "G21 G90 G17");
    let _ = writeln!(s, "M5");
    let _ = writeln!(s, "G0 Z{}", n(z));
    let coins = [(t!("avant gauche"), x0, y0), (t!("avant droit"), x0 + w, y0), (t!("arriere droit"), x0 + w, y0 + h), (t!("arriere gauche"), x0, y0 + h)];
    for (i, (nom, x, y)) in coins.into_iter().enumerate() {
        if i > 0 {
            let (_, px, py) = coins[i - 1];
            for q in contournement(Vec2::new(px, py), Vec2::new(x, y), brides, course) {
                let _ = writeln!(s, "G0 X{} Y{}", n(q.x), n(q.y));
            }
        }
        let _ = writeln!(s, "G0 X{} Y{}", n(x), n(y));
        let _ = writeln!(s, "{}", tf!("(coin {nom} : verifier, puis reprendre)"));
        let _ = writeln!(s, "M0");
    }
    for q in contournement(Vec2::new(x0, y0 + h), Vec2::new(x0, y0), brides, course) {
        let _ = writeln!(s, "G0 X{} Y{}", n(q.x), n(q.y));
    }
    let _ = writeln!(s, "G0 X{} Y{}", n(x0), n(y0));
    let _ = writeln!(s, "M2");
    s
}

/// Points de passage pour longer le bord `a`-`b` du brut (parcouru dans le sens direct : le brut
/// est à gauche) en contournant les brides par la droite, à 5 mm.
fn contournement(a: Vec2, b: Vec2, brides: &[[f64; 4]], course: [f64; 4]) -> Vec<Vec2> {
    const JEU: f64 = 5.0;
    let l = (b - a).length();
    if l < 1e-9 {
        return Vec::new();
    }
    let u = (b - a) * (1.0 / l);
    let dehors = Vec2::new(u.y, -u.x);
    let mut zones: Vec<(f64, f64, f64)> = brides
        .iter()
        .filter_map(|r| {
            let coins = [Vec2::new(r[0], r[1]), Vec2::new(r[2], r[1]), Vec2::new(r[2], r[3]), Vec2::new(r[0], r[3])];
            let le_long = coins.map(|c| (c.x - a.x) * u.x + (c.y - a.y) * u.y);
            let a_cote = coins.map(|c| (c.x - a.x) * dehors.x + (c.y - a.y) * dehors.y);
            let min = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
            let max = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
            // une zone tout entière sur le brut ne gêne pas le tour
            (min(a_cote) < JEU && max(a_cote) > -JEU && max(le_long) > 0.0 && min(le_long) < l)
                .then(|| ((min(le_long) - JEU).max(0.0), (max(le_long) + JEU).min(l), max(a_cote) + JEU))
        })
        .collect();
    zones.sort_by(|p, q| p.0.total_cmp(&q.0));
    // brides voisines : un seul détour
    let mut fondues: Vec<(f64, f64, f64)> = Vec::new();
    for z in zones {
        match fondues.last_mut() {
            Some(d) if z.0 <= d.1 => (d.1, d.2) = (d.1.max(z.1), d.2.max(z.2)),
            _ => fondues.push(z),
        }
    }
    let dedans = |p: &Vec2| p.x >= course[0] - 1e-6 && p.y >= course[1] - 1e-6 && p.x <= course[2] + 1e-6 && p.y <= course[3] + 1e-6;
    fondues
        .into_iter()
        .map(|(d, f, e)| [a + u * d, a + u * d + dehors * e, a + u * f + dehors * e, a + u * f])
        .filter(|v| v.iter().all(dedans))
        .flatten()
        .collect()
}

/// Hauteur du bout de l'outil au-dessus de sa pointe, à la distance `d` de son axe.
pub(crate) fn profil(outil: &Tool, r: f64, d: f64) -> f64 {
    match outil.kind {
        ToolKind::Ball => r - (r * r - d * d).max(0.0).sqrt(),
        ToolKind::VBit => {
            let demi = (outil.angle.clamp(5.0, 175.0) / 2.0).to_radians();
            d / demi.tan()
        }
        ToolKind::Forme(p) => p.hauteur(d),
        ToolKind::Flat | ToolKind::Other(_) => 0.0,
    }
}

/// Simulation pas à pas : garde la matière et le rang du prochain bloc, pour avancer par
/// morceaux (une image après l'autre) sans tout refaire.
#[derive(Debug, Clone)]
pub struct Simulation {
    pub blocs: Vec<Bloc>,
    pub matiere: Matiere,
    /// Blocs déjà joués.
    pub fait: usize,
    pub bilan: Bilan,
    /// Change à chaque enlèvement de matière : une image en cache est périmée.
    pub revision: u64,
    /// Bloc en cours : part déjà parcourue et volume déjà enlevé.
    entame: (f64, f64),
    outils: Vec<Tool>,
    neuve: Matiere,
}

impl Simulation {
    pub fn new(job: &Job) -> Self {
        let m = Matiere::new(job);
        Self {
            blocs: blocs(job),
            neuve: m.clone(),
            matiere: m,
            fait: 0,
            bilan: Bilan::default(),
            revision: 0,
            entame: (0.0, 0.0),
            outils: job.groups.iter().map(|g| g.tool.clone()).collect(),
        }
    }

    /// Joue les blocs jusqu'au rang `n` (exclu), au plus `budget` blocs ; revient au brut neuf
    /// si `n` est en arrière. Renvoie vrai s'il reste des blocs à jouer pour atteindre `n`.
    pub fn avancer(&mut self, n: usize, budget: usize) -> bool {
        let n = n.min(self.blocs.len());
        if n < self.fait {
            self.recommencer();
        }
        let fin = n.min(self.fait.saturating_add(budget.max(1)));
        while self.fait < fin {
            let Some(b) = self.blocs.get(self.fait) else { break };
            let Some(outil) = self.outils.get(b.groupe) else { break };
            let v = self.matiere.couper(outil, b.depart, b.mouvement.target()) + std::mem::take(&mut self.entame).1;
            self.revision += 1;
            if matches!(b.mouvement, Move::Rapid(_)) && v > VIDE {
                self.bilan.rapides_dans_la_matiere.push(self.fait);
            }
            self.bilan.volumes.push(v);
            self.fait += 1;
        }
        self.fait < n
    }

    /// Revient au brut neuf.
    pub fn recommencer(&mut self) {
        self.matiere = self.neuve.clone();
        self.fait = 0;
        self.bilan = Bilan::default();
        self.entame = (0.0, 0.0);
        self.revision += 1;
    }

    /// Avance dans le bloc en cours, jusqu'à la part `f` (0..1) de sa longueur ; à appeler une fois
    /// les blocs précédents joués. Revenir en arrière dans un bloc ne rend pas la matière.
    pub fn entamer(&mut self, f: f64) {
        let (Some(b), f) = (self.blocs.get(self.fait), f.clamp(0.0, 1.0)) else { return };
        let Some(outil) = self.outils.get(b.groupe) else { return };
        if f <= self.entame.0 {
            return;
        }
        let d = b.mouvement.target() - b.depart;
        let v = self.matiere.couper(outil, b.depart + d * self.entame.0, b.depart + d * f);
        self.entame = (f, self.entame.1 + v);
        self.revision += 1;
    }

    /// Part parcourue du bloc en cours.
    pub fn part(&self) -> f64 {
        self.entame.0
    }

    /// Instant de fin de chaque bloc depuis le début du programme (s), aux vitesses du programme.
    pub fn instants(&self) -> Vec<f64> {
        let mut t = 0.0;
        self.blocs
            .iter()
            .map(|b| {
                t += crate::stats([&b.mouvement], b.depart).seconds;
                t
            })
            .collect()
    }

    /// Par opération (groupe, op) : longueur usinée et longueur usinée dans le vide (mm), une
    /// fois tous les blocs joués.
    pub fn passes_a_vide(&self) -> Vec<((usize, usize), f64, f64)> {
        let mut v: Vec<((usize, usize), f64, f64)> = Vec::new();
        for (k, b) in self.blocs.iter().enumerate().take(self.fait) {
            let Move::Feed(p, _) = b.mouvement else { continue };
            let l = (p - b.depart).length();
            let vide = self.bilan.volumes.get(k).is_some_and(|x| *x <= VIDE);
            let cle = (b.groupe, b.op);
            match v.iter_mut().find(|e| e.0 == cle) {
                Some(e) => {
                    e.1 += l;
                    if vide {
                        e.2 += l;
                    }
                }
                None => v.push((cle, l, if vide { l } else { 0.0 })),
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::{Park, ToolGroup};
    use crate::{Heights, Operation};

    fn outil(kind: ToolKind, d: f64) -> Tool {
        Tool { number: 1, name: "essai".into(), kind, diameter: d, angle: 90.0 }
    }

    fn travail(kind: ToolKind, steps: Vec<Step>) -> Job {
        Job {
            title: "essai".into(),
            stock_size: (40.0, 20.0, 10.0),
            stock_corner: (0.0, 0.0),
            machine: String::new(),
            heights: Heights::new(10.0, 1.0),
            groups: vec![ToolGroup::new(
                outil(kind, 6.0),
                vec![Operation { name: "rainure".into(), kind: "Découpe".into(), rpm: 10000.0, steps, ..Operation::default() }],
            )],
            design: Vec::new(),
            warnings: Vec::new(),
            park: Park::default(),
            arcs: false,
            pouces: false,
            approach: 0.0,
            finesse: 0.0,
            z0_under: false,
            trial: crate::job::Trial::default(),
            material: String::new(),
        }
    }

    fn rainure() -> Vec<Step> {
        vec![
            Step::Move(Move::Rapid(Vec3::new(5.0, 10.0, 10.0))),
            Step::Move(Move::Rapid(Vec3::new(5.0, 10.0, 1.0))),
            Step::Move(Move::Feed(Vec3::new(5.0, 10.0, -2.0), 300.0)),
            Step::Move(Move::Feed(Vec3::new(35.0, 10.0, -2.0), 800.0)),
            Step::Move(Move::Rapid(Vec3::new(35.0, 10.0, 10.0))),
        ]
    }

    #[test]
    fn a_flat_slot_removes_its_volume() {
        let mut s = Simulation::new(&travail(ToolKind::Flat, rainure()));
        while s.avancer(usize::MAX, 2) {}
        // rainure de 30 x 6 x 2 mm plus les deux bouts ronds (cercle de 3 mm de rayon, 2 mm de haut)
        let attendu = 30.0 * 6.0 * 2.0 + std::f64::consts::PI * 9.0 * 2.0;
        let v = s.matiere.enleve();
        assert!((v - attendu).abs() / attendu < 0.05, "{v} au lieu de {attendu}");
        assert!(s.bilan.rapides_dans_la_matiere.is_empty());
        assert!((s.matiere.hauteur(Vec2::new(20.0, 10.0)).unwrap_or(0.0) + 2.0).abs() < 1e-6);
        assert!(s.matiere.hauteur(Vec2::new(20.0, 17.0)).is_some_and(|z| z.abs() < 1e-9));
    }

    #[test]
    fn a_ball_leaves_a_round_bottom_in_the_section() {
        let mut s = Simulation::new(&travail(ToolKind::Ball, rainure()));
        s.avancer(usize::MAX, usize::MAX);
        let c = s.matiere.coupe(false, 20.0);
        let fond = c.iter().map(|p| p.1).fold(0.0, f64::min);
        assert!((fond + 2.0).abs() < 0.05, "{fond}");
        // à 2 mm de l'axe, la boule laisse r - sqrt(r2 - 4) = 0,76 mm au-dessus du fond
        let bord = c.iter().min_by(|a, b| (a.0 - 12.0).abs().total_cmp(&(b.0 - 12.0).abs())).map_or(0.0, |p| p.1);
        assert!((bord + 2.0 - (3.0 - 5.0_f64.sqrt())).abs() < 0.2, "{bord}");
    }

    #[test]
    fn a_rapid_through_the_stock_is_reported_and_a_second_pass_cuts_air() {
        let mut steps = rainure();
        // seconde passe identique : dans le vide
        steps.extend(rainure());
        // rapide qui traverse la matière
        steps.push(Step::Move(Move::Rapid(Vec3::new(35.0, 18.0, -1.0))));
        let mut s = Simulation::new(&travail(ToolKind::Flat, steps));
        while s.avancer(usize::MAX, 3) {}
        assert_eq!(s.bilan.rapides_dans_la_matiere.len(), 1);
        let p = s.passes_a_vide();
        assert_eq!(p.len(), 1);
        let (_, total, vide) = p[0];
        assert!((total - 66.0).abs() < 1e-6 && (vide - 33.0).abs() < 1e-6, "{total} {vide}");
    }

    #[test]
    fn going_back_restarts_from_the_fresh_stock() {
        let mut s = Simulation::new(&travail(ToolKind::Flat, rainure()));
        s.avancer(usize::MAX, usize::MAX);
        assert!(s.matiere.enleve() > 1.0);
        s.avancer(2, usize::MAX);
        assert_eq!(s.fait, 2);
        assert!(s.matiere.enleve() < 1e-9);
        assert_eq!(texte(&s.blocs[3]), "G1 X35 Y10 Z-2 F800");
    }

    #[test]
    fn the_stock_check_visits_the_four_corners_with_a_pause() {
        let mut j = travail(ToolKind::Flat, rainure());
        j.z0_under = true;
        const LOIN: [f64; 4] = [-100.0, -100.0, 300.0, 300.0];
        let g = controle_brut(&j, &[], LOIN);
        assert!(g.is_ascii());
        assert_eq!(g.matches("M0").count(), 4);
        assert!(g.contains("G0 X40 Y20"));
        assert!(g.contains("G0 Z20"), "{g}");
        assert!(!g.contains("M3"));
        // bride à cheval sur le bord avant (brut de 40 x 20) : contournée par l'avant, à 5 mm
        let g = controle_brut(&j, &[[15.0, -8.0, 25.0, 4.0]], LOIN);
        assert!(g.contains("G0 X10 Y0\nG0 X10 Y-13\nG0 X30 Y-13\nG0 X30 Y0\nG0 X40 Y0"), "{g}");
        // pas la place de la contourner : elle est survolée
        let g = controle_brut(&j, &[[15.0, -8.0, 25.0, 4.0]], [0.0, 0.0, 300.0, 180.0]);
        assert!(!g.contains("Y-13"), "{g}");
    }

    #[test]
    fn only_passes_over_removed_material_go_faster() {
        let f = |x: f64, y: f64, z: f64| Step::Move(Move::Feed(Vec3::new(x, y, z), 500.0));
        let trait_ = vec![Step::Move(Move::Rapid(Vec3::new(5.0, 10.0, 5.0))), f(5.0, 10.0, -2.0), f(35.0, 10.0, -2.0), f(35.0, 10.0, 5.0)];
        let mut job = travail(ToolKind::Flat, trait_.clone());
        // une fraise plus fine repasse dans la même rainure : seul son trajet accélère
        let mut fine = job.groups[0].clone();
        fine.tool.diameter = 2.0;
        job.groups.push(fine);
        let vites = |j: &Job, g: usize| j.groups[g].ops[0].steps.iter().filter(|s| matches!(s, Step::Move(Move::Feed(_, v)) if *v > 2000.0)).count();
        let (j, l) = accelerer(&job, 0.3, 3000.0);
        assert_eq!(vites(&j, 1), 2, "le trait et la remontée");
        assert!(l > 30.0);
        // seul, le parcours reste celui d'un brut neuf (la remontée est libre)
        let seul = travail(ToolKind::Flat, trait_);
        assert!(vites(&accelerer(&seul, 0.3, 3000.0).0, 0) <= 1);
    }

    /// Finir d'un coup une simulation déjà entamée (fiche de gamme après l'étape Simulation).
    #[test]
    fn a_started_simulation_can_be_finished_without_a_budget() {
        let mut s = Simulation::new(&travail(ToolKind::Flat, rainure()));
        s.avancer(1, usize::MAX);
        assert_eq!(s.fait, 1);
        assert!(!s.avancer(usize::MAX, usize::MAX));
        assert_eq!(s.fait, s.blocs.len());
    }

    /// Un trou au foret : la distance notée de part et d'autre redonne le vrai cercle.
    #[test]
    fn the_flank_of_the_tool_is_known_between_two_cells() {
        let trou = vec![Step::Move(Move::Rapid(Vec3::new(20.0, 10.0, 1.0))), Step::Move(Move::Feed(Vec3::new(20.0, 10.0, -12.0), 300.0))];
        let mut s = Simulation::new(&travail(ToolKind::Flat, trou));
        s.avancer(usize::MAX, usize::MAX);
        let m = &s.matiere;
        let mut parois = 0;
        for j in 0..m.ny {
            for i in 0..m.nx - 1 {
                let (a, b) = (j * m.nx + i, j * m.nx + i + 1);
                if m.z[a] == m.z[b] {
                    continue;
                }
                let (bas, haut) = if m.z[a] < m.z[b] { (a, b) } else { (b, a) };
                let (d, h) = (f64::from(m.flancs[bas].dedans), f64::from(m.flancs[haut].dehors));
                let t = d / (d + h);
                let c = |k: usize| m.centre(k % m.nx, k / m.nx);
                let p = c(bas) + (c(haut) - c(bas)) * t;
                assert!(((p - Vec2::new(20.0, 10.0)).length() - 3.0).abs() < 0.1 * m.pas, "{p:?}");
                parois += 1;
            }
        }
        assert!(parois > 50);
    }

    #[test]
    fn a_block_can_be_played_in_part_and_keeps_its_volume() {
        let mut entier = Simulation::new(&travail(ToolKind::Flat, rainure()));
        entier.avancer(usize::MAX, usize::MAX);
        let mut s = Simulation::new(&travail(ToolKind::Flat, rainure()));
        s.avancer(3, usize::MAX);
        s.entamer(0.5);
        assert!(s.matiere.hauteur(Vec2::new(15.0, 10.0)).is_some_and(|z| z < -1.9));
        assert!(s.matiere.hauteur(Vec2::new(30.0, 10.0)).is_some_and(|z| z == 0.0));
        s.avancer(usize::MAX, usize::MAX);
        assert!((s.bilan.volumes[3] - entier.bilan.volumes[3]).abs() < 1e-3);
        // 30 mm à 800 mm/min
        let t = s.instants();
        assert!((t[3] - t[2] - 30.0 / 800.0 * 60.0).abs() < 1e-9);
    }
}
