//! Contrôles avant l'écriture ou l'envoi d'un programme (lot 4) : sortie de course, brides, martyr,
//! sabot d'aspiration, outils et vitesses, découpes sans ponts, zones trop étroites. Chaque
//! contrôle dit ce qui ne va pas et comment y remédier.

use makercraft_langue::{t, tf, unites};
use makercraft_c2d::Contour;
use makercraft_cam::gcode::num;
use makercraft_cam::job::Job;
use makercraft_cam::{Move, ops};
use makercraft_geom::{Vec2, Vec3};
use makercraft_mkc::{Clamp, PathKind, Project, Toolpath};
use makercraft_tooldb::{CutParams, ToolDb};

use super::{gamme, outillage, toolpaths};

const EPS: f64 = 1e-6;
/// Rayon de l'écrou d'une pince ER11 (mm).
const RAYON_ECROU: f64 = 9.5;
/// Sortie d'outil sous l'écrou, tant qu'on ne l'a pas mesurée (mm) : le bas de la fourchette de la
/// check-list (15 à 20 mm).
pub const SORTIE: f64 = 15.0;
/// Un morceau libéré plus petit que cela (mm²) part avec la fraise ou l'aspiration.
const PETIT: f64 = 400.0;

/// Gravité d'un contrôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Niveau {
    /// Pourrait abîmer la machine : rien ne s'écrit ni ne part.
    Bloquant,
    /// À corriger, ou à assumer (jamais par un élève).
    Corriger,
    /// À lire avant de lancer.
    Lire,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Controle {
    pub niveau: Niveau,
    pub texte: String,
    /// Ce qu'il faut faire.
    pub remede: String,
    /// Parcours concerné (rang dans le projet).
    pub parcours: Option<usize>,
}

/// Ce que la banque d'outils sait d'un parcours.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reference {
    /// Longueur de coupe de la fraise (mm).
    pub longueur: Option<f64>,
    /// Vitesse à ne pas dépasser avec cette fraise (tr/min).
    pub rpm_max: Option<f64>,
    pub coupe: Option<CutParams>,
}

/// Ce que la banque sait de la machine et des outils du projet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct References {
    pub tr_max: Option<f64>,
    /// Vitesse la plus basse de la broche.
    pub tr_min: Option<f64>,
    /// Une par parcours du projet, même rang.
    pub parcours: Vec<Reference>,
}

impl References {
    pub fn lire(db: &ToolDb, p: &Project) -> Self {
        let machine = outillage::machine(db, p);
        let profil = db.profile(&machine).ok();
        let classe = profil.as_ref().map_or(machine.as_str(), |x| x.class.as_str());
        let tr_max = profil.as_ref().map(|x| x.spindle_rpm_max).filter(|v| *v > 0.0).or_else(|| db.machine(classe).ok().map(|m| m.rpm_max));
        let parcours = p
            .toolpaths
            .iter()
            .map(|t| {
                let fiche = db.tool(&t.tool.id).ok();
                Reference {
                    longueur: fiche.as_ref().and_then(|o| o.flute_length_mm),
                    rpm_max: fiche.and_then(|o| o.rpm_max),
                    coupe: outillage::coupe(db, &t.tool.id, &p.stock.material, &machine).ok().flatten(),
                }
            })
            .collect();
        let tr_min = db.machine(classe).ok().map(|m| m.rpm_min);
        Self { tr_max, tr_min, parcours }
    }
}

/// Zone que la fraise ne peut pas atteindre, dans le repère du dessin.
#[derive(Debug, Clone, PartialEq)]
pub struct Etroit {
    pub parcours: usize,
    pub contour: Vec<Vec2>,
}

/// Zones plus étroites que la fraise dans les poches et les contours intérieurs (t253). Les
/// arrondis laissés dans les angles droits sont normaux : ils ne comptent pas.
pub fn zones_etroites(p: &Project, calques: &[(String, Vec<Contour>)]) -> Vec<Etroit> {
    let mut out = Vec::new();
    for (i, t) in p.toolpaths.iter().enumerate() {
        let r = t.tool.diameter / 2.0;
        if !t.enabled || t.setup != p.setup || t.rest.is_some() || r <= EPS || !matches!(t.kind, PathKind::Poche | PathKind::ContourInterieur) {
            continue;
        }
        let cs: Vec<&Contour> = calques.iter().filter(|(n, _)| t.layers.contains(n)).flat_map(|(_, c)| c).filter(|c| c.closed).collect();
        for region in ops::regions(&cs) {
            out.extend(ops::too_narrow(&region, r).into_iter().map(|contour| Etroit { parcours: i, contour }));
        }
    }
    out
}

