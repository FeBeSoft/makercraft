//! Lien entre les parcours et la banque d'outils : outils proposés avec leurs valeurs de coupe,
//! numéro T du magasin, pince et queue, écarts entre la copie du projet et la fiche.

use makercraft_langue::unites;
use makercraft_langue::{t, tf};
use makercraft_assistant_parcours::{Calque, Coupe, OutilDispo, Trace};
use makercraft_dao::Sketch;
use makercraft_geom::{Bounds2, Vec2};
use makercraft_mkc::{PathTool, Project};
use makercraft_tooldb::{CutParams, Origin, ProfileTool, StockItem, Tool, ToolDb};

fn copie(t: &Tool) -> PathTool {
    PathTool {
        id: t.id.clone(),
        name: t.name.clone(),
        kind: t.kind.clone(),
        diameter: t.diameter_mm,
        angle: t.angle_deg.unwrap_or(0.0),
        flutes: t.flutes,
        shank: t.shank_mm,
        ..PathTool::default()
    }
}

/// Outil d'une fiche du magasin : numéro T, nom et pince de la fiche, cotes de la banque.
fn copie_fiche(t: &Tool, it: &StockItem, profil: &[ProfileTool]) -> PathTool {
    let collet = it.collet_mm.or_else(|| profil.iter().find(|p| p.tool.id == t.id).map(|p| p.collet_mm));
    let name = if it.name.is_empty() { t.name.clone() } else { it.name.clone() };
    PathTool { name, number: Some(it.number), collet, ..copie(t) }
}

/// Machine de la banque à prendre pour le projet : celle choisie, sinon (projet neuf, machine pas
/// encore choisie) la première machine de l'atelier, sinon la classe des petites 3018, qui est
/// celle du nom donné par défaut.
pub fn machine(db: &ToolDb, p: &Project) -> String {
    if !p.machine.tooldb_id.is_empty() {
        return p.machine.tooldb_id.clone();
    }
    db.profiles().ok().and_then(|v| v.into_iter().next()).map_or_else(|| "cnc3018".to_owned(), |x| x.id)
}

/// Valeurs de coupe pour la machine du projet : un profil d'atelier ou une classe de machine.
pub fn coupe(db: &ToolDb, tool_id: &str, matiere: &str, machine: &str) -> Result<Option<CutParams>, String> {
    if tool_id.is_empty() || matiere.is_empty() {
        return Ok(None);
    }
    if db.profile(machine).is_ok() { db.suggest_in(tool_id, matiere, machine) } else { db.suggest(tool_id, matiere, machine) }
        .map_err(|e| e.to_string())
}

fn source(o: Origin) -> &'static str {
    match o {
        Origin::Computed => t!("calculées d'après la référence du fabricant"),
        Origin::User => t!("tes réglages enregistrés"),
        Origin::Atelier => t!("essais de l'atelier"),
        Origin::Mixed => t!("tes réglages, complétés par l'atelier ou le calcul"),
    }
}

