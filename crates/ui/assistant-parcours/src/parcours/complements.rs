//! Ce qui complète un perçage : pointage avant (t306), ébavurage après (t307), un parcours par
//! étage d'un trou étagé (t308), débourrage d'office des trous profonds (t309) et profils de
//! perçage enregistrés (t331).

use makercraft_langue::unites;
use eframe::egui::{RichText, Ui};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Style, champs};
use makercraft_mkc::{Counterbore, DrillSettings, HoleKind, PathKind, Toolpath};
use serde::{Deserialize, Serialize};

use super::percage::TypeTrou;
use super::{Cone, Parcours};
use crate::outils::{cote, proposer_pointage};

/// Réglages de perçage gardés sous un nom, à reprendre sur un autre contour.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfilPercage {
    pub nom: String,
    pub trou: HoleKind,
    pub une_fraise: bool,
    /// Diamètre des cercles pour lesquels il a été fait (mm).
    pub diametre: Option<f64>,
    /// Dépassement sous le brut (mm) quand le trou le traverse ; la profondeur suit alors la plaque.
    pub traverse: Option<f64>,
    /// Le perçage, sans nom ni contour.
    pub tp: Toolpath,
    /// Second outil d'un trou évasé : diamètre en surface, profondeur du lamage, parcours.
    pub second: Option<(f64, f64, Toolpath)>,
    pub pointer: bool,
    pub ebavurer: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Complements {
    pub(super) pointer: bool,
    /// Largeur du petit chanfrein d'entrée (mm).
    ebavurer: Option<f64>,
    /// Diamètre et profondeur pour lesquels les plongées ont été réglées d'office.
    profond: Option<(f64, f64)>,
    /// Profil repris, tel qu'il était.
    profil: Option<ProfilPercage>,
    /// L'outil du profil manque dans la banque.
    outil_absent: Option<String>,
    garder: bool,
    nom: String,
    retires: Vec<String>,
}

/// Rapport profondeur sur diamètre au-delà duquel un foret doit remonter les copeaux. Les forets
/// hélicoïdaux passent en général 5 diamètres d'une traite et demandent un débourrage de 5 à 7,
/// une forme spéciale au-delà (cnccookbook.com/deep-hole-drilling). On commence dès 3 : pas
/// d'arrosage et peu de rigidité sur les machines visées.
const DEBOURRER: f64 = 3.0;
const PROFOND: f64 = 5.0;
const TROP: f64 = 7.0;

impl Parcours {
    fn elancement(&self) -> f64 {
        let d = self.tp.tool.diameter;
        if self.tp.tool.kind == "drill" && d > 0.0 { (self.tp.depth - self.tp.start_depth) / d } else { 0.0 }
    }

    /// Trou profond : débourrage et plongées courtes, une seule fois par outil et profondeur ; ce
    /// que l'utilisateur règle ensuite est gardé.
    pub(super) fn regler_profond(&mut self) {
        let (r, cle) = (self.elancement(), (self.tp.tool.diameter, self.tp.depth));
        if self.rang.is_some() || r < DEBOURRER || self.plus.profond == Some(cle) {
            return;
        }
        self.plus.profond = Some(cle);
        let d = cle.0;
        self.tp.drill.chip_break = false;
        self.tp.stepdown = self.tp.stepdown.min(d);
        if r >= PROFOND {
            self.tp.drill.min_peck = (d * 5.0).round() / 10.0;
            self.tp.drill.decrease = ((d * 10.0).round() / 100.0).max(0.05);
        }
    }

    pub(super) fn dire_profond(&self, ui: &mut Ui, st: &Style) {
        let r = self.elancement();
        if r >= DEBOURRER {
            let mut t = tf!(
                "Trou profond, {} fois le diamètre : le foret sort à chaque plongée pour vider ses goujures",
                cote((r * 10.0).round() / 10.0)
            );
            t.push_str(if r >= PROFOND { t!(", et les plongées raccourcissent vers le fond.") } else { "." });
            champs::note(ui, st, &t);
        }
        if r > TROP {
            champs::alerte(
                ui,
                st,
                t!("Plus de 7 fois le diamètre : un foret ordinaire dévie et casse facilement. Perce des deux côtés, ou finis à la perceuse."),
            );
        }
        let fond = self.tp.depth + self.tp.tip();
        let longueur = self.ctx.outils.iter().find(|o| o.outil.same(&self.tp.tool)).and_then(|o| o.longueur);
        if let Some(l) = longueur.filter(|l| fond > *l + 1e-6) {
            champs::alerte(
                ui,
                st,
                &tf!(
                    "La partie coupante fait {} mm : à {} mm de fond, les copeaux ne sortent plus et la queue frotte dans le trou.",
                    cote(l),
                    cote(fond)
                ),
            );
        }
    }

