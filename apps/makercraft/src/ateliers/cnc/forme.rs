//! Fenêtre « Outil de forme » (t265) : un contour du dessin devient le demi-profil d'une fraise,
//! rangée dans la banque et retenue pour la pièce.

use eframe::egui::{ComboBox, Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_c2d::{Contour, Profil};
use makercraft_cam::gcode::num;
use makercraft_dao::text::Stroke;
use makercraft_geom::Vec2 as P2;
use makercraft_mkc::PathTool;
use makercraft_tooldb::Tool;

use super::fenetres::Ouverte;
use super::texte::apercu;
use super::{Cnc, Request, Step, toolpaths};
use crate::aide;

/// Où passe l'axe de la fraise dans le contour choisi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axe {
    Gauche,
    Droite,
    Milieu,
}

pub(super) struct OutilForme {
    contours: Vec<(String, Vec<Contour>)>,
    choisi: usize,
    axe: Axe,
    nom: String,
    dents: u32,
    queue: f64,
    lu: Result<(Vec<[f64; 2]>, f64), String>,
}

impl OutilForme {
    fn new(contours: Vec<(String, Vec<Contour>)>, choisi: usize) -> Self {
        let mut o = Self { contours, choisi, axe: Axe::Gauche, nom: t!("Fraise de forme").into(), dents: 2, queue: 6.0, lu: Err(String::new()) };
        // un contour fermé est plutôt la silhouette entière
        if o.contours.get(choisi).is_some_and(|c| c.1.iter().any(|c| c.closed)) {
            o.axe = Axe::Milieu;
        }
        o.lire();
        o
    }

    fn lire(&mut self) {
        let Some((_, v)) = self.contours.get(self.choisi) else {
            self.lu = Err(t!("Dessiner d'abord le demi-profil de la fraise").into());
            return;
        };
        let xs = || v.iter().flat_map(|c| &c.points).map(|p| p.x);
        let (a, b) = (xs().fold(f64::INFINITY, f64::min), xs().fold(f64::NEG_INFINITY, f64::max));
        self.lu = Profil::du_dessin(
            v,
            match self.axe {
                Axe::Gauche => a,
                Axe::Droite => b,
                Axe::Milieu => (a + b) / 2.0,
            },
        );
    }

    /// Silhouette entière, l'axe au milieu.
    fn silhouette(p: &[[f64; 2]]) -> Stroke {
        let mut points: Vec<P2> = p.iter().rev().map(|q| P2::new(-q[0], q[1])).collect();
        points.extend(p.iter().map(|q| P2::new(q[0], q[1])));
        Stroke { points, closed: true }
    }
}

/// Rayon du bout, rayon et hauteur du profil.
fn cotes(p: &[[f64; 2]]) -> (f64, f64, f64) {
    let bout = p.iter().take_while(|q| q[1] < 1e-3).map(|q| q[0]).fold(0.0, f64::max);
    p.last().map_or((bout, 0.0, 0.0), |q| (bout, q[0], q[1]))
}

