//! Pièces venues d'autres projets `.mkc`, posées sur la plaque sans être recopiées (t401).
//!
//! Le projet ne garde que le chemin, et la place de chaque exemplaire (`Grid::externes`). Au
//! moment du calcul, les parcours de chaque fichier sont ajoutés à une copie du projet, une fois
//! par exemplaire, avec leurs contours et leurs points posés à la main remis en place. Tout ce qui
//! suit (contrôles, simulation, G-code, coût) travaille sur ce projet déplié.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use makercraft_c2d::Contour;
use makercraft_dao::sketch::Sketch;
use makercraft_geom::Vec2;
use makercraft_langue::{t, tf};
use makercraft_mkc::{Externe, MkcFile, PathKind, Placed, Project, Toolpath};

use super::toolpaths::{self, Drawing};

/// Un fichier relu : son projet et les contours de son dessin.
#[derive(Debug)]
pub(super) struct Source {
    pub projet: Project,
    pub dessin: Drawing,
}

impl Source {
    pub fn lire(p: &Path) -> Result<Self, String> {
        let f = MkcFile::read(p)?;
        let dessin = match &f.drawing {
            Some((nom, octets)) => Drawing::read(&Sketch::from_bytes(octets, nom)?),
            None => Drawing::default(),
        };
        Ok(Self { projet: f.project, dessin })
    }

    /// Parcours repris : ceux du premier montage, sauf le relief et le surfaçage, qui valent pour
    /// tout un brut.
    fn parcours(&self) -> impl Iterator<Item = &Toolpath> {
        self.projet.toolpaths.iter().filter(|t| t.enabled && t.setup == 0 && !matches!(t.kind, PathKind::Relief3d | PathKind::Surfacage))
    }

    /// Silhouette à ranger et place demandée par la fraise du contour.
    pub fn encombrement(&self) -> (Vec<Vec2>, f64) {
        let p = Project { toolpaths: self.parcours().cloned().collect(), setup: 0, ..self.projet.clone() };
        (toolpaths::silhouette_de(&p, &self.dessin), toolpaths::layout_de(&p, &self.dessin).margin)
    }

    /// Ce que le fichier contient et qui ne sera pas repris, ou qui ne va pas avec cette plaque.
    fn reserves(&self, plaque: &Project) -> Vec<String> {
        let p = &self.projet;
        let mut v = Vec::new();
        // une épaisseur convertie depuis un ancien fichier vaut parfois 3.0000000000000004
        let epaisseur = |p: &Project| (p.stock.size[2] * 1000.0).round() / 1000.0;
        if (epaisseur(p) - epaisseur(plaque)).abs() > 0.05 {
            v.push(tf!("réglé pour un brut de {} mm, la plaque en fait {} mm : ses profondeurs restent les siennes", epaisseur(p), epaisseur(plaque)));
        }
        if !p.stock.material.is_empty() && p.stock.material != plaque.stock.material {
            v.push(t!("réglé pour une autre matière : vérifier ses vitesses").to_owned());
        }
        if p.toolpaths.iter().any(|t| t.enabled && t.setup != 0) {
            v.push(t!("plusieurs montages : seul le premier est repris").to_owned());
        }
        if p.toolpaths.iter().any(|t| t.enabled && matches!(t.kind, PathKind::Relief3d | PathKind::Surfacage)) {
            v.push(t!("le relief et le surfaçage ne sont pas repris").to_owned());
        }
        if p.grid.count() > 1 || !p.grid.externes.is_empty() {
            v.push(t!("ses propres copies ne sont pas reprises, seulement la pièce dessinée").to_owned());
        }
        if self.parcours().next().is_none() {
            v.push(t!("aucun parcours à usiner").to_owned());
        }
        v
    }
}

/// Nom court d'un fichier, sans dossier ni extension.
pub(super) fn nom(e: &Externe) -> String {
    let p = Path::new(&e.fichier);
    p.file_stem().map_or_else(|| e.fichier.clone(), |s| s.to_string_lossy().into_owned())
}

/// Fichier d'une pièce externe : là où il était, sinon à côté du projet.
pub(super) fn chemin(e: &Externe, projet: Option<&Path>) -> PathBuf {
    let p = PathBuf::from(&e.fichier);
    if p.is_file() {
        return p;
    }
    match (projet.and_then(Path::parent), p.file_name()) {
        (Some(d), Some(n)) if d.join(n).is_file() => d.join(n),
        _ => p,
    }
}

