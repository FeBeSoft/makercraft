//! Ordre des parcours (gamme d'usinage) : ce qui doit passer avant quoi, l'ordre conseillé avec
//! ses raisons, et les groupes d'outils de l'arbre.
//!
//! Règles : le détourage traversant en dernier (la pièce n'est plus tenue ensuite), les découpes
//! intérieures traversantes juste avant, un parcours qui part du fond d'une poche après elle, la
//! grosse fraise avant la petite dans une même poche. Le reste suit le nombre de changements
//! d'outil, puis l'ordre habituel : perçages (du moins profond au plus profond), poches, gravures, contours.

use makercraft_langue::{t, tf};
use makercraft_mkc::{HoleKind, PathKind, Project, Toolpath};

const EPS: f64 = 1e-6;

/// Ordre conseillé.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Conseil {
    /// (rang actuel du parcours, pourquoi il est à cette place), dans le nouvel ordre.
    pub ordre: Vec<(usize, String)>,
    /// Changements d'outil avant et après.
    pub changements: (usize, usize),
}

#[cfg(test)]
impl Conseil {
    pub fn change(&self) -> bool {
        self.ordre.iter().enumerate().any(|(i, (r, _))| i != *r)
    }
}

/// 0 : rien ne se détache ; puis les découpes traversantes, la pièce elle-même en dernier.
fn detache(p: &Project, t: &Toolpath) -> u8 {
    if t.depth < p.stock.size[2] - EPS {
        return 0;
    }
    match t.kind {
        PathKind::ContourInterieur => 1,
        PathKind::SurLeTrait => 2,
        PathKind::ContourExterieur => 3,
        _ => 0,
    }
}

/// Raison pour laquelle `a` doit passer avant `b`, s'il y en a une.
fn avant(p: &Project, a: &Toolpath, b: &Toolpath) -> Option<String> {
    let (da, db) = (detache(p, a), detache(p, b));
    if da != db {
        return (da < db).then(|| match db {
            3 => t!("En dernier : la pièce se détache, plus rien ne peut être usiné dessus").to_owned(),
            _ => t!("Après les usinages dans la masse : cette découpe traverse la plaque").to_owned(),
        });
    }
    if a.kind == PathKind::Surfacage && b.kind != PathKind::Surfacage {
        return Some(t!("Après le surfaçage, qui donne le dessus de la planche").to_owned());
    }
    let commun = a.layers.iter().any(|l| b.layers.contains(l));
    if a.start_depth < b.start_depth - EPS && a.depth >= b.start_depth - EPS && (commun || a.kind == PathKind::Poche) {
        return Some(tf!("Après « {} », qui creuse jusqu'à sa profondeur de départ", a.name));
    }
    if commun && a.kind == PathKind::Percage && b.kind == PathKind::Percage {
        // empreinte plus étroite que le trou : un pointage ; plus large : elle casse l'arête du trou
        let empreinte = |t: &Toolpath| (t.drill.hole == HoleKind::Pointage).then(|| t.half_angle_tan().map(|k| 2.0 * (t.depth - t.start_depth) * k)).flatten();
        match (empreinte(a), empreinte(b)) {
            (Some(e), None) if e < b.tool.diameter => return Some(tf!("Après « {} » : l'empreinte guide le foret", a.name)),
            (None, Some(e)) if e > a.tool.diameter => return Some(tf!("Après « {} » : l'arête du trou se casse une fois percé", a.name)),
            _ => {}
        }
    }
    if a.kind == PathKind::Relief3d && b.kind == PathKind::Relief3d && !a.carve.finish && b.carve.finish {
        return Some(tf!("Après « {} » : l'ébauche dégage, la finition lisse", a.name));
    }
    if (a.start_depth - b.start_depth).abs() < EPS && commun && a.kind == PathKind::Poche && b.kind == PathKind::Poche && a.tool.diameter > b.tool.diameter + EPS {
        return Some(tf!("Après « {} » : la grosse fraise ébauche, la petite finit", a.name));
    }
    None
}

/// Place habituelle d'un type de parcours.
fn rang(t: &Toolpath) -> u8 {
    match t.kind {
        PathKind::Surfacage => 0,
        PathKind::Percage => 1,
        PathKind::Poche => 2,
        PathKind::Gravure | PathKind::GravureV | PathKind::Chanfrein | PathKind::Texture | PathKind::Relief3d => 3,
        _ => 4,
    }
}

fn raison(p: &Project, place: &[usize], i: usize) -> String {
    let v = &p.toolpaths;
    let t = &v[i];
    let mut motifs = place.iter().rev().filter_map(|a| avant(p, &v[*a], t));
    if let Some(m) = motifs.next() {
        if detache(p, t) == 3 && t.tabs.enabled {
            return tf!("{m} ; ses ponts la retiennent");
        }
        return m;
    }
    if place.last().is_some_and(|a| v[*a].tool.same(&t.tool)) {
        return t!("Même outil que le précédent : pas de changement").to_owned();
    }
    match t.kind {
        PathKind::Surfacage => t!("En premier : il donne le dessus de la planche"),
        PathKind::Percage => t!("Tôt : la plaque est encore entière et bien tenue"),
        PathKind::Poche => t!("Avant toute découpe : le brut est encore rigide"),
        PathKind::Gravure | PathKind::GravureV | PathKind::Chanfrein | PathKind::Texture | PathKind::Relief3d => t!("Avant toute découpe : la surface ne bouge pas"),
        _ => t!("Après les perçages, poches et gravures"),
    }
    .to_owned()
}