    /// Le foret peut-il être précédé d'un pointage ?
    fn pointable(&self) -> bool {
        self.tp.tool.kind == "drill"
            && !matches!(self.trou, TypeTrou::Pointage | TypeTrou::Serrure)
            && !(self.deux_outils() && self.trou != TypeTrou::Lame)
    }

    fn ebavurable(&self) -> bool {
        matches!(self.trou, TypeTrou::Simple | TypeTrou::Alesage | TypeTrou::Taraude) && !self.tp.threaded()
    }

    /// Pointage et ébavurage, proposés à la création.
    pub(super) fn groupe_complements(&mut self, ui: &mut Ui, st: &Style) {
        if self.rang.is_some() || !(self.pointable() || self.ebavurable()) {
            return;
        }
        let (pointable, ebavurable) = (self.pointable(), self.ebavurable());
        champs::groupe(ui, st, t!("Avant et après"), |ui| {
            if pointable {
                champs::ligne(ui, st, t!("Pointer les trous avant"), |ui| champs::coche(ui, st, &mut self.plus.pointer, t!("Oui"), t!("Non")));
                if self.plus.pointer {
                    match self.pointage() {
                        Some(p) => champs::note(
                            ui,
                            st,
                            &tf!(
                                "{} marque chaque centre sur {} mm : le foret ne dévie pas en entrant.",
                                makercraft_langue::banque(&p.tool.name),
                                cote(p.depth - p.start_depth)
                            ),
                        ),
                        None => champs::alerte(ui, st, t!("Aucune pointe à graver ni fraise en V : le pointage ne sera pas créé.")),
                    }
                }
            }
            if ebavurable {
                let mut oui = self.plus.ebavurer.is_some();
                if champs::ligne(ui, st, t!("Ébavurer l'entrée après"), |ui| champs::coche(ui, st, &mut oui, t!("Oui"), t!("Non"))).changed() {
                    self.plus.ebavurer = oui.then_some(0.3);
                }
                if let Some(l) = &mut self.plus.ebavurer {
                    champs::ligne(ui, st, t!("Largeur du chanfrein"), |ui| champs::nombre(ui, l, 0.1, 2.0, "mm"));
                }
                if self.plus.ebavurer.is_some() {
                    match self.ebavurage() {
                        Some(p) => champs::note(
                            ui,
                            st,
                            &tf!("{} casse l'arête du dessus. Pour l'arête du dessous, il faut retourner la pièce.", makercraft_langue::banque(&p.tool.name)),
                        ),
                        None => champs::alerte(ui, st, t!("Aucune fraise conique assez large : l'ébavurage ne sera pas créé.")),
                    }
                }
            }
            if self.plus.pointer || self.plus.ebavurer.is_some() {
                champs::note(ui, st, t!("Chacun devient un parcours à part, réglable ensuite comme les autres."));
            }
        });
    }

    /// Perçage d'appoint sur les mêmes cercles avec l'outil `i`.
    fn appoint(&self, i: usize, suffixe: &str, profondeur: f64, hole: HoleKind) -> Option<Toolpath> {
        let mut c = Cone::nouveau(0.0, false, 0.0);
        self.monter_cone(&mut c, i);
        c.outil.then(|| Toolpath {
            name: format!("{} - {suffixe}", self.tp.name.trim()),
            tool: c.tp.tool,
            stepdown: c.tp.stepdown,
            feed: c.tp.feed,
            plunge: c.tp.plunge,
            rpm: c.tp.rpm,
            depth: self.tp.start_depth + profondeur,
            link: None,
            drill: DrillSettings { hole, only: self.tp.drill.only, ..DrillSettings::default() },
            ..self.tp.clone()
        })
    }

