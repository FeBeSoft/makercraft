//! Du projet aux trajectoires : chaque parcours prend les contours de ses calques et son outil,
//! et les opérations 2,5D de `makercraft-cam` (contour, poche, perçage, gravure) en tirent les
//! mouvements. Le travail obtenu donne le G-code, les lignes de la vue 3D et les vérifications.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use makercraft_langue::{t, tf, unites};
use makercraft_c2d::{Contour, Tool, ToolKind};
use makercraft_cam::bore::{self, Bore, Hole};
use makercraft_cam::job::{Job, ToolGroup};
use makercraft_cam::leads::{Entry, Lead};
use makercraft_cam::ops::{self, Clearing, Cut, ProfilePlan, Side};
use makercraft_cam::reliefs::{self, Into};
use makercraft_cam::tabs::{Ring, Tabs};
use makercraft_cam::texture::Texture;
use makercraft_cam::vcarve::{self, Chamfer, VCut};
use makercraft_cam::{Heights, Move, Operation, Step, equal_step};
use makercraft_dao::Sketch;
use makercraft_geom::{Bounds2, Vec2, Vec3};
use super::serie::Variantes;
use makercraft_mkc::{EdgeSide, EntryKind, FinishSettings, Flip, OVERHANG, PathKind, PathTool, Project, ReliefKind, Toolpath};

/// Finesse du découpage des arcs du dessin pour l'usinage (mm).
pub const TOLERANCE: f64 = 0.01;

fn contours_of(sketch: &Sketch, layers: &[String]) -> Vec<Contour> {
    layers.iter().flat_map(|l| sketch.contours(l, TOLERANCE)).map(|p| Contour { points: p.points, closed: p.closed }).collect()
}

/// Contours du dessin par calque, détachés du moteur de dessin pour le calcul en tâche de fond.
#[derive(Debug, Clone, Default)]
pub struct Drawing(Vec<(String, Vec<Contour>)>);

impl Drawing {
    pub fn read(sketch: &Sketch) -> Self {
        Self(sketch.layers().into_iter().map(|l| (l.name.clone(), contours_of(sketch, &[l.name]))).collect())
    }

    pub fn contours(&self, layers: &[String]) -> Vec<Contour> {
        layers.iter().flat_map(|l| self.0.iter().filter(move |(n, _)| n == l)).flat_map(|(_, c)| c).cloned().collect()
    }

    /// Contours de chaque calque.
    pub fn calques(&self) -> &[(String, Vec<Contour>)] {
        &self.0
    }

    /// Ajoute un calque.
    pub fn ajouter(&mut self, nom: String, contours: Vec<Contour>) {
        self.0.push((nom, contours));
    }

    fn all(&self) -> Vec<Contour> {
        self.0.iter().flat_map(|(_, c)| c).cloned().collect()
    }
}

/// Avancement d'un calcul, et demande d'arrêt.
#[derive(Debug, Default)]
pub struct Avancement {
    fait: AtomicUsize,
    total: AtomicUsize,
    arret: AtomicBool,
}

impl Avancement {
    pub fn arreter(&self) {
        self.arret.store(true, Ordering::Relaxed);
    }

    fn arrete(&self) -> bool {
        self.arret.load(Ordering::Relaxed)
    }

    /// Parcours calculés, parcours à calculer.
    pub fn etat(&self) -> (usize, usize) {
        (self.fait.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }
}

fn tool_of(tp: &Toolpath, number: i64) -> Tool {
    let kind = match tp.tool.kind.as_str() {
        "ballnose" => ToolKind::Ball,
        "vbit" | "engraver" => ToolKind::VBit,
        "form" => makercraft_c2d::Profil::new(&tp.tool.profile).map_or(ToolKind::Flat, ToolKind::Forme),
        _ => ToolKind::Flat,
    };
    Tool { number, name: tp.tool.name.clone(), kind, diameter: tp.tool.diameter, angle: tp.tool.angle }
}

/// Centre (moyenne des sommets) d'un contour fermé : point de perçage.
fn center(c: &Contour) -> Vec2 {
    let n = c.points.len().max(1) as f64;
    let s = c.points.iter().fold(Vec2::new(0.0, 0.0), |a, p| a + *p);
    Vec2::new(s.x / n, s.y / n)
}

/// Un parcours préparé : les découpes gardent leur plan, pour y ajouter les ponts des voisins.
enum Prepared {
    /// Ébauche et finitions, dans l'ordre où elles se font.
    Cutout(Vec<(Pass, ProfilePlan)>),
    Steps(Vec<Step>),
}

/// Partie d'un contour ou d'une poche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pass {
    Rough,
    Floor,
    Side,
}

impl Pass {
    fn comment(self) -> Option<Step> {
        match self {
            Self::Rough => None,
            Self::Floor => Some(Step::Comment(t!("finition du fond").to_owned())),
            Self::Side => Some(Step::Comment(t!("finition des flancs").to_owned())),
        }
    }
}

/// Ébauche et finitions demandées. Les flancs se finissent en une seule hauteur, après le fond :
/// aucune trace de passe n'y reste.
fn passes(cut: &Cut, f: &FinishSettings, warnings: &mut Vec<String>) -> Vec<(Pass, Cut)> {
    let side = f.side_stock.max(0.0);
    let floor = f.floor_stock.clamp(0.0, (cut.end_depth - cut.start_depth).max(0.0));
    let rough_end = cut.end_depth - floor;
    let mut out = Vec::new();
    if f.roughing {
        out.push((Pass::Rough, Cut { leave: side, end_depth: rough_end, stepdown: equal_step(cut.start_depth, rough_end, cut.stepdown), ..*cut }));
    }
    if f.floor {
        if floor > 0.0 {
            out.push((Pass::Floor, Cut { leave: side, start_depth: rough_end, stepdown: floor, feed: f.floor_feed.unwrap_or(cut.feed), ..*cut }));
        } else {
            warnings.push(t!("finition du fond sans surépaisseur de fond : rien à enlever").to_owned());
        }
    }
    if f.side {
        let end = if f.floor { cut.end_depth } else { rough_end };
        if side > cut.tool_radius / 2.0 {
            warnings.push(tf!("{side:.2} mm à enlever sur toute la hauteur en finition des flancs : beaucoup pour cette fraise"));
        }
        out.push((Pass::Side, Cut { leave: 0.0, end_depth: end, stepdown: end - cut.start_depth, feed: f.side_feed.unwrap_or(cut.feed), ..*cut }));
    }
    if !f.roughing && !f.floor && !f.side {
        warnings.push(t!("ni ébauche ni finition : rien à usiner").to_owned());
    }
    out
}

/// Plans d'une découpe. Les finitions reprennent les ponts de la première, au même endroit.
fn cutout(items: &[(&Contour, Side)], cuts: &[(Pass, Cut)], tabs: Option<&Tabs>, warnings: &mut Vec<String>) -> Prepared {
    let mut out: Vec<(Pass, ProfilePlan)> = Vec::with_capacity(cuts.len());
    for (pass, cut) in cuts {
        let plan = match out.first() {
            None => ProfilePlan::new(items, cut, tabs, warnings),
            Some((_, first)) => {
                let same = tabs.map(|t| Tabs { manual: Some(first.tabs().into_iter().map(|m| m.0).collect()), ..t.clone() });
                // les remarques sont celles de la première, déjà notées
                ProfilePlan::new(items, cut, same.as_ref(), &mut Vec::new())
            }
        };
        out.push((*pass, plan));
    }
    Prepared::Cutout(out)
}

fn heights(project: &Project) -> Heights {
    Heights::new(project.clearance(), 1.0)
}

/// Hauteurs d'un parcours : les siennes entre deux zones, celle du projet au début et à la fin.
fn heights_of(project: &Project, tp: &Toolpath) -> Heights {
    let h = heights(project);
    let clear_z = tp.approach.map_or(h.clear_z, |v| v.clamp(0.1, h.safe_z.max(0.1)));
    Heights { clear_z, travel_z: tp.retract.map_or(h.safe_z, |v| v.clamp(clear_z, h.safe_z.max(clear_z))), ..h }
}

/// Ponts d'un parcours ; leur hauteur se compte depuis le dessous du brut (ou depuis le fond de la
/// découpe si elle ne traverse pas).
fn tabs_of(project: &Project, tp: &Toolpath) -> Option<Tabs> {
    let t = &tp.tabs;
    (t.enabled && tp.kind.is_cutout()).then(|| Tabs {
        width: t.width.max(0.1),
        top_depth: (tp.depth.abs().min(project.stock.size[2]) - t.height.abs()).max(0.0),
        spacing: t.spacing.max(1.0),
        count: t.count.map(|n| n.max(1) as usize),
        manual: t.points.as_ref().map(|v| v.iter().map(|p| Vec2::new(p[0], p[1])).collect()),
    })
}

/// Entrée et sortie demandées pour un contour ou une poche.
fn lead_of(tp: &Toolpath) -> Lead {
    let l = &tp.lead;
    if !tp.can_finish() {
        return Lead::default();
    }
    let entry = match l.entry {
        _ if !EntryKind::of(tp.kind).contains(&l.entry) => Entry::Plunge,
        EntryKind::Plongee => Entry::Plunge,
        EntryKind::Arc => Entry::Arc,
        EntryKind::Helice => Entry::Helix,
        EntryKind::Rampe => Entry::Ramp,
    };
    Lead {
        entry,
        radius: l.radius.unwrap_or(tp.tool.diameter / 2.0),
        angle: l.angle,
        exit: l.exit,
        overlap: l.overlap.max(0.0),
        starts: l.starts.iter().map(|p| Vec2::new(p[0], p[1])).collect(),
        corners: Vec::new(),
    }
}

/// Coins que l'outil du parcours ne peut pas vider au fond.
fn tight_corners(tp: &Toolpath, cs: &[Contour]) -> Vec<Vec2> {
    let closed: Vec<&Contour> = cs.iter().filter(|c| c.closed).collect();
    match tp.kind {
        PathKind::ContourInterieur => reliefs::cutout_corners(&closed, Side::Inside),
        PathKind::ContourExterieur => reliefs::cutout_corners(&closed, Side::Outside),
        PathKind::Poche => reliefs::pocket_corners(&closed),
        _ => Vec::new(),
    }
}

/// Dégagements demandés, coin par coin.
fn reliefs_of(tp: &Toolpath, corners: &[Vec2]) -> Vec<(Vec2, Into)> {
    let into = |p: &Vec2| match tp.relief.at([p.x, p.y]) {
        ReliefKind::Aucun => None,
        ReliefKind::Diagonal => Some((*p, Into::Diagonal)),
        ReliefKind::Horizontal => Some((*p, Into::Horizontal)),
        ReliefKind::Vertical => Some((*p, Into::Vertical)),
    };
    corners.iter().filter_map(into).collect()
}

/// Zone parcourue par le centre de l'outil pour dresser tout le brut, débord compris.
fn facing_zone(project: &Project, tp: &Toolpath) -> ops::Region {
    let (x, y) = stock_offset(project);
    let e = (tp.overhang.unwrap_or(OVERHANG) - tp.tool.diameter / 2.0).max(0.0);
    ops::rectangle(Vec2::new(x - e, y - e), Vec2::new(x + project.stock.size[0] + e, y + project.stock.size[1] + e))
}

/// Contours suivis par un parcours ; un relief pris en entier compte pour son rectangle, dont
/// l'imbrication a besoin.
fn suivis(project: &Project, drawing: &Drawing, tp: &Toolpath) -> Vec<Contour> {
    match &project.relief {
        Some(r) if tp.kind == PathKind::Relief3d && tp.layers.is_empty() => {
            let ([x, y], [l, p]) = (r.origin, r.size());
            let points = [(x, y), (x + l, y), (x + l, y + p), (x, y + p)].map(|(x, y)| Vec2::new(x, y)).to_vec();
            vec![Contour { points, closed: true }]
        }
        _ => drawing.contours(&tp.layers),
    }
}