/// Nombre de changements d'outil dans un ordre (parcours actifs seulement).
pub fn changements<'a>(v: impl IntoIterator<Item = &'a Toolpath>) -> usize {
    let mut last: Option<&Toolpath> = None;
    let mut n = 0;
    for t in v.into_iter().filter(|t| t.enabled) {
        if last.is_some_and(|l| !l.tool.same(&t.tool)) {
            n += 1;
        }
        last = Some(t);
    }
    n
}

/// Ordre conseillé pour les parcours du projet.
pub fn conseiller(p: &Project) -> Conseil {
    let v = &p.toolpaths;
    let n = v.len();
    let mut place: Vec<usize> = Vec::with_capacity(n);
    let mut ordre = Vec::with_capacity(n);
    while place.len() < n {
        let reste: Vec<usize> = (0..n).filter(|i| !place.contains(i)).collect();
        let libre = |i: usize, sauf: Option<usize>| reste.iter().all(|a| *a == i || sauf.is_some_and(|s| v[*a].tool.same(&v[s].tool)) || avant(p, &v[*a], &v[i]).is_none());
        // un outil que l'on pourra ranger après coup passe avant celui qu'il faudra reprendre
        let a_finir = |i: usize| reste.iter().filter(|k| v[**k].tool.same(&v[i].tool)).all(|k| libre(*k, Some(i)));
        let dernier = place.last().copied();
        let suivant = reste.iter().copied().filter(|i| libre(*i, None)).min_by_key(|i| {
            let meme = dernier.is_some_and(|d| v[d].tool.same(&v[*i].tool));
            // trous : du moins profond au plus profond
            let fond = if v[*i].kind == PathKind::Percage { (v[*i].depth * 1000.0) as i64 } else { 0 };
            (!meme, !a_finir(*i), rang(&v[*i]), fond, *i)
        });
        // les règles ne peuvent pas se contredire ; par sûreté, le premier qui reste
        let Some(i) = suivant.or_else(|| reste.first().copied()) else { break };
        ordre.push((i, raison(p, &place, i)));
        place.push(i);
    }
    Conseil { changements: (changements(v), changements(place.iter().map(|i| &v[*i]))), ordre }
}

/// Ce qui ne va pas dans l'ordre actuel des parcours actifs.
pub fn alertes(p: &Project) -> Vec<String> {
    let v: Vec<&Toolpath> = p.toolpaths.iter().filter(|t| t.enabled).collect();
    let mut out = Vec::new();
    for (i, a) in v.iter().enumerate() {
        if let Some(b) = v[i + 1..].iter().find(|b| avant(p, b, a).is_some()) {
            out.push(tf!("« {} » devrait passer après « {} »", a.name, b.name));
        }
        if a.start_depth > EPS && !v.iter().any(|b| avant(p, b, a).is_some() || (b.start_depth < a.start_depth - EPS && b.depth >= a.start_depth - EPS)) {
            out.push(tf!("« {} » part {} mm sous le dessus, mais aucun parcours ne creuse jusque-là", a.name, a.start_depth));
        }
    }
    out
}

/// Place d'un nouveau parcours : avant le premier qui doit le suivre, sinon à la fin.
pub fn place(p: &Project, t: &Toolpath) -> usize {
    p.toolpaths.iter().position(|x| avant(p, t, x).is_some()).unwrap_or(p.toolpaths.len())
}

