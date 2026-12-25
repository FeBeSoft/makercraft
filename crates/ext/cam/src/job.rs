//! Travail complet : les parcours d'un projet regroupés par outil, prêts à écrire en G-code.

use makercraft_langue::unites;
use makercraft_langue::{t, tf};
use makercraft_c2d::{Contour, Project, Tool, ToolKind, ToolpathKind};
use makercraft_geom::{Vec2, Vec3};

use crate::ops::{self, Cut, Side};
use crate::{Heights, Operation, Stats, stats};

/// Opérations consécutives faites avec le même outil (un fichier G-code, un zéro Z).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolGroup {
    pub tool: Tool,
    pub ops: Vec<Operation>,
    /// Pince ER à monter (Ø mm), donnée par le profil de l'atelier quand l'outil y figure.
    pub collet_mm: Option<f64>,
    /// Diamètre de queue (mm) si connu, rappelé quand la pince ne l'est pas.
    pub shank_mm: Option<f64>,
}

impl ToolGroup {
    pub fn new(tool: Tool, ops: Vec<Operation>) -> Self {
        Self { tool, ops, collet_mm: None, shank_mm: None }
    }

    pub fn stats(&self, h: Heights) -> Stats {
        stats(self.ops.iter().flat_map(Operation::moves), Vec3::new(0.0, 0.0, h.safe_z))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub title: String,
    pub stock_size: (f64, f64, f64),
    /// Coin avant gauche du brut, vu du zéro pièce : (0, 0) si le zéro y est pris.
    pub stock_corner: (f64, f64),
    pub machine: String,
    pub heights: Heights,
    pub groups: Vec<ToolGroup>,
    /// Formes du dessin (pour l'aperçu).
    pub design: Vec<Contour>,
    pub warnings: Vec<String>,
    /// Dégagement de fin de programme.
    pub park: Park,
    /// Écrire les arcs en `G2` / `G3` (sinon en petits segments).
    pub arcs: bool,
    /// Écrire le G-code en pouces (`G20`), sorties Grbl et ISO ; le travail reste en mm.
    pub pouces: bool,
    /// Jeu des vis rattrapé : chaque plongée est abordée depuis l'avant gauche, de cette distance
    /// (t257) ; 0 pour aller au plus court.
    pub approach: f64,
    /// Petits segments (sans arcs) allégés à cet écart près (mm) ; 0 : tels que calculés, à 0,01 mm.
    pub finesse: f64,
    /// Zéro Z pris sous le brut, sur le martyr (t036) : chaque Z écrit remonte de l'épaisseur.
    pub z0_under: bool,
    pub trial: Trial,
    /// Matière du brut (clé de la banque), écrite en tête : elle sert à suivre l'usure.
    pub material: String,
}

impl Job {
    /// Le même travail réduit aux parcours choisis (rangs dans le projet).
    #[must_use]
    pub fn only(&self, keep: impl Fn(usize) -> bool) -> Self {
        let mut j = self.clone();
        for g in &mut j.groups {
            g.ops.retain(|o| keep(o.path));
        }
        j.groups.retain(|g| !g.ops.is_empty());
        j
    }

    /// Renseigne pince et queue de chaque groupe (le plus souvent depuis la banque d'outils,
    /// `Db::profile_tools`) : `f` rend `(pince, queue)` pour un outil, `None` si inconnu.
    pub fn set_holders(&mut self, f: impl Fn(&Tool) -> (Option<f64>, Option<f64>)) {
        for g in &mut self.groups {
            (g.collet_mm, g.shank_mm) = f(&g.tool);
        }
    }
}

/// Où envoyer la broche en fin de programme, après la montée en Z de sécurité, pour sortir la
/// pièce.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Park {
    /// Derrière le brut : bord gauche, bord du fond + `margin` (marche sans prise d'origine).
    Stock { margin: f64 },
    /// Coordonnées pièce données.
    Work { x: f64, y: f64 },
    /// Coordonnées machine `G53` : seulement si la machine fait sa prise d'origine.
    Machine { x: f64, y: f64 },
}

/// Essai avant la vraie pièce : le même programme, relevé en Z.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Trial {
    #[default]
    None,
    /// À vide (t073) : broche arrêtée, relevé de cette hauteur.
    Dry(f64),
    /// Dans une mousse de cette épaisseur posée sur le brut (t264) : la broche tourne.
    Foam(f64),
}