/// Ébauche ou finition du relief du projet (t200).
fn relief(project: &Project, cs: &[Contour], tp: &Toolpath, warnings: &mut Vec<String>, suivi: &Avancement) -> Vec<Step> {
    let Some(r) = &project.relief else {
        warnings.push(t!("pas de relief dans ce projet : en créer un à l'étape Dessin").to_owned());
        return Vec::new();
    };
    let (x, y) = stock_offset(project);
    let carte = makercraft_cam::carte::Carte {
        origine: Vec2::new(r.origin[0], r.origin[1]),
        pas: r.step,
        nx: r.nx,
        ny: r.ny,
        z: &r.z.0,
        brut: [x, y, x + project.stock.size[0], y + project.stock.size[1]],
    };
    let f = tp.carve.finish;
    let reglage = makercraft_cam::carte::Reglage {
        ecart: tp.stepover.max(0.05),
        passe: tp.stepdown.abs().max(0.05),
        profondeur: tp.depth.abs(),
        angle: tp.raster.unwrap_or(0.0),
        avance: tp.feed,
        plongee: tp.plunge,
        reste: if f { 0.0 } else { tp.carve.stock.max(0.0) },
        finition: f,
    };
    let zone = if tp.layers.is_empty() { &[] } else { cs };
    if !tp.layers.is_empty() && !cs.iter().any(|c| c.closed) {
        warnings.push(t!("aucun contour fermé dans les calques choisis : rien n'est usiné").to_owned());
        return Vec::new();
    }
    if tp.depth.abs() + 0.01 < r.depth() {
        warnings.push(tf!("le relief descend à {} mm, plus bas que ce parcours", makercraft_cam::gcode::num(r.depth())));
    }
    makercraft_cam::carte::usiner(heights_of(project, tp), &carte, zone, &tool_of(tp, 0), &reglage, &|| suivi.arrete())
}

fn prepare(project: &Project, cs: &[Contour], tp: &Toolpath, warnings: &mut Vec<String>, suivi: &Avancement) -> Prepared {
    let h = heights_of(project, tp);
    let refs: Vec<&Contour> = cs.iter().collect();
    let cut = Cut {
        tool_radius: tp.tool.cut_radius(),
        start_depth: tp.start_depth.clamp(0.0, tp.depth.abs()),
        end_depth: tp.depth.abs(),
        stepdown: tp.stepdown.abs().max(0.05),
        feed: tp.feed,
        plunge: tp.plunge,
        climb: tp.climb && tp.can_finish(),
        leave: 0.0,
    };
    let finish = if tp.can_finish() { tp.finish.clone() } else { FinishSettings::default() };
    if tp.kind == PathKind::Surfacage {
        let cut = Cut { stepdown: equal_step(cut.start_depth, cut.end_depth, cut.stepdown), ..cut };
        return Prepared::Steps(ops::surface(h, &facing_zone(project, tp), &cut, tp.stepover, tp.raster.unwrap_or(0.0)));
    }
    if tp.kind == PathKind::Relief3d {
        return Prepared::Steps(relief(project, cs, tp, warnings, suivi));
    }
    if tp.kind.needs_angle() && tp.half_angle_tan().is_none() {
        warnings.push(t!("il faut une fraise en V, avec son angle : rien n'est usiné").to_owned());
        return Prepared::Steps(Vec::new());
    }
    if tp.layers.is_empty() {
        warnings.push(t!("aucun calque choisi").to_owned());
    } else if cs.is_empty() {
        warnings.push(t!("les calques choisis sont vides").to_owned());
    }
    let closed: Vec<&Contour> = refs.iter().copied().filter(|c| c.closed).collect();
    let tabs = tabs_of(project, tp);
    if let Some(t) = &tabs
        && t.top_depth <= 0.0
    {
        warnings.push(t!("ponts aussi hauts que la découpe : rien ne sera coupé à leur place").to_owned());
    }
    match tp.kind {
        PathKind::ContourExterieur | PathKind::ContourInterieur => {
            let side = if tp.kind == PathKind::ContourExterieur { Side::Outside } else { Side::Inside };
            let items: Vec<(&Contour, Side)> = closed.iter().map(|c| (*c, side)).collect();
            if items.len() < refs.len() {
                warnings.push(t!("contours ouverts ignorés (utiliser « Sur le trait »)").to_owned());
            }
            cutout(&items, &passes(&cut, &finish, warnings), tabs.as_ref(), warnings)
        }
        PathKind::SurLeTrait => {
            let items: Vec<(&Contour, Side)> = refs.iter().map(|c| (*c, Side::OnLine)).collect();
            cutout(&items, &passes(&cut, &finish, warnings), tabs.as_ref(), warnings)
        }
        PathKind::Poche => {
            let mut regions = ops::regions(&closed);
            if let Some(d) = tp.rest {
                if d <= tp.tool.diameter + 1e-6 {
                    warnings.push(tf!("reprise après une fraise de {} mm : celle-ci doit être plus petite", makercraft_cam::gcode::num(d)));
                }
                regions = regions.iter().map(|r| ops::rest(r, d / 2.0, tp.tool.diameter / 2.0)).filter(|r| !r.0.is_empty()).collect();
                if regions.is_empty() && !closed.is_empty() {
                    warnings.push(t!("la fraise précédente a tout vidé : rien à reprendre").to_owned());
                    return Prepared::Steps(Vec::new());
                }
            }
            let lead = Lead { corners: reliefs_of(tp, &tight_corners(tp, cs)), ..lead_of(tp) };
            let clearing = tp.raster.map_or(Clearing::Rings, |angle| Clearing::Raster { angle });
            let mut steps = Vec::new();
            for (i, (pass, cut)) in passes(&cut, &finish, warnings).into_iter().enumerate() {
                steps.extend(pass.comment());
                let mut told = Vec::new();
                steps.extend(match pass {
                    Pass::Side => ops::pocket_walls(h, &regions, &cut, &lead, finish.roughing),
                    _ => ops::pocket(h, &regions, &cut, tp.stepover.max(0.05), clearing, Some(&lead), &mut told),
                });
                if i == 0 {
                    warnings.append(&mut told);
                }
            }
            Prepared::Steps(steps)
        }
        PathKind::Percage => {
            let d = &tp.drill;
            let chosen = |c: &&&Contour| d.only.is_none_or(|x| super::outillage::diametre(&c.points).is_some_and(|y| (x - y).abs() < 0.03));
            let pts: Vec<Vec2> = closed.iter().filter(chosen).map(|c| center(c)).collect();
            if let Some(x) = d.only.filter(|_| pts.is_empty() && !closed.is_empty()) {
                warnings.push(tf!("aucun cercle de {} mm dans les calques choisis", makercraft_cam::gcode::num(x)));
            }
            let levels = d.levels(cut.start_depth, tp.depth.abs() + tp.tip(), tp.stepdown.abs());
            let retreat = if d.chip_break { ops::Retreat::Break { back: d.back } } else { ops::Retreat::Clear { above: d.back } };
            if let Some(k) = d.keyhole.filter(|_| d.hole == makercraft_mkc::HoleKind::Serrure) {
                let pts = ops::nearest_order(pts, Vec2::ZERO, |p| *p);
                let fente = bore::Keyhole { depth: tp.depth.abs(), length: k.length, angle: k.angle, feed: tp.feed, plunge: tp.plunge };
                return Prepared::Steps(bore::keyhole(h, &pts, &fente, warnings));
            }
            if tp.interpolated() {
                return interpolate(h, closed.iter().copied().filter(|c| chosen(&c)).collect(), tp, &cut, &levels, retreat, warnings);
            }
            if let Some(th) = d.thread.filter(|_| tp.threaded()) {
                let t = bore::Thread {
                    tool_radius: tp.tool.cut_radius(),
                    major: th.major,
                    pitch: th.pitch,
                    start_depth: cut.start_depth,
                    end_depth: cut.start_depth + th.length.min((tp.depth.abs() - cut.start_depth).max(0.0)).max(0.0),
                    feed: tp.feed,
                    plunge: tp.plunge,
                };
                let pts = ops::nearest_order(pts, Vec2::ZERO, |p| *p);
                return Prepared::Steps(bore::thread_mill(h, &pts, &t, warnings));
            }
            let pts = ops::nearest_order(pts, Vec2::ZERO, |p| *p);
            Prepared::Steps(ops::drill_levels(h, &pts, &levels, retreat, tp.plunge))
        }
        PathKind::Gravure => {
            let cut = Cut { stepdown: equal_step(cut.start_depth, cut.end_depth, cut.stepdown), ..cut };
            Prepared::Steps(ops::engrave(h, &refs, &cut))
        }
        PathKind::GravureV => {
            let v = VCut {
                angle: tp.tool.angle,
                radius: tp.tool.cut_radius(),
                start_depth: cut.start_depth,
                max_depth: cut.end_depth,
                stepdown: cut.stepdown,
                stepover: tp.stepover.max(0.05),
                feed: tp.feed,
                plunge: tp.plunge,
                floor: !tp.keep_middle,
                solid: tp.plug,
            };
            let mut steps = if closed.is_empty() { Vec::new() } else { vcarve::vcarve(h, &ops::regions(&closed), &v, warnings) };
            // tracé ouvert : aucune largeur à suivre, la pointe reste à la profondeur demandée
            let open: Vec<&Contour> = refs.iter().copied().filter(|c| !c.closed).collect();
            if !open.is_empty() {
                let cut = Cut { stepdown: equal_step(cut.start_depth, cut.end_depth, cut.stepdown), ..cut };
                steps.extend(ops::engrave(h, &open, &cut));
            }
            Prepared::Steps(steps)
        }
        PathKind::Chanfrein => {
            if closed.len() < refs.len() {
                warnings.push(t!("contours ouverts ignorés : un chanfrein demande des contours fermés").to_owned());
            }
            let side = match tp.chamfer.side {
                EdgeSide::Auto => None,
                EdgeSide::Piece => Some(Side::Outside),
                EdgeSide::Trou => Some(Side::Inside),
            };
            let mut c = Chamfer {
                angle: tp.tool.angle,
                radius: tp.tool.cut_radius(),
                width: tp.chamfer.width.max(0.01),
                tip: tp.chamfer.tip.max(0.0),
                start_depth: tp.start_depth.max(0.0),
                stepdown: cut.stepdown,
                feed: tp.feed,
                plunge: tp.plunge,
            };
            c.stepdown = equal_step(c.start_depth, c.depth(), c.stepdown);
            Prepared::Steps(vcarve::chamfer(h, &closed, side, &c, warnings))
        }
        PathKind::Texture => {
            let s = &tp.texture;
            let t = Texture {
                angle: tp.raster.unwrap_or(0.0),
                pitch: tp.stepover,
                min_length: s.min_length,
                max_length: s.max_length,
                variation: s.variation,
                seed: s.seed,
            };
            Prepared::Steps(makercraft_cam::texture::texture(h, &ops::regions(&closed), &cut, &t))
        }
        // traités plus haut
        PathKind::Surfacage | PathKind::Relief3d => Prepared::Steps(Vec::new()),
    }
}

/// Perçage à la fraise droite : les cercles plus larges qu'elle, et tous ceux d'une fraisure, se
/// font par interpolation (ébauche puis finition) ; les autres, à sa taille, en plongée.
fn interpolate(
    h: Heights,
    cs: Vec<&Contour>,
    tp: &Toolpath,
    cut: &Cut,
    levels: &[f64],
    retreat: ops::Retreat,
    warnings: &mut Vec<String>,
) -> Prepared {
    let r = cut.tool_radius;
    let cone = tp.drill.countersink.map(|c| (c.diameter / 2.0, (c.angle.clamp(10.0, 170.0) / 2.0).to_radians().tan()));
    let etages: Vec<(f64, f64)> = tp.drill.counterbore.iter().chain(&tp.drill.steps).map(|c| (c.diameter / 2.0, c.depth.max(0.0))).collect();
    let wider = cone.is_some() || !etages.is_empty();
    let (mut holes, mut plunged, mut odd) = (Vec::new(), Vec::new(), 0);
    for c in cs {
        // diamètre imposé (avant-trou, alésage) à la place de celui du cercle dessiné
        let drawn = super::outillage::diametre(&c.points);
        match drawn.map(|d| tp.drill.diameter.filter(|x| *x > 0.0).unwrap_or(d)) {
            Some(d) if d / 2.0 > r + 0.01 || wider => holes.push(Hole { center: center(c), radius: d / 2.0, cone, steps: etages.clone() }),
            Some(_) => plunged.push(center(c)),
            None => {
                odd += 1;
                plunged.push(center(c));
            }
        }
    }
    if odd > 0 {
        warnings.push(tf!("{odd} contour(s) qui ne sont pas des cercles : la fraise y plonge au centre"));
    }
    if cone.is_some_and(|(top, _)| holes.iter().any(|h| top <= h.radius + 1e-6)) {
        warnings.push(t!("fraisure pas plus large que le trou : seul le trou droit est fait").to_owned());
    }
    let holes = ops::nearest_order(holes, Vec2::ZERO, |h| h.center);
    let b = Bore {
        tool_radius: r,
        start_depth: cut.start_depth,
        end_depth: cut.end_depth,
        stepdown: cut.stepdown,
        stepover: tp.stepover,
        feed: tp.feed,
        plunge: tp.plunge,
        finish_stock: tp.drill.finish_stock,
        cone_pass: tp.drill.cone_pass_pct / 100.0,
    };
    let mut steps = bore::bore(h, &holes, &b, warnings);
    if !plunged.is_empty() {
        let pts = ops::nearest_order(plunged, Vec2::ZERO, |p| *p);
        steps.extend(ops::drill_levels(h, &pts, levels, retreat, tp.plunge));
    }
    Prepared::Steps(steps)
}

