//! Fichiers des logiciels d'origine des Charly Robot (`.cao`, `.fao`, `.pcb`), lus et écrits par
//! l'Interface Charly. MakerCraft ne connaît pas ces formats : il demande un dessin ou confie un
//! programme par les messages décrits dans `docs/reference/modules-machines.md`. Sans l'Interface,
//! les commandes sont grisées.

use std::path::{Path, PathBuf};
use std::time::Duration;

use makercraft_langue::{n, t, tf};
use makercraft_cam::job::{Job, Trial, tool_label};
use makercraft_cam::{Move, Park, Step};
use makercraft_dao::text::Stroke as Trace;
use makercraft_geom::Vec2;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::interface_charly::Client;

/// Extensions confiées à l'Interface.
pub const EXTENSIONS: [&str; 3] = ["cao", "fao", "pcb"];
/// Première version de l'Interface qui lit et écrit ces fichiers.
const DEPUIS: [u32; 2] = [0, 2];
const DELAI: Duration = Duration::from_secs(30);

/// Réponse affichée quand un de ces fichiers arrive sans l'Interface.
pub const ABSENTE: &str = n!("ce fichier s'ouvre avec l'Interface Charly 0.2 ou plus récente, à installer dans Options > Machines");

/// L'Interface de cette version sait-elle le faire ? Une version inconnue est essayée : le
/// programme répondra.
pub fn assez_recente(version: &str) -> bool {
    let mut n = version.split(['.', '-']).map(|v| v.parse::<u32>().ok());
    match (n.next().flatten(), n.next().flatten()) {
        (Some(a), Some(b)) => [a, b] >= DEPUIS,
        _ => true,
    }
}