fn aire(c: &Contour) -> f64 {
    c.signed_area().abs()
}

/// Zones fixes de la table et brides en place pour ce parcours, dans le repère du programme, avec
/// leur hauteur au-dessus du dessus du brut.
fn obstacles(p: &Project, rang: usize, table: (f64, f64)) -> Vec<(&Clamp, (f64, f64), f64)> {
    let brut = toolpaths::stock_offset(p);
    let mut v: Vec<_> = p.clamps_at(rang).into_iter().map(|c| (c, brut, c.height)).collect();
    // hauteur des zones de la table : comptée depuis le martyr
    v.extend(p.machine.zones.iter().map(|z| (z, table, z.height - p.stock.shims - p.stock.size[2])));
    v
}

struct Liste(Vec<Controle>);

impl Liste {
    fn dire(&mut self, niveau: Niveau, parcours: Option<usize>, texte: String, remede: &str) {
        let c = Controle { niveau, texte, remede: remede.to_owned(), parcours };
        if !self.0.contains(&c) {
            self.0.push(c);
        }
    }
}

/// Tous les contrôles, les plus graves d'abord. `sortie` : longueur d'outil sous l'écrou (mm).
pub fn controler(p: &Project, job: &Job, calques: &[(String, Vec<Contour>)], refs: &References, sortie: f64) -> Vec<Controle> {
    let mut l = Liste(Vec::new());
    let coin = p.stock.on_table(p.machine.travel);
    // passage du repère du programme à celui de la table
    let table = (job.stock_corner.0 - coin[0], job.stock_corner.1 - coin[1]);
    course(&mut l, p, job, table);
    // t401 : une pièce dont le fichier manque ne serait pas usinée, sans que rien ne le montre
    for e in &p.grid.externes {
        l.dire(Niveau::Bloquant, None, tf!("Fichier introuvable ou illisible : {}", e.fichier), t!("Remets le fichier à sa place ou à côté du projet, ou retire-le à l'étape Imbrication."));
    }
    for g in &job.groups {
        for op in &g.ops {
            let Some(tp) = p.toolpaths.get(op.path) else { continue };
            let fond = op.moves().map(|m| m.target().z).fold(0.0, f64::min);
            bridage(&mut l, p, op, tp, g.tool.diameter / 2.0, sortie, table);
            profondeur(&mut l, p, op.path, tp, -fond);
            engagement(&mut l, p, op.path, tp);
            outil(&mut l, op.path, tp, -fond, sortie, refs);
            for w in &op.warnings {
                l.dire(Niveau::Lire, Some(op.path), format!("{} : {w}", tp.name), "");
            }
        }
    }
    decoupes(&mut l, p, calques);
    fil(&mut l, p, calques);
    for e in zones_etroites(p, calques) {
        if let Some(t) = p.toolpaths.get(e.parcours) {
            l.dire(
                Niveau::Lire,
                Some(e.parcours),
                tf!(
                    "{} : des détails sont plus étroits que la fraise de {} mm, ils resteront pleins (en rouge sur le dessin)",
                    t.name,
                    num(t.tool.diameter)
                ),
                t!("Prendre une fraise plus petite, ou ajouter une reprise de matière avec une petite fraise."),
            );
        }
    }
    projet(&mut l, p, job);
    l.0.sort_by_key(|c| c.niveau);
    l.0
}

/// Le programme tient-il dans les courses de la machine (t024) ?
fn course(l: &mut Liste, p: &Project, job: &Job, table: (f64, f64)) {
    let [cx, cy, cz] = p.machine.travel;
    let mut haut = job.heights.safe_z;
    let mut bas: f64 = 0.0;
    for g in &job.groups {
        for op in &g.ops {
            let (mut min, mut max) = (Vec2::new(0.0, 0.0), Vec2::new(cx, cy));
            for q in op.moves().map(Move::target) {
                min = Vec2::new(min.x.min(q.x - table.0), min.y.min(q.y - table.1));
                max = Vec2::new(max.x.max(q.x - table.0), max.y.max(q.y - table.1));
                (haut, bas) = (haut.max(q.z), bas.min(q.z));
            }
            let trop = [(-min.x, t!("à gauche")), (max.x - cx, t!("à droite")), (-min.y, t!("à l'avant")), (max.y - cy, t!("à l'arrière"))];
            for (d, ou) in trop.into_iter().filter(|(d, _)| *d > 0.01) {
                l.dire(
                    Niveau::Bloquant,
                    Some(op.path),
                    tf!("{} sort de la course de la machine de {} mm {ou}", op.name, num(d)),
                    t!("Déplacer le brut sur la table (étape Brut), ou réduire la pièce."),
                );
            }
        }
    }
    if haut - bas > cz + EPS {
        l.dire(
            Niveau::Bloquant,
            None,
            tf!("Il faut {} mm de course en Z, la machine en a {}", num(haut - bas), unites::nombre(cz)),
            t!("Baisser la hauteur de sécurité ou la profondeur."),
        );
    }
}