/// Grille de copies calculée pour le dessin.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// Encombrement des contours usinés : xmin, ymin, xmax, ymax.
    pub piece: [f64; 4],
    /// Écart entre deux copies et pas de la grille (mm).
    pub gap: f64,
    pub pitch: [f64; 2],
    /// Place à garder autour des pièces pour l'outil de découpe.
    pub margin: f64,
    /// Place de chaque copie ; la première est le dessin lui-même.
    pub offsets: Vec<Place>,
}

/// Place d'une copie : le dessin tourné de `angle` degrés autour de son origine, puis déplacé de
/// `shift`. Une copie de la grille est seulement déplacée.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    pub shift: Vec2,
    pub angle: f64,
}

impl Place {
    pub fn at(shift: Vec2) -> Self {
        Self { shift, angle: 0.0 }
    }

    /// Point du dessin reporté sur la copie.
    pub fn apply(&self, p: Vec2) -> Vec2 {
        self.turn(p) + self.shift
    }

    /// Rotation seule (un écart, une direction).
    pub fn turn(&self, v: Vec2) -> Vec2 {
        if self.angle.abs() < 1e-12 {
            return v;
        }
        let (s, c) = self.angle.to_radians().sin_cos();
        Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
    }

    /// Rotation inverse.
    fn unturn(&self, v: Vec2) -> Vec2 {
        Place { angle: -self.angle, ..Place::default() }.turn(v)
    }

    fn same_angle(&self, o: &Place) -> bool {
        let d = (self.angle - o.angle).rem_euclid(360.0);
        !(1e-6..=360.0 - 1e-6).contains(&d)
    }
}

impl Layout {
    fn new(project: &Project, used: &[(&Toolpath, Vec<Contour>)]) -> Self {
        let mut b = Bounds2::default();
        for p in used.iter().flat_map(|(_, cs)| cs).flat_map(|c| &c.points) {
            b.include(*p);
        }
        let piece = if b.is_empty() { [0.0; 4] } else { [b.min.x, b.min.y, b.max.x, b.max.y] };
        let widest = |cut: bool| {
            used.iter()
                .filter(|(t, _)| if cut { t.kind.is_cutout() } else { t.kind != PathKind::Surfacage })
                .map(|(t, _)| t.tool.diameter)
                .fold(0.0, f64::max)
        };
        // place prise autour de la pièce : tout l'outil à l'extérieur, la moitié sur le trait
        let margin = used
            .iter()
            .map(|(t, cs)| match t.kind {
                // surépaisseur : celle de la pièce et celle de sa voisine
                PathKind::ContourExterieur => t.tool.diameter + 2.0 * t.finish.side_stock.max(0.0),
                PathKind::SurLeTrait | PathKind::Gravure => t.tool.diameter / 2.0,
                PathKind::GravureV if cs.iter().any(|c| !c.closed) => t.tool.diameter / 2.0,
                _ => 0.0,
            })
            .fold(0.0, f64::max);
        let tool = if widest(true) > 0.0 { widest(true) } else { widest(false) };
        // contour extérieur : deux pièces voisines partagent la même saignée, d'un seul passage
        let shared = used.iter().any(|(t, _)| t.kind == PathKind::ContourExterieur);
        let gap = project.grid.gap.unwrap_or(if shared { margin } else { tool + 2.0 }).max(0.0);
        let pitch = [piece[2] - piece[0] + gap, piece[3] - piece[1] + gap];
        let (cols, rows) = (project.grid.columns.max(1), project.grid.rows.max(1));
        let mut offsets = Vec::new();
        if !project.grid.placed.is_empty() {
            // copies posées une à une : le dessin, puis chacune à sa place
            offsets.push(Place::default());
            offsets.extend(project.grid.placed.iter().map(|q| Place { shift: Vec2::new(q.x, q.y), angle: q.angle }));
            return Self { piece, gap, pitch, margin, offsets };
        }
        // en serpentin : une rangée dans un sens, la suivante dans l'autre
        for j in 0..rows {
            for i in 0..cols {
                let i = if j % 2 == 0 { i } else { cols - 1 - i };
                // case vidée à la main : pas de copie
                if !project.grid.has(i, j) {
                    continue;
                }
                offsets.push(Place::at(Vec2::new(f64::from(i) * pitch[0], f64::from(j) * pitch[1])));
            }
        }
        Self { piece, gap, pitch, margin, offsets }
    }

    /// Colonnes et rangées qui tiennent sur le brut à partir de la place du dessin.
    pub fn fill(&self, project: &Project) -> (u32, u32) {
        let (ox, oy) = stock_offset(project);
        let n = |free: f64, pitch: f64| if pitch > 1e-6 && free > 0.0 { ((free / pitch + 1e-9).floor() as u32 + 1).min(GRID_MAX) } else { 1 };
        (
            n(ox + project.stock.size[0] - self.margin - self.piece[2], self.pitch[0]),
            n(oy + project.stock.size[1] - self.margin - self.piece[3], self.pitch[1]),
        )
    }

    /// Points du dessin reportés sur chaque copie, sans le dessin lui-même.
    pub fn on_copies(&self, points: &[Vec2]) -> Vec<Vec2> {
        self.offsets.iter().skip(1).flat_map(|o| points.iter().map(move |p| o.apply(*p))).collect()
    }

    /// Écart de la copie `j` à la copie `k`, vu dans le dessin de `k`, quand elles ont le même
    /// sens ; une copie tournée autrement ne partage pas de trait avec elle.
    fn relative(&self, j: usize, k: usize) -> Option<Vec2> {
        let (a, b) = (self.offsets.get(j)?, self.offsets.get(k)?);
        a.same_angle(b).then(|| b.unturn(a.shift - b.shift))
    }

    fn near(&self, d: &Vec2) -> bool {
        d.x.abs() < self.pitch[0] * 1.5 && d.y.abs() < self.pitch[1] * 1.5
    }

    /// Voisines de la copie `k` déjà usinées quand vient son tour : décalages depuis cette copie.
    fn done_before(&self, k: usize) -> Vec<Vec2> {
        (0..k).filter_map(|j| self.relative(j, k)).filter(|d| self.near(d)).collect()
    }

    /// Décalages d'une copie à ses voisines (la copie elle-même comprise).
    fn neighbours(&self, project: &Project) -> Vec<Vec2> {
        if !project.grid.placed.is_empty() {
            let mut out = vec![Vec2::ZERO];
            for k in 0..self.offsets.len() {
                for j in 0..self.offsets.len() {
                    if let Some(d) = self.relative(j, k).filter(|d| j != k && self.near(d))
                        && !out.iter().any(|o: &Vec2| (*o - d).length() < 1e-6)
                    {
                        out.push(d);
                    }
                }
            }
            return out;
        }
        let span = |n: u32| if n > 1 { vec![0.0, -1.0, 1.0] } else { vec![0.0] };
        let rows = span(project.grid.rows);
        span(project.grid.columns)
            .into_iter()
            .flat_map(|i| rows.iter().map(move |j| Vec2::new(i * self.pitch[0], j * self.pitch[1])).collect::<Vec<_>>())
            .collect()
    }

    fn checks(&self, project: &Project) -> Vec<String> {
        let mut out = Vec::new();
        if self.offsets.len() < 2 {
            return out;
        }
        if self.gap < self.margin - 0.01 {
            out.push(tf!(
                "Copies trop serrées : {:.2} mm d'écart pour un outil qui en demande {}, il entamerait la pièce voisine",
                self.gap,
                unites::pres(self.margin, 2)
            ));
        }
        let (ox, oy) = stock_offset(project);
        let s = project.stock.size;
        let [x0, y0, x1, y1] = self.piece;
        let coins = [Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)];
        let dehors = self
            .offsets
            .iter()
            .flat_map(|o| coins.iter().map(move |c| o.apply(*c)))
            .any(|q| q.x < ox - 1e-6 || q.y < oy - 1e-6 || q.x > ox + s[0] + 1e-6 || q.y > oy + s[1] + 1e-6);
        if dehors {
            out.push(t!("Des copies dépassent du brut").to_owned());
        }
        out
    }
}

/// Copies au plus par direction.
pub const GRID_MAX: u32 = 100;

/// Ce que donne un parcours : remarques, et ponts posés sur le contour du dessin.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PathInfo {
    /// Rang du parcours dans le projet.
    pub index: usize,
    pub warnings: Vec<String>,
    pub tabs: Vec<Vec2>,
    /// Points de départ des contours fermés, sur le dessin.
    pub starts: Vec<Vec2>,
    /// Coins qui peuvent recevoir un dégagement.
    pub corners: Vec<Vec2>,
}

/// Travail calculé, avec ce qu'il faut pour l'afficher.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    pub job: Job,
    pub paths: Vec<PathInfo>,
    pub layout: Layout,
    /// Contours des copies, sans le dessin lui-même.
    pub copies: Vec<Contour>,
    /// Rang de la copie de chaque contour de `copies` (1 : la première après le dessin).
    pub rangs: Vec<usize>,
    /// Projet déplié, quand la plaque porte des pièces d'autres fichiers (t401) : c'est lui que
    /// désignent les rangs de parcours du travail.
    pub projet: Option<Box<Project>>,
    /// Calques du dessin déplié.
    pub calques: Vec<(String, Vec<Contour>)>,
}

impl Built {
    /// Aucun parcours.
    pub fn empty() -> Self {
        let p = Project::default();
        let s = p.stock.size;
        let job = Job {
            title: String::new(),
            stock_size: (s[0], s[1], s[2]),
            stock_corner: stock_offset(&p),
            machine: String::new(),
            heights: heights(&p),
            groups: Vec::new(),
            design: Vec::new(),
            warnings: Vec::new(),
            park: makercraft_cam::Park::default(),
            arcs: true,
            pouces: false,
            approach: 0.0,
            finesse: 0.0,
            z0_under: p.stock.z_origin == makercraft_mkc::ZOrigin::Dessous,
            trial: makercraft_cam::job::Trial::default(),
            material: String::new(),
        };
        Self { job, paths: Vec::new(), layout: Layout::new(&p, &[]), copies: Vec::new(), rangs: Vec::new(), projet: None, calques: Vec::new() }
    }
}

/// Pose les entrées, les sorties et les dégagements d'une découpe.
fn entrer(plans: &mut [(Pass, ProfilePlan)], tp: &Toolpath, corners: &[Vec2], pieces: &[Contour], warnings: &mut Vec<String>) {
    let Some(((pass, first), others)) = plans.split_first_mut() else { return };
    let mut lead = Lead { corners: reliefs_of(tp, corners), ..lead_of(tp) };
    // flancs finis sans ébauche ici : l'arc plongerait sur toute la hauteur
    if matches!(pass, Pass::Side) && lead.entry == Entry::Arc {
        lead.entry = Entry::Helix;
    }
    first.lead(&lead, pieces, warnings);
    for (pass, plan) in others {
        plan.lead_like(first, matches!(pass, Pass::Side));
    }
}

/// Mouvements d'un parcours sur les contours d'une seule copie (texte différent par copie).
fn mouvements(project: &Project, cs: &[Contour], tp: &Toolpath, warnings: &mut Vec<String>, suivi: &Avancement) -> Vec<Step> {
    if cs.is_empty() {
        return Vec::new();
    }
    match prepare(project, cs, tp, warnings, suivi) {
        Prepared::Steps(s) => s,
        Prepared::Cutout(mut plans) => {
            let pieces: Vec<Contour> = cs.iter().filter(|c| c.closed).cloned().collect();
            entrer(&mut plans, tp, &tight_corners(tp, cs), &pieces, warnings);
            let h = heights_of(project, tp);
            plans.iter().flat_map(|(pass, plan)| pass.comment().into_iter().chain(plan.steps(h, warnings))).collect()
        }
    }
}

