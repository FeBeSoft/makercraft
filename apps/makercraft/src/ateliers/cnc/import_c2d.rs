//! Import d'un projet Carbide Create (`.c2d`) dans le projet en cours (t046, t157) : les formes
//! sur des contours, le brut, et les parcours avec leurs outils et leurs vitesses. Le G-code
//! chiffré du fichier n'est jamais lu : MakerCraft recalcule lui-même les trajectoires.
//!
//! Un contour MakerCraft est un calque. Une forme reste sur son calque Carbide Create, sauf si
//! un parcours la choisit seule et qu'aucun parcours n'usine son calque entier : elle passe
//! alors sur un contour au nom de ce parcours.

use std::collections::BTreeMap;
use std::path::Path;

use makercraft_langue::{t, tf};
use makercraft_c2d::{self as c2d, ToolKind, ToolpathKind};
use makercraft_dao::text::Stroke;
use makercraft_geom::Vec2;
use makercraft_mkc::{PathKind, PathTool, Toolpath, ZOrigin};

use super::{Cnc, Request};

impl Cnc {
    /// Ruban, Importer > Carbide Create : ajoute le projet .c2d au projet en cours.
    pub(super) fn import_c2d(&mut self, req: &mut Vec<Request>) {
        let Some(p) = rfd::FileDialog::new().set_title(t!("Importer un projet Carbide Create")).add_filter(t!("Carbide Create"), &["c2d"]).pick_file() else { return };
        let msg = self.poser_c2d(&p).unwrap_or_else(|e| tf!("Import impossible : {e}"));
        req.push(Request::Status(msg));
    }

    /// Pose les formes, le brut et les parcours d'un .c2d ; renvoie le compte rendu.
    pub(super) fn poser_c2d(&mut self, path: &Path) -> Result<String, String> {
        let pr = c2d::Project::open(path).map_err(|e| e.to_string())?;
        let i = convertir(&pr);
        if i.brut.iter().all(|v| *v > 0.0) {
            self.project.stock.size = i.brut;
        }
        if i.z_dessous {
            self.project.stock.z_origin = ZOrigin::Dessous;
        }
        let s = self.stock_rect();
        let decalage = Vec2::new(s[0], s[1]);
        let mut noms: BTreeMap<String, String> = BTreeMap::new();
        let mut formes = 0;
        for (voulu, traces) in &i.calques {
            let libre = self.sketch.free_layer_name(voulu);
            let v: Vec<Stroke> = traces.iter().map(|t| Stroke { points: t.points.iter().map(|p| *p + decalage).collect(), closed: t.closed }).collect();
            formes += v.len();
            self.sketch.add_strokes(t!("Import Carbide Create"), &libre, &v)?;
            noms.insert(voulu.clone(), libre);
        }
        let n = i.parcours.len();
        for mut tp in i.parcours {
            for l in &mut tp.layers {
                if let Some(x) = noms.get(l.as_str()) {
                    l.clone_from(x);
                }
            }
            self.conseiller_ponts(&mut tp);
            self.project.toolpaths.push(tp);
        }
        let nom = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut msg = tf!("{nom} importé : {formes} tracés sur {} contours, {n} parcours (trajectoires recalculées par MakerCraft)", i.calques.len());
        if !i.remarques.is_empty() {
            msg.push_str(&tf!(" - à vérifier : {}", i.remarques.join(" ; ")));
        }
        Ok(msg)
    }
}

/// Ce que l'import pose dans le projet.
#[derive(Debug, Default)]
pub(super) struct Import {
    /// Tracés par contour (nom souhaité), dans l'ordre de première apparition. Coordonnées depuis
    /// le coin avant gauche du brut.
    pub calques: Vec<(String, Vec<Stroke>)>,
    /// Largeur, profondeur, épaisseur du brut (mm).
    pub brut: [f64; 3],
    /// Zéro Z sous le brut dans Carbide Create.
    pub z_dessous: bool,
    pub parcours: Vec<Toolpath>,
    pub remarques: Vec<String>,
}

fn calque_de(e: &c2d::Element) -> String {
    let n = e.layer_name.trim();
    if n.is_empty() || n == e.layer_uuid { t!("Carbide Create").to_owned() } else { n.to_owned() }
}

fn nom_parcours(tp: &c2d::Toolpath) -> String {
    let n = tp.name.trim();
    if n.is_empty() { tp.kind.label() } else { n.to_owned() }
}