    fn pointage(&self) -> Option<Toolpath> {
        let i = proposer_pointage(&self.ctx, &self.tp.layers)?.0;
        self.appoint(i, "pointage", super::percage::POINTAGE, HoleKind::Pointage)
    }

    fn ebavurage(&self) -> Option<Toolpath> {
        let (l, d) = (self.plus.ebavurer?, self.diametre_usine().unwrap_or(self.tp.tool.diameter));
        let i = *self.fraises_coniques(d + 2.0 * l).first()?;
        let t = (self.ctx.outils.get(i)?.outil.angle / 2.0).to_radians().tan();
        self.appoint(i, t!("ébavurage"), (d / 2.0 + l) / t, HoleKind::Pointage)
    }

    /// Outil par étage, du plus large au plus étroit ; `None` : pas d'outil à ce diamètre.
    pub(super) fn etages(&self) -> Vec<(Counterbore, Option<Toolpath>)> {
        if self.trou != TypeTrou::Etage || self.tp.interpolated() {
            return Vec::new();
        }
        let mut v = self.tp.drill.steps.clone();
        v.sort_by(|a, b| b.diameter.total_cmp(&a.diameter));
        v.iter()
            .enumerate()
            .map(|(n, e)| {
                let i = self.fraises_a_lamer(e.diameter).first().copied();
                (*e, i.and_then(|i| self.appoint(i, &tf!("étage {}", n + 1), e.depth, HoleKind::Simple)))
            })
            .collect()
    }

    /// Parcours à ajouter avant et après le perçage (création seulement).
    pub fn complements(&self) -> (Vec<Toolpath>, Vec<Toolpath>) {
        if self.tp.kind != PathKind::Percage || self.rang.is_some() {
            return (Vec::new(), Vec::new());
        }
        let mut avant: Vec<Toolpath> = self.etages().into_iter().filter_map(|e| e.1).collect();
        if self.plus.pointer && self.pointable() {
            // après les étages : le foret part du fond du dernier
            let fond = self.etages().iter().map(|e| e.0.depth).fold(0.0, f64::max);
            avant.extend(self.pointage().map(|p| Toolpath { start_depth: p.start_depth + fond, depth: p.depth + fond, ..p }));
        }
        let apres = if self.ebavurable() { self.ebavurage().into_iter().collect() } else { Vec::new() };
        (avant, apres)
    }

    /// Le perçage tel qu'il entre dans le projet : avec un outil par étage, il ne fait plus que le
    /// trou du fond.
    pub fn percage_final(&self) -> Toolpath {
        let mut tp = self.tp.clone();
        if self.rang.is_none() && !self.etages().is_empty() {
            tp.drill.hole = HoleKind::Simple;
            tp.drill.steps.clear();
        }
        tp
    }

    /// Tableau des étages.
    pub(super) fn page_etages(&mut self, ui: &mut Ui, st: &Style) {
        let trou = self.diametre_de_base().unwrap_or(self.tp.tool.diameter);
        let fond = self.tp.depth - self.tp.start_depth;
        let mut retirer = None;
        champs::groupe(ui, st, t!("Étages au-dessus du trou"), |ui| {
            for (i, e) in self.tp.drill.steps.iter_mut().enumerate() {
                champs::ligne(ui, st, &tf!("Étage {}", i + 1), |ui| {
                    ui.label(RichText::new("Ø").color(st.faible));
                    champs::nombre(ui, &mut e.diameter, trou, 200.0, "mm");
                    ui.label(RichText::new(t!("jusqu'à")).color(st.faible));
                    champs::nombre(ui, &mut e.depth, 0.05, 200.0, "mm");
                    if champs::bouton(ui, st, t!("Retirer"), false, true).clicked() {
                        retirer = Some(i);
                    }
                });
                if e.depth > fond - 1e-6 {
                    champs::alerte(ui, st, t!("Cet étage descend aussi bas que le trou : il le remplace entièrement."));
                }
            }
            if champs::bouton(ui, st, t!("Ajouter un étage"), false, self.tp.drill.steps.len() < 8).clicked() {
                let (d, p) = self.tp.drill.steps.last().map_or((trou, fond), |e| (e.diameter, e.depth));
                self.tp.drill.steps.push(Counterbore { diameter: ((d + 2.0) * 10.0).round() / 10.0, depth: (p * 5.0).round() / 10.0 });
            }
            champs::note(ui, st, &tf!("Du trou de Ø {} mm vers le haut. Les profondeurs se comptent depuis le départ du perçage.", cote(trou)));
        });
        if let Some(i) = retirer {
            self.tp.drill.steps.remove(i);
        }
        for (e, tp) in self.etages() {
            match tp {
                Some(tp) => champs::note(ui, st, &tf!("Ø {} mm : {}, dans un parcours à part.", cote(e.diameter), makercraft_langue::banque(&tp.tool.name))),
                None => champs::alerte(
                    ui,
                    st,
                    &tf!(
                        "Ø {} mm : aucune fraise à lamer ni fraise droite de ce diamètre. Prends une seule fraise droite (étape Outil).",
                        cote(e.diameter)
                    ),
                ),
            }
        }
    }