/// Brides, vis et zones de la table : la fraise ne les touche pas, l'écrou non plus (t275).
fn bridage(l: &mut Liste, p: &Project, op: &makercraft_cam::Operation, tp: &Toolpath, r: f64, sortie: f64, table: (f64, f64)) {
    // origine de la table vue du zéro pièce
    let vers = (table.0, table.1);
    for (c, off, haut) in obstacles(p, op.path, vers) {
        if toolpaths::path_hits(op, c, off, r, haut) {
            l.dire(
                Niveau::Bloquant,
                Some(op.path),
                tf!("{} passe dans la zone de {}", tp.name, c.name),
                t!("Déplacer la bride, ou raccourcir le parcours."),
            );
        } else if toolpaths::path_hits(op, c, off, RAYON_ECROU.max(r), haut - sortie) {
            l.dire(
                Niveau::Bloquant,
                Some(op.path),
                tf!("{} : l'écrou de la pince descendrait sur {}", tp.name, c.name),
                t!("Sortir davantage la fraise de la pince, ou éloigner la bride."),
            );
        }
        if let Some(libre) = p.machine.sabot
            && haut > 0.0
            && p.clearance() + libre.min(sortie) < haut
        {
            l.dire(
                Niveau::Corriger,
                None,
                tf!("Avec le sabot d'aspiration, la brosse passe trop bas au-dessus de {}", c.name),
                t!("Augmenter la hauteur de sécurité, ou retirer le sabot."),
            );
        }
    }
}

/// Entame du martyr (t251) et sabot d'aspiration (t263).
fn profondeur(l: &mut Liste, p: &Project, rang: usize, tp: &Toolpath, fond: f64) {
    let entame = fond - p.stock.size[2] - p.stock.shims;
    if entame > EPS {
        let e = num(entame);
        match &p.machine.martyr {
            Some(m) if entame >= m.size[2] - EPS => l.dire(
                Niveau::Bloquant,
                Some(rang),
                tf!("{} traverse le martyr ({e} mm sous le brut, martyr de {} mm) et touche la table", tp.name, num(m.size[2])),
                t!("Réduire la profondeur du parcours."),
            ),
            Some(m) if entame > p.into_martyr + EPS => l.dire(
                Niveau::Bloquant,
                Some(rang),
                tf!("{} entre de {e} mm dans le martyr ({}), la limite est de {} mm", tp.name, m.material, num(p.into_martyr)),
                t!("Réduire la profondeur, ou augmenter l'entame permise à l'étape Machine."),
            ),
            Some(_) => l.dire(Niveau::Lire, Some(rang), tf!("{} entame le martyr de {e} mm", tp.name), ""),
            None => l.dire(
                Niveau::Corriger,
                Some(rang),
                tf!("{} descend {e} mm sous le brut, et aucun martyr n'est déclaré", tp.name),
                t!("Déclarer le martyr à l'étape Machine s'il y en a un ; sinon la fraise touche la table."),
            ),
        }
    }
    if let Some(libre) = p.machine.sabot
        && fond > libre + EPS
    {
        l.dire(
            Niveau::Corriger,
            Some(rang),
            tf!("{} descend à {} mm, le sabot d'aspiration touche le brut à partir de {} mm", tp.name, num(fond), num(libre)),
            t!("Retirer le sabot pour ce parcours, ou sortir davantage la fraise."),
        );
    }
}