type Lu = (Option<SystemTime>, Result<Arc<Source>, String>);

/// Fichiers déjà relus, avec leur date.
#[derive(Default)]
pub(super) struct Fichiers {
    lus: HashMap<PathBuf, Lu>,
    vus: Option<Instant>,
}

/// Temps entre deux regards sur les dates des fichiers.
const VEILLE: Duration = Duration::from_secs(2);

impl Fichiers {
    pub fn lire(&mut self, p: &Path) -> Result<Arc<Source>, String> {
        let date = date(p);
        if let Some((d, r)) = self.lus.get(p)
            && *d == date
        {
            return r.clone();
        }
        let r = Source::lire(p).map(Arc::new);
        self.lus.insert(p.to_owned(), (date, r.clone()));
        r
    }

    /// Un fichier relu a-t-il changé depuis ? Les dates ne se regardent que toutes les deux secondes.
    pub fn change(&mut self, maintenant: bool) -> bool {
        if self.lus.is_empty() || (!maintenant && self.vus.is_some_and(|t| t.elapsed() < VEILLE)) {
            return false;
        }
        self.vus = Some(Instant::now());
        let avant = self.lus.len();
        self.lus.retain(|p, (d, _)| *d == date(p));
        self.lus.len() != avant
    }
}

fn date(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Un exemplaire posé : ses contours, pour l'affichage.
pub(super) struct Exemplaire {
    pub contours: Vec<Contour>,
    decoupe: Vec<Vec2>,
}

/// Ce que le dépliage a ajouté.
#[derive(Default)]
pub(super) struct Deplie {
    pub exemplaires: Vec<Exemplaire>,
    pub alertes: Vec<String>,
}

/// Parcours `t` d'un fichier, posé avec son exemplaire. Les calques prennent le préfixe `prefixe`.
fn poser(t: &Toolpath, q: &Placed, prefixe: &str) -> Toolpath {
    let mut t = t.clone();
    let place = |p: &mut [f64; 2]| *p = q.apply(*p);
    t.tabs.points.iter_mut().flatten().for_each(place);
    t.lead.starts.iter_mut().for_each(place);
    t.relief.corners.iter_mut().for_each(|c| place(&mut c.0));
    if q.angle != 0.0 {
        t.raster = match t.raster {
            Some(a) => Some(a + q.angle),
            None if t.kind == PathKind::Texture => Some(q.angle),
            None => None,
        };
        if let Some(k) = &mut t.drill.keyhole {
            k.angle += q.angle;
        }
    }
    for l in &mut t.layers {
        *l = format!("{prefixe} / {l}");
    }
    t.link = None;
    t
}

/// Réunit des suites de parcours sans changer l'ordre de chacune, en rapprochant ceux d'un même
/// outil pour en changer le moins possible.
fn reunir(suites: Vec<Vec<Toolpath>>) -> Vec<Toolpath> {
    let mut out: Vec<Toolpath> = Vec::new();
    for suite in suites {
        // rien de cette suite ne passe avant `libre`
        let mut libre = 0;
        for t in suite {
            let k = out.iter().enumerate().skip(libre).rev().find(|(_, o)| o.tool.same(&t.tool)).map_or(out.len(), |(i, _)| i + 1);
            out.insert(k, t);
            libre = k + 1;
        }
    }
    out
}

/// Ajoute au projet et au dessin les exemplaires des pièces externes. Un fichier illisible reste
/// dans `grid.externes` : les contrôles refusent alors d'usiner.
pub(super) fn deplier(project: &mut Project, dessin: &mut Drawing, sources: &[Result<Arc<Source>, String>]) -> Deplie {
    let mut d = Deplie::default();
    let externes = std::mem::take(&mut project.grid.externes);
    let mut suites = vec![std::mem::take(&mut project.toolpaths)];
    for (e, s) in externes.into_iter().zip(sources) {
        let nom = nom(&e);
        let s = match s {
            Ok(s) => s,
            Err(_) => {
                project.grid.externes.push(e);
                continue;
            }
        };
        d.alertes.extend(s.reserves(project).into_iter().map(|r| format!("{nom} : {r}")));
        let plusieurs = e.places.len() > 1;
        let titres: Vec<String> = (1..=e.places.len()).map(|k| if plusieurs { format!("{nom} {k}") } else { nom.clone() }).collect();
        // même outil : tous les exemplaires d'un parcours, puis le parcours suivant
        let mut suite = Vec::new();
        for t in s.parcours() {
            for (k, (q, titre)) in e.places.iter().zip(&titres).enumerate() {
                let mut t = poser(t, q, titre);
                t.name = format!("{titre} - {}", t.name);
                t.setup = project.setup;
                if k > 0 {
                    // l'arrêt demandé avant ce parcours vaut pour tous les exemplaires
                    t.stop = None;
                }
                suite.push(t);
            }
        }
        suites.push(suite);
        let mut calques: Vec<&String> = s.parcours().flat_map(|t| &t.layers).collect();
        calques.sort();
        calques.dedup();
        let decoupes: Vec<&String> = s.parcours().filter(|t| t.kind.is_cutout()).flat_map(|t| &t.layers).collect();
        for (q, titre) in e.places.iter().zip(&titres) {
            let mut x = Exemplaire { contours: Vec::new(), decoupe: Vec::new() };
            for l in &calques {
                let cs: Vec<Contour> = s
                    .dessin
                    .contours(std::slice::from_ref(*l))
                    .into_iter()
                    .map(|c| Contour { points: c.points.iter().map(|p| point(q, *p)).collect(), closed: c.closed })
                    .collect();
                if decoupes.contains(l) {
                    x.decoupe.extend(cs.iter().flat_map(|c| c.points.iter().copied()));
                }
                x.contours.extend(cs.iter().cloned());
                dessin.ajouter(format!("{titre} / {l}"), cs);
            }
            d.exemplaires.push(x);
        }
    }
    project.toolpaths = reunir(suites);
    let fraise = project.toolpaths.iter().filter(|t| t.enabled && t.kind.is_cutout()).map(|t| t.tool.diameter).fold(0.0, f64::max);
    let formes: Vec<Vec<Vec2>> = d.exemplaires.iter().map(|x| toolpaths::hull(x.decoupe.clone())).collect();
    let contact = toolpaths::formes_trop_proches(&formes, fraise - 0.02);
    if !contact.is_empty() {
        let paires: Vec<String> = contact.iter().take(4).map(|(a, b)| tf!("{} et {}", a + 1, b + 1)).collect();
        let suite = if contact.len() > 4 { "..." } else { "" };
        d.alertes.push(tf!("Copies trop proches, la fraise entamerait la voisine : {}{suite}", paires.join(", ")));
    }
    if d.exemplaires.iter().any(|x| sort_du_brut(project, x)) {
        d.alertes.push(t!("Des copies dépassent du brut").to_owned());
    }
    d
}

/// Vrai si le tracé de la pièce, sans la largeur de la fraise, passe un bord de la plaque.
fn sort_du_brut(project: &Project, x: &Exemplaire) -> bool {
    let (ox, oy) = toolpaths::stock_offset(project);
    let [l, h, _] = project.stock.size;
    x.contours
        .iter()
        .flat_map(|c| &c.points)
        .any(|p| p.x < ox - 1e-6 || p.y < oy - 1e-6 || p.x > ox + l + 1e-6 || p.y > oy + h + 1e-6)
}

fn point(q: &Placed, p: Vec2) -> Vec2 {
    let [x, y] = q.apply([p.x, p.y]);
    Vec2::new(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_mkc::{PathTool, TabSettings};

    fn piece(outil: f64) -> Arc<Source> {
        let coins = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]].map(|[x, y]| Vec2::new(x, y));
        let mut dessin = Drawing::default();
        dessin.ajouter("Contour 1".into(), vec![Contour { points: coins.to_vec(), closed: true }]);
        let tp = Toolpath {
            name: "Découpe".into(),
            kind: PathKind::ContourExterieur,
            layers: vec!["Contour 1".into()],
            tool: PathTool { kind: "flat".into(), diameter: outil, ..PathTool::default() },
            depth: 3.0,
            stepdown: 1.0,
            tabs: TabSettings { enabled: true, points: Some(vec![[20.0, 0.0]]), ..TabSettings::default() },
            ..Toolpath::default()
        };
        let mut projet = Project { toolpaths: vec![tp], ..Project::default() };
        projet.stock.size = [60.0, 40.0, 3.0];
        Arc::new(Source { projet, dessin })
    }

    fn plaque() -> Project {
        let mut p = Project::default();
        p.stock.size = [200.0, 150.0, 3.0];
        p
    }

    #[test]
    fn linked_projects_are_cut_on_an_empty_sheet() {
        let mut p = plaque();
        let q = |x: f64, y: f64, angle: f64| Placed { x, y, angle };
        p.grid.externes = vec![
            Externe { fichier: "un.mkc".into(), places: vec![q(10.0, 10.0, 0.0), q(100.0, 10.0, 90.0)] },
            Externe { fichier: "deux.mkc".into(), places: vec![q(10.0, 60.0, 0.0)] },
        ];
        let mut dessin = Drawing::default();
        let d = deplier(&mut p, &mut dessin, &[Ok(piece(2.0)), Ok(piece(2.0))]);
        assert!(d.alertes.is_empty(), "{:?}", d.alertes);
        assert_eq!((d.exemplaires.len(), p.toolpaths.len(), p.grid.externes.len()), (3, 3, 0));
        // le pont posé à la main suit la pièce tournée
        let pont = p.toolpaths[1].tabs.points.clone().unwrap_or_default();
        assert!((pont[0][0] - 100.0).abs() < 1e-9 && (pont[0][1] - 30.0).abs() < 1e-9, "{pont:?}");
        let b = toolpaths::build_from(&p, &dessin, "essai", &[], &toolpaths::Avancement::default()).unwrap_or_else(|| panic!("calcul arrêté"));
        assert_eq!((b.job.groups.len(), b.job.groups[0].ops.len()), (1, 3));
        assert!(b.job.warnings.is_empty(), "{:?}", b.job.warnings);
        // la pièce tournée occupe X 80 à 100, Y 10 à 50 : la fraise passe à 1 mm autour
        let xs: Vec<f64> = b.job.groups[0].ops[1].moves().filter(|m| m.target().z < 0.0).map(|m| m.target().x).collect();
        let (lo, hi) = xs.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        assert!((lo - 79.0).abs() < 1.1 && (hi - 101.0).abs() < 1.1, "{lo} {hi}");
    }

    #[test]
    fn a_missing_file_stays_in_the_project_and_touching_pieces_are_told() {
        let mut p = plaque();
        let e = |f: &str, x: f64| Externe { fichier: f.into(), places: vec![Placed { x, y: 10.0, angle: 0.0 }] };
        p.grid.externes = vec![e("a.mkc", 10.0), e("perdu.mkc", 90.0), e("b.mkc", 51.0)];
        let d = deplier(&mut p, &mut Drawing::default(), &[Ok(piece(2.0)), Err("absent".into()), Ok(piece(2.0))]);
        assert_eq!(p.grid.externes.iter().map(nom).collect::<Vec<_>>(), ["perdu"]);
        assert!(d.alertes.iter().any(|a| a.contains("trop proches")), "{:?}", d.alertes);
    }

    #[test]
    fn a_linked_piece_past_the_edge_is_told() {
        for (x, dehors) in [(160.0, false), (161.0, true), (-1.0, true)] {
            let mut p = plaque();
            p.grid.externes = vec![Externe { fichier: "un.mkc".into(), places: vec![Placed { x, y: 10.0, angle: 0.0 }] }];
            let d = deplier(&mut p, &mut Drawing::default(), &[Ok(piece(2.0))]);
            assert_eq!(d.alertes.iter().any(|a| a.contains("dépassent")), dehors, "{x} : {:?}", d.alertes);
        }
    }

    #[test]
    fn tools_are_changed_as_little_as_possible() {
        let t = |n: &str, d: f64| Toolpath { name: n.into(), tool: PathTool { diameter: d, ..PathTool::default() }, ..Toolpath::default() };
        let r = reunir(vec![vec![t("a1", 1.0), t("a2", 2.0)], vec![t("b1", 1.0), t("b2", 2.0)], vec![t("c2", 2.0), t("c1", 1.0)]]);
        let noms: Vec<&str> = r.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(noms, ["a1", "b1", "a2", "b2", "c2", "c1"]);
    }
}