    /// Profils pour ce type de trou et ce diamètre.
    pub(super) fn profils_compatibles(&self) -> Vec<&ProfilPercage> {
        if self.rang.is_some() {
            return Vec::new();
        }
        let d = self.diametre_de_base();
        let proche = |p: &ProfilPercage| d.zip(p.diametre).is_none_or(|(a, b)| (a - b).abs() < 0.16);
        self.ctx.profils.iter().filter(|p| p.trou == self.trou.genre() && proche(p) && !self.plus.retires.contains(&p.nom)).collect()
    }

    pub(super) fn page_profils(&mut self, ui: &mut Ui, st: &Style) {
        let profils: Vec<ProfilPercage> = self.profils_compatibles().into_iter().cloned().collect();
        let choisi = self.plus.profil.as_ref().map(|p| p.nom.clone());
        if ui.radio(choisi.is_none(), t!("Sans profil, je règle tout")).clicked() {
            self.plus.profil = None;
        }
        for p in &profils {
            ui.horizontal(|ui| {
                if ui.radio(choisi.as_ref() == Some(&p.nom), RichText::new(&p.nom).size(14.0).color(st.texte)).clicked() {
                    self.reprendre(p);
                }
                let prof = p.traverse.map_or_else(|| unites::texte(format!("{} mm", cote(p.tp.depth))), |_| t!("traversant").to_owned());
                ui.label(RichText::new(format!("{}, {prof}", makercraft_langue::banque(&p.tp.tool.name))).size(12.5).color(st.faible));
                if ui.link(RichText::new("oublier").size(12.5)).on_hover_text(t!("Le profil disparaît à la validation du perçage")).clicked() {
                    self.plus.retires.push(p.nom.clone());
                }
            });
        }
        if let Some(o) = &self.plus.outil_absent {
            champs::alerte(
                ui,
                st,
                &tf!("L'outil du profil, {o}, n'est plus dans la banque : l'outil proposé le remplace, ses valeurs sont à vérifier."),
            );
        }
        champs::note(
            ui,
            st,
            t!("Un profil remplit les étapes suivantes. Tu peux tout changer ; il reste tel quel tant que tu ne l'enregistres pas à la fin."),
        );
    }

    fn reprendre(&mut self, p: &ProfilPercage) {
        let present = self.ctx.outils.iter().any(|o| o.outil.same(&p.tp.tool));
        let avant = self.tp.clone();
        self.une_fraise = p.une_fraise;
        self.tp = Toolpath { name: avant.name, layers: avant.layers, ..p.tp.clone() };
        self.tp.drill.only = avant.drill.only;
        if self.diametre_libre() {
            self.tp.drill.diameter = avant.drill.diameter;
        }
        if let Some(plus) = p.traverse {
            self.tp.depth = self.ctx.epaisseur + plus;
        }
        self.cone = p.second.clone().map(|(surface, prof, tp)| Cone { surface, prof, lamage: self.trou == TypeTrou::Lame, outil: true, tp });
        self.outil_choisi = present;
        self.conseil = present.then(|| t!("c'est celui du profil").to_owned());
        self.plus.outil_absent = (!present).then(|| makercraft_langue::banque(&p.tp.tool.name).to_owned());
        if !present {
            self.proposer_outil();
        }
        self.plus.pointer = p.pointer;
        self.plus.ebavurer = p.ebavurer;
        // les plongées du profil sont voulues
        self.plus.profond = Some((self.tp.tool.diameter, self.tp.depth));
        self.plus.nom = p.nom.clone();
        self.plus.profil = Some(p.clone());
        self.accorder();
    }