/// Fraise et vitesses.
fn outil(l: &mut Liste, rang: usize, tp: &Toolpath, fond: f64, sortie: f64, refs: &References) {
    let nom = &tp.name;
    let r = refs.parcours.get(rang).cloned().unwrap_or_default();
    if let Some(longueur) = r.longueur.filter(|v| *v > 0.0 && fond > v + EPS) {
        l.dire(
            Niveau::Corriger,
            Some(rang),
            tf!("{nom} descend à {} mm avec une fraise qui coupe sur {} mm", num(fond), num(longueur)),
            t!("Prendre une fraise plus longue, ou réduire la profondeur."),
        );
    }
    if fond > sortie + EPS {
        l.dire(
            Niveau::Corriger,
            Some(rang),
            tf!("{nom} descend à {} mm : l'écrou de la pince touche le brut si la fraise ne sort que de {} mm", num(fond), num(sortie)),
            t!("Sortir davantage la fraise de la pince."),
        );
    }
    if let Some(m) = refs.tr_max.filter(|m| tp.rpm > m + EPS) {
        l.dire(
            Niveau::Corriger,
            Some(rang),
            tf!("{nom} demande {:.0} tr/min, la broche en fait {m:.0} au plus", tp.rpm),
            t!("Baisser la rotation, et l'avance dans la même proportion."),
        );
    }
    if let Some(m) = r.rpm_max.filter(|m| tp.rpm > m + EPS) {
        l.dire(
            Niveau::Corriger,
            Some(rang),
            tf!("{nom} demande {:.0} tr/min, cette fraise en supporte {m:.0} au plus", tp.rpm),
            t!("Baisser la rotation, et l'avance dans la même proportion."),
        );
    }
    if let Some((m, mini)) = r.rpm_max.zip(refs.tr_min).filter(|(m, mini)| m < mini) {
        l.dire(
            Niveau::Corriger,
            Some(rang),
            tf!("{nom} : cette fraise tourne à {m:.0} tr/min au plus, la broche ne descend pas sous {mini:.0}"),
            t!("Prendre une autre fraise, ou finir à la perceuse."),
        );
    }
    if tp.plunge > tp.feed + EPS && tp.kind != PathKind::Percage {
        l.dire(
            Niveau::Corriger,
            Some(rang),
            tf!("{nom} plonge plus vite ({:.0} mm/min) qu'il n'avance ({:.0} mm/min)", tp.plunge, tp.feed),
            t!("Baisser la vitesse de plongée."),
        );
    }
    let Some(c) = r.coupe else { return };
    let trop = |v: f64, conseil: f64| conseil > 0.0 && v > conseil * 1.1;
    for (quoi, v, conseil, ecrire) in [
        (t!("l'avance"), tp.feed, c.feed_mm_min, unites::avance as fn(f64) -> String),
        (t!("la plongée"), tp.plunge, c.plunge_mm_min, unites::avance),
        (t!("la passe"), tp.stepdown, c.stepdown_mm, unites::longueur),
    ] {
        if trop(v, conseil) {
            l.dire(
                Niveau::Lire,
                Some(rang),
                tf!("{nom} : {quoi} est de {}, la banque conseille {}", ecrire(v), ecrire((conseil * 100.0).round() / 100.0)),
                t!("Reprendre les vitesses proposées, ou essayer d'abord dans une mousse posée sur le brut."),
            );
        }
    }
}

/// Pièces libres en fin de coupe, comptées avec les copies ; petites chutes d'un contour intérieur
/// (t253, t337). Une peau laissée au fond tient la pièce comme des ponts.
fn decoupes(l: &mut Liste, p: &Project, calques: &[(String, Vec<Contour>)]) {
    for (i, t) in p.toolpaths.iter().enumerate() {
        let peau = t.finish.floor_stock > EPS && !t.finish.floor;
        if !t.enabled || t.setup != p.setup || !t.kind.is_cutout() || t.tabs.enabled || peau || t.depth < p.stock.size[2] - EPS {
            continue;
        }
        let copies = p.grid.count() as usize;
        let cs = calques.iter().filter(|(n, _)| t.layers.contains(n)).flat_map(|(_, c)| c).filter(|c| c.closed);
        let (petits, grands): (Vec<_>, Vec<_>) = cs.partition(|c| aire(c) < PETIT);
        if t.kind != PathKind::ContourInterieur && !petits.is_empty() {
            // petite pièce : le double face ne la retient presque pas, la surface collée est trop faible
            let (n, k) = ((petits.len() + grands.len()) * copies, petits.len() * copies);
            let quoi = if n == 1 { t!("1 pièce sera libre").to_owned() } else { tf!("{n} pièces seront libres") };
            l.dire(
                Niveau::Corriger,
                Some(i),
                tf!("{} : {quoi} en fin de coupe, sans pont, dont {k} de moins de 4 cm² que la fraise peut arracher", t.name),
                t!("Ajouter des ponts d'attache. Un double face seul ne suffit pas sur une si petite surface."),
            );
            continue;
        }
        if !grands.is_empty() {
            let n = grands.len() * copies;
            let combien = if n == 1 { t!("la pièce ou la chute sera libre").to_owned() } else { tf!("{n} pièces ou chutes seront libres") };
            l.dire(
                if p.stock.tape { Niveau::Lire } else { Niveau::Corriger },
                Some(i),
                tf!("{} traverse la plaque sans pont : {combien} sous la fraise", t.name),
                t!("Ajouter des ponts d'attache, ou coller la pièce au double face."),
            );
        }
        if !petits.is_empty() {
            l.dire(
                Niveau::Lire,
                Some(i),
                tf!("{} libère {} petit(s) morceau(x) qui peuvent être projetés", t.name, petits.len() * copies),
                t!("Ajouter des ponts, laisser une peau de 0,2 mm au fond, ou vider la forme en poche."),
            );
        }
    }
}