impl Trial {
    pub fn lift(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Dry(h) | Self::Foam(h) => h.max(0.0),
        }
    }

    pub fn spindle_off(self) -> bool {
        matches!(self, Self::Dry(_))
    }
}

impl Default for Park {
    fn default() -> Self {
        Self::Stock { margin: 10.0 }
    }
}

impl Park {
    /// Choix selon la machine : `G53` si elle a une prise d'origine et une position de
    /// dégagement connue, sinon coordonnées pièce.
    pub fn for_machine(homing: bool, machine_xy: Option<(f64, f64)>) -> Self {
        match machine_xy {
            Some((x, y)) if homing => Self::Machine { x, y },
            _ => Self::default(),
        }
    }
}

/// Description française d'un outil.
pub fn tool_label(t: &Tool) -> String {
    let kind = match t.kind {
        ToolKind::Flat => t!("fraise droite").to_owned(),
        ToolKind::Ball => t!("fraise boule").to_owned(),
        ToolKind::VBit => tf!("fraise en V {:.0} deg", t.angle),
        ToolKind::Forme(_) => t!("outil de forme").to_owned(),
        ToolKind::Other(k) => tf!("outil type {k}"),
    };
    unites::texte(format!("T{} {} - {} D{:.3} mm", t.number, makercraft_langue::banque(&t.name), kind, t.diameter))
}