fn shifted(steps: &[Step], o: Place) -> impl Iterator<Item = Step> + '_ {
    let at = move |p: Vec3| {
        let q = o.apply(Vec2::new(p.x, p.y));
        Vec3::new(q.x, q.y, p.z)
    };
    steps.iter().map(move |s| match s {
        Step::Move(Move::Rapid(p)) => Step::Move(Move::Rapid(at(*p))),
        Step::Move(Move::Feed(p, f)) => Step::Move(Move::Feed(at(*p), *f)),
        Step::Comment(c) => Step::Comment(c.clone()),
    })
}

/// Une opération et ses mouvements, différents d'une copie à l'autre quand une découpe voisine est
/// déjà faite.
struct Repeated {
    op: Operation,
    /// Variantes des mouvements, et celle de chaque copie.
    steps: Vec<Vec<Step>>,
    which: Vec<usize>,
    /// Fait une seule fois pour toute la plaque (surfaçage).
    once: bool,
}

impl Repeated {
    fn new(op: Operation, p: Prepared, layout: &Layout, h: Heights) -> Self {
        let mut variants: Vec<(Vec<Vec2>, Vec<Step>)> = Vec::new();
        let mut which = Vec::with_capacity(layout.offsets.len());
        match p {
            Prepared::Cutout(plans) => {
                for k in 0..layout.offsets.len() {
                    let done = layout.done_before(k);
                    let same = |v: &Vec<Vec2>| v.len() == done.len() && done.iter().all(|d| v.iter().any(|e| (*d - *e).length() < 1e-6));
                    let i = variants.iter().position(|(v, _)| same(v)).unwrap_or_else(|| {
                        // les remarques sont celles de la première copie, déjà notées
                        let steps = plans
                            .iter()
                            .flat_map(|(pass, plan)| pass.comment().into_iter().chain(plan.steps_beside(h, &done, &mut Vec::new())))
                            .collect();
                        variants.push((done, steps));
                        variants.len() - 1
                    });
                    which.push(i);
                }
            }
            Prepared::Steps(s) => {
                variants.push((Vec::new(), s));
                which.resize(layout.offsets.len(), 0);
            }
        }
        Self { once: false, op, steps: variants.into_iter().map(|v| v.1).collect(), which }
    }

    fn copy(&self, k: usize, o: Place) -> impl Iterator<Item = Step> + '_ {
        shifted(&self.steps[self.which[k]], o)
    }
}

/// Répète les opérations d'un outil sur toutes les copies : parcours par parcours, ou pièce par
/// pièce.
fn repeat(ops: &[Repeated], offsets: &[Place], piece_by_piece: bool) -> Vec<Operation> {
    let n = offsets.len();
    if n < 2 {
        return ops.iter().map(|r| Operation { steps: r.copy(0, Place::default()).collect(), ..r.op.clone() }).collect();
    }
    if piece_by_piece {
        return offsets
            .iter()
            .enumerate()
            .flat_map(|(k, o)| {
                ops.iter().filter(move |r| k == 0 || !r.once).map(move |r| Operation {
                    name: if r.once { r.op.name.clone() } else { tf!("{} - pièce {}/{n}", r.op.name, k + 1) },
                    steps: r.copy(k, *o).collect(),
                    warnings: if k == 0 { r.op.warnings.clone() } else { Vec::new() },
                    stop: r.op.stop.clone().filter(|_| k == 0),
                    ..r.op.clone()
                })
            })
            .collect();
    }
    ops.iter()
        .map(|r| {
            if r.once {
                return Operation { steps: r.copy(0, Place::default()).collect(), ..r.op.clone() };
            }
            let mut steps = Vec::new();
            for (k, o) in offsets.iter().enumerate() {
                steps.push(Step::Comment(tf!("pièce {}/{n}", k + 1)));
                steps.extend(r.copy(k, *o));
            }
            Operation { steps, ..r.op.clone() }
        })
        .collect()
}

/// Numéro T de chaque parcours : celui du magasin, sinon le premier numéro libre (ni au magasin,
/// `reserved`, ni pris par un autre outil du projet).
fn numbers(used: &[&Toolpath], reserved: &[u32]) -> Vec<i64> {
    let mut given: Vec<(&PathTool, i64)> = Vec::new();
    let mut out = Vec::with_capacity(used.len());
    for t in used {
        let n = if let Some(n) = t.tool.number {
            i64::from(n)
        } else if let Some((_, n)) = given.iter().find(|(o, _)| o.same(&t.tool)) {
            *n
        } else {
            let taken = |n: i64| {
                reserved.iter().copied().chain(used.iter().filter_map(|t| t.tool.number)).any(|r| i64::from(r) == n)
                    || given.iter().any(|(_, g)| *g == n)
            };
            let n = (1..).find(|n| !taken(*n)).unwrap_or(0);
            given.push((&t.tool, n));
            n
        };
        out.push(n);
    }
    out
}

/// [`build_with`] sans magasin.
#[cfg(test)]
pub fn build(project: &Project, sketch: &Sketch, title: &str) -> Built {
    build_from(project, &Drawing::read(sketch), title, &[], &Avancement::default()).unwrap_or_else(|| panic!("calcul arrêté"))
}

/// Grille de copies seule, sans calculer les trajets.
pub fn layout(project: &Project, sketch: &Sketch) -> Layout {
    layout_de(project, &Drawing::read(sketch))
}

/// La même, sur un dessin déjà lu.
pub fn layout_de(project: &Project, drawing: &Drawing) -> Layout {
    let used: Vec<(&Toolpath, Vec<Contour>)> =
        project.toolpaths.iter().filter(|t| t.enabled && t.setup == project.setup).map(|t| (t, drawing.contours(&t.layers))).collect();
    Layout::new(&Montage::de(project).projet(project), &used)
}

/// Silhouette de la pièce à imbriquer : l'enveloppe convexe des contours découpés (sinon de tous
/// les contours usinés), dans le repère du dessin. Vide sans parcours.
pub fn silhouette(project: &Project, sketch: &Sketch) -> Vec<Vec2> {
    silhouette_de(project, &Drawing::read(sketch))
}

/// La même, sur un dessin déjà lu.
pub fn silhouette_de(project: &Project, drawing: &Drawing) -> Vec<Vec2> {
    let used: Vec<(&Toolpath, Vec<Contour>)> =
        project.toolpaths.iter().filter(|t| t.enabled && t.kind != PathKind::Surfacage).map(|t| (t, drawing.contours(&t.layers))).collect();
    let cut: Vec<Vec2> = used.iter().filter(|(t, _)| t.kind.is_cutout()).flat_map(|(_, cs)| cs).flat_map(|c| c.points.iter().copied()).collect();
    let points = if cut.len() >= 3 { cut } else { used.iter().flat_map(|(_, cs)| cs).flat_map(|c| c.points.iter().copied()).collect() };
    hull(points)
}

/// Paires de pièces qui se touchent, dessin compris (rang 0) : leurs enveloppes convexes à moins de
/// `ecart` l'une de l'autre. Une pièce creuse peut donc être signalée à tort.
fn trop_proches(piece: &[Vec2], places: &[Place], ecart: f64) -> Vec<(usize, usize)> {
    if piece.len() < 3 {
        return Vec::new();
    }
    let formes: Vec<Vec<Vec2>> = places.iter().map(|o| piece.iter().map(|p| o.apply(*p)).collect()).collect();
    formes_trop_proches(&formes, ecart)
}