/// Ce qui concerne tout le projet.
fn projet(l: &mut Liste, p: &Project, job: &Job) {
    if p.stock.material.is_empty() {
        l.dire(
            Niveau::Lire,
            None,
            t!("La matière du brut n'est pas choisie : les vitesses ne sont pas contrôlées").to_owned(),
            t!("Choisir la matière à l'étape Brut."),
        );
    }
    for (k, a) in job.groups.iter().enumerate() {
        if let Some(b) = job
            .groups
            .iter()
            .skip(k + 1)
            .find(|b| b.tool.number == a.tool.number && (b.tool.name != a.tool.name || (b.tool.diameter - a.tool.diameter).abs() > EPS))
        {
            l.dire(
                Niveau::Corriger,
                None,
                tf!("Deux outils différents portent le numéro T{} : {} et {}", a.tool.number, makercraft_langue::banque(&a.tool.name), makercraft_langue::banque(&b.tool.name)),
                t!("Changer l'un des deux numéros dans le magasin."),
            );
        }
    }
    let ordre = |w: &String| (w.clone(), t!("Voir l'ordre conseillé à l'étape Parcours."));
    for (w, remede) in gamme::alertes(p).iter().map(ordre).chain(job.warnings.iter().map(|w| (w.clone(), ""))) {
        l.dire(Niveau::Lire, None, w, remede);
    }
}

/// Un déplacement rapide passe-t-il dans la matière restante ? À partir du rejeu (étape Simulation).
pub fn rapides(sim: &makercraft_cam::sim::Simulation, job: &Job) -> Vec<Controle> {
    let mut l = Liste(Vec::new());
    for k in &sim.bilan.rapides_dans_la_matiere {
        if let Some(op) = sim.blocs.get(*k).and_then(|b| job.groups.get(b.groupe)?.ops.get(b.op)) {
            l.dire(
                Niveau::Bloquant,
                Some(op.path),
                tf!("{} : un déplacement rapide traverse la matière", op.name),
                t!("Augmenter la hauteur de dégagement du parcours."),
            );
        }
    }
    l.0
}

/// Poussières d'une matière (t259) : danger, aspirateur conseillé.
pub struct Poussieres {
    pub danger: &'static str,
    pub classe: &'static str,
}

/// Clé de la banque vers le risque. Classes d'aspirateur selon EN 60335-2-69 : L, M ou H.
pub fn poussieres(matiere: &str) -> Option<Poussieres> {
    let p = |danger, classe| Some(Poussieres { danger, classe });
    match matiere {
        "bois_dur" => p(t!("Poussières de bois dur (chêne, hêtre) cancérogènes par inhalation."), "M"),
        "mdf" => p(t!("Poussières très fines, avec colle et souvent du hêtre : cancérogènes par inhalation."), "M"),
        "bois_tendre" | "contreplaque" | "osb" => p(t!("Poussières de bois irritantes et inflammables."), "M"),
        "pcb" => p(t!("Fibre de verre et résine : poussières irritantes pour les poumons, la peau et les yeux."), "H"),
        "plastique_dur" => p(t!("PVC : ne jamais le laisser chauffer, il dégage du chlorure d'hydrogène."), "L"),
        "pmma" | "bicouche" | "mousse" => p(t!("Copeaux électrostatiques, qui collent partout : aspirer pendant la coupe."), "L"),
        "alu" | "dibond" => p(t!("Copeaux coupants et chauds : ne pas les aspirer avec des poussières de bois."), "L"),
        "laiton" | "acier" => p(t!("Copeaux coupants et brûlants : ne pas les aspirer, les retirer au pinceau."), "L"),
        _ => None,
    }
}

/// Points à cocher avant de lancer (t076).
pub fn liste_a_cocher(p: &Project, sortie: f64, ponts: bool) -> Vec<String> {
    let mut v = vec![
        t!("Le brut est bien tenu, il ne bouge pas quand on le pousse à la main").to_owned(),
        tf!("La fraise sort de {} mm de la pince, et la pince est à son diamètre", num(sortie)),
        t!("Le zéro pièce est pris avec cet outil").to_owned(),
    ];
    if p.stock.tape {
        v.push(t!("Le double face est pressé sur toute la surface").to_owned());
    }
    if ponts {
        v.push(t!("Les ponts d'attache sont à leur place sur le dessin").to_owned());
    }
    if p.machine.sabot.is_some() {
        v.push(t!("Le sabot passe au-dessus des brides sur tout le parcours").to_owned());
    }
    v.push(t!("Le passage à vide a été fait, broche arrêtée").to_owned());
    if let Some(x) = poussieres(&p.stock.material) {
        v.push(tf!("L'aspiration est en marche (aspirateur de classe {} au moins)", x.classe));
    }
    v.push(t!("Lunettes sur le nez, cheveux et manches attachés, une main près de l'arrêt").to_owned());
    v
}