fn arrondi(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn valeurs(p: &CutParams) -> Coupe {
    Coupe {
        stepdown: arrondi(p.stepdown_mm),
        stepover: p.stepover_mm.map(arrondi),
        feed: p.feed_mm_min.round(),
        plunge: p.plunge_mm_min.round(),
        rpm: p.rpm.round(),
        source: source(p.origin).to_owned(),
    }
}

/// Outils proposés : fiches du magasin, puis profil de la machine, puis reste de la banque, et
/// ceux du projet que la banque ne connaît pas. `eleve` : seulement ceux ouverts aux élèves.
pub fn liste(db: &ToolDb, p: &Project, eleve: bool) -> Result<Vec<OutilDispo>, String> {
    let err = |e: makercraft_tooldb::Error| e.to_string();
    let outils = db.tools().map_err(err)?;
    let fiches = db.stock_items().map_err(err)?;
    let machine = machine(db, p);
    let machine = machine.as_str();
    let atelier = db.profile_tools(machine).unwrap_or_default();
    let profil = db.profile(machine).ok();
    let classe = profil.as_ref().map_or(machine, |x| x.class.as_str());
    let classe = db.machines().map_err(err)?.into_iter().find(|m| m.id == classe);
    let max = classe.as_ref().map(|m| m.max_diameter_mm);
    let pinces = profil.as_ref().map(|x| x.collets_mm.clone()).unwrap_or_default();

    let mut v: Vec<OutilDispo> = Vec::new();
    for it in fiches.iter().filter(|it| !eleve || it.pupils) {
        let Some(t) = outils.iter().find(|t| t.id == it.tool_id) else { continue };
        let souci = (it.usable() == 0).then(|| t!("plus un seul en état").to_owned());
        let measured = db.real_diameter(it.number).ok().flatten();
        v.push(OutilDispo { outil: PathTool { measured, ..copie_fiche(t, it, &atelier) }, atelier: true, souci, ..OutilDispo::default() });
    }
    if !eleve {
        // numéros du profil : seulement tant que le magasin est vide, il fait foi ensuite
        for a in atelier.iter().filter(|a| !fiches.iter().any(|f| f.tool_id == a.tool.id)) {
            let number = fiches.is_empty().then_some(a.number);
            v.push(OutilDispo { outil: PathTool { number, collet: Some(a.collet_mm), ..copie(&a.tool) }, atelier: true, ..OutilDispo::default() });
        }
        for t in &outils {
            if !v.iter().any(|o| o.outil.id == t.id) {
                v.push(OutilDispo { outil: copie(t), ..OutilDispo::default() });
            }
        }
    }
    for o in v.iter_mut().filter(|o| o.outil.kind == "form") {
        o.outil.profile = db.tool_profile(&o.outil.id).unwrap_or_default();
    }
    for t in de_la_piece(p) {
        match v.iter_mut().find(|o| o.outil.same(&t)) {
            Some(o) => o.retenu = true,
            None => v.push(OutilDispo { outil: t, retenu: true, ..OutilDispo::default() }),
        }
    }
    // une pince du profil, ou une pince ER11 en stock dans les accessoires, prend la queue
    let pince = |q: f64| pinces.iter().any(|c| (c - q).abs() < 0.2) || db.collet_for(q).ok().flatten().is_some_and(|a| a.qty > 0);
    for o in &mut v {
        let banque = outils.iter().find(|t| t.id == o.outil.id);
        o.longueur = banque.and_then(|t| t.flute_length_mm);
        o.utilise = p.toolpaths.iter().any(|t| t.tool.same(&o.outil));
        if o.souci.is_none()
            && let Some(t) = taille(&o.outil, max, &pince, !pinces.is_empty())
        {
            (o.souci, o.gros, o.sans_pince) = (Some(t.texte), t.gros, t.sans_pince);
        }
        // vitesse maxi de l'outil sous le minimum de la broche : dit en premier, c'est le plus grave
        if let Some((n, mini)) = banque.and_then(|t| t.rpm_max).zip(classe.as_ref().map(|m| m.rpm_min)).filter(|(n, mini)| n < mini)
            && (o.souci.is_none() || o.gros)
            && !o.sans_pince
        {
            o.souci = Some(tf!("{n:.0} tr/min au plus, la broche ne descend pas sous {mini:.0}"));
            (o.lent, o.gros) = (true, false);
        }
        o.coupe = coupe(db, &o.outil.id, &p.stock.material, machine).ok().flatten().map(|c| valeurs(&c));
    }
    Ok(v)
}

/// Où se range un outil dans le tableau de l'étape Machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rang {
    Magasin,
    Profil,
    Banque,
}

impl Rang {
    pub fn label(self) -> &'static str {
        match self {
            Self::Magasin => t!("Magasin"),
            Self::Profil => t!("Profil de la machine"),
            Self::Banque => t!("Reste de la banque"),
        }
    }
}

/// Outils que la machine du projet peut prendre, rangés (magasin, profil, reste de la banque),
/// tirés de [`liste`]. `magasin` : outils de la banque qui ont une fiche au magasin ; `banque` :
/// tous ceux de la banque. Sont écartés ceux que seul le projet connaît, ceux trop gros pour la
/// broche et, une fois la matière choisie (`matiere`), ceux sans vitesses pour elle : leurs
/// nombres sont rendus à part.
pub fn pour_la_machine(dispo: &[OutilDispo], magasin: &[String], banque: &[String], matiere: bool) -> Ecartes {
    let mut v = Vec::new();
    let (mut trop_gros, mut hors_matiere) = (0, 0);
    for o in dispo {
        let rang = if o.atelier && magasin.contains(&o.outil.id) {
            Rang::Magasin
        } else if o.atelier {
            Rang::Profil
        } else if banque.contains(&o.outil.id) {
            Rang::Banque
        } else {
            continue;
        };
        if o.sans_pince {
            trop_gros += 1;
        } else if matiere && o.coupe.is_none() {
            hors_matiere += 1;
        } else {
            v.push((rang, o.clone()));
        }
    }
    // aucun outil n'a de vitesses pour cette matière : l'atelier reste affiché, sans vitesses
    let aucune_vitesse = matiere && v.iter().all(|(_, o)| o.coupe.is_none());
    if aucune_vitesse {
        v = dispo
            .iter()
            .filter(|o| o.atelier && !o.sans_pince)
            .map(|o| (if magasin.contains(&o.outil.id) { Rang::Magasin } else { Rang::Profil }, o.clone()))
            .collect();
        hors_matiere = 0;
        v.sort_by_key(|(r, _)| *r);
    }
    // tri stable : l'ordre de la liste est gardé dans chaque rang
    v.sort_by_key(|(r, _)| *r);
    Ecartes { lignes: v, trop_gros, hors_matiere, aucune_vitesse }
}

