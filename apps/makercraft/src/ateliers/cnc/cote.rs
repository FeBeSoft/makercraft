//! Correction de cote (t271) : la pièce mesurée dit le diamètre réel de la fraise (usure, flexion),
//! gardé dans la fiche de l'outil et pris par les parcours suivants. Pour ne pas rater la première
//! pièce, l'ébauche peut être usinée seule, mesurée, puis finie avec la fraise corrigée.

use eframe::egui::Ui;
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_cam::gcode::num;
use makercraft_mkc::{PathKind, Toolpath};

use super::fenetres::Ouverte;
use super::{Cnc, Request};
use crate::aide;

/// Surépaisseur laissée par l'ébauche de la première pièce (mm).
const SUREPAISSEUR: f64 = 0.3;

pub(super) struct Cote {
    parcours: usize,
    nom: String,
    outil: String,
    /// Diamètre nominal et diamètre pris pour calculer la pièce mesurée.
    nominal: f64,
    pris: f64,
    /// Matière encore laissée sur chaque flanc au moment de la mesure.
    reste: f64,
    /// Cote d'un contour extérieur (la pièce), sinon d'une ouverture.
    dehors: bool,
    voulue: f64,
    mesuree: f64,
    /// Préparer la première pièce au lieu de corriger.
    preparer: bool,
    deja_prepare: bool,
}

impl Cote {
    pub(super) fn new(i: usize, t: &Toolpath, finition_en_attente: bool) -> Self {
        let reste = if t.finish.side { 0.0 } else { t.finish.side_stock.max(0.0) };
        Self {
            parcours: i,
            nom: t.name.clone(),
            outil: t.tool.name.clone(),
            nominal: t.tool.diameter,
            pris: t.tool.cut_radius() * 2.0,
            reste,
            dehors: t.kind == PathKind::ContourExterieur,
            voulue: 50.0,
            mesuree: 50.0 + if t.kind == PathKind::ContourExterieur { 2.0 * reste } else { -2.0 * reste },
            preparer: false,
            deja_prepare: finition_en_attente,
        }
    }

    /// Cote que la pièce devrait avoir à ce stade.
    fn attendue(&self) -> f64 {
        if self.dehors { self.voulue + 2.0 * self.reste } else { self.voulue - 2.0 * self.reste }
    }

    /// Diamètre réel : une pièce trop grande ou une ouverture trop petite, la fraise coupe plus
    /// étroit que prévu.
    fn reel(&self) -> f64 {
        let e = self.mesuree - self.attendue();
        self.pris + if self.dehors { -e } else { e }
    }

    fn souci(&self) -> Option<String> {
        let d = self.reel();
        (d < self.nominal * 0.85 || d > self.nominal * 1.1)
            .then(|| tf!("Diamètre déduit : {} mm pour une fraise de {} mm. L'écart est trop grand pour de l'usure : vérifier la mesure, la fraise montée et les pas par mm.", num(d), num(self.nominal)))
    }
}

impl Assistant for Cote {
    fn titre(&self) -> String {
        t!("Corriger la cote").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("choix", t!("Quand mesurer"), true), Etape::new("mesure", t!("Mesure"), !self.preparer)]
    }

    fn consigne(&self, etape: &str) -> String {
        if etape == "choix" {
            tf!("Parcours « {} », fraise {}.", self.nom, self.outil)
        } else {
            t!("Mesurer au pied à coulisse, à mi-hauteur, une cote que ce parcours a coupée des deux côtés.").to_owned()
        }
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        if etape == "choix" {
            ui.radio_value(&mut self.preparer, false, t!("La pièce est usinée, je saisis ce que je mesure"));
            ui.add_enabled_ui(!self.deja_prepare, |ui| {
                ui.radio_value(&mut self.preparer, true, t!("Préparer une première pièce : ébauche, mesure, puis finition corrigée"))
            });
            if self.preparer {
                champs::note(
                    ui,
                    st,
                    &tf!(
                        "Le parcours laissera {} mm sur les flancs, et une finition est ajoutée après lui, décochée. Usiner l'ébauche, mesurer sans débrider ni perdre le zéro, puis revenir ici : la finition sera cochée avec la fraise corrigée.",
                        num(SUREPAISSEUR)
                    ),
                );
            } else if self.reste > 0.0 {
                champs::note(ui, st, &tf!("Ce parcours laisse {} mm sur chaque flanc : MakerCraft en tient compte.", num(self.reste)));
            }
            return;
        }
        champs::groupe(ui, st, if self.dehors { t!("Largeur de la pièce") } else { t!("Largeur de l'ouverture") }, |ui| {
            champs::ligne(ui, st, t!("Cote du dessin"), |ui| champs::nombre(ui, &mut self.voulue, 0.1, 5000.0, "mm"));
            champs::ligne(ui, st, t!("Cote mesurée"), |ui| champs::nombre(ui, &mut self.mesuree, 0.1, 5000.0, "mm"));
        });
        match self.souci() {
            Some(s) => champs::alerte(ui, st, &s),
            None => champs::note(
                ui,
                st,
                &tf!("Diamètre réel de la fraise : {} mm (nominal {} mm).", num((self.reel() * 1000.0).round() / 1000.0), num(self.nominal)),
            ),
        }
        champs::note(ui, st, t!("Si l'écart grandit avec la longueur mesurée, ce n'est pas la fraise : refaire les pas par mm dans Machines."));
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        (etape == "mesure" && self.souci().is_some()).then(|| t!("L'écart est trop grand").to_owned())
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: t!("La correction reste dans la fiche de l'outil jusqu'au prochain exemplaire neuf.").to_owned(),
            page: Some(aide::url("cnc.parcours")),
        }
    }

    fn libelle_fin(&self) -> String {
        if self.preparer { t!("Préparer") } else { t!("Corriger") }.to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }
}

