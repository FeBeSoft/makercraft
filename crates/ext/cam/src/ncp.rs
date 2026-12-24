//! Fichier NCP des logiciels Isel, Remote et ProNC (t163) : une instruction par ligne,
//! coordonnées absolues en micromètres entiers, vitesses en micromètres par seconde.
//!
//! `FASTABS` (rapide), `MOVEABS` (travail), `VEL`, `SPINDLE`, `WAIT` (ms), `HALT`, `PROGEND` ;
//! commentaires après un point-virgule. Les courbes partent en segments : le repère du centre des
//! `CWABS` / `CCWABS` reste à vérifier avec le logiciel Isel. Jamais essayé sur machine.

use makercraft_langue::{t, tf};
use crate::gcode::{ascii, num};
use crate::job::{Job, Park, ToolGroup, tool_label};
use crate::{Move, Step};

struct Ecrit {
    out: String,
    /// Dernière position écrite, en micromètres.
    pos: [Option<i64>; 3],
    vel: Option<i64>,
    dz: f64,
}

fn um(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

impl Ecrit {
    fn ligne(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push_str("\r\n");
    }

    fn note(&mut self, s: &str) {
        self.ligne(&format!("; {}", ascii(s)));
    }

    fn aller(&mut self, rapide: bool, p: [Option<f64>; 3], avance: Option<f64>) {
        let mut mots = String::new();
        for (i, axe) in ['X', 'Y', 'Z'].into_iter().enumerate() {
            let Some(v) = p[i] else { continue };
            let u = um(if i == 2 { v + self.dz } else { v });
            if self.pos[i] != Some(u) {
                mots.push_str(&format!(" {axe}{u}"));
                self.pos[i] = Some(u);
            }
        }
        if mots.is_empty() {
            return;
        }
        if let Some(f) = avance {
            // mm/min vers µm/s
            let v = (f.max(1.0) * 1000.0 / 60.0).round() as i64;
            if self.vel != Some(v) {
                self.ligne(&format!("VEL {v}"));
                self.vel = Some(v);
            }
        }
        self.ligne(&format!("{}{mots}", if rapide { "FASTABS" } else { "MOVEABS" }));
    }

    fn monter(&mut self, z: f64) {
        self.aller(true, [None, None, Some(z)], None);
    }
}

/// Programme NCP de ces groupes d'outils ; entre deux outils, broche coupée et `HALT`.
pub fn write(job: &Job, groupes: &[ToolGroup]) -> String {
    let surz = if job.z0_under { job.stock_size.2 } else { 0.0 };
    let mut w = Ecrit { out: String::new(), pos: [None; 3], vel: None, dz: surz + job.trial.lift() };
    let sur = job.heights.safe_z;
    w.ligne("IMF_PBL makercraft");
    w.note(&format!("MakerCraft - {}", job.title));
    let (x, y, z) = job.stock_size;
    w.note(&tf!("Brut {} x {} x {} mm, coin avant gauche en X{} Y{}", num(x), num(y), num(z), num(job.stock_corner.0), num(job.stock_corner.1)));
    w.note(if job.z0_under { t!("Z0 = dessus du martyr") } else { t!("Z0 = dessus du brut") });
    match job.trial {
        crate::job::Trial::None => {}
        crate::job::Trial::Dry(d) => w.note(&tf!("PASSAGE A VIDE : broche arretee, tout le programme releve de {} mm", num(d))),
        crate::job::Trial::Foam(d) => w.note(&tf!("ESSAI DANS UNE MOUSSE de {} mm posee sur le brut", num(d))),
    }
    w.note(t!("Micrometres et micrometres par seconde. Sortie jamais essayee sur machine : passage a vide d'abord."));
    for (i, g) in groupes.iter().enumerate() {
        w.monter(sur);
        w.note(&tf!("Outil : {}", tool_label(&g.tool)));
        if i > 0 {
            w.note(t!("Changer l'outil, refaire le zero Z, puis reprendre"));
            w.ligne("HALT");
            w.pos[2] = None;
            w.monter(sur);
        }
        let mut regime = None;
        for op in &g.ops {
            if let Some(s) = &op.stop {
                w.monter(sur);
                w.ligne("SPINDLE OFF");
                w.note(&tf!("Controle : {s}"));
                w.ligne("HALT");
                w.pos[2] = None;
                w.monter(sur);
                regime = None;
            }
            w.note(&format!("{} : {}", op.kind, op.name));
            for a in &op.warnings {
                w.note(&tf!("ATTENTION : {a}"));
            }
            if op.rpm > 0.0 && regime != Some(op.rpm) && !job.trial.spindle_off() {
                w.ligne(&format!("SPINDLE CW RPM{}", op.rpm.round() as i64));
                if regime.is_none() {
                    w.ligne("WAIT 2000");
                }
                regime = Some(op.rpm);
            }
            for s in &op.steps {
                match s {
                    Step::Comment(c) => w.note(c),
                    Step::Move(Move::Rapid(p)) => w.aller(true, [Some(p.x), Some(p.y), Some(p.z)], None),
                    Step::Move(Move::Feed(p, f)) => w.aller(false, [Some(p.x), Some(p.y), Some(p.z)], Some(*f)),
                }
            }
        }
        w.monter(sur);
        w.ligne("SPINDLE OFF");
    }
    // les coordonnées machine n'ont pas d'équivalent sûr ici : dégagement derrière le brut
    let (fx, fy) = match job.park {
        Park::Work { x, y } => (x, y),
        Park::Stock { margin } => (job.stock_corner.0, job.stock_corner.1 + job.stock_size.1 + margin),
        Park::Machine { .. } => (job.stock_corner.0, job.stock_corner.1 + job.stock_size.1 + 10.0),
    };
    w.aller(true, [Some(fx), Some(fy), None], None);
    w.ligne("PROGEND");
    w.out
}