/// Outils retenus pour le tableau de l'étape Machine, et combien ont été écartés.
#[derive(Debug, Clone, Default)]
pub struct Ecartes {
    pub lignes: Vec<(Rang, OutilDispo)>,
    pub trop_gros: usize,
    /// Sans vitesses pour la matière choisie (la banque n'a rien pour elle ou pour ce type d'outil).
    pub hors_matiere: usize,
    /// La banque n'a de vitesses pour aucun outil dans cette matière : l'atelier est montré sans.
    pub aucune_vitesse: bool,
}

/// Ce que la taille d'un outil impose.
#[derive(Debug)]
struct Taille {
    texte: String,
    /// Au-dessus du Ø conseillé pour la machine.
    gros: bool,
    /// Gros, et aucune pince de l'atelier pour sa queue : il ne se monte pas.
    sans_pince: bool,
}

/// `None` s'il n'y a rien à dire. Au-dessus du Ø conseillé pour la machine, l'outil reste permis
/// si une pince de l'atelier (profil ou accessoires en stock) prend sa queue : on change de pince
/// et on prend des passes légères.
fn taille(t: &PathTool, max: Option<f64>, pince: &dyn Fn(f64) -> bool, pinces_connues: bool) -> Option<Taille> {
    let queue = t.shank.or(t.collet);
    if let Some(m) = max.filter(|m| t.diameter > m + 1e-6) {
        let monte = queue.is_some_and(|q| t.collet.is_some() || pince(q));
        let texte = match queue {
            Some(_) if monte => tf!("Ø {} mm, au-dessus des {} mm conseillés pour cette broche : passes légères", gnum(t.diameter), gnum(m)),
            Some(q) => tf!("trop gros pour la broche, et aucune pince de l'atelier pour sa queue de {} mm", gnum(q)),
            None => t!("trop gros pour la broche").to_owned(),
        };
        return Some(Taille { texte, gros: true, sans_pince: !monte });
    }
    let q = t.shank.filter(|_| t.collet.is_none() && pinces_connues)?;
    (!pince(q)).then(|| Taille { texte: tf!("pas de pince pour sa queue de {} mm", gnum(q)), gros: false, sans_pince: false })
}

fn gnum(v: f64) -> String {
    makercraft_cam::gcode::num(v)
}

/// Outils de la pièce : ceux retenus, puis ceux des parcours qui n'y sont pas encore.
pub fn de_la_piece(p: &Project) -> Vec<PathTool> {
    let mut v = p.tools.clone();
    for t in &p.toolpaths {
        if !v.iter().any(|o| o.same(&t.tool)) {
            v.push(t.tool.clone());
        }
    }
    v
}

/// Complète numéro T, pince et queue des outils que le projet ne portait pas encore.
pub fn completer(p: &mut Project, db: &ToolDb) {
    let fiches = db.stock_items().unwrap_or_default();
    let atelier = db.profile_tools(&machine(db, p)).unwrap_or_default();
    for t in p.toolpaths.iter_mut().map(|t| &mut t.tool).filter(|t| !t.id.is_empty()) {
        let fiche = fiches.iter().filter(|f| f.tool_id == t.id).min_by_key(|f| (t.number != Some(f.number), f.usable() == 0, f.number));
        let profil = atelier.iter().find(|a| a.tool.id == t.id);
        if t.number.is_none() {
            t.number = fiche.map(|f| f.number).or_else(|| profil.filter(|_| fiches.is_empty()).map(|a| a.number));
        }
        if t.collet.is_none() {
            t.collet = fiche.and_then(|f| f.collet_mm).or_else(|| profil.map(|a| a.collet_mm));
        }
        if t.shank.is_none() {
            t.shank = db.tool(&t.id).ok().and_then(|t| t.shank_mm);
        }
    }
}