    fn en_profil(&self) -> ProfilPercage {
        let sans = |tp: &Toolpath| Toolpath {
            name: String::new(),
            layers: Vec::new(),
            link: None,
            drill: DrillSettings { only: None, ..tp.drill.clone() },
            ..tp.clone()
        };
        let plus = self.tp.depth - self.ctx.epaisseur;
        ProfilPercage {
            nom: self.plus.nom.trim().to_owned(),
            trou: self.trou.genre(),
            une_fraise: self.une_fraise,
            diametre: self.diametre_de_base(),
            traverse: (plus > -1e-6).then(|| (plus.max(0.0) * 1000.0).round() / 1000.0),
            tp: sans(&self.tp),
            second: self.cone.as_ref().filter(|c| c.outil).map(|c| (c.surface, c.prof, sans(&c.tp))),
            pointer: self.plus.pointer && self.pointable(),
            ebavurer: self.plus.ebavurer.filter(|_| self.ebavurable()),
        }
    }

    /// Dernière étape : garder ces réglages sous un nom, s'ils ne viennent pas tels quels d'un profil.
    pub(super) fn groupe_garder(&mut self, ui: &mut Ui, st: &Style) {
        if self.rang.is_some() || self.ctx.eleve {
            return;
        }
        let actuel = self.en_profil();
        let inchange = self.plus.profil.as_ref().is_some_and(|p| {
            // la profondeur d'un trou traversant suit la plaque, elle ne change pas le profil
            let mut a = ProfilPercage { nom: p.nom.clone(), diametre: p.diametre, ..actuel.clone() };
            if a.traverse.is_some() && a.traverse == p.traverse {
                a.tp.depth = p.tp.depth;
            }
            a == *p
        });
        if inchange {
            self.plus.garder = false;
            return;
        }
        champs::groupe(ui, st, t!("Profil de perçage"), |ui| {
            champs::ligne(ui, st, t!("Garder ces réglages"), |ui| champs::coche(ui, st, &mut self.plus.garder, t!("Oui, comme profil"), t!("Non")));
            if self.plus.garder {
                if self.plus.nom.is_empty() {
                    self.plus.nom = self.nom_profil();
                }
                champs::ligne(ui, st, t!("Nom du profil"), |ui| champs::texte(ui, &mut self.plus.nom, t!("Trou fraisé M3"), 260.0));
                if self.ctx.profils.iter().any(|p| p.nom == self.plus.nom.trim()) {
                    champs::note(ui, st, t!("Un profil porte déjà ce nom : il sera remplacé."));
                }
            }
        });
    }

    fn nom_profil(&self) -> String {
        let d = self.diametre_de_base().unwrap_or(self.tp.tool.diameter);
        Self::vis(d).map_or_else(|| format!("{} Ø {}", self.trou.titre(), unites::nombre(d)), |v| format!("{} M{}", self.trou.titre(), cote(v.0)))
    }