pub fn concerne(path: &Path) -> bool {
    path.extension().is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// L'Interface installée, lancée le temps d'un fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lecteur(pub PathBuf);

/// Fichier rendu par l'Interface.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Lu {
    pub brut: Option<[f64; 3]>,
    calques: Vec<Calque>,
    /// Points isolés : ce sont souvent des trous à percer.
    points: Vec<[f64; 2]>,
    /// Les mêmes déplacements en G-code, quand le fichier est un programme.
    pub gcode: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Calque {
    nom: String,
    traces: Vec<Ligne>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Ligne {
    points: Vec<[f64; 2]>,
    ferme: bool,
}

impl Lu {
    /// Tracés par calque ; un point isolé devient un petit cercle, à percer ou à effacer.
    pub fn calques(&self) -> Vec<(String, Vec<Trace>)> {
        let point = |p: &[f64; 2]| Vec2::new(p[0], p[1]);
        let trace = |l: &Ligne| Trace { points: l.points.iter().map(point).collect(), closed: l.ferme };
        let mut v: Vec<_> = self.calques.iter().map(|c| (c.nom.clone(), c.traces.iter().map(trace).collect::<Vec<_>>())).collect();
        if !self.points.is_empty() {
            let rond = |c: Vec2| Trace {
                points: (0..24).map(|i| f64::from(i) * std::f64::consts::TAU / 24.0).map(|a| c + Vec2::new(a.cos(), a.sin()) * 0.5).collect(),
                closed: true,
            };
            v.push((t!("Points").to_owned(), self.points.iter().map(point).map(rond).collect()));
        }
        v
    }
}

impl Lecteur {
    fn demander(&self, cmd: &'static str, q: Value) -> Result<Value, String> {
        let mut c = Client::lancer(&self.0)?;
        c.bonjour()?;
        c.echange(cmd, q, DELAI)
    }

    pub fn lire(&self, path: &Path) -> Result<Lu, String> {
        let r = self.demander("lire", json!({"fichier": path.display().to_string()}))?;
        serde_json::from_value(r).map_err(|e| tf!("réponse de l'Interface Charly illisible : {e}"))
    }

    /// `entete` : inscrire aussi le brut et la matière dans le fichier.
    pub fn ecrire(&self, path: &Path, job: &Job, entete: bool) -> Result<(), String> {
        let q = json!({"format": "pcb", "fichier": path.display().to_string(), "entete": entete, "programme": programme(job)});
        self.demander("ecrire", q).map(drop)
    }
}

/// Le travail tel que l'Interface le reçoit : hauteurs calculées, textes faits.
fn programme(job: &Job) -> Value {
    let (x, y, z) = job.stock_size;
    let dz = job.trial.lift() + if job.z0_under { z } else { 0.0 };
    let mut notes = vec![tf!("Brut {x} x {y} x {z} mm, Z0 = {}", if job.z0_under { t!("dessus du martyr") } else { t!("dessus du brut") })];
    match job.trial {
        Trial::None => {}
        Trial::Dry(d) => notes.push(tf!("PASSAGE A VIDE : broche arretee, tout est releve de {d} mm")),
        Trial::Foam(d) => notes.push(tf!("ESSAI DANS UNE MOUSSE de {d} mm posee sur le brut")),
    }
    let fin = match job.park {
        Park::Work { x, y } => [x, y],
        Park::Stock { margin } => [job.stock_corner.0, job.stock_corner.1 + y + margin],
        // les coordonnées machine n'ont pas de sens dans ce fichier
        Park::Machine { .. } => [job.stock_corner.0, job.stock_corner.1 + y + 10.0],
    };
    let pas = |s: &Step| match s {
        Step::Comment(_) => None,
        Step::Move(Move::Rapid(p)) => Some(json!([p.x, p.y, p.z + dz])),
        Step::Move(Move::Feed(p, f)) => Some(json!([p.x, p.y, p.z + dz, f])),
    };
    let operation = |o: &makercraft_cam::Operation| {
        let mut n = vec![format!("{} : {}", o.kind, o.name)];
        n.extend(o.warnings.iter().map(|a| tf!("ATTENTION : {a}")));
        json!({
            "notes": n,
            "tr_min": (o.rpm > 0.0 && !job.trial.spindle_off()).then_some(o.rpm),
            "trajet": o.steps.iter().filter_map(pas).collect::<Vec<_>>(),
        })
    };
    let outils: Vec<Value> = job
        .groups
        .iter()
        .map(|g| {
            json!({
                "numero": u16::try_from(g.tool.number).unwrap_or(0),
                "nom": tool_label(&g.tool),
                "diametre": g.tool.diameter,
                "operations": g.ops.iter().map(operation).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "titre": format!("MakerCraft - {}", job.title),
        "matiere": job.material,
        "brut": [x, y, z],
        "notes": notes,
        "z_sur": job.heights.safe_z + dz,
        "fin": fin,
        "outils": outils,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use makercraft_c2d::{Tool, ToolKind};
    use makercraft_cam::job::ToolGroup;
    use makercraft_cam::{Heights, Operation};
    use makercraft_geom::Vec3;

    pub(crate) fn job() -> Job {
        let tool = Tool { number: 3, name: "Plate".into(), kind: ToolKind::Flat, diameter: 2.0, angle: 0.0 };
        let m = |x: f64, y: f64, z: f64| Vec3::new(x, y, z);
        let steps = vec![
            Step::Move(Move::Rapid(m(5.0, 5.0, 10.0))),
            Step::Move(Move::Rapid(m(5.0, 5.0, 1.0))),
            Step::Comment("descente".into()),
            Step::Move(Move::Feed(m(5.0, 5.0, -2.0), 300.0)),
            Step::Move(Move::Feed(m(15.25, 5.0, -2.0), 800.0)),
            Step::Move(Move::Rapid(m(15.25, 5.0, 10.0))),
        ];
        let op = Operation { name: "Tour".into(), kind: "Découpe".into(), rpm: 12000.0, steps, ..Operation::default() };
        Job {
            title: "Essai".into(),
            stock_size: (90.0, 50.0, 9.0),
            stock_corner: (0.0, 0.0),
            machine: String::new(),
            heights: Heights::new(10.0, 1.0),
            groups: vec![ToolGroup::new(tool, vec![op])],
            design: vec![],
            warnings: vec![],
            park: Park::default(),
            arcs: false,
            pouces: false,
            approach: 0.0,
            finesse: 0.0,
            z0_under: false,
            trial: Trial::default(),
            material: "Contreplaqué".into(),
        }
    }

    #[test]
    fn versions_qui_savent_lire() {
        assert!(!assez_recente("0.1.0") && assez_recente("0.2.0") && assez_recente("1.0.0") && assez_recente(""));
        assert!(concerne(Path::new("a/Piece.CAO")) && !concerne(Path::new("a.nc")) && !concerne(Path::new("pcb")));
    }

    #[test]
    fn dessin_recu() {
        let r = json!({"ok": true, "genre": "dessin", "brut": [90.0, 50.0, 3.0], "ignores": 1, "points": [[5.0, 6.0]],
            "calques": [{"nom": "plan 1", "traces": [{"points": [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]], "ferme": true}]}]});
        let Ok(lu) = serde_json::from_value::<Lu>(r) else { panic!("réponse refusée") };
        let c = lu.calques();
        assert_eq!((lu.brut, c.len(), c[0].0.as_str(), c[1].0.as_str()), (Some([90.0, 50.0, 3.0]), 2, "plan 1", "Points"));
        assert!(c[0].1[0].closed && c[0].1[0].points.len() == 3 && c[1].1[0].points.len() == 24);
        assert!(lu.gcode.is_none());
    }

    #[test]
    fn programme_confie() {
        let mut j = job();
        let p = programme(&j);
        assert_eq!((&p["z_sur"], &p["fin"]), (&json!(10.0), &json!([0.0, 60.0])));
        let o = &p["outils"][0]["operations"][0];
        assert_eq!((&o["tr_min"], &o["notes"]), (&json!(12000.0), &json!(["Découpe : Tour"])));
        assert_eq!(o["trajet"][2], json!([5.0, 5.0, -2.0, 300.0]));
        assert_eq!(o["trajet"].as_array().map(Vec::len), Some(5));
        // à vide : tout remonte, la broche n'est pas mise en route
        (j.trial, j.park) = (Trial::Dry(20.0), Park::Work { x: 0.0, y: 0.0 });
        let p = programme(&j);
        let o = &p["outils"][0]["operations"][0];
        assert_eq!((&p["z_sur"], &p["fin"], &o["tr_min"]), (&json!(30.0), &json!([0.0, 0.0]), &Value::Null));
        assert_eq!(o["trajet"][2], json!([5.0, 5.0, 18.0, 300.0]));
    }

    /// Aller et retour avec la vraie Interface, si son chemin est donné (elle n'est pas dans ce
    /// dépôt).
    #[test]
    fn aller_et_retour_avec_le_programme() {
        let Some(exe) = std::env::var_os("CHARLY_INTERFACE_EXE") else { return };
        let l = Lecteur(exe.into());
        let f = std::env::temp_dir().join(format!("makercraft-charly-{}.pcb", std::process::id()));
        l.ecrire(&f, &job(), true).unwrap_or_else(|e| panic!("{e}"));
        let lu = l.lire(&f).unwrap_or_else(|e| panic!("{e}"));
        let _ = std::fs::remove_file(&f);
        assert_eq!(lu.brut, Some([90.0, 50.0, 9.0]));
        assert_eq!(lu.calques()[0].1[0].points, [Vec2::new(5.0, 5.0), Vec2::new(15.25, 5.0)]);
        assert!(lu.gcode.is_some_and(|g| g.contains("M3 S12000")));
        assert!(l.lire(&f).is_err());
    }
}