/// Engagement de la fraise en ébauche (t260) : au plus 0,7 D de côté dans une poche, et 0,5 D en
/// profondeur dans le métal.
fn engagement(l: &mut Liste, p: &Project, rang: usize, tp: &Toolpath) {
    let d = tp.tool.diameter;
    if tp.tool.kind != "flat" || d <= 0.0 || !tp.can_finish() || !tp.finish.roughing {
        return;
    }
    if tp.kind == PathKind::Poche && tp.stepover > 0.7 * d + EPS {
        l.dire(
            Niveau::Lire,
            Some(rang),
            tf!("{} : recouvrement de {} mm, plus de 70 % de la fraise", tp.name, num(tp.stepover)),
            t!("Rester sous 0,7 fois le diamètre : la fraise force moins et ne laisse pas de crêtes."),
        );
    }
    if matches!(p.stock.material.as_str(), "alu" | "alu_fonte" | "laiton" | "acier" | "dibond") && tp.stepdown > 0.5 * d + EPS {
        l.dire(
            Niveau::Lire,
            Some(rang),
            tf!("{} : passe de {} mm dans du métal, plus de la moitié du diamètre", tp.name, num(tp.stepdown)),
            t!("Viser 0,3 à 0,5 fois le diamètre en ébauche."),
        );
    }
}

/// Largeur sous laquelle un détail en bois massif casse s'il est en travers du fil (mm).
const FRAGILE: f64 = 4.0;

/// Détails fins en travers du fil (t266) : dents, languettes, jambes de lettres.
fn fil(l: &mut Liste, p: &Project, calques: &[(String, Vec<Contour>)]) {
    let en_x = match p.stock.grain {
        makercraft_mkc::Grain::Aucun => return,
        makercraft_mkc::Grain::X => true,
        makercraft_mkc::Grain::Y => false,
    };
    for (i, t) in p.toolpaths.iter().enumerate() {
        if !t.enabled || t.setup != p.setup || t.kind != PathKind::ContourExterieur {
            continue;
        }
        let cs: Vec<&Contour> = calques.iter().filter(|(n, _)| t.layers.contains(n)).flat_map(|(_, c)| c).filter(|c| c.closed).collect();
        let n = ops::regions(&cs)
            .iter()
            .flat_map(|r| ops::too_narrow(r, FRAGILE / 2.0))
            .filter(|c| {
                let (a, b) = c.iter().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), q| {
                    (Vec2::new(a.x.min(q.x), a.y.min(q.y)), Vec2::new(b.x.max(q.x), b.y.max(q.y)))
                });
                let (le_long, travers) = if en_x { (b.x - a.x, b.y - a.y) } else { (b.y - a.y, b.x - a.x) };
                travers > 1.5 * le_long
            })
            .count();
        if n > 0 {
            l.dire(
                Niveau::Lire,
                Some(i),
                tf!("{} : {n} détail(s) de moins de {} mm en travers du fil du bois, ils casseront facilement", t.name, num(FRAGILE)),
                t!("Tourner la pièce de 90° sur le brut, ou élargir ces détails."),
            );
        }
    }
}