/// Paires d'enveloppes convexes à moins de `ecart` l'une de l'autre ; une forme vide est ignorée.
pub fn formes_trop_proches(formes: &[Vec<Vec2>], ecart: f64) -> Vec<(usize, usize)> {
    // écart selon les normales des côtés de `a` : le plus grand vide que l'une d'elles montre
    let vide = |a: &[Vec2], b: &[Vec2]| {
        (0..a.len())
            .filter_map(|i| {
                let d = a[(i + 1) % a.len()] - a[i];
                let l = d.length();
                // enveloppe dans le sens trigonométrique : la normale sortante est à droite
                (l > 1e-9).then(|| b.iter().map(|p| ((p.x - a[i].x) * d.y - (p.y - a[i].y) * d.x) / l).fold(f64::INFINITY, f64::min))
            })
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let mut v = Vec::new();
    for i in 0..formes.len() {
        for j in i + 1..formes.len() {
            if formes[i].len() < 3 || formes[j].len() < 3 {
                continue;
            }
            if vide(&formes[i], &formes[j]).max(vide(&formes[j], &formes[i])) < ecart {
                v.push((i, j));
            }
        }
    }
    v
}

/// Enveloppe convexe (chaîne monotone), dans le sens trigonométrique.
pub fn hull(mut v: Vec<Vec2>) -> Vec<Vec2> {
    v.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    v.dedup_by(|a, b| (*a - *b).length() < 1e-9);
    if v.len() < 3 {
        return v;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut h: Vec<Vec2> = Vec::with_capacity(v.len() * 2);
    for pass in 0..2 {
        let start = h.len();
        let it: Box<dyn Iterator<Item = &Vec2>> = if pass == 0 { Box::new(v.iter()) } else { Box::new(v.iter().rev()) };
        for p in it {
            while h.len() >= start + 2 && cross(h[h.len() - 2], h[h.len() - 1], *p) <= 0.0 {
                h.pop();
            }
            h.push(*p);
        }
        h.pop();
    }
    h
}

/// Travail complet, dans l'ordre des parcours : ceux qui se suivent avec le même outil forment un
/// groupe, répété sur les copies de la grille. `reserved` : numéros T du magasin.
#[cfg(test)]
pub fn build_with(project: &Project, sketch: &Sketch, title: &str, reserved: &[u32]) -> Built {
    build_from(project, &Drawing::read(sketch), title, reserved, &Avancement::default()).unwrap_or_else(|| panic!("calcul arrêté"))
}

/// Le même calcul sur un dessin déjà lu ; `None` s'il a été arrêté en route.
pub fn build_from(project: &Project, drawing: &Drawing, title: &str, reserved: &[u32], suivi: &Avancement) -> Option<Built> {
    // tout se calcule dans le repère du dessin ; les trajets sont posés sur le montage à la fin
    let vue = Montage::de(project);
    let montage = project;
    let dans_le_dessin = vue.projet(project);
    let project = &dans_le_dessin;
    let h = heights(project);
    let active: Vec<(usize, &Toolpath)> = project.toolpaths.iter().enumerate().filter(|(_, t)| t.enabled && t.setup == project.setup).collect();
    let used: Vec<(&Toolpath, Vec<Contour>)> = active.iter().map(|(_, t)| (*t, suivis(project, drawing, t))).collect();
    suivi.total.store(used.len(), Ordering::Relaxed);
    let layout = Layout::new(project, &used);
    let contact = {
        let decoupes = || used.iter().filter(|(t, _)| t.kind.is_cutout());
        let points = decoupes().flat_map(|(_, cs)| cs).flat_map(|c| c.points.iter().copied()).collect();
        let fraise = decoupes().map(|(t, _)| t.tool.diameter).fold(0.0, f64::max);
        // placées par MakerCraft, les copies peuvent partager un trait de fraise, pas moins
        if project.grid.placed.is_empty() { Vec::new() } else { trop_proches(&hull(points), &layout.offsets, fraise - 0.02) }
    };
    let mut paths: Vec<PathInfo> = active.iter().map(|(i, _)| PathInfo { index: *i, ..PathInfo::default() }).collect();
    let mut prepared: Vec<Prepared> = Vec::with_capacity(used.len());
    for ((t, cs), info) in used.iter().zip(&mut paths) {
        if suivi.arrete() {
            return None;
        }
        prepared.push(prepare(project, cs, t, &mut info.warnings, suivi));
        suivi.fait.fetch_add(1, Ordering::Relaxed);
    }

    // ponts de tous les parcours ; une découpe qui passerait dans le pont d'un autre (copie
    // voisine, ou contour tout proche) se relève aussi à cet endroit
    let mut ties: Vec<(Vec<Vec2>, f64, f64, f64)> = Vec::new();
    for ((p, (t, _)), info) in prepared.iter().zip(&used).zip(&mut paths) {
        if let Prepared::Cutout(plans) = p
            && let Some((_, plan)) = plans.first()
        {
            let marks = plan.tabs();
            info.tabs = marks.iter().map(|m| m.0).collect();
            if !marks.is_empty() {
                ties.push((marks.into_iter().map(|m| m.1).collect(), t.tabs.width, t.tool.diameter / 2.0, plan.top_depth()));
            }
        }
    }
    let around = layout.neighbours(project);
    for p in &mut prepared {
        if let Prepared::Cutout(plans) = p {
            for (points, width, radius, top) in &ties {
                for o in &around {
                    let moved: Vec<Vec2> = points.iter().map(|q| *q + *o).collect();
                    for (_, plan) in plans.iter_mut() {
                        plan.guard(&moved, *width, *radius, *top);
                    }
                }
            }
        }
    }

    // entrées et sorties, une fois tous les ponts placés : hors des pièces, copies comprises
    let pieces: Vec<Contour> = used
        .iter()
        .filter(|(t, _)| t.kind.is_cutout())
        .flat_map(|(_, cs)| cs)
        .filter(|c| c.closed)
        .flat_map(|c| around.iter().map(move |o| Contour { points: c.points.iter().map(|p| *p + *o).collect(), closed: true }))
        .collect();
    for ((p, (tp, cs)), info) in prepared.iter_mut().zip(&used).zip(&mut paths) {
        info.corners = tight_corners(tp, cs);
        let Prepared::Cutout(plans) = p else { continue };
        entrer(plans, tp, &info.corners, &pieces, &mut info.warnings);
        info.starts = plans.first().map(|(_, p)| p.starts()).unwrap_or_default();
    }

    let (variantes, mut textes) = Variantes::calculer(&project.grid.series, drawing, layout.offsets.len());
    let sorties = {
        let fixes = used.iter().filter(|(t, _)| t.kind.is_cutout() && !variantes.touche(&t.layers));
        variantes.debordent(&hull(fixes.flat_map(|(_, cs)| cs).flat_map(|c| c.points.iter().copied()).collect()))
    };
    if !sorties.is_empty() {
        let v: Vec<String> = sorties.iter().take(6).map(|k| (k + 1).to_string()).collect();
        textes.push(tf!("Texte plus large que la pièce : copie(s) {}{}", v.join(", "), if sorties.len() > 6 { "..." } else { "" }));
    }

    let mut groups: Vec<(ToolGroup, Vec<Repeated>)> = Vec::new();
    let mut mounted: Option<&PathTool> = None;
    let numbers = numbers(&used.iter().map(|(t, _)| *t).collect::<Vec<_>>(), reserved);
    for (((p, (tp, _)), info), number) in prepared.into_iter().zip(&used).zip(&mut paths).zip(numbers) {
        if suivi.arrete() {
            return None;
        }
        if let Prepared::Cutout(plans) = &p
            && let Some((_, plan)) = plans.first()
        {
            plan.steps(heights_of(project, tp), &mut info.warnings);
        }
        // un texte par copie : ces parcours se calculent copie par copie
        let mut propres: Vec<Vec<Step>> = Vec::new();
        if tp.kind != PathKind::Surfacage && variantes.touche(&tp.layers) {
            if tp.kind.is_cutout() && !variantes.seulement(&tp.layers) {
                info.warnings.push(t!("le texte qui change d'une copie à l'autre doit avoir son propre parcours : ici, les ponts des pièces voisines ne sont pas contournés").to_owned());
            }
            for k in 1..layout.offsets.len() {
                if suivi.arrete() {
                    return None;
                }
                let mut w = Vec::new();
                propres.push(mouvements(project, &variantes.contours(drawing, &tp.layers, k), tp, &mut w, suivi));
                w.retain(|m| !info.warnings.contains(m));
                info.warnings.extend(w);
            }
        }
        let op = Operation {
            name: tp.name.clone(),
            kind: tp.kind.label().to_owned(),
            rpm: tp.rpm,
            steps: Vec::new(),
            warnings: info.warnings.clone(),
            path: info.index,
            stop: tp.stop.as_ref().map(consigne),
        };
        let mut op = Repeated { once: tp.kind == PathKind::Surfacage, ..Repeated::new(op, p, &layout, heights_of(project, tp)) };
        for (k, s) in propres.into_iter().enumerate() {
            op.which[k + 1] = op.steps.len();
            op.steps.push(s);
        }
        match groups.last_mut() {
            Some(g) if mounted.is_some_and(|m| m.same(&tp.tool)) => g.1.push(op),
            _ => groups.push((
                ToolGroup { collet_mm: tp.tool.collet, shank_mm: tp.tool.shank, ..ToolGroup::new(tool_of(tp, number), Vec::new()) },
                vec![op],
            )),
        }
        mounted = Some(&tp.tool);
    }
    let groups = groups.into_iter().map(|(g, ops)| ToolGroup { ops: repeat(&ops, &layout.offsets, project.grid.piece_by_piece), ..g }).collect();

    let mut copies: Vec<Contour> = Vec::new();
    let mut rangs = Vec::new();
    let mut seen: Vec<&String> = Vec::new();
    for l in used.iter().flat_map(|(t, _)| &t.layers) {
        if seen.contains(&l) {
            continue;
        }
        seen.push(l);
        for (k, o) in layout.offsets.iter().enumerate().skip(1) {
            for c in variantes.contours(drawing, std::slice::from_ref(l), k) {
                copies.push(Contour { points: c.points.iter().map(|p| o.apply(*p)).collect(), closed: c.closed });
                rangs.push(k);
            }
        }
    }
    let s = project.stock.size;
    let mut design = drawing.all();
    design.extend(copies.iter().cloned());
    // dégagement derrière le brut, sans dépasser la course de la machine
    let travel = montage.machine.travel;
    let behind = travel[1] - montage.stock.on_table(travel)[1] - s[1];
    let mut job = Job {
        title: title.to_owned(),
        stock_size: (s[0], s[1], s[2]),
        stock_corner: stock_offset(montage),
        machine: project.machine.name.clone(),
        heights: h,
        groups,
        design,
        warnings: layout.checks(project),
        park: makercraft_cam::Park::Stock { margin: behind.clamp(0.0, 10.0) },
        arcs: true,
        pouces: false,
        approach: 0.0,
        finesse: 0.0,
        z0_under: project.stock.z_origin == makercraft_mkc::ZOrigin::Dessous,
        trial: makercraft_cam::job::Trial::default(),
        material: project.stock.material.clone(),
    };
    if !contact.is_empty() {
        let paires: Vec<String> = contact.iter().take(4).map(|(a, b)| tf!("{} et {}", a + 1, b + 1)).collect();
        let suite = if contact.len() > 4 { "..." } else { "" };
        job.warnings.push(tf!("Copies trop proches, la fraise entamerait la voisine : {}{suite}", paires.join(", ")));
    }
    job.warnings.extend(textes);
    vue.poser(&mut job);
    Some(Built { job, paths, layout, copies, rangs, projet: None, calques: Vec::new() })
}

/// Rang du contour fermé d'un parcours le plus proche de `p`.
pub fn contour_at(sketch: &Sketch, tp: &Toolpath, p: Vec2) -> Option<usize> {
    let d = |c: &Contour| makercraft_cam::tabs::Ring::new(c.points.clone()).nearest(p).1;
    contours_of(sketch, &tp.layers)
        .iter()
        .filter(|c| c.closed && c.points.len() >= 3)
        .map(d)
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|x| x.0)
}

/// Point le plus proche de `p` sur les contours fermés d'un parcours, et sa distance.
pub fn snap_to_contours(sketch: &Sketch, tp: &Toolpath, p: Vec2) -> Option<(Vec2, f64)> {
    contours_of(sketch, &tp.layers)
        .into_iter()
        .filter(|c| c.closed && c.points.len() >= 3)
        .map(|c| {
            let r = Ring::new(c.points);
            let (s, d) = r.nearest(p);
            (r.point(s), d)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Mouvements d'une opération en polylignes 3D : (points, rapide ?).
pub fn polylines(op: &Operation, start: [f64; 3]) -> Vec<(Vec<[f64; 3]>, bool)> {
    let mut out: Vec<(Vec<[f64; 3]>, bool)> = Vec::new();
    let mut last = start;
    for st in &op.steps {
        let Step::Move(m) = st else { continue };
        let (p, rapid) = match m {
            Move::Rapid(p) => (*p, true),
            Move::Feed(p, _) => (*p, false),
        };
        let p = [p.x, p.y, p.z];
        match out.last_mut() {
            Some((pts, r)) if *r == rapid => pts.push(p),
            _ => out.push((vec![last, p], rapid)),
        }
        last = p;
    }
    out
}

/// Position du coin avant gauche du brut dans le repère du dessin (zéro pièce).
pub fn stock_offset(project: &Project) -> (f64, f64) {
    let [x, y] = project.stock.corner_from_zero();
    (x, y)
}

/// Passage du repère du dessin à celui du montage affiché (t192) : le dessin est tracé dans le
/// repère du premier montage ; les suivants peuvent retourner la pièce ou changer de zéro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Montage {
    /// Coin avant gauche du brut vu du zéro : celui du dessin, celui du montage.
    dessin: (f64, f64),
    ici: (f64, f64),
    taille: [f64; 2],
    flip: Flip,
}

impl Montage {
    pub fn de(p: &Project) -> Self {
        let premier = if p.setup == 0 { &p.stock } else { p.setups.first().map_or(&p.stock, |s| &s.stock) };
        let coin = |s: &makercraft_mkc::Stock| {
            let [x, y] = s.corner_from_zero();
            (x, y)
        };
        Self { dessin: coin(premier), ici: coin(&p.stock), taille: [p.stock.size[0], p.stock.size[1]], flip: p.stock.flip }
    }

    pub fn neutre(&self) -> bool {
        self.flip == Flip::Aucun && self.dessin == self.ici
    }

    /// Coin du brut dans le repère du dessin.
    pub fn coin_dessin(&self) -> (f64, f64) {
        self.dessin
    }

    fn miroir(&self, u: f64, v: f64) -> (f64, f64) {
        match self.flip {
            Flip::Aucun => (u, v),
            Flip::X => (u, self.taille[1] - v),
            Flip::Y => (self.taille[0] - u, v),
        }
    }

    pub fn vers_machine(&self, p: Vec2) -> Vec2 {
        let (u, v) = self.miroir(p.x - self.dessin.0, p.y - self.dessin.1);
        Vec2::new(u + self.ici.0, v + self.ici.1)
    }

    pub fn vers_dessin(&self, p: Vec2) -> Vec2 {
        let (u, v) = self.miroir(p.x - self.ici.0, p.y - self.ici.1);
        Vec2::new(u + self.dessin.0, v + self.dessin.1)
    }

    /// Le projet vu dans le repère du dessin. En miroir, avaler devient opposition : le sens est
    /// inversé d'avance pour que la pièce soit bien usinée dans le sens choisi.
    fn projet(&self, p: &Project) -> Project {
        let mut q = p.clone();
        if p.setup != 0
            && let Some(s) = p.setups.first()
        {
            q.stock.xy_origin = s.stock.xy_origin;
        }
        q.stock.flip = Flip::Aucun;
        if self.flip != Flip::Aucun {
            for t in &mut q.toolpaths {
                t.climb = !t.climb;
            }
        }
        q
    }

    fn poser(&self, job: &mut Job) {
        if self.neutre() {
            return;
        }
        let at = |p: Vec3| {
            let q = self.vers_machine(Vec2::new(p.x, p.y));
            Vec3::new(q.x, q.y, p.z)
        };
        for o in job.groups.iter_mut().flat_map(|g| &mut g.ops) {
            for s in &mut o.steps {
                if let Step::Move(m) = s {
                    *m = match *m {
                        Move::Rapid(p) => Move::Rapid(at(p)),
                        Move::Feed(p, f) => Move::Feed(at(p), f),
                    };
                }
            }
        }
        for p in job.design.iter_mut().flat_map(|c| &mut c.points) {
            *p = self.vers_machine(*p);
        }
    }
}

/// Consigne d'un arrêt : la note, puis les brides à poser et à retirer (dans cet ordre, pour que
/// la pièce reste toujours tenue).
fn consigne(s: &makercraft_mkc::Stop) -> String {
    let mut v = Vec::new();
    if !s.note.trim().is_empty() {
        v.push(s.note.trim().to_owned());
    }
    if !s.add.is_empty() {
        v.push(format!("poser {}", s.add.join(", ")));
    }
    if !s.remove.is_empty() {
        v.push(tf!("puis retirer {}", s.remove.join(", ")));
    }
    if v.is_empty() { t!("verifier avant de continuer").to_owned() } else { v.join(" ; ") }
}

/// Le segment `a`-`b` passe-t-il au-dessus du rectangle (x0, y0, x1, y1) plus bas que `height` ?
fn crosses(a: Vec3, b: Vec3, r: [f64; 4], height: f64) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, v, lo, hi) in [(a.x, d.x, r[0], r[2]), (a.y, d.y, r[1], r[3])] {
        if v.abs() < 1e-12 {
            if p <= lo || p >= hi {
                return false;
            }
        } else {
            let (u, w) = ((lo - p) / v, (hi - p) / v);
            t0 = t0.max(u.min(w));
            t1 = t1.min(u.max(w));
        }
    }
    t0 < t1 + 1e-12 && (a.z + d.z * t0).min(a.z + d.z * t1) < height
}

/// Le segment `a`-`b` passe-t-il à moins de `d` du point `c` (vu de dessus), plus bas que `height` ?
fn near_disc(a: Vec3, b: Vec3, c: Vec2, d: f64, height: f64) -> bool {
    let (ab, ac) = (Vec2::new(b.x - a.x, b.y - a.y), Vec2::new(c.x - a.x, c.y - a.y));
    let l2 = ab.x * ab.x + ab.y * ab.y;
    if l2 < 1e-12 {
        return ac.length() < d && a.z.min(b.z) < height;
    }
    // portion du segment dans le disque
    let t = (ac.x * ab.x + ac.y * ab.y) / l2;
    let h2 = d * d - (ac - ab * t).length().powi(2);
    if h2 <= 0.0 {
        return false;
    }
    let k = (h2 / l2).sqrt();
    let (t0, t1) = ((t - k).max(0.0), (t + k).min(1.0));
    t0 < t1 && (a.z + (b.z - a.z) * t0).min(a.z + (b.z - a.z) * t1) < height
}

/// Le trajet passe-t-il à moins de `r` de la zone `c`, plus bas que `height` ? `off` : origine de
/// la zone dans le repère du trajet. Tout le trajet compte, pas seulement ses sommets.
pub fn path_hits(op: &Operation, c: &makercraft_mkc::Clamp, off: (f64, f64), r: f64, height: f64) -> bool {
    let r = r + c.margin.max(0.0);
    let zone = [c.x + off.0 - r, c.y + off.1 - r, c.x + off.0 + c.w + r, c.y + off.1 + c.h + r];
    let [cx, cy] = c.center();
    let mut last: Option<Vec3> = None;
    op.moves().any(|m| {
        let p = m.target();
        let a = last.replace(p).unwrap_or(p);
        crosses(a, p, zone, height) && (!c.round || near_disc(a, p, Vec2::new(cx + off.0, cy + off.1), r + c.w.min(c.h) / 2.0, height))
    })
}

/// Usinages qui passent dans une zone de bridage (sous le dessus de la bride) : (parcours, bride).
/// C'est le bord de la fraise qui compte, et seulement les brides en place à ce moment-là.
pub fn clamp_hits(project: &Project, job: &Job) -> Vec<(String, String)> {
    let mut hits = Vec::new();
    let off = stock_offset(project);
    for g in &job.groups {
        for op in &g.ops {
            for c in project.clamps_at(op.path) {
                if path_hits(op, c, off, g.tool.diameter / 2.0, c.height) {
                    hits.push((op.name.clone(), c.name.clone()));
                }
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_mkc::{Clamp, Grid, TabSettings, Toolpath};

    fn job(p: &Project, s: &Sketch, title: &str) -> Job {
        build(p, s, title).job
    }

    /// Pièce retournée (t192) : chaque montage n'usine que ses parcours, en miroir autour du
    /// milieu du brut.
    #[test]
    fn a_flipped_setup_mirrors_its_own_paths() {
        let s = square_sketch();
        let mut p = cutout(false);
        p.stock.size = [100.0, 80.0, 10.0];
        let droit = job(&p, &s, "essai");
        p.add_setup();
        p.stock.flip = makercraft_mkc::Flip::Y;
        assert!(job(&p, &s, "essai").groups.is_empty());
        p.toolpaths[0].setup = 1;
        let envers = job(&p, &s, "essai");
        let bornes = |j: &Job| {
            j.groups
                .iter()
                .flat_map(|g| &g.ops)
                .flat_map(Operation::moves)
                .filter(|m| matches!(m, Move::Feed(..)))
                .fold((f64::MAX, f64::MIN), |(a, b), m| (a.min(m.target().x), b.max(m.target().x)))
        };
        let ((a, b), (c, d)) = (bornes(&droit), bornes(&envers));
        assert!((a + d - 100.0).abs() < 0.01 && (b + c - 100.0).abs() < 0.01, "{a} {b} / {c} {d}");
        p.show_setup(0);
        assert!(job(&p, &s, "essai").groups.is_empty());
    }

    fn square_sketch() -> Sketch {
        let mut s = Sketch::new();
        for t in ["rectang", "20,20", "60,50"] {
            if let Err(e) = s.session.cmdline(t) {
                panic!("{t} : {e}");
            }
        }
        s
    }

    #[test]
    fn copies_too_close_are_told() {
        let carre = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)].map(|p| Vec2::new(p.0, p.1));
        let places = [Place::default(), Place::at(Vec2::new(23.0, 0.0)), Place { shift: Vec2::new(10.0, 24.0), angle: 45.0 }];
        // 3 mm entre les deux premières ; la troisième, tournée de 45°, est à 4 mm du dessin
        assert_eq!(trop_proches(&carre, &places, 2.98), Vec::<(usize, usize)>::new());
        assert_eq!(trop_proches(&carre, &places, 3.5), [(0, 1)]);
        assert_eq!(trop_proches(&carre, &[Place::default(), Place::at(Vec2::new(15.0, 5.0))], 0.0), [(0, 1)]);
    }

    #[test]
    fn the_silhouette_is_a_convex_hull() {
        let pts = [(0.0, 0.0), (10.0, 0.0), (5.0, 2.0), (10.0, 4.0), (0.0, 4.0), (5.0, 1.0)];
        let h = hull(pts.iter().map(|p| Vec2::new(p.0, p.1)).collect());
        assert_eq!(h.len(), 4, "{h:?}");
    }

    #[test]
    fn outside_profile_follows_the_layer() {
        let s = square_sketch();
        let mut p = Project::default();
        p.toolpaths.push(Toolpath { name: "Découpe".into(), layers: vec!["Contour 1".into()], depth: 3.0, stepdown: 1.0, ..Toolpath::default() });
        let job = job(&p, &s, "essai");
        assert_eq!(job.groups.len(), 1);
        let op = &job.groups[0].ops[0];
        assert!(op.warnings.is_empty(), "{:?}", op.warnings);
        let lowest = op.moves().map(|m| m.target().z).fold(f64::INFINITY, f64::min);
        assert!((lowest + 3.0).abs() < 1e-6, "{lowest}");
        // contour extérieur : l'outil passe hors du carré
        let min_x = op.moves().map(|m| m.target().x).fold(f64::INFINITY, f64::min);
        assert!(min_x < 20.0 - 1.0, "{min_x}");
        assert!(!polylines(op, [0.0, 0.0, 5.0]).is_empty());
        let code = makercraft_cam::gcode::write_all(&job);
        assert!(code.contains("G1"));
    }

    #[test]
    fn empty_layer_choice_is_reported_and_clamps_are_checked() {
        let s = square_sketch();
        let mut p = Project::default();
        p.toolpaths.push(Toolpath { name: "Vide".into(), ..Toolpath::default() });
        p.toolpaths.push(Toolpath { name: "Découpe".into(), layers: vec!["Contour 1".into()], ..Toolpath::default() });
        p.clamps.push(Clamp { name: "B1".into(), x: 15.0, y: 15.0, w: 10.0, h: 10.0, height: 15.0, ..Clamp::default() });
        let job = job(&p, &s, "essai");
        assert!(job.groups[0].ops[0].warnings.iter().any(|w| w.contains("aucun calque")));
        let hits = clamp_hits(&p, &job);
        assert!(hits.iter().any(|(op, c)| op == "Découpe" && c == "B1"), "{hits:?}");
    }

    fn cutout(tabs: bool) -> Project {
        let mut p = Project::default();
        p.stock.size = [200.0, 150.0, 3.0];
        p.toolpaths.push(Toolpath {
            name: "Découpe".into(),
            layers: vec!["Contour 1".into()],
            tabs: TabSettings { enabled: tabs, ..TabSettings::default() },
            ..Toolpath::default()
        });
        p
    }

    #[test]
    fn a_long_edge_over_a_clamp_is_seen() {
        let s = square_sketch();
        let mut p = cutout(false);
        // bride au milieu du bord du bas : aucun sommet du trajet n'est dedans
        p.clamps.push(Clamp { name: "B1".into(), x: 35.0, y: 5.0, w: 8.0, h: 14.0, height: 10.0, ..Clamp::default() });
        assert_eq!(clamp_hits(&p, &job(&p, &s, "essai")).len(), 1);
        p.clamps[0].y = -10.0;
        assert!(clamp_hits(&p, &job(&p, &s, "essai")).is_empty());
    }

    #[test]
    fn tabs_reach_the_job() {
        let s = square_sketch();
        let b = build(&cutout(true), &s, "essai");
        assert!(b.paths[0].tabs.len() >= 2, "{:?}", b.paths);
        assert!(b.paths[0].warnings.is_empty(), "{:?}", b.paths[0].warnings);
        // dessus des ponts à 2 mm du dessous du brut : traversées à Z-1
        let feeds_at = |j: &Job, z: f64| {
            let mut last = None;
            j.groups[0].ops[0]
                .moves()
                .filter(|m| {
                    let q = m.target();
                    let same = last.replace(q).is_some_and(|l: Vec3| (l.z - z).abs() < 1e-9 && (q.z - z).abs() < 1e-9);
                    same && matches!(m, Move::Feed(..))
                })
                .count()
        };
        assert!(feeds_at(&b.job, -1.0) > feeds_at(&job(&cutout(false), &s, "essai"), -1.0));
        // le temps compte les ponts
        let h = b.job.heights;
        assert!((b.job.groups[0].stats(h).seconds - job(&cutout(false), &s, "essai").groups[0].stats(h).seconds).abs() > 0.1);
        let code = makercraft_cam::gcode::write_all(&b.job);
        assert!(code.is_ascii());
    }

    #[test]
    fn the_grid_repeats_every_toolpath() {
        let s = square_sketch();
        let mut p = cutout(true);
        p.toolpaths.push(Toolpath {
            name: "Trait".into(),
            kind: PathKind::Gravure,
            depth: 0.5,
            layers: vec!["Contour 1".into()],
            ..Toolpath::default()
        });
        let one = build(&p, &s, "essai");
        let lengths = |j: &Job| j.groups[0].stats(j.heights).cut_length;
        p.grid = Grid { columns: 3, rows: 2, ..Grid::default() };
        let six = build(&p, &s, "essai");
        // pièce de 40 x 30, outil de 3,175
        assert!((six.layout.pitch[0] - 43.175).abs() < 1e-6 && (six.layout.pitch[1] - 33.175).abs() < 1e-6, "{:?}", six.layout);
        assert_eq!(six.layout.offsets.len(), 6);
        assert_eq!(six.copies.len(), 5);
        let marks = six.layout.on_copies(&[Vec2::ZERO]);
        assert_eq!(marks, six.layout.offsets[1..].iter().map(|o| o.shift).collect::<Vec<_>>());
        assert!(six.job.warnings.is_empty(), "{:?}", six.job.warnings);
        assert_eq!(six.job.groups[0].ops.len(), 2);
        // les bords communs ne sont coupés qu'une fois
        assert!(lengths(&six.job) > 4.0 * lengths(&one.job) && lengths(&six.job) < 5.5 * lengths(&one.job));
        p.grid.piece_by_piece = true;
        let pieces = build(&p, &s, "essai");
        let names: Vec<&str> = pieces.job.groups[0].ops.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names.len(), 12);
        assert_eq!(&names[..3], ["Découpe - pièce 1/6", "Trait - pièce 1/6", "Découpe - pièce 2/6"]);
        assert!((lengths(&pieces.job) - lengths(&six.job)).abs() < 1e-6);
        // remplir : 200 x 150 à partir de (20, 20)
        assert_eq!(six.layout.fill(&p), (4, 3));
        // une case vidée à la main : cinq pièces, rien à sa place
        p.grid.toggle(1, 1);
        let five = build(&p, &s, "essai");
        let vide = Vec2::new(six.layout.pitch[0], six.layout.pitch[1]);
        assert_eq!((five.layout.offsets.len(), p.grid.count()), (5, 5));
        assert!(!five.layout.offsets.iter().any(|o| (o.shift - vide).length() < 1e-6));
        assert_eq!(five.job.groups[0].ops.len(), 10);
        p.grid = Grid { columns: 5, rows: 3, gap: Some(1.0), ..Grid::default() };
        let bad = build(&p, &s, "essai");
        assert_eq!(bad.job.warnings.len(), 2, "{:?}", bad.job.warnings);
    }

    #[test]
    fn each_copy_has_its_own_text() {
        use makercraft_dao::text::{Align, Font, Support, TextSpec, trace};
        let mut s = square_sketch();
        let spec = TextSpec { text: "!!nom!!".into(), font: Font::Stroke(0), height: 5.0, spacing: 0.0, align: Align::Center, support: Support::Line(0.0), center: Vec2::new(35.0, 35.0), lift: 0.0 };
        // posé ailleurs que prévu : le texte a été déplacé depuis
        let v = trace(&TextSpec { text: "I".into(), center: Vec2::new(40.0, 35.0), ..spec.clone() }).unwrap_or_else(|e| panic!("{e}")).0;
        s.add_strokes("Texte", "Nom", &v).unwrap_or_else(|e| panic!("{e}"));
        let mut p = cutout(true);
        p.toolpaths.push(Toolpath { name: "Trait".into(), kind: PathKind::Gravure, depth: 0.5, layers: vec!["Nom".into()], ..Toolpath::default() });
        let noms = ["I", "II", "IIII", "IIIIIIIIIIIIIIIIIIIIIIIIIIIIIIII"];
        let rows = noms.iter().map(|n| vec![(*n).to_owned()]).collect();
        p.grid = Grid { columns: 3, rows: 1, series: vec![super::super::serie::garder(&spec, "Nom", vec!["nom".into()], rows, 0)], ..Grid::default() };
        let b = build(&p, &s, "essai");
        // une plongée par lettre, au milieu de chaque pièce
        let plongees = |b: &Built| {
            let mut z = 5.0;
            let mut v = Vec::new();
            for st in &b.job.groups[0].ops[1].steps {
                if let Step::Move(Move::Rapid(q) | Move::Feed(q, _)) = st {
                    if q.z < -1e-6 && z > -1e-6 {
                        v.push(q.x);
                    }
                    z = q.z;
                }
            }
            v
        };
        let x = plongees(&b);
        assert_eq!(x.len(), 7, "{x:?}");
        for (i, k) in [(0..1, 0.0), (1..3, 1.0), (3..7, 2.0)] {
            let v = &x[i];
            let m = v.iter().sum::<f64>() / v.len() as f64;
            assert!((m - 40.0 - k * b.layout.pitch[0]).abs() < 1.0, "{k} {v:?}");
        }
        assert_eq!(b.copies.len(), 2 + 6);
        assert_eq!(b.rangs.len(), b.copies.len());
        assert!(b.job.warnings.iter().any(|w| w.contains("1 ligne(s)")), "{:?}", b.job.warnings);
        // plaque suivante : le dernier nom est trop large, et il manque deux noms
        p.grid.series[0].first = 2;
        let v = trace(&TextSpec { text: "IIII".into(), ..spec }).unwrap_or_else(|e| panic!("{e}")).0;
        let h = s.objects_on("Nom");
        s.retirer("Texte", &h).unwrap_or_else(|e| panic!("{e}"));
        s.add_strokes("Texte", "Nom", &v).unwrap_or_else(|e| panic!("{e}"));
        let b = build(&p, &s, "essai");
        assert!(b.job.warnings.iter().any(|w| w.contains("1 copie(s) sans texte")) && b.job.warnings.iter().any(|w| w.contains("plus large") && w.contains('2')), "{:?}", b.job.warnings);
    }

    /// Ébauche à 0,3 mm des flancs et 0,5 mm du fond, puis les deux finitions à la cote.
    #[test]
    fn roughing_and_finishing_meet_the_size() {
        let s = square_sketch();
        let mut p = cutout(true);
        let t = &mut p.toolpaths[0];
        (t.depth, t.stepdown) = (3.0, 1.0);
        t.finish = FinishSettings { side_stock: 0.3, floor_stock: 0.5, side: true, floor: true, side_feed: Some(321.0), ..FinishSettings::default() };
        let r = t.tool.diameter / 2.0;
        // gauche du contour : distance du centre de l'outil au bord, par profondeur
        let lefts = |p: &Project, x: f64| {
            let mut z: Vec<f64> = job(p, &s, "essai").groups[0].ops[0]
                .moves()
                .filter(|m| matches!(m, Move::Feed(q, _) if (q.x - x).abs() < 1e-3))
                .map(|m| m.target().z)
                .collect();
            z.sort_by(f64::total_cmp);
            z.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            z
        };
        let rough = lefts(&p, 20.0 - r - 0.3);
        assert!(rough.iter().any(|z| (z + 2.5).abs() < 1e-6) && rough.iter().any(|z| (z + 2.5 / 3.0).abs() < 1e-6), "{rough:?}");
        let last = lefts(&p, 20.0 - r);
        assert!(last.first().is_some_and(|z| (z + 3.0).abs() < 1e-6) && !last.iter().any(|z| (z + 2.5).abs() < 1e-6), "{last:?}");
        let j = job(&p, &s, "essai");
        assert!(j.groups[0].ops[0].warnings.is_empty(), "{:?}", j.groups[0].ops[0].warnings);
        assert!(j.groups[0].ops[0].moves().any(|m| matches!(m, Move::Feed(_, f) if *f == 321.0)));
        // deux copies : la surépaisseur de chacune garde sa place
        p.grid = Grid { columns: 2, rows: 1, ..Grid::default() };
        assert!((build(&p, &s, "essai").layout.gap - (2.0 * r + 0.6)).abs() < 1e-9);
        p.grid = Grid::default();
        // finition des flancs seule
        p.toolpaths[0].finish.roughing = false;
        p.toolpaths[0].finish.floor = false;
        assert!(lefts(&p, 20.0 - r - 0.3).is_empty() && !lefts(&p, 20.0 - r).is_empty());
        // sens : en avalant, l'extérieur se parcourt en horaire
        let turn = |p: &Project| {
            let q: Vec<Vec2> =
                job(p, &s, "essai").groups[0].ops[0].moves().filter(|m| matches!(m, Move::Feed(..))).map(|m| m.target().xy()).collect();
            q.windows(2).map(|w| (w[0] - Vec2::new(40.0, 35.0)).cross(w[1] - Vec2::new(40.0, 35.0))).sum::<f64>()
        };
        assert!(turn(&p) > 0.0);
        p.toolpaths[0].climb = true;
        assert!(turn(&p) < 0.0);
    }

    #[test]
    fn facing_is_done_once_and_heights_are_respected() {
        let s = square_sketch();
        let mut p = cutout(false);
        p.toolpaths.insert(0, Toolpath { name: "Dessus".into(), kind: PathKind::Surfacage, depth: 0.5, ..Toolpath::default() });
        p.grid = Grid { columns: 2, rows: 2, ..Grid::default() };
        for piece_by_piece in [false, true] {
            p.grid.piece_by_piece = piece_by_piece;
            let j = job(&p, &s, "essai");
            let n = j.groups.iter().flat_map(|g| &g.ops).filter(|o| o.name.starts_with("Dessus")).count();
            assert_eq!(n, 1);
            let op = &j.groups[0].ops[0];
            assert!(op.warnings.is_empty(), "{:?}", op.warnings);
            let x = op.moves().map(|m| m.target().x).fold(f64::INFINITY, f64::min);
            assert!((x + 13.0 - 3.175 / 2.0).abs() < 1e-6, "{x}");
        }
        // déplacements bas entre deux zones d'un même parcours, jamais entre deux parcours
        p.toolpaths[1].retract = Some(2.0);
        p.toolpaths[1].approach = Some(0.5);
        let j = job(&p, &s, "essai");
        for op in j.groups.iter().flat_map(|g| &g.ops) {
            let z: Vec<f64> = op.moves().map(|m| m.target().z).collect();
            assert_eq!((z.first(), z.last()), (Some(&5.0), Some(&5.0)));
        }
        assert!(j.groups[0].ops.iter().flat_map(Operation::moves).any(|m| (m.target().z - 0.5).abs() < 1e-9));
    }

    #[test]
    fn leads_never_touch_the_copies() {
        let s = square_sketch();
        let mut p = cutout(true);
        p.grid = Grid { columns: 2, rows: 2, ..Grid::default() };
        // copies à un diamètre de fraise : pas de place pour une hélice, rampe ; plus loin, elle tient
        for (entry, gap) in [
            (EntryKind::Arc, None),
            (EntryKind::Helice, None),
            (EntryKind::Rampe, None),
            (EntryKind::Arc, Some(12.0)),
            (EntryKind::Helice, Some(12.0)),
        ] {
            p.grid.gap = gap;
            for finish in [false, true] {
                p.toolpaths[0].lead = makercraft_mkc::LeadSettings { entry, exit: true, overlap: 3.0, ..Default::default() };
                p.toolpaths[0].finish = FinishSettings { side_stock: if finish { 0.2 } else { 0.0 }, side: finish, ..FinishSettings::default() };
                let b = build(&p, &s, "essai");
                if gap.is_some() {
                    assert!(b.paths[0].warnings.is_empty(), "{entry:?} : {:?}", b.paths[0].warnings);
                }
                assert_eq!(b.paths[0].starts.len(), 1);
                let r = p.toolpaths[0].tool.diameter / 2.0;
                let rings: Vec<_> = b.job.design.iter().filter(|c| c.closed).map(|c| makercraft_cam::tabs::Ring::new(c.points.clone())).collect();
                for m in b.job.groups.iter().flat_map(|g| &g.ops).flat_map(Operation::moves).filter(|m| m.target().z < 0.0) {
                    for k in &rings {
                        assert!(k.nearest(m.target().xy()).1 > r - 0.03, "{entry:?} {finish} : {m:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn corners_are_cleared_one_by_one() {
        // un carré vidé ou découpé de l'intérieur : la fraise atteint les coins demandés
        let s = square_sketch();
        for kind in [PathKind::ContourInterieur, PathKind::Poche] {
            let mut p = cutout(false);
            p.toolpaths[0].kind = kind;
            let r = p.toolpaths[0].tool.diameter / 2.0;
            let reach = |p: &Project, c: Vec2| {
                let j = job(p, &s, "essai");
                let moves: Vec<Vec2> =
                    j.groups[0].ops[0].moves().filter(|m| matches!(m, Move::Feed(q, _) if q.z < 0.0)).map(|m| m.target().xy()).collect();
                moves.iter().map(|q| (*q - c).length()).fold(f64::INFINITY, f64::min)
            };
            let b = build(&p, &s, "essai");
            assert_eq!(b.paths[0].corners.len(), 4, "{kind:?}");
            let c = b.paths[0].corners.clone();
            assert!((reach(&p, c[0]) - r * 2f64.sqrt()).abs() < 0.01);
            for k in [ReliefKind::Diagonal, ReliefKind::Horizontal, ReliefKind::Vertical] {
                p.toolpaths[0].relief.kind = k;
                assert!(c.iter().all(|q| (reach(&p, *q) - r).abs() < 0.01), "{kind:?} {k:?}");
            }
            p.toolpaths[0].relief.corners = vec![([c[1].x, c[1].y], ReliefKind::Aucun)];
            assert!(reach(&p, c[1]) > r * 1.4 && (reach(&p, c[0]) - r).abs() < 0.01);
        }
    }

    #[test]
    fn v_tools_rest_and_texture_make_paths() {
        let s = square_sketch();
        let mut p = cutout(false);
        p.toolpaths[0].depth = 2.0;
        let low = |p: &Project| {
            let b = build(p, &s, "essai");
            let z = b.job.groups[0].ops[0].moves().map(|m| m.target().z).fold(0.0, f64::min);
            (z, b.paths[0].warnings.clone())
        };
        // sans fraise en V, rien n'est usiné et c'est dit
        for kind in [PathKind::GravureV, PathKind::Chanfrein] {
            p.toolpaths[0].kind = kind;
            let (z, w) = low(&p);
            assert!(z >= 0.0 && w.iter().any(|w| w.contains("fraise en V")), "{w:?}");
        }
        p.toolpaths[0].tool.angle = 90.0;
        assert!((low(&p).0 + 1.5).abs() < 0.01, "chanfrein : {:?}", low(&p));
        assert!((p.toolpaths[0].chamfer_depth().unwrap_or(0.0) - 1.5).abs() < 1e-9);
        for kind in [PathKind::GravureV, PathKind::Texture] {
            p.toolpaths[0].kind = kind;
            let (z, w) = low(&p);
            assert!(z < -1.0 && z > -2.001 && w.is_empty(), "{kind:?} : {z} {w:?}");
        }
        // reprise : la même poche, moins longue que l'ébauche complète
        p.toolpaths[0].kind = PathKind::Poche;
        let moves = |p: &Project| build(p, &s, "essai").job.groups[0].ops[0].moves().filter(|m| matches!(m, Move::Feed(..))).count();
        let d = p.toolpaths[0].tool.diameter;
        assert!(moves(&p) > 0);
        p.toolpaths[0].rest = Some(d * 2.0);
        assert!(moves(&p) > 0 && low(&p).1.is_empty());
        p.toolpaths[0].rest = Some(d);
        assert!(low(&p).1.iter().any(|w| w.contains("plus petite")));
    }

    #[test]
    fn v_carving_follows_open_strokes_at_the_chosen_depth() {
        let mut s = square_sketch();
        let mut p = cutout(false);
        (p.toolpaths[0].kind, p.toolpaths[0].depth, p.toolpaths[0].stepdown, p.toolpaths[0].tool.angle) = (PathKind::GravureV, 1.0, 0.6, 90.0);
        let longueur = |p: &Project, s: &Sketch| {
            let b = build(p, s, "essai");
            assert!(b.paths[0].warnings.is_empty(), "{:?}", b.paths[0].warnings);
            let m: Vec<Vec3> = b.job.groups[0].ops[0].moves().map(|m| m.target()).collect();
            // pointe au fond, à l'écart du carré
            m.windows(2).filter(|w| w.iter().all(|q| (q.z + 1.0).abs() < 1e-9 && q.x > 100.0)).map(|w| (w[1] - w[0]).length()).sum::<f64>()
        };
        assert!(longueur(&p, &s) < 1e-9);
        for t in ["line", "110,10", "130,10", ""] {
            if let Err(e) = s.session.cmdline(t) {
                panic!("{t} : {e}");
            }
        }
        assert!((longueur(&p, &s) - 20.0).abs() < 1e-6, "{}", longueur(&p, &s));
    }

    #[test]
    fn the_number_of_tabs_is_per_piece() {
        let s = square_sketch();
        let mut p = cutout(true);
        for n in [3, 4, 6] {
            p.toolpaths[0].tabs.count = Some(n);
            assert_eq!(build(&p, &s, "essai").paths[0].tabs.len(), n as usize);
        }
    }

    #[test]
    fn a_stopped_computation_gives_nothing() {
        let (p, s) = (cutout(true), square_sketch());
        let suivi = Avancement::default();
        assert!(build_from(&p, &Drawing::read(&s), "essai", &[], &suivi).is_some());
        assert_eq!(suivi.etat(), (1, 1));
        suivi.arreter();
        assert!(build_from(&p, &Drawing::read(&s), "essai", &[], &suivi).is_none());
    }

    #[test]
    fn only_the_chosen_holes_are_drilled() {
        let mut s = Sketch::new();
        for t in ["circle", "20,20", "2", "circle", "40,20", "2", "circle", "60,20", "4"] {
            if let Err(e) = s.session.cmdline(t) {
                panic!("{t} : {e}");
            }
        }
        let mut p = Project::default();
        // un foret plonge ; une fraise droite plus petite tournerait dans le Ø8 (interpolation)
        let drill = PathTool { kind: "drill".into(), diameter: 4.0, ..PathTool::default() };
        p.toolpaths.push(Toolpath {
            kind: PathKind::Percage,
            tool: drill,
            layers: vec!["Contour 1".into()],
            depth: 5.0,
            stepdown: 2.0,
            ..Toolpath::default()
        });
        let holes = |p: &Project| {
            let mut x: Vec<i64> =
                job(p, &s, "essai").groups[0].ops[0].moves().filter(|m| m.target().z < 0.0).map(|m| m.target().x.round() as i64).collect();
            x.dedup();
            x
        };
        assert_eq!(holes(&p), [20, 40, 60]);
        p.toolpaths[0].drill.only = Some(4.0);
        assert_eq!(holes(&p), [20, 40]);
    }

    /// Essai t325 (18/12/2026) : une seule fraise droite Ø2 fait le trou de Ø3,4 et sa fraisure
    /// de Ø6,5, par interpolation, ébauche puis finition.
    #[test]
    fn a_flat_end_mill_makes_the_whole_countersunk_hole() {
        let mut s = Sketch::new();
        if let Err(e) = s.session.cmdline("circle 20,20 1.7") {
            panic!("{e}");
        }
        let flat = PathTool { kind: "flat".into(), diameter: 2.0, flutes: 2, ..PathTool::default() };
        let mut p = Project::default();
        let mut tp =
            Toolpath { kind: PathKind::Percage, tool: flat, layers: vec!["Contour 1".into()], depth: 3.2, stepdown: 1.0, ..Toolpath::default() };
        tp.drill.countersink = Some(makercraft_mkc::Countersink { diameter: 6.5, angle: 90.0 });
        p.toolpaths.push(tp);
        let b = build(&p, &s, "essai");
        assert!(b.job.warnings.is_empty(), "{:?}", b.job.warnings);
        let c = Vec2::new(20.0, 20.0);
        let cuts: Vec<Vec3> =
            b.job.groups[0].ops[0].moves().filter(|m| matches!(m, Move::Feed(..)) && m.target().z < 0.0).map(Move::target).collect();
        // bord de la fraise : jamais hors du cône ni du trou, et il les atteint
        let wall = |z: f64| (3.25 + z).max(1.7);
        assert!(cuts.iter().all(|q| (q.xy() - c).length() + 1.0 <= wall(q.z) + 0.02));
        let at = |lo: f64, hi: f64| {
            cuts.iter().filter(|q| -q.z > lo && -q.z <= hi).map(|q| (q.xy() - c).length() + 1.0 - wall(q.z)).fold(f64::MIN, f64::max)
        };
        assert!(at(0.0, 1.5).abs() < 0.02, "fraisure : {}", at(0.0, 1.5));
        assert!(at(3.1, 3.2).abs() < 0.02, "fond du trou : {}", at(3.1, 3.2));
        assert!((cuts.iter().map(|q| q.z).fold(0.0, f64::min) + 3.2).abs() < 1e-6);
        // plus de fraisure : le trou droit seul, toujours fini au diamètre
        p.toolpaths[0].drill.countersink = None;
        let b = build(&p, &s, "essai");
        let far = b.job.groups[0].ops[0].moves().filter(|m| m.target().z < -0.5).map(|m| (m.target().xy() - c).length()).fold(0.0, f64::max);
        assert!((far - 0.7).abs() < 0.02, "{far}");
    }

    /// Remarque de Manu (12/12/2026) : deux pièces voisines, un seul passage entre elles.
    #[test]
    fn a_shared_edge_is_cut_once() {
        let s = square_sketch();
        let mut p = cutout(false);
        p.toolpaths[0].depth = 3.0;
        p.toolpaths[0].stepdown = 1.0;
        for piece_by_piece in [false, true] {
            p.grid = Grid { columns: 3, rows: 2, gap: None, piece_by_piece, ..Grid::default() };
            let b = build(&p, &s, "essai");
            assert!(b.job.warnings.is_empty(), "{:?}", b.job.warnings);
            // passages au fond, au milieu de chaque côté de chaque pièce
            let passes = |q: Vec2| {
                let mut n = 0;
                for op in &b.job.groups[0].ops {
                    let mut last: Option<Vec3> = None;
                    for m in op.moves() {
                        let c = m.target();
                        let a = last.replace(c).unwrap_or(c);
                        let (d, v) = (c.xy() - a.xy(), q - a.xy());
                        let l = d.length();
                        if matches!(m, Move::Feed(..))
                            && (a.z + 3.0).abs() < 1e-6
                            && (c.z + 3.0).abs() < 1e-6
                            && l > 1e-9
                            && (d.cross(v) / l).abs() < 1e-3
                            && (0.0..l).contains(&(d.dot(v) / l))
                        {
                            n += 1;
                        }
                    }
                }
                n
            };
            let r = 3.175 / 2.0;
            for o in &b.layout.offsets {
                for q in [Vec2::new(20.0 - r, 33.0), Vec2::new(60.0 + r, 33.0), Vec2::new(39.0, 20.0 - r), Vec2::new(39.0, 50.0 + r)] {
                    assert_eq!(passes(q + o.shift), 1, "{:?}", q + o.shift);
                }
            }
        }
        // écart plus grand : chaque pièce a son propre tour
        p.grid = Grid { columns: 2, rows: 1, gap: Some(10.0), ..Grid::default() };
        let two = build(&p, &s, "essai").job;
        p.grid = Grid::default();
        let one = build(&p, &s, "essai").job;
        assert!((two.groups[0].stats(two.heights).cut_length - 2.0 * one.groups[0].stats(one.heights).cut_length).abs() < 1e-6);
    }

    #[test]
    fn the_list_order_is_the_machining_order() {
        let s = square_sketch();
        let mut p = Project::default();
        let tp = |name: &str, d: f64, number: Option<u32>| Toolpath {
            name: name.into(),
            layers: vec!["Contour 1".into()],
            tool: PathTool { name: format!("F{d}"), diameter: d, number, collet: number.map(|_| d), ..PathTool::default() },
            ..Toolpath::default()
        };
        p.toolpaths = vec![tp("a", 3.0, Some(12)), tp("b", 1.0, None), tp("c", 2.0, None), tp("d", 3.0, Some(12)), tp("e", 3.0, Some(12))];
        let job = build_with(&p, &s, "essai", &[1, 2]).job;
        let got: Vec<(i64, usize)> = job.groups.iter().map(|g| (g.tool.number, g.ops.len())).collect();
        // T du magasin, et numéros libres pour les autres
        assert_eq!(got, [(12, 1), (3, 1), (4, 1), (12, 2)]);
        let code = makercraft_cam::gcode::write_all(&job);
        assert!(code.contains("T12") && code.contains("pince ER11 3"), "{code}");
    }

    #[test]
    fn a_start_depth_leaves_the_top_alone() {
        let s = square_sketch();
        let mut p = Project::default();
        let base = Toolpath { layers: vec!["Contour 1".into()], start_depth: 2.0, ..Toolpath::default() };
        p.toolpaths.push(Toolpath { kind: PathKind::Gravure, depth: 2.5, stepdown: 0.5, ..base.clone() });
        p.toolpaths.push(Toolpath { kind: PathKind::Percage, depth: 6.0, stepdown: 2.0, ..base.clone() });
        p.toolpaths.push(Toolpath { kind: PathKind::Poche, depth: 3.0, stepdown: 0.5, ..base });
        let job = job(&p, &s, "essai");
        for (op, first) in job.groups[0].ops.iter().zip([-2.5, -4.0, -2.5]) {
            let mut lowest = 0.0f64;
            let mut feeds = Vec::new();
            for m in op.moves() {
                let z = m.target().z;
                // jamais de descente rapide sous ce que ce parcours a lui-même creusé
                assert!(!matches!(m, Move::Rapid(_)) || z >= lowest - 1e-9, "{} : rapide à {z}", op.kind);
                if matches!(m, Move::Feed(..)) {
                    lowest = lowest.min(z);
                    feeds.push(z);
                }
            }
            let z = feeds.into_iter().find(|z| *z < -1e-9).unwrap_or(0.0);
            assert!((z - first).abs() < 1e-9, "{} : première passe à {z}", op.kind);
        }
    }

    /// Aucune copie ne doit couper les ponts de sa voisine.
    #[test]
    fn copies_keep_each_other_s_tabs() {
        let s = square_sketch();
        let mut p = cutout(true);
        // pont sur le bord droit seulement : la copie de droite passe dans la même saignée
        p.toolpaths[0].tabs.points = Some(vec![[60.0, 40.0]]);
        p.grid = Grid { columns: 2, ..Grid::default() };
        let b = build(&p, &s, "essai");
        let tab = Vec2::new(60.0 + 3.175 / 2.0, 40.0);
        let mut last: Option<Vec3> = None;
        for m in b.job.groups[0].ops[0].moves() {
            let q = m.target();
            let a = last.replace(q).unwrap_or(q);
            for i in 0..=200 {
                let c = a + (q - a) * (f64::from(i) / 200.0);
                assert!(c.z >= -1.0 - 1e-6 || (c.xy() - tab).length() >= 3.175 / 2.0 - 1e-6, "pont coupé en {c:?}");
            }
        }
        assert_eq!(b.paths[0].tabs.len(), 1);
    }

    #[test]
    fn points_snap_to_the_contour() {
        let s = square_sketch();
        let p = cutout(true);
        let Some((q, d)) = snap_to_contours(&s, &p.toolpaths[0], Vec2::new(40.0, 17.0)) else { panic!("contour") };
        assert!((q - Vec2::new(40.0, 20.0)).length() < 1e-6 && (d - 3.0).abs() < 1e-6);
    }
}