    /// Liste des profils à enregistrer après la validation ; `None` si rien n'a changé.
    pub fn profils_a_ecrire(&self) -> Option<Vec<ProfilPercage>> {
        let nouveau = (self.plus.garder && self.tp.kind == PathKind::Percage).then(|| self.en_profil()).filter(|p| !p.nom.is_empty());
        if nouveau.is_none() && self.plus.retires.is_empty() {
            return None;
        }
        let garde = |p: &&ProfilPercage| !self.plus.retires.contains(&p.nom) && nouveau.as_ref().is_none_or(|n| n.nom != p.nom);
        let mut v: Vec<ProfilPercage> = self.ctx.profils.iter().filter(garde).cloned().collect();
        v.extend(nouveau);
        v.sort_by(|a, b| a.nom.cmp(&b.nom));
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use makercraft_mkc::PathTool;

    use super::*;
    use crate::outils::{Calque, Contexte, OutilDispo};

    fn outil(kind: &str, d: f64, angle: f64) -> OutilDispo {
        OutilDispo {
            outil: PathTool { name: format!("{kind} {d}"), kind: kind.into(), diameter: d, angle, ..PathTool::default() },
            atelier: true,
            longueur: Some(20.0),
            ..OutilDispo::default()
        }
    }

    fn percage(epaisseur: f64) -> Parcours {
        let ctx = Contexte {
            epaisseur,
            calques: vec![Calque { nom: "Trous".into(), fermes: 2, cercle: Some(3.4), trous: vec![(3.4, 2)], ..Calque::default() }],
            outils: vec![
                outil("drill", 3.4, 118.0),
                outil("engraver", 3.175, 30.0),
                outil("vbit", 10.0, 90.0),
                outil("counterbore", 6.5, 0.0),
                outil("flat", 2.0, 0.0),
            ],
            ..Contexte::default()
        };
        let tp = Toolpath {
            kind: PathKind::Percage,
            name: "P".into(),
            layers: vec!["Trous".into()],
            depth: epaisseur,
            stepdown: 5.0,
            ..Toolpath::default()
        };
        Parcours::nouveau(tp, ctx)
    }

    #[test]
    fn pointage_et_ebavurage() {
        let mut a = percage(5.0);
        a.plus.pointer = true;
        a.plus.ebavurer = Some(0.3);
        let (avant, apres) = a.complements();
        assert_eq!((avant.len(), apres.len()), (1, 1));
        assert_eq!((avant[0].tool.kind.as_str(), avant[0].depth), ("engraver", 0.5));
        // Ø 3,4 plus 0,3 de chaque côté, cône à 90° : 2 mm de profondeur
        assert!((apres[0].depth - 2.0).abs() < 1e-9, "{}", apres[0].depth);
        assert_eq!(apres[0].layers, a.tp.layers);
    }

    #[test]
    fn un_trou_profond_debourre() {
        let mut a = percage(20.0);
        a.tp.drill.chip_break = true;
        a.accorder();
        assert!(!a.tp.drill.chip_break && a.tp.stepdown <= 3.4 && a.tp.drill.decrease > 0.0);
        // un réglage fait ensuite à la main reste
        a.tp.stepdown = 1.0;
        a.tp.drill.chip_break = true;
        a.accorder();
        assert_eq!((a.tp.stepdown, a.tp.drill.chip_break), (1.0, true));
        let mut court = percage(5.0);
        court.accorder();
        assert_eq!(court.tp.drill.decrease, 0.0);
    }

    #[test]
    fn trou_etage() {
        let mut a = percage(8.0);
        a.choisir_type(TypeTrou::Etage);
        assert_eq!(a.tp.tool.kind, "drill");
        a.tp.drill.steps = vec![Counterbore { diameter: 6.5, depth: 3.0 }];
        let (avant, _) = a.complements();
        assert_eq!((avant.len(), avant[0].tool.kind.as_str(), avant[0].depth), (1, "counterbore", 3.0));
        let f = a.percage_final();
        assert_eq!((f.drill.hole, f.drill.steps.len()), (HoleKind::Simple, 0));
        // une seule fraise : un seul parcours, qui garde ses étages
        a.choisir_methode(true);
        assert!(a.tp.interpolated() && a.complements().0.is_empty());
        assert_eq!(a.percage_final().drill.hole, HoleKind::Etage);
        assert!(!a.percage_final().drill.steps.is_empty());
    }

    #[test]
    fn profil_garde_et_repris() {
        let mut a = percage(5.0);
        a.choisir_type(TypeTrou::Fraise);
        a.tp.depth = 5.2;
        a.tp.rpm = 9000.0;
        a.plus.garder = true;
        a.plus.nom = "Trou fraisé M3".into();
        let v = a.profils_a_ecrire().unwrap_or_default();
        assert_eq!((v.len(), v[0].traverse), (1, Some(0.2)));

        // autre plaque : la profondeur suit, le reste vient du profil
        let mut b = percage(10.0);
        b.ctx.profils = v.clone();
        assert!(b.profils_compatibles().is_empty(), "pas pour un trou simple");
        b.choisir_type(TypeTrou::Fraise);
        assert_eq!(b.profils_compatibles().len(), 1);
        b.reprendre(&v[0]);
        assert!((b.tp.depth - 10.2).abs() < 1e-9);
        assert_eq!((b.tp.rpm, b.tp.name.as_str(), b.fraisure().is_some()), (9000.0, "P", true));
        assert_eq!(b.profils_a_ecrire(), None);
        b.plus.retires.push(v[0].nom.clone());
        assert_eq!(b.profils_a_ecrire(), Some(Vec::new()));
    }
}