/// Fiche actuelle d'un outil du projet (même numéro T, sinon même outil de la banque).
pub fn fiche(dispo: &[OutilDispo], t: &PathTool) -> Option<PathTool> {
    let meme: Vec<&PathTool> = dispo.iter().map(|o| &o.outil).filter(|o| !t.id.is_empty() && o.id == t.id).collect();
    meme.iter().find(|o| o.number == t.number).or_else(|| meme.first()).map(|o| (*o).clone())
}

/// Ce qui a changé entre la copie du projet et la fiche, champ par champ.
pub fn differences(projet: &PathTool, fiche: &PathTool) -> Vec<String> {
    let mut out = Vec::new();
    let mut dire = |champ: &str, a: String, b: String| {
        if a != b {
            out.push(tf!("{champ} : {a} dans le projet, {b} dans la fiche"));
        }
    };
    let cote = |v: f64| unites::texte(format!("{} mm", (v * 1000.0).round() / 1000.0));
    let option = |v: Option<f64>| v.map_or_else(|| t!("rien").to_owned(), cote);
    dire(t!("Nom"), makercraft_langue::banque(&projet.name).to_owned(), makercraft_langue::banque(&fiche.name).to_owned());
    dire(t!("Diamètre"), cote(projet.diameter), cote(fiche.diameter));
    dire(t!("Diamètre réel"), projet.measured.map_or_else(|| "nominal".to_owned(), cote), fiche.measured.map_or_else(|| "nominal".to_owned(), cote));
    dire(t!("Type"), projet.kind.clone(), fiche.kind.clone());
    dire(t!("Angle"), format!("{}°", projet.angle), format!("{}°", fiche.angle));
    dire(t!("Dents"), projet.flutes.to_string(), fiche.flutes.to_string());
    // ce que l'ancien projet ne notait pas n'est pas une différence
    if projet.number.is_some() {
        dire(t!("Numéro"), format!("T{}", projet.number.unwrap_or(0)), fiche.number.map_or_else(|| t!("aucun").to_owned(), |n| format!("T{n}")));
    }
    if projet.collet.is_some() {
        dire(t!("Pince"), option(projet.collet), option(fiche.collet));
    }
    if projet.shank.is_some() {
        dire(t!("Queue"), option(projet.shank), option(fiche.shank));
    }
    out
}

/// Remplace un outil du projet par sa fiche, dans la liste et dans les parcours.
pub fn mettre_a_jour(p: &mut Project, ancien: &PathTool, nouveau: &PathTool) {
    for t in p.tools.iter_mut().chain(p.toolpaths.iter_mut().map(|t| &mut t.tool)) {
        if t.same(ancien) {
            *t = nouveau.clone();
        }
    }
}

/// Calques usinables du dessin, avec ce qui guide le choix de l'outil.
pub fn calques(s: &Sketch) -> Vec<Calque> {
    s.layers()
        .into_iter()
        .filter(|l| l.objects > 0 && !makercraft_dao::sketch::is_reference_layer(&l.name))
        .map(|l| {
            let v = s.contours(&l.name, super::toolpaths::TOLERANCE);
            let fermes: Vec<&[Vec2]> = v.iter().filter(|c| c.closed).map(|c| c.points.as_slice()).collect();
            let cotes = |p: &[Vec2]| {
                let mut b = Bounds2::default();
                p.iter().for_each(|q| b.include(*q));
                let (x, y) = (b.max.x - b.min.x, b.max.y - b.min.y);
                (x.min(y), x.max(y))
            };
            let mut trous: Vec<(f64, usize)> = Vec::new();
            for d in fermes.iter().filter_map(|p| diametre(p)) {
                match trous.iter_mut().find(|t| (t.0 - d).abs() < 0.03) {
                    Some(t) => t.1 += 1,
                    None => trous.push((d, 1)),
                }
            }
            let cercles: Option<Vec<f64>> = fermes.iter().map(|p| diametre(p)).collect();
            let cercle = cercles.and_then(|d| d.first().copied().filter(|a| d.iter().all(|b| (a - b).abs() < 0.02)));
            Calque {
                nom: l.name,
                fermes: fermes.len(),
                ouverts: v.len() - fermes.len(),
                largeur_min: fermes.iter().map(|p| cotes(p).0).min_by(f64::total_cmp),
                longueur_max: fermes.iter().map(|p| cotes(p).1).max_by(f64::total_cmp),
                cercle,
                trous,
                traces: v
                    .iter()
                    .map(|c| Trace { points: c.points.iter().map(|p| [p.x, p.y]).collect(), ferme: c.closed, cercle: diametre(&c.points).filter(|_| c.closed) })
                    .collect(),
            }
        })
        .collect()
}