/// Construit le travail à partir d'un projet Carbide Create. `only` : ne garder que les parcours
/// dont le nom contient ce texte (sans tenir compte de la casse).
pub fn job_from_c2d(pr: &Project, title: &str, only: Option<&str>) -> Job {
    let h = Heights::new(pr.stock.retract.clamp(2.0, 50.0), 1.0);
    let mut warnings = Vec::new();
    if pr.stock.zero_z.abs() > 1e-9 {
        warnings.push(tf!("zéro Z du projet = {} : le G-code suppose le zéro sur le DESSUS du brut", pr.stock.zero_z));
    }
    let mut groups: Vec<ToolGroup> = Vec::new();
    for tp in &pr.toolpaths {
        if let Some(f) = only
            && !tp.name.to_lowercase().contains(&f.to_lowercase())
        {
            continue;
        }
        if !tp.enabled {
            warnings.push(tf!("« {} » désactivé dans Carbide Create : ignoré", tp.name));
            continue;
        }
        let elements = pr.elements_for(tp);
        if elements.is_empty() {
            warnings.push(tf!("« {} » : aucune forme à usiner", tp.name));
            continue;
        }
        let r = tp.tool.diameter / 2.0;
        if r <= 1e-6 {
            warnings.push(tf!("« {} » : diamètre d'outil nul, ignoré", tp.name));
            continue;
        }
        let cut = Cut {
            tool_radius: r,
            start_depth: tp.start_depth,
            end_depth: tp.end_depth,
            stepdown: tp.stepdown,
            feed: tp.speeds.feed,
            plunge: tp.speeds.plunge,
            climb: tp.climb,
            leave: 0.0,
        };
        let mut op = Operation { name: tp.name.clone(), kind: tp.kind.label(), rpm: tp.speeds.rpm, ..Operation::default() };
        let contours: Vec<&Contour> = elements.iter().flat_map(|e| e.contours.iter()).collect();
        op.steps = match &tp.kind {
            ToolpathKind::Cutout => {
                if elements.iter().any(|e| e.has_tabs) && !tp.ignore_tabs {
                    op.warnings.push(t!("attaches dessinées non reproduites : bien brider les pièces").into());
                }
                let closed: Vec<&Contour> = contours.iter().copied().filter(|c| c.closed).collect();
                let items: Vec<(&Contour, Side)> = contours
                    .iter()
                    .map(|c| {
                        if !c.closed {
                            return (*c, Side::OnLine);
                        }
                        let p = c.points.first().copied().unwrap_or(Vec2::ZERO);
                        let depth = closed.iter().filter(|o| o.signed_area().abs() > c.signed_area().abs() && o.contains(p)).count();
                        let outside = depth.is_multiple_of(2) != tp.flip_inside_outside;
                        (*c, if outside { Side::Outside } else { Side::Inside })
                    })
                    .collect();
                // les trous d'une pièce avant son contour extérieur, puis au plus proche voisin
                let (inner, outer): (Vec<_>, Vec<_>) = items.into_iter().partition(|(_, s)| *s == Side::Inside);
                let first = |it: &(&Contour, Side)| it.0.points.first().copied().unwrap_or(Vec2::ZERO);
                let mut items = ops::nearest_order(inner, Vec2::ZERO, first);
                let from = items.last().map(first).unwrap_or(Vec2::ZERO);
                items.extend(ops::nearest_order(outer, from, first));
                if tp.end_depth >= pr.stock.thickness - 1e-6 && !elements.iter().any(|e| e.has_tabs) {
                    op.warnings.push(t!("aucune attache : les pièces seront libres à la dernière passe (bien les maintenir)").into());
                }
                ops::profile(h, &items, &cut, &mut op.warnings)
            }
            ToolpathKind::Pocket => {
                let centre = |r: &geo::MultiPolygon<f64>| {
                    let pts: Vec<Vec2> = r.0.iter().flat_map(|p| p.exterior().0.iter().map(|c| Vec2::new(c.x, c.y))).collect();
                    let b: makercraft_geom::Bounds2 = pts.into_iter().collect();
                    (b.min + b.max) * 0.5
                };
                let regs = ops::nearest_order(ops::regions(&contours), Vec2::ZERO, centre);
                ops::pocket(h, &regs, &Cut { leave: tp.stock_to_leave, ..cut }, tp.stepover, ops::Clearing::Rings, None, &mut op.warnings)
            }
            ToolpathKind::Drill => {
                let mut pts = Vec::new();
                let mut wide = 0usize;
                for e in &elements {
                    let center = e.center.or_else(|| {
                        e.contours.first().map(|c| {
                            let b = c.bounds();
                            (b.min + b.max) * 0.5
                        })
                    });
                    if let Some(c) = center {
                        pts.push(c);
                    }
                    if e.radius.is_some_and(|rad| rad * 2.0 > tp.tool.diameter * 1.05) {
                        wide += 1;
                    }
                }
                if wide > 0 {
                    op.warnings.push(tf!("{wide} trou(s) plus large(s) que l'outil : percé(s) au centre seulement"));
                }
                let pts = ops::nearest_order(pts, Vec2::ZERO, |p| *p);
                ops::drill(h, &pts, 0.0, tp.end_depth, tp.peck, tp.speeds.plunge)
            }
            ToolpathKind::VCarve => {
                op.kind = t!("Gravure (V-carve approché)").into();
                op.warnings.push(tf!("V-carve approché : gravure SUR le trait à {:.2} mm (pas de V à profondeur variable)", tp.end_depth));
                let contours = ops::nearest_order(contours, Vec2::ZERO, |c| c.points.first().copied().unwrap_or(Vec2::ZERO));
                ops::engrave(h, &contours, &cut)
            }
            ToolpathKind::Other(t) => {
                warnings.push(tf!("« {} » : type de parcours « {t} » pas encore géré, ignoré", tp.name));
                continue;
            }
        };
        if op.steps.is_empty() {
            warnings.push(tf!("« {} » : aucune trajectoire produite", tp.name));
            continue;
        }
        let same_tool = groups.last().is_some_and(|g| g.tool.number == tp.tool.number && (g.tool.diameter - tp.tool.diameter).abs() < 1e-6);
        match groups.last_mut() {
            Some(g) if same_tool => g.ops.push(op),
            _ => groups.push(ToolGroup::new(tp.tool.clone(), vec![op])),
        }
    }
    // formes utilisées par au moins un parcours (les calques de construction sont ignorés)
    let used: std::collections::HashSet<&str> = pr.toolpaths.iter().flat_map(|tp| pr.elements_for(tp)).map(|e| e.id.as_str()).collect();
    let design = pr.elements.iter().filter(|e| used.contains(e.id.as_str())).flat_map(|e| e.contours.iter().cloned()).collect();
    Job {
        title: title.to_owned(),
        stock_size: (pr.stock.width, pr.stock.height, pr.stock.thickness),
        stock_corner: (0.0, 0.0),
        machine: pr.machine.clone(),
        heights: h,
        groups,
        design,
        warnings,
        park: Park::default(),
        arcs: false,
        pouces: false,
        approach: 0.0,
        finesse: 0.0,
        z0_under: pr.stock.zero_z > 1e-6,
        trial: Trial::default(),
        material: String::new(),
    }
}