/// La finition préparée qui suit le parcours `i`, encore décochée.
fn finition_en_attente(v: &[Toolpath], i: usize) -> bool {
    v.get(i + 1).is_some_and(|f| !f.enabled && !f.finish.roughing && f.finish.side && f.layers == v[i].layers && f.kind == v[i].kind)
}

impl Cnc {
    pub(super) fn ouvrir_cote(&mut self) {
        let Some((i, t)) = self.selected_path.and_then(|i| self.project.toolpaths.get(i).map(|t| (i, t))) else { return };
        if !t.can_finish() {
            return;
        }
        let a = Cote::new(i, t, finition_en_attente(&self.project.toolpaths, i));
        self.ouvrir(Ouverte::Cote(Box::new(a)), "cnc-cote");
    }

    pub(super) fn poser_cote(&mut self, a: &Cote, req: &mut Vec<Request>) {
        let i = a.parcours;
        let Some(t) = self.project.toolpaths.get(i).cloned() else { return };
        self.retenir(&tf!("cote de « {} »", t.name));
        if a.preparer {
            let mut f = t.clone();
            f.name = tf!("{} (finition)", t.name);
            f.enabled = false;
            (f.finish.roughing, f.finish.side, f.finish.side_stock) = (false, true, SUREPAISSEUR);
            // les ponts se coupent avec la finition, pas avant la mesure
            let e = &mut self.project.toolpaths[i];
            (e.finish.roughing, e.finish.side, e.finish.side_stock) = (true, false, SUREPAISSEUR);
            self.project.toolpaths.insert(i + 1, f);
            req.push(Request::Status(t!("Première pièce préparée : usiner l'ébauche, mesurer, puis « Corriger la cote »").to_owned()));
            return;
        }
        let reel = (a.reel() * 1000.0).round() / 1000.0;
        for x in self.project.tools.iter_mut().chain(self.project.toolpaths.iter_mut().map(|x| &mut x.tool)).filter(|x| x.same(&t.tool)) {
            x.measured = Some(reel);
        }
        let mut msg = tf!("Fraise corrigée à {} mm", num(reel));
        if finition_en_attente(&self.project.toolpaths, i) {
            self.project.toolpaths[i].enabled = false;
            self.project.toolpaths[i + 1].enabled = true;
            msg.push_str(t!(", finition cochée et ébauche décochée : écrire le programme sans toucher au zéro"));
        }
        if let Some(n) = t.tool.number {
            let date = crate::ateliers::machines::equip::today();
            let r = self.tooldb().and_then(|db| db.set_real_diameter(n, Some(reel), &date).map_err(|e| e.to_string()));
            match r {
                Ok(()) => msg.push_str(&tf!(", noté dans la fiche T{n}")),
                Err(e) => msg.push_str(&tf!(" ; fiche T{n} pas modifiée ({e})")),
            }
        }
        req.push(Request::Status(msg));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_mkc::PathTool;

    fn parcours(kind: PathKind) -> Toolpath {
        Toolpath { kind, tool: PathTool { kind: "flat".into(), diameter: 3.0, ..PathTool::default() }, ..Toolpath::default() }
    }

    #[test]
    fn the_measured_part_gives_the_real_diameter() {
        // pièce trop grande de 0,06 : la fraise coupe à 2,94
        let mut c = Cote::new(0, &parcours(PathKind::ContourExterieur), false);
        c.mesuree = 50.06;
        assert!((c.reel() - 2.94).abs() < 1e-9 && c.souci().is_none());
        // ouverture trop petite d'autant : même fraise
        let mut c = Cote::new(0, &parcours(PathKind::Poche), false);
        c.mesuree = 49.94;
        assert!((c.reel() - 2.94).abs() < 1e-9);
        // mesure après l'ébauche : la surépaisseur ne compte pas comme une erreur
        let mut t = parcours(PathKind::ContourExterieur);
        t.finish.side_stock = 0.3;
        let mut c = Cote::new(0, &t, true);
        assert!((c.mesuree - 50.6).abs() < 1e-9 && (c.reel() - 3.0).abs() < 1e-9);
        c.mesuree = 52.0;
        assert!(c.souci().is_some());
    }
}