/// Diamètre d'un contour si c'est un cercle.
pub fn diametre(p: &[Vec2]) -> Option<f64> {
    if p.len() < 8 {
        return None;
    }
    let mut b = Bounds2::default();
    p.iter().for_each(|q| b.include(*q));
    let c = (b.min + b.max) * 0.5;
    let d = b.max.x - b.min.x;
    (d > 1e-6 && p.iter().all(|q| ((*q - c).length() * 2.0 - d).abs() < 0.05 + d * 0.002)).then(|| arrondi(d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_mkc::Toolpath;

    fn outil(id: &str, n: Option<u32>) -> PathTool {
        PathTool { id: id.into(), name: id.into(), number: n, ..PathTool::default() }
    }

    #[test]
    fn differences_are_told_field_by_field() {
        let a = outil("f3", None);
        assert!(differences(&a, &PathTool { number: Some(4), collet: Some(3.175), ..a.clone() }).is_empty());
        let b = PathTool { diameter: 3.0, flutes: 1, ..a.clone() };
        let d = differences(&a, &b);
        assert_eq!(d.len(), 2, "{d:?}");
        assert_eq!(d[0], "Diamètre : 3.175 mm dans le projet, 3 mm dans la fiche");
    }

    #[test]
    fn an_update_reaches_the_list_and_the_paths() {
        let a = outil("f3", Some(2));
        let mut p = Project { tools: vec![a.clone()], ..Project::default() };
        p.toolpaths.push(Toolpath { tool: a.clone(), ..Toolpath::default() });
        p.toolpaths.push(Toolpath { tool: outil("v60", None), ..Toolpath::default() });
        assert_eq!(de_la_piece(&p).len(), 2);
        let b = PathTool { diameter: 3.0, ..a.clone() };
        mettre_a_jour(&mut p, &a, &b);
        assert_eq!((p.tools[0].diameter, p.toolpaths[0].tool.diameter), (3.0, 3.0));
        assert_eq!(p.toolpaths[1].tool.name, "v60");
    }

    #[test]
    fn the_machine_table_ranks_tools_and_hides_the_big_ones() {
        let dispo = |id: &str, atelier: bool, gros: bool| OutilDispo {
            outil: outil(id, None),
            atelier,
            gros,
            sans_pince: gros,
            coupe: (id != "sec").then(Coupe::default),
            ..OutilDispo::default()
        };
        let v = [
            dispo("banque", false, false),
            dispo("profil", true, false),
            dispo("fiche", true, false),
            dispo("gros", false, true),
            dispo("projet", false, false),
            dispo("sec", true, false),
        ];
        let ids = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (magasin, banque) = (ids(&["fiche"]), ids(&["banque", "profil", "fiche", "gros", "sec"]));
        let t = pour_la_machine(&v, &magasin, &banque, true);
        let rangs: Vec<(Rang, &str)> = t.lignes.iter().map(|(r, o)| (*r, o.outil.id.as_str())).collect();
        assert_eq!(rangs, [(Rang::Magasin, "fiche"), (Rang::Profil, "profil"), (Rang::Banque, "banque")]);
        assert_eq!((t.trop_gros, t.hors_matiere), (1, 1));
        // matière pas choisie : rien n'est écarté pour elle
        assert_eq!(pour_la_machine(&v, &magasin, &banque, false).lignes.len(), 4);
        // aucune vitesse pour cette matière : les outils de l'atelier restent, sans vitesses
        let secs: Vec<OutilDispo> = v.iter().map(|o| OutilDispo { coupe: None, ..o.clone() }).collect();
        let t = pour_la_machine(&secs, &magasin, &banque, true);
        assert!(t.aucune_vitesse && t.hors_matiere == 0);
        let ids: Vec<&str> = t.lignes.iter().map(|(_, o)| o.outil.id.as_str()).collect();
        assert_eq!(ids, ["fiche", "profil", "sec"]);
    }

    #[test]
    fn a_new_project_takes_the_machine_of_the_workshop() {
        let dir = std::env::temp_dir().join(format!("makercraft-machine-neuve-{}", std::process::id()));
        let db = ToolDb::open(&dir).unwrap_or_else(|e| panic!("{e}"));
        let mut p = Project::default();
        assert!(p.machine.tooldb_id.is_empty());
        let premier = db.profiles().unwrap_or_else(|e| panic!("{e}")).into_iter().next().map_or_else(|| "cnc3018".to_owned(), |x| x.id);
        assert_eq!(machine(&db, &p), premier);
        // les vitesses viennent sans que la machine ait été choisie
        for m in ["bois", "MDF", "luminium", "PVC", "ousse"] {
            p.stock.material = db
                .materials()
                .unwrap_or_else(|e| panic!("{e}"))
                .into_iter()
                .find(|x| x.1.to_lowercase().contains(&m.to_lowercase()))
                .map(|x| x.0)
                .unwrap_or_else(|| panic!("matière {m}"));
            let v = liste(&db, &p, false).unwrap_or_else(|e| panic!("{e}"));
            assert!(v.iter().any(|o| o.atelier && o.coupe.is_some()), "{m}");
        }
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_big_tool_is_allowed_when_a_collet_takes_its_shank() {
        let t = |d: f64, q: f64| PathTool { diameter: d, shank: Some(q), ..outil("x", None) };
        let pinces = |q: f64| [3.175, 6.0].iter().any(|c| (c - q).abs() < 0.2);
        // Ø 10 queue 6 : la pince de 6 est là, l'outil reste, avec un avertissement
        let r = taille(&t(10.0, 6.0), Some(6.0), &pinces, true);
        assert!(r.as_ref().is_some_and(|x| x.gros && !x.sans_pince && x.texte.contains("conseillés")), "{r:?}");
        // Ø 12,7 queue 6,35 : pas de pince, il ne se monte pas
        assert!(taille(&t(12.7, 6.35), Some(6.0), &pinces, true).is_some_and(|x| x.sans_pince));
        // sous le Ø conseillé, avec sa pince : rien à dire
        assert!(taille(&t(3.175, 3.175), Some(6.0), &pinces, true).is_none());
        assert!(taille(&t(4.0, 4.0), Some(6.0), &pinces, true).is_some_and(|x| !x.gros && !x.sans_pince && x.texte.contains("pince")));
    }

    #[test]
    fn circles_are_recognised() {
        let c: Vec<Vec2> = (0..40)
            .map(|i| Vec2::new(10.0, 5.0) + Vec2::new((f64::from(i) * 9.0).to_radians().cos(), (f64::from(i) * 9.0).to_radians().sin()) * 1.5)
            .collect();
        assert_eq!(diametre(&c), Some(3.0));
        assert_eq!(diametre(&[Vec2::new(0.0, 0.0), Vec2::new(3.0, 0.0), Vec2::new(3.0, 3.0), Vec2::new(0.0, 3.0)]), None);
    }

    #[test]
    fn the_bank_gives_tools_speeds_and_numbers() {
        let dir = std::env::temp_dir().join(format!("makercraft-outillage-{}", std::process::id()));
        let db = ToolDb::open(&dir).unwrap_or_else(|e| panic!("{e}"));
        let mut p = Project::default();
        p.machine.tooldb_id = "genmitsu-3018-pro".into();
        p.stock.material =
            db.materials().unwrap_or_else(|e| panic!("{e}")).into_iter().find(|m| m.0.contains("bois")).map(|m| m.0).unwrap_or_default();
        let v = liste(&db, &p, false).unwrap_or_else(|e| panic!("{e}"));
        assert!(v.iter().any(|o| o.atelier) && v.iter().any(|o| o.coupe.is_some()));
        // fraise limitée à 300 tr/min, sous le minimum de la broche : le souci est dit
        let Some(f) = v.iter().find(|o| o.outil.id == "ferrex-90-8.3") else { panic!("Ferrex absente") };
        assert!(f.lent && f.souci.as_ref().is_some_and(|s| s.contains("300")), "{f:?}");
        assert_eq!(f.coupe.as_ref().map(|c| c.rpm), Some(300.0));
        // l'outil de l'atelier apporte son numéro et sa pince au projet qui ne les avait pas
        let Some(o) = v.iter().find(|o| o.atelier && o.outil.number.is_some()) else { panic!("outil numéroté") };
        p.toolpaths.push(Toolpath { tool: PathTool { number: None, collet: None, ..o.outil.clone() }, ..Toolpath::default() });
        completer(&mut p, &db);
        assert_eq!(p.toolpaths[0].tool.number, o.outil.number);
        assert!(p.toolpaths[0].tool.collet.is_some());
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