/// Groupes de l'arbre : parcours qui se suivent avec le même outil.
pub fn groupes(v: &[Toolpath]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, t) in v.iter().enumerate() {
        match out.last_mut() {
            Some(g) if v[g.start].tool.same(&t.tool) => g.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// Déplace les parcours `de` devant celui de rang `vers` (rangs d'avant le déplacement).
/// Renvoie le nouveau rang du premier, ou `None` si rien ne bouge.
pub fn deplacer(v: &mut Vec<Toolpath>, de: std::ops::Range<usize>, vers: usize) -> Option<usize> {
    if de.is_empty() || de.end > v.len() || vers > v.len() || (de.start..=de.end).contains(&vers) {
        return None;
    }
    let pris: Vec<Toolpath> = v.drain(de.clone()).collect();
    let a = if vers > de.start { vers - pris.len() } else { vers };
    v.splice(a..a, pris);
    Some(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_mkc::PathTool;

    fn tp(nom: &str, kind: PathKind, d: f64, depth: f64) -> Toolpath {
        Toolpath { name: nom.into(), kind, depth, layers: vec![nom.into()], tool: PathTool { name: format!("Ø{d}"), diameter: d, ..PathTool::default() }, ..Toolpath::default() }
    }

    fn projet(v: Vec<Toolpath>) -> Project {
        let mut p = Project::default();
        p.stock.size[2] = 5.0;
        p.toolpaths = v;
        p
    }

    fn noms(p: &Project) -> Vec<&str> {
        conseiller(p).ordre.iter().map(|(i, _)| p.toolpaths[*i].name.as_str()).collect()
    }

    #[test]
    fn spotting_drilling_then_deburring() {
        let percage = |nom: &str, d: f64, depth: f64, angle: f64, hole: HoleKind| {
            let mut t = tp(nom, PathKind::Percage, d, depth);
            t.layers = vec!["Trous".into()];
            t.tool.angle = angle;
            t.drill.hole = hole;
            t
        };
        let p = projet(vec![
            percage("Ébavurage", 10.0, 2.0, 90.0, HoleKind::Pointage),
            percage("Foret", 3.4, 5.0, 118.0, HoleKind::Simple),
            percage("Pointage", 3.175, 0.5, 30.0, HoleKind::Pointage),
        ]);
        assert_eq!(noms(&p), ["Pointage", "Foret", "Ébavurage"]);
    }

    #[test]
    fn the_cutout_goes_last_and_tools_are_not_taken_twice() {
        let p = projet(vec![
            tp("Détourage", PathKind::ContourExterieur, 3.175, 5.0),
            tp("Poche", PathKind::Poche, 3.175, 2.0),
            tp("Texte", PathKind::Gravure, 0.2, 0.5),
            tp("Trous", PathKind::Percage, 2.0, 5.0),
            tp("Fenêtre", PathKind::ContourInterieur, 3.175, 5.0),
        ]);
        // la gravure passe avant la poche : la fraise de 3,175 n'est montée qu'une fois
        assert_eq!(noms(&p), ["Trous", "Texte", "Poche", "Fenêtre", "Détourage"]);
        let c = conseiller(&p);
        assert!(c.change() && c.changements == (3, 2), "{c:?}");
        assert!(c.ordre[4].1.starts_with("En dernier"), "{c:?}");
        assert!(!alertes(&p).is_empty());
        let mut q = p.clone();
        q.toolpaths = c.ordre.iter().map(|(i, _)| p.toolpaths[*i].clone()).collect();
        assert!(!conseiller(&q).change());
        assert!(alertes(&q).is_empty(), "{:?}", alertes(&q));
    }

    #[test]
    fn a_path_at_the_bottom_of_a_pocket_follows_it() {
        let mut texte = tp("Texte", PathKind::Gravure, 0.2, 2.5);
        texte.start_depth = 2.0;
        let mut p = projet(vec![texte, tp("Poche", PathKind::Poche, 3.0, 2.0)]);
        assert_eq!(noms(&p), ["Poche", "Texte"]);
        assert!(alertes(&p).iter().any(|a| a.contains("après « Poche »")), "{:?}", alertes(&p));
        p.toolpaths.remove(1);
        assert!(alertes(&p).iter().any(|a| a.contains("aucun parcours ne creuse")), "{:?}", alertes(&p));
    }

    #[test]
    fn the_big_cutter_roughs_before_the_small_one() {
        let mut fine = tp("Finition", PathKind::Poche, 1.0, 2.0);
        fine.layers = vec!["A".into()];
        let mut grosse = tp("Ébauche", PathKind::Poche, 6.0, 2.0);
        grosse.layers = vec!["A".into()];
        assert_eq!(noms(&projet(vec![fine, grosse])), ["Ébauche", "Finition"]);
    }

    #[test]
    fn a_new_path_goes_before_the_cutout() {
        let p = projet(vec![tp("Trous", PathKind::Percage, 2.0, 5.0), tp("Détourage", PathKind::ContourExterieur, 3.0, 5.0)]);
        assert_eq!(place(&p, &tp("Poche", PathKind::Poche, 3.0, 2.0)), 1);
        assert_eq!(place(&p, &tp("Autre", PathKind::ContourExterieur, 3.0, 5.0)), 2);
    }

    #[test]
    fn groups_and_moves_follow_the_list() {
        let mut v = vec![tp("A", PathKind::Poche, 3.0, 1.0), tp("B", PathKind::Poche, 3.0, 1.0), tp("C", PathKind::Poche, 1.0, 1.0)];
        assert_eq!(groupes(&v), [0..2, 2..3]);
        assert_eq!(deplacer(&mut v, 0..2, 3), Some(1));
        let n = |v: &[Toolpath]| v.iter().map(|t| t.name.clone()).collect::<String>();
        assert_eq!(n(&v), "CAB");
        assert_eq!(deplacer(&mut v, 2..3, 0), Some(0));
        assert_eq!(n(&v), "BCA");
        assert_eq!(groupes(&v).len(), 3);
        assert_eq!(deplacer(&mut v, 1..2, 2), None);
    }
}