/// Durée, profondeur et encombrement d'un travail, pour le résumé.
pub fn etendue(job: &Job) -> Option<(Vec3, Vec3)> {
    let mut pts = job.groups.iter().flat_map(|g| &g.ops).flat_map(|o| o.moves()).map(Move::target);
    let a = pts.next()?;
    Some(pts.fold((a, a), |(i, s), p| (Vec3::new(i.x.min(p.x), i.y.min(p.y), i.z.min(p.z)), Vec3::new(s.x.max(p.x), s.y.max(p.y), s.z.max(p.z)))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_cam::job::ToolGroup;
    use makercraft_cam::{Heights, Operation, Step};
    use makercraft_mkc::{Martyr, PathTool, Stock};

    fn carre(x: f64, y: f64, c: f64) -> Contour {
        Contour { points: vec![Vec2::new(x, y), Vec2::new(x + c, y), Vec2::new(x + c, y + c), Vec2::new(x, y + c)], closed: true }
    }

    /// Brut de 100 x 80 x 10 au coin de la table ; une ligne droite à la profondeur `z`.
    fn essai(de: Vec2, a: Vec2, z: f64) -> (Project, Job) {
        let tool = PathTool { name: "F3".into(), kind: "flat".into(), diameter: 3.0, ..PathTool::default() };
        let tp = Toolpath {
            name: "Trait".into(),
            enabled: true,
            kind: PathKind::Gravure,
            tool,
            depth: z,
            feed: 500.0,
            plunge: 100.0,
            rpm: 8000.0,
            stepdown: 1.0,
            ..Toolpath::default()
        };
        let p = Project {
            stock: Stock { size: [100.0, 80.0, 10.0], material: "mdf".into(), ..Stock::default() },
            toolpaths: vec![tp],
            ..Project::default()
        };
        let steps = vec![
            Step::Move(Move::Rapid(Vec3::new(de.x, de.y, 5.0))),
            Step::Move(Move::Feed(Vec3::new(de.x, de.y, -z), 100.0)),
            Step::Move(Move::Feed(Vec3::new(a.x, a.y, -z), 500.0)),
        ];
        let outil = makercraft_c2d::Tool { number: 1, name: "F3".into(), kind: makercraft_c2d::ToolKind::Flat, diameter: 3.0, angle: 0.0 };
        let job = Job {
            title: "essai".into(),
            stock_size: (100.0, 80.0, 10.0),
            stock_corner: (0.0, 0.0),
            machine: "3018".into(),
            heights: Heights::new(5.0, 1.0),
            groups: vec![ToolGroup::new(outil, vec![Operation { name: "Trait".into(), steps, ..Operation::default() }])],
            design: Vec::new(),
            warnings: Vec::new(),
            park: makercraft_cam::job::Park::default(),
            arcs: true,
            pouces: false,
            approach: 0.0,
            finesse: 0.0,
            z0_under: false,
            trial: makercraft_cam::job::Trial::default(),
            material: String::new(),
        };
        (p, job)
    }

    fn textes(p: &Project, j: &Job, n: Niveau) -> Vec<String> {
        controler(p, j, &[], &References::default(), SORTIE).into_iter().filter(|c| c.niveau == n).map(|c| c.texte).collect()
    }

    #[test]
    fn un_programme_sage_ne_dit_rien() {
        let (p, j) = essai(Vec2::new(10.0, 10.0), Vec2::new(90.0, 10.0), 2.0);
        assert_eq!(controler(&p, &j, &[], &References::default(), SORTIE), Vec::new());
    }

    #[test]
    fn sortir_des_courses_bloque() {
        let (mut p, j) = essai(Vec2::new(10.0, 10.0), Vec2::new(90.0, 10.0), 2.0);
        // brut poussé vers la droite : la fin du trait dépasse de 20 mm
        p.stock.table_offset = [230.0, 0.0];
        let v = textes(&p, &j, Niveau::Bloquant);
        assert!(v.len() == 1 && v[0].contains("20 mm à droite"), "{v:?}");
        p.stock.table_offset = [0.0; 2];
        p.machine.travel[2] = 6.0;
        assert!(textes(&p, &j, Niveau::Bloquant).iter().any(|t| t.contains("course en Z")));
    }

    #[test]
    fn le_martyr_a_une_limite() {
        let (mut p, j) = essai(Vec2::new(10.0, 10.0), Vec2::new(90.0, 10.0), 10.5);
        assert!(textes(&p, &j, Niveau::Corriger).iter().any(|t| t.contains("aucun martyr")));
        p.machine.martyr = Some(Martyr::default());
        assert!(textes(&p, &j, Niveau::Bloquant).is_empty());
        assert!(textes(&p, &j, Niveau::Lire).iter().any(|t| t.contains("0.5 mm")));
        p.into_martyr = 0.2;
        assert!(textes(&p, &j, Niveau::Bloquant).iter().any(|t| t.contains("limite")));
        p.machine.martyr = Some(Martyr { size: [300.0, 180.0, 0.4], ..Martyr::default() });
        assert!(textes(&p, &j, Niveau::Bloquant).iter().any(|t| t.contains("touche la table")));
    }

    #[test]
    fn les_vis_du_martyr_et_l_ecrou_sont_proteges() {
        let (mut p, j) = essai(Vec2::new(10.0, 10.0), Vec2::new(90.0, 10.0), 10.5);
        p.machine.martyr = Some(Martyr::default());
        // vis noyée sous le brut, sur le trajet : une passe qui entre dans le martyr la touche
        p.machine.zones = vec![Clamp::screw("Vis 1", 50.0, 10.0, 12.0, 0.0)];
        assert!(textes(&p, &j, Niveau::Bloquant).iter().any(|t| t.contains("Vis 1")));
        // bride haute à côté du trait : la fraise passe, l'écrou non
        let (mut p, j) = essai(Vec2::new(10.0, 10.0), Vec2::new(90.0, 10.0), 8.0);
        p.clamps = vec![Clamp { name: "B1".into(), x: 40.0, y: 15.0, w: 20.0, h: 20.0, height: 12.0, ..Clamp::default() }];
        assert!(textes(&p, &j, Niveau::Bloquant).iter().any(|t| t.contains("écrou")));
        p.clamps[0].y = 30.0;
        assert!(textes(&p, &j, Niveau::Bloquant).is_empty());
    }

    #[test]
    fn vitesses_et_sabot() {
        let (mut p, j) = essai(Vec2::new(10.0, 10.0), Vec2::new(90.0, 10.0), 9.0);
        p.machine.sabot = Some(8.0);
        p.toolpaths[0].rpm = 20000.0;
        let refs = References {
            tr_max: Some(10000.0),
            tr_min: Some(1000.0),
            parcours: vec![Reference { longueur: Some(6.0), rpm_max: Some(400.0), coupe: None }],
        };
        let v = controler(&p, &j, &[], &refs, SORTIE);
        for mot in ["sabot", "20000", "coupe sur 6", "supporte 400", "pas sous 1000"] {
            assert!(v.iter().any(|c| c.texte.contains(mot)), "{mot} : {v:?}");
        }
    }

    #[test]
    fn details_trop_fins_et_petits_morceaux() {
        let (mut p, _) = essai(Vec2::ZERO, Vec2::ZERO, 2.0);
        p.toolpaths[0].kind = PathKind::Poche;
        p.toolpaths[0].layers = vec!["A".into()];
        // un carré de 20 : les angles ne comptent pas
        assert!(zones_etroites(&p, &[("A".into(), vec![carre(0.0, 0.0, 20.0)])]).is_empty());
        // une fente de 2 mm pour une fraise de 3
        let fente = Contour { points: vec![Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 2.0), Vec2::new(0.0, 2.0)], closed: true };
        assert_eq!(zones_etroites(&p, &[("A".into(), vec![fente])]).len(), 1);
        // languette de 3 x 20 mm dressée le long de Y : fragile si le fil suit X
        p.toolpaths[0].kind = PathKind::ContourExterieur;
        let pts = [(0.0, 0.0), (30.0, 0.0), (30.0, 10.0), (18.0, 10.0), (18.0, 30.0), (15.0, 30.0), (15.0, 10.0), (0.0, 10.0)];
        let languette = [("A".to_owned(), vec![Contour { points: pts.map(|(x, y)| Vec2::new(x, y)).to_vec(), closed: true }])];
        for (g, n) in [(makercraft_mkc::Grain::X, 1), (makercraft_mkc::Grain::Y, 0), (makercraft_mkc::Grain::Aucun, 0)] {
            p.stock.grain = g;
            let mut l = Liste(Vec::new());
            fil(&mut l, &p, &languette);
            assert_eq!(l.0.len(), n, "{g:?}");
        }
        p.toolpaths[0].kind = PathKind::ContourInterieur;
        p.toolpaths[0].depth = 10.0;
        let mut l = Liste(Vec::new());
        decoupes(&mut l, &p, &[("A".into(), vec![carre(0.0, 0.0, 10.0), carre(20.0, 0.0, 40.0)])]);
        assert_eq!(l.0.iter().map(|c| c.niveau).collect::<Vec<_>>(), [Niveau::Corriger, Niveau::Lire]);
        // petite pièce détourée sans pont : à corriger, copies comptées, même avec un double face
        let dire = |p: &Project| {
            let mut l = Liste(Vec::new());
            decoupes(&mut l, p, &[("A".into(), vec![carre(0.0, 0.0, 15.0)])]);
            l.0
        };
        p.toolpaths[0].kind = PathKind::ContourExterieur;
        (p.grid.columns, p.grid.rows, p.stock.tape) = (7, 2, true);
        let v = dire(&p);
        assert!(v.len() == 1 && v[0].niveau == Niveau::Corriger && v[0].texte.contains("14 pièces"), "{:?}", v.iter().map(|c| &c.texte).collect::<Vec<_>>());
        // une peau au fond, ou des ponts : plus rien à dire
        p.toolpaths[0].finish.floor_stock = 0.2;
        assert!(dire(&p).is_empty());
        p.toolpaths[0].finish.floor_stock = 0.0;
        p.toolpaths[0].tabs.enabled = true;
        assert!(dire(&p).is_empty());
    }
}