impl Assistant for OutilForme {
    fn titre(&self) -> String {
        t!("Outil de forme").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("profil", t!("Profil"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Dessiner la partie coupante à l'échelle, debout, la pointe en bas : une moitié à partir de l'axe, ou la silhouette entière.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let avant = (self.choisi, self.axe);
        champs::ligne(ui, st, t!("Contour du profil"), |ui| {
            let nom = |i: usize| self.contours.get(i).map_or(t!("aucun"), |c| c.0.as_str());
            ComboBox::from_id_salt("forme-contour").width(240.0).selected_text(nom(self.choisi)).show_ui(ui, |ui| {
                for i in 0..self.contours.len() {
                    ui.selectable_value(&mut self.choisi, i, nom(i));
                }
            });
        });
        champs::ligne(ui, st, t!("Axe de la fraise"), |ui| {
            ui.selectable_value(&mut self.axe, Axe::Gauche, t!("Bord gauche"));
            ui.selectable_value(&mut self.axe, Axe::Droite, t!("Bord droit"));
            ui.selectable_value(&mut self.axe, Axe::Milieu, t!("Milieu"));
        });
        if avant != (self.choisi, self.axe) {
            self.lire();
        }
        champs::ligne(ui, st, t!("Nom"), |ui| champs::texte(ui, &mut self.nom, t!("nom de la fraise"), 240.0));
        champs::ligne(ui, st, t!("Dents"), |ui| champs::entier(ui, &mut self.dents, 1, 8, ""));
        champs::ligne(ui, st, t!("Queue"), |ui| champs::nombre(ui, &mut self.queue, 1.0, 20.0, "mm"));
        ui.add_space(6.0);
        match &self.lu {
            Ok((p, perdu)) => {
                let (bout, r, h) = cotes(p);
                apercu(ui, st, 190.0, &[Self::silhouette(p)], None);
                champs::note(ui, st, &tf!("Ø {} mm au plus large, Ø {} mm au bout, {} mm de haut.", num(2.0 * r), num(2.0 * bout), num(h)));
                if *perdu > 0.05 {
                    champs::alerte(
                        ui,
                        st,
                        &tf!(
                            "Une partie passe sous une plus large, comme dans une queue d'aronde ({} mm). Le calcul et la simulation la voient pleine.",
                            num(*perdu)
                        ),
                    );
                }
            }
            Err(e) => champs::alerte(ui, st, e),
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        if self.nom.trim().is_empty() {
            return Some(t!("Donner un nom à la fraise").into());
        }
        self.lu.as_ref().err().cloned()
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: t!("Un contour usiné avec cette fraise est à la cote au bout de l'outil ; la moulure mord au-dessus. Les vitesses sont à saisir : aucune table ne les donne pour une forme particulière.")
                .to_owned(),
            page: Some(aide::url("cnc.forme")),
        }
    }

    fn libelle_fin(&self) -> String {
        t!("Ajouter aux outils").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.bloque("profil").map_or(Ok(()), Err)
    }

    fn taille(&self) -> Vec2 {
        vec2(680.0, 620.0)
    }
}

impl Cnc {
    pub(super) fn ouvrir_forme(&mut self) {
        let contours: Vec<(String, Vec<Contour>)> =
            toolpaths::Drawing::read(&self.sketch).calques().iter().filter(|c| !c.1.is_empty()).cloned().collect();
        let voulu = self.sketch.session.selection().iter().find_map(|h| self.sketch.layer_of(*h));
        let i = voulu.and_then(|v| contours.iter().position(|c| c.0 == v)).unwrap_or(0);
        self.ouvrir(Ouverte::Forme(Box::new(OutilForme::new(contours, i))), "cnc-forme");
    }

    /// Range la fraise dans la banque et la retient pour la pièce.
    pub(super) fn poser_forme(&mut self, f: &OutilForme, req: &mut Vec<Request>) {
        let Ok((profil, _)) = &f.lu else { return };
        let (bout, r, h) = cotes(profil);
        let arrondi = |v: f64| (v * 1000.0).round() / 1000.0;
        let mut t = Tool {
            id: String::new(),
            name: f.nom.trim().to_owned(),
            kind: "form".into(),
            diameter_mm: arrondi(2.0 * r),
            flutes: f.dents,
            angle_deg: None,
            tip_diameter_mm: Some(arrondi(2.0 * bout)),
            flute_length_mm: Some(arrondi(h)),
            shank_mm: Some(f.queue),
            rpm_max: None,
        };
        let fait = self.tooldb().and_then(|db| {
            let e = |e: makercraft_tooldb::Error| e.to_string();
            let pris = db.tools().map_err(e)?;
            let n = (1..).find(|n| !pris.iter().any(|x| x.id == format!("perso-form-{n}"))).unwrap_or(1);
            t.id = format!("perso-form-{n}");
            db.save_user_tool(&t).map_err(e)?;
            db.save_tool_profile(&t.id, profil).map_err(e)
        });
        if let Err(e) = fait {
            req.push(Request::Status(tf!("Banque d'outils : {e}")));
            return;
        }
        self.retenir(t!("Outil de forme"));
        self.project.tools.push(PathTool {
            id: t.id.clone(),
            name: t.name.clone(),
            kind: t.kind.clone(),
            diameter: t.diameter_mm,
            flutes: t.flutes,
            shank: t.shank_mm,
            profile: profil.clone(),
            ..PathTool::default()
        });
        self.step = Step::Outils;
        req.push(Request::Status(tf!("« {} » ajoutée à la banque et aux outils de la pièce", t.name)));
    }
}

#[cfg(test)]
mod tests {
    use makercraft_mkc::{PathKind, Toolpath};

    use super::*;

    #[test]
    fn a_drawn_profile_moulds_the_edge_of_a_part() {
        let mut c = Cnc::default();
        c.project.stock.size = [80.0, 80.0, 10.0];
        let carre = |a: f64, b: f64| Stroke { points: vec![P2::new(a, a), P2::new(b, a), P2::new(b, b), P2::new(a, b)], closed: true };
        // bout de 2 mm de rayon, puis pente à 45° jusqu'à 5 mm
        let profil = Stroke { points: vec![P2::new(100.0, 0.0), P2::new(102.0, 0.0), P2::new(105.0, 3.0)], closed: false };
        for (nom, s) in [("piece", carre(20.0, 60.0)), ("fraise", profil)] {
            assert!(c.sketch.add_strokes("essai", nom, &[s]).is_ok());
        }
        c.ouvrir_forme();
        let Some((Ouverte::Forme(mut f), _)) = c.fenetre.take() else { panic!("fenêtre") };
        f.choisi = f.contours.iter().position(|c| c.0 == "fraise").unwrap_or(9);
        f.axe = Axe::Gauche;
        f.lire();
        let Ok((p, _)) = &f.lu else { panic!("{:?}", f.lu) };
        assert_eq!(cotes(p), (2.0, 5.0, 3.0));
        let tool = PathTool { kind: "form".into(), diameter: 10.0, profile: p.clone(), ..PathTool::default() };
        c.project.toolpaths = vec![Toolpath {
            name: "moulure".into(),
            enabled: true,
            kind: PathKind::ContourExterieur,
            layers: vec!["piece".into()],
            tool,
            depth: 3.0,
            stepdown: 3.0,
            ..Toolpath::default()
        }];
        let job = c.job().clone();
        let mut s = makercraft_cam::sim::Simulation::new(&job);
        s.avancer(usize::MAX, usize::MAX);
        let coin = c.stock_rect();
        // au milieu du côté gauche : au fond à la cote, la pente mord de 3 mm en haut
        for (x, z) in [(19.0, -3.0), (21.5, -1.5), (24.0, 0.0)] {
            let h = s.matiere.hauteur(P2::new(x, 40.0));
            assert!(h.is_some_and(|h| (h - z).abs() < 0.35), "x {x} : {h:?} au lieu de {z} ({coin:?})");
        }
        let g = makercraft_cam::gcode::write_all(&job);
        assert!(g.contains("outil de forme"), "{g}");
    }
}