fn outil(t: &c2d::Tool) -> PathTool {
    let kind = match t.kind {
        ToolKind::Flat | ToolKind::Other(_) | ToolKind::Forme(_) => "flat",
        ToolKind::Ball => "ballnose",
        ToolKind::VBit => "vbit",
    };
    let name = if t.name.trim().is_empty() { tf!("Outil Carbide Create n° {}", t.number) } else { t.name.trim().to_owned() };
    PathTool { id: String::new(), name, kind: kind.into(), diameter: t.diameter, angle: if t.kind == ToolKind::VBit { t.angle } else { 0.0 }, ..PathTool::default() }
}

pub(super) fn convertir(p: &c2d::Project) -> Import {
    let mut out = Import {
        brut: [p.stock.width, p.stock.height, p.stock.thickness],
        z_dessous: p.stock.zero_z > 1e-6,
        remarques: p.warnings.clone(),
        ..Import::default()
    };
    // calques usinés en entier par au moins un parcours : leurs formes y restent
    let entiers: Vec<&str> = p.toolpaths.iter().flat_map(|t| t.layers.iter().map(String::as_str)).filter(|u| !u.is_empty()).collect();
    let mut place: BTreeMap<&str, String> = BTreeMap::new();
    for tp in &p.toolpaths {
        let nom = nom_parcours(tp);
        let kind = match &tp.kind {
            ToolpathKind::Cutout => {
                let formes = p.elements_for(tp);
                if !formes.is_empty() && formes.iter().all(|e| e.contours.iter().all(|c| !c.closed)) {
                    PathKind::SurLeTrait
                } else if tp.flip_inside_outside {
                    PathKind::ContourInterieur
                } else {
                    PathKind::ContourExterieur
                }
            }
            ToolpathKind::Pocket => PathKind::Poche,
            ToolpathKind::Drill => PathKind::Percage,
            ToolpathKind::VCarve => PathKind::GravureV,
            ToolpathKind::Other(t) => {
                out.remarques.push(tf!("Parcours « {nom} » ({t}) non repris : type inconnu de MakerCraft."));
                continue;
            }
        };
        let mut layers: Vec<String> = Vec::new();
        let mut melange = false;
        for e in p.elements_for(tp) {
            let c = if entiers.contains(&e.layer_uuid.as_str()) {
                melange |= !tp.layers.contains(&e.layer_uuid);
                calque_de(e)
            } else {
                place.entry(e.id.as_str()).or_insert_with(|| nom.clone()).clone()
            };
            if !layers.contains(&c) {
                layers.push(c);
            }
        }
        if melange {
            out.remarques.push(tf!("« {nom} » usine des contours entiers : des formes choisies une à une y côtoient d'autres formes, à vérifier."));
        }
        if layers.is_empty() {
            out.remarques.push(tf!("Parcours « {nom} » sans forme : gardé, contours à choisir."));
        }
        let profondeur = (tp.end_depth - tp.start_depth).max(0.0);
        let mut t = Toolpath {
            name: nom.clone(),
            enabled: tp.enabled,
            kind,
            layers,
            tool: outil(&tp.tool),
            start_depth: tp.start_depth.max(0.0),
            depth: tp.end_depth.max(0.05),
            stepdown: if tp.stepdown > 1e-6 { tp.stepdown } else { profondeur.max(0.05) },
            stepover: if tp.stepover > 1e-6 { tp.stepover } else { tp.tool.diameter * 0.4 },
            feed: tp.speeds.feed,
            plunge: tp.speeds.plunge,
            rpm: tp.speeds.rpm,
            climb: tp.climb,
            ..Toolpath::default()
        };
        if kind == PathKind::Percage {
            t.stepdown = if tp.peck > 1e-6 { tp.peck } else { profondeur.max(0.05) };
        }
        if tp.stock_to_leave > 1e-6 {
            t.finish.side_stock = tp.stock_to_leave;
            t.finish.floor_stock = if kind == PathKind::Poche { tp.stock_to_leave } else { 0.0 };
        }
        let attaches = p.elements_for(tp).iter().any(|e| e.has_tabs);
        if attaches && !tp.ignore_tabs && matches!(kind, PathKind::ContourExterieur | PathKind::ContourInterieur) {
            t.tabs.enabled = true;
            out.remarques.push(tf!("« {nom} » : attaches dessinées dans Carbide Create, remplacées par des ponts placés tout seuls."));
        }
        out.parcours.push(t);
    }
    for e in &p.elements {
        if e.contours.is_empty() {
            out.remarques.push(tf!("Forme {} ({}) sans tracé lisible, laissée de côté.", e.id, e.kind));
            continue;
        }
        let c = place.get(e.id.as_str()).cloned().unwrap_or_else(|| calque_de(e));
        let traces = e.contours.iter().filter(|c| c.points.len() >= 2).map(|c| Stroke { points: c.points.clone(), closed: c.closed });
        match out.calques.iter_mut().find(|(n, _)| *n == c) {
            Some((_, v)) => v.extend(traces),
            None => out.calques.push((c, traces.collect())),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carre(x: f64, taille: f64) -> c2d::Contour {
        let p = |a: f64, b: f64| Vec2::new(x + a, b);
        c2d::Contour { points: vec![p(0.0, 0.0), p(taille, 0.0), p(taille, taille), p(0.0, taille)], closed: true }
    }

    fn forme(id: &str, calque: &str, c: c2d::Contour) -> c2d::Element {
        c2d::Element { id: id.into(), kind: "rectangle".into(), layer_uuid: format!("u-{calque}"), layer_name: calque.into(), text: None, center: None, radius: None, has_tabs: false, contours: vec![c] }
    }

    fn parcours(nom: &str, kind: ToolpathKind, layers: &[&str], ids: &[&str]) -> c2d::Toolpath {
        c2d::Toolpath {
            name: nom.into(),
            kind,
            enabled: true,
            tool: c2d::Tool { number: 201, name: "Fraise 1/8".into(), kind: ToolKind::Flat, diameter: 3.175, angle: 0.0 },
            speeds: c2d::Speeds { feed: 1000.0, plunge: 300.0, rpm: 18_000.0 },
            layers: layers.iter().map(|l| format!("u-{l}")).collect(),
            element_ids: ids.iter().map(|s| (*s).to_owned()).collect(),
            start_depth: 0.0,
            end_depth: 6.0,
            stepdown: 1.5,
            stepover: 1.2,
            stock_to_leave: 0.0,
            peck: 0.0,
            flip_inside_outside: false,
            ignore_tabs: false,
            climb: false,
            raw: serde_json::Value::Null,
        }
    }

    fn projet() -> c2d::Project {
        c2d::Project {
            params: Default::default(),
            stock: c2d::Stock { width: 120.0, height: 80.0, thickness: 6.0, zero_z: 0.0, retract: 5.0 },
            machine: "Shapeoko".into(),
            layers: vec![],
            elements: vec![forme("a", "Pieces", carre(0.0, 20.0)), forme("b", "Pieces", carre(30.0, 10.0)), forme("c", "Gravure", carre(60.0, 5.0))],
            toolpaths: vec![parcours("Détourage", ToolpathKind::Cutout, &["Pieces"], &[]), parcours("Poche c", ToolpathKind::Pocket, &[], &["c"]), parcours("Spirale", ToolpathKind::Other("advanced_3d".into()), &[], &[])],
            attachments: vec![],
            warnings: vec![],
        }
    }

    #[test]
    fn shapes_land_on_contours_and_paths_keep_their_settings() {
        let i = convertir(&projet());
        assert_eq!(i.brut, [120.0, 80.0, 6.0]);
        let noms: Vec<&str> = i.calques.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(noms, ["Pieces", "Poche c"]);
        assert_eq!(i.calques[0].1.len(), 2);
        assert_eq!(i.parcours.len(), 2, "le parcours inconnu est laissé de côté");
        let d = &i.parcours[0];
        assert_eq!((d.kind, d.layers.clone(), d.depth, d.stepdown, d.feed), (PathKind::ContourExterieur, vec!["Pieces".to_owned()], 6.0, 1.5, 1000.0));
        assert_eq!(d.tool.diameter, 3.175);
        assert_eq!((i.parcours[1].kind, i.parcours[1].layers.clone()), (PathKind::Poche, vec!["Poche c".to_owned()]));
        assert!(i.remarques.iter().any(|r| r.contains("Spirale")));
    }

    #[test]
    fn a_shape_on_a_whole_layer_stays_there() {
        let mut p = projet();
        // la forme « a » est aussi choisie seule par la poche : elle reste sur « Pieces »
        p.toolpaths[1].element_ids.push("a".into());
        let i = convertir(&p);
        assert!(i.parcours[1].layers.contains(&"Pieces".to_owned()));
        assert!(i.remarques.iter().any(|r| r.contains("Poche c")));
    }
}
