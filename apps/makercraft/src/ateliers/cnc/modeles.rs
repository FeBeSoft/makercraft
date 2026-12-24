//! Modèles : projets prêts à l'emploi (t105) et réglages d'un ou plusieurs parcours à recharger
//! sur un autre dessin (t276). En mode élève avec un mot de passe prof, seuls les modèles du
//! dossier commun du prof sont proposés, avec les projets livrés.

use std::path::{Path, PathBuf};

use eframe::egui::{self, ScrollArea, Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_parcours::Parcours;
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_dao::text::{Align, Font, Stroke, Support, TextSpec, trace};
use makercraft_geom::Vec2 as P2;
use makercraft_mkc::{PathKind, Toolpath};
use serde::{Deserialize, Serialize};

use super::fenetres::Ouverte;
use super::texte::apercu;
use super::{Cnc, Request, Step};
use crate::aide;
use crate::prefs::Prefs;

const SUFFIXE: &str = ".parcours.json";

/// Dossier des modèles de projets de l'utilisateur.
fn dossier_projets() -> PathBuf {
    Prefs::dir().join("modeles-projets")
}

fn dossier_parcours() -> PathBuf {
    Prefs::dir().join("modeles-parcours")
}

#[derive(Debug, Clone, PartialEq)]
enum Choix {
    PorteCles,
    Badge,
    Fichier(PathBuf),
}

impl Choix {
    fn nom(&self) -> String {
        match self {
            Self::PorteCles => t!("Porte-clés").into(),
            Self::Badge => t!("Badge").into(),
            Self::Fichier(p) => p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        }
    }
}

/// Un calque du modèle, et ce qu'on en fait.
struct Trait {
    calque: &'static str,
    traces: Vec<Stroke>,
    kind: PathKind,
    profondeur: f64,
}

/// Rectangle à coins arrondis, dans le sens trigonométrique.
fn arrondi(l: f64, h: f64, r: f64, c: P2) -> Stroke {
    let r = r.min(l / 2.0).min(h / 2.0);
    let mut points = Vec::new();
    for (k, (sx, sy)) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].into_iter().enumerate() {
        let o = P2::new(c.x + sx * (l / 2.0 - r), c.y + sy * (h / 2.0 - r));
        for i in 0..=12 {
            let a = (k as f64 - 1.0 + f64::from(i) / 12.0) * std::f64::consts::FRAC_PI_2;
            points.push(P2::new(o.x + r * a.cos(), o.y + r * a.sin()));
        }
    }
    Stroke { points, closed: true }
}

/// Fenêtre « Projet depuis un modèle ».
pub(super) struct ProjetModele {
    choix: Vec<Choix>,
    choisi: usize,
    texte: String,
    epaisseur: f64,
    /// Le projet ouvert a des modifications : accord pour les laisser.
    perdre: Option<bool>,
}

impl ProjetModele {
    fn new(dossiers: &[PathBuf], modifie: bool) -> Self {
        let mut f: Vec<PathBuf> = dossiers.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path()).collect();
        f.retain(|p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mkc")) && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('~'))
        });
        f.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        let choix = [Choix::PorteCles, Choix::Badge].into_iter().chain(f.into_iter().map(Choix::Fichier)).collect();
        Self { choix, choisi: 0, texte: t!("Prénom").into(), epaisseur: 3.0, perdre: modifie.then_some(false) }
    }

    fn actuel(&self) -> &Choix {
        self.choix.get(self.choisi).unwrap_or(&Choix::PorteCles)
    }

    /// Brut (longueur, largeur) et tracés du modèle, le zéro au coin avant gauche du brut.
    fn traits(&self) -> Result<([f64; 2], Vec<Trait>), String> {
        let porte_cles = *self.actuel() == Choix::PorteCles;
        // la largeur laissée au texte
        let (brut, taille, rayon, place) =
            if porte_cles { ([90.0, 46.0], [70.0, 26.0], 13.0, 44.0) } else { ([100.0, 70.0], [80.0, 50.0], 5.0, 70.0) };
        let c = P2::new(brut[0] / 2.0, brut[1] / 2.0);
        let centre = if porte_cles { P2::new(c.x + 6.0, c.y) } else { P2::new(c.x, c.y - 3.0) };
        let mut spec = TextSpec {
            text: self.texte.trim().to_owned(),
            font: Font::Stroke(0),
            height: if porte_cles { 9.0 } else { 14.0 },
            spacing: 0.0,
            align: Align::Center,
            support: Support::Line(0.0),
            center: centre,
            lift: 0.0,
        };
        if spec.text.is_empty() {
            return Err(t!("écris un texte à graver").into());
        }
        let largeur = |v: &[Stroke]| {
            let x = || v.iter().flat_map(|s| &s.points).map(|p| p.x);
            x().fold(f64::MIN, f64::max) - x().fold(f64::MAX, f64::min)
        };
        let (mut v, manque) = trace(&spec)?;
        if !manque.is_empty() {
            return Err(tf!("la police n'a pas ces caractères : {manque}"));
        }
        let l = largeur(&v);
        if l > place {
            spec.height *= place / l;
            if spec.height < 3.0 {
                return Err(t!("texte trop long pour cette pièce").into());
            }
            v = trace(&spec)?.0;
        }
        let trou = if porte_cles { arrondi(5.0, 5.0, 2.5, P2::new(c.x - 27.0, c.y)) } else { arrondi(14.0, 4.0, 2.0, P2::new(c.x, c.y + 19.0)) };
        let e = self.epaisseur;
        Ok((
            brut,
            vec![
                Trait { calque: t!("Gravure"), traces: v, kind: PathKind::Gravure, profondeur: (e / 6.0).clamp(0.2, 0.5) },
                Trait { calque: if porte_cles { t!("Trou") } else { t!("Fente") }, traces: vec![trou], kind: PathKind::ContourInterieur, profondeur: e },
                Trait { calque: t!("Contour"), traces: vec![arrondi(taille[0], taille[1], rayon, c)], kind: PathKind::ContourExterieur, profondeur: e },
            ],
        ))
    }
}

impl Assistant for ProjetModele {
    fn titre(&self) -> String {
        t!("Projet depuis un modèle").into()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("modele", t!("Modèle"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Brut, outils et parcours sont déjà réglés ; tout reste modifiable ensuite.").into()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        ScrollArea::vertical().max_height(190.0).auto_shrink([false, true]).show(ui, |ui| {
            for (i, c) in self.choix.iter().enumerate() {
                ui.selectable_value(&mut self.choisi, i, c.nom());
            }
        });
        ui.add_space(6.0);
        if let Choix::Fichier(p) = self.actuel() {
            champs::note(ui, st, &tf!("Projet de l'atelier : {}. Il s'ouvre comme un projet neuf, le modèle n'est pas modifié.", p.display()));
        } else {
            champs::ligne(ui, st, t!("Texte gravé"), |ui| champs::texte(ui, &mut self.texte, t!("Prénom"), 240.0));
            champs::ligne(ui, st, t!("Épaisseur de la plaque"), |ui| champs::nombre(ui, &mut self.epaisseur, 1.0, 12.0, "mm"));
            match self.traits() {
                Ok((_, t)) => {
                    let fond = t.last().and_then(|t| t.traces.first()).cloned();
                    let v: Vec<Stroke> = t.iter().take(2).flat_map(|t| t.traces.clone()).collect();
                    apercu(ui, st, 150.0, &v, fond.as_ref());
                }
                Err(e) => champs::alerte(ui, st, &e),
            }
            champs::note(ui, st, t!("Prévu pour du contreplaqué : change la matière à l'étape Brut, puis demande les vitesses, si la plaque est autre."));
        }
        if let Some(p) = &mut self.perdre {
            champs::ligne(ui, st, t!("Le projet ouvert est modifié"), |ui| champs::coche(ui, st, p, t!("Le fermer sans enregistrer"), t!("Le garder")));
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        if self.perdre == Some(false) {
            return Some(t!("enregistre d'abord le projet ouvert, ou accepte de le fermer").into());
        }
        match self.actuel() {
            Choix::Fichier(_) => None,
            _ => self.traits().err(),
        }
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: tf!(
                "Un projet .mkc posé dans {} ou dans le dossier des modèles de la classe apparaît dans cette liste.",
                dossier_projets().display()
            ),
            page: Some(aide::url("cnc.modeles")),
        }
    }

    fn libelle_fin(&self) -> String {
        t!("Créer le projet").into()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(700.0, 620.0)
    }
}

/// Format d'un fichier de modèle. La version 1 ne porte qu'un parcours.
#[derive(Serialize, Deserialize)]
struct Fichier {
    modele_parcours: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parcours: Option<Toolpath>,
    /// Version 2 : plusieurs parcours, avec le nom de leurs contours d'origine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groupe: Vec<Toolpath>,
}

/// Un parcours seul perd ses contours ; un groupe garde leurs noms, pour les retrouver sur un
/// dessin fait de la même façon.
fn ecrire(v: &[Toolpath]) -> Result<String, String> {
    let sans = |t: &Toolpath| Toolpath { link: None, ..t.clone() };
    let f = match v {
        [un] => Fichier { modele_parcours: 1, parcours: Some(Toolpath { layers: Vec::new(), ..sans(un) }), groupe: Vec::new() },
        _ => Fichier { modele_parcours: 2, parcours: None, groupe: v.iter().map(sans).collect() },
    };
    serde_json::to_string_pretty(&f).map_err(|e| e.to_string())
}

fn lire(texte: &str) -> Result<Vec<Toolpath>, String> {
    let f: Fichier = serde_json::from_str(texte).map_err(|e| e.to_string())?;
    let v = match (f.modele_parcours, f.parcours) {
        (1, Some(p)) => vec![Toolpath { layers: Vec::new(), link: None, ..p }],
        (2, _) if !f.groupe.is_empty() => f.groupe,
        _ => return Err(t!("fichier vide, ou écrit par une version plus récente de MakerCraft").into()),
    };
    Ok(v)
}

impl Cnc {
    pub(super) fn ouvrir_projet_modele(&mut self) {
        let mut d = Vec::new();
        if !self.eleve || self.modeles_prof.is_none() {
            d.push(dossier_projets());
        }
        d.extend(self.modeles_prof.clone());
        let f = ProjetModele::new(&d, self.dirty());
        self.ouvrir(Ouverte::ProjetModele(Box::new(f)), "cnc-projet-modele");
    }

    pub(super) fn poser_projet_modele(&mut self, m: &ProjetModele, req: &mut Vec<Request>) {
        let r = match m.actuel() {
            Choix::Fichier(p) => self.open(p).map(|_| {
                // le modèle ne doit pas être écrasé par « Enregistrer »
                self.path = None;
                tf!("Projet créé d'après « {} » : enregistrez-le sous son nom", m.actuel().nom())
            }),
            _ => self.projet_livre(m),
        };
        req.push(Request::Status(r.unwrap_or_else(|e| tf!("Modèle non ouvert : {e}"))));
    }

    fn projet_livre(&mut self, m: &ProjetModele) -> Result<String, String> {
        let (brut, traits) = m.traits()?;
        self.new_project();
        self.machine_auto = false;
        self.machine_de_l_atelier();
        self.project.stock.size = [brut[0], brut[1], m.epaisseur];
        self.project.stock.material = "contreplaque".into();
        for t in &traits {
            self.sketch.add_strokes(&m.actuel().nom(), t.calque, &t.traces)?;
        }
        let mut sans_outil = Vec::new();
        for t in &traits {
            let mut tp = self.modele_parcours(t.kind);
            (tp.name, tp.layers, tp.depth) = (t.calque.to_owned(), vec![t.calque.to_owned()], t.profondeur);
            let p = Parcours::nouveau(tp, self.contexte());
            if !p.outil_propose() {
                sans_outil.push(t.calque);
            }
            self.retenir_outil(&p.tp.tool);
            self.project.toolpaths.push(p.tp);
        }
        self.selected_path = Some(0);
        self.step = Step::Parcours;
        Ok(if sans_outil.is_empty() {
            tf!("{} créé : vérifiez les parcours, puis la simulation", m.actuel().nom())
        } else {
            tf!("{} créé, sans outil proposé pour : {}. Choisissez-le dans les réglages du parcours", m.actuel().nom(), sans_outil.join(", "))
        })
    }

    /// Garde le projet ouvert comme modèle de projet.
    pub(super) fn enregistrer_projet_modele(&mut self, req: &mut Vec<Request>) {
        let d = dossier_projets();
        let _ = std::fs::create_dir_all(&d);
        let Some(p) = rfd::FileDialog::new()
            .set_title(t!("Enregistrer comme modèle de projet"))
            .set_directory(&d)
            .add_filter(t!("Projet MakerCraft"), &["mkc"])
            .save_file()
        else {
            return;
        };
        let r = self.octets().and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string()));
        req.push(Request::Status(
            r.map_or_else(|e| tf!("Modèle non enregistré : {e}"), |()| tf!("Modèle de projet enregistré : {}", p.display())),
        ));
    }

    /// Modèle de parcours : le parcours choisi, ou tous ceux du projet (`tous`).
    pub(super) fn enregistrer_modele(&mut self, tous: bool, req: &mut Vec<Request>) {
        let v: Vec<Toolpath> = if tous {
            self.project.toolpaths.clone()
        } else {
            self.selected_path.and_then(|i| self.project.toolpaths.get(i)).cloned().into_iter().collect()
        };
        let Some(premier) = v.first() else { return };
        let nom = if tous { t!("Tous les parcours").to_owned() } else { premier.name.clone() };
        let d = dossier_parcours();
        let _ = std::fs::create_dir_all(&d);
        let Some(p) = rfd::FileDialog::new()
            .set_title(t!("Enregistrer comme modèle de parcours"))
            .set_directory(&d)
            .set_file_name(format!("{nom}{SUFFIXE}"))
            .add_filter(t!("Modèle de parcours"), &["json"])
            .save_file()
        else {
            return;
        };
        req.push(Request::Status(match ecrire(&v).and_then(|t| std::fs::write(&p, t).map_err(|e| e.to_string())) {
            Ok(()) => tf!("Modèle enregistré : {} parcours", v.len()),
            Err(e) => tf!("Modèle non enregistré : {e}"),
        }));
    }

    /// Recharge un modèle de parcours : la liste du prof en mode élève, sinon un fichier au choix.
    pub(super) fn ouvrir_modele(&mut self, req: &mut Vec<Request>) {
        if self.eleve
            && let Some(d) = self.modeles_prof.clone()
        {
            let mut l: Vec<PathBuf> = std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).collect();
            l.retain(|p| p.to_string_lossy().ends_with(SUFFIXE));
            l.sort();
            if l.is_empty() {
                req.push(Request::Status(t!("Le professeur n'a pas encore préparé de modèle de parcours").into()));
            } else {
                self.ouvrir(Ouverte::ModeleParcours(Box::new(ListeModeles { l, choisi: 0 })), "cnc-modele-parcours");
            }
            return;
        }
        let d = dossier_parcours();
        if let Some(p) =
            rfd::FileDialog::new().set_title(t!("Parcours depuis un modèle")).set_directory(&d).add_filter(t!("Modèle de parcours"), &["json"]).pick_file()
        {
            self.charger_modele(&p, req);
        }
    }

    pub(super) fn charger_modele(&mut self, p: &Path, req: &mut Vec<Request>) {
        let v = match std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| lire(&t)) {
            Ok(v) => v,
            Err(e) => {
                req.push(Request::Status(tf!("Modèle illisible : {e}")));
                return;
            }
        };
        self.step = Step::Parcours;
        let msg = self.prendre_modele(v);
        req.push(Request::Status(msg));
    }

    fn prendre_modele(&mut self, v: Vec<Toolpath>) -> String {
        let mut libre = Vec::new();
        let noms: Vec<String> = self.project.toolpaths.iter().map(|t| t.name.clone()).collect();
        for mut tp in v {
            let n = noms.iter().filter(|x| x.starts_with(&tp.name)).count();
            if n > 0 {
                tp.name = format!("{} {}", tp.name, n + 1);
            }
            libre.push(tp);
        }
        if let [un] = libre.as_slice() {
            let ctx = self.contexte();
            self.ouvrir(Ouverte::Parcours(Box::new(Parcours::nouveau_modele(un.clone(), ctx))), "cnc-parcours");
            return t!("Modèle chargé : choisissez les contours dans l'assistant").into();
        }
        let calques: Vec<String> = self.sketch.layers().into_iter().map(|l| l.name).collect();
        self.retenir(t!("modèle de parcours"));
        let (total, mut vides) = (libre.len(), Vec::new());
        for mut tp in libre {
            tp.layers.retain(|l| calques.contains(l));
            if tp.layers.is_empty() && !matches!(tp.kind, PathKind::Surfacage | PathKind::Relief3d) {
                // sans contour, il attend d'être complété au lieu d'usiner autre chose
                tp.enabled = false;
                vides.push(tp.name.clone());
            }
            self.retenir_outil(&tp.tool);
            self.project.toolpaths.push(tp);
        }
        self.selected_path = Some(self.project.toolpaths.len() - total);
        if vides.is_empty() {
            tf!("{total} parcours ajoutés, sur les contours du même nom")
        } else {
            tf!("{total} parcours ajoutés ; à compléter (double-clic pour choisir le contour, puis cocher) : {}", vides.join(", "))
        }
    }
}

/// Modèles de parcours du prof, au choix de l'élève.
pub(super) struct ListeModeles {
    l: Vec<PathBuf>,
    choisi: usize,
}

impl ListeModeles {
    pub(super) fn fichier(&self) -> Option<&PathBuf> {
        self.l.get(self.choisi)
    }
}

impl Assistant for ListeModeles {
    fn titre(&self) -> String {
        t!("Parcours depuis un modèle").into()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("liste", t!("Modèle"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Les réglages préparés par le professeur ; il reste à choisir les contours.").into()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, _st: &Style) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, p) in self.l.iter().enumerate() {
                let n = p.file_name().map(|n| n.to_string_lossy().trim_end_matches(SUFFIXE).to_owned()).unwrap_or_default();
                ui.selectable_value(&mut self.choisi, i, n);
            }
        });
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: t!("Outil, profondeurs, vitesses et ponts viennent du modèle.").into(), page: Some(aide::url("cnc.modeles")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Prendre").into()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(560.0, 420.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_path_loses_its_contours_a_group_keeps_their_names() {
        let tp =
            Toolpath { name: "Poche 6 mm".into(), layers: vec!["Calque 1".into()], depth: 4.5, stepdown: 1.5, link: Some(3), ..Toolpath::default() };
        let t = ecrire(std::slice::from_ref(&tp)).unwrap_or_default();
        assert!(!t.contains("Calque 1"));
        let v = lire(&t).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((v[0].name.as_str(), v[0].layers.len(), v[0].link), ("Poche 6 mm", 0, None));
        assert!((v[0].depth - 4.5).abs() < 1e-9);
        let v = lire(&ecrire(&[tp.clone(), tp]).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((v.len(), v[1].layers[0].as_str(), v[1].link), (2, "Calque 1", None));
        assert!(lire("{}").is_err() && lire(r#"{"modele_parcours":9}"#).is_err());
    }

    #[test]
    fn a_group_finds_the_contours_of_the_same_name() {
        let mut c = Cnc::default();
        c.sketch.add_strokes("x", "Contour", &[arrondi(20.0, 10.0, 2.0, P2::new(20.0, 20.0))]).unwrap_or_else(|e| panic!("{e}"));
        let tp = |n: &str| Toolpath { name: n.into(), layers: vec![n.into()], enabled: true, ..Toolpath::default() };
        let m = c.prendre_modele(vec![tp("Contour"), tp("Trou")]);
        assert_eq!(c.project.toolpaths.iter().map(|t| t.enabled).collect::<Vec<_>>(), [true, false]);
        assert!(m.contains("Trou") && !m.contains("Contour,"), "{m}");
    }

    #[test]
    fn delivered_projects_are_ready_to_cut() {
        for i in 0..2 {
            let mut c = Cnc::default();
            let mut m = ProjetModele::new(&[], false);
            m.choisi = i;
            m.texte = "Zoé".into();
            let msg = c.projet_livre(&m).unwrap_or_else(|e| panic!("{e}"));
            assert!(!msg.contains("sans outil"), "{msg}");
            let job = c.job().clone();
            assert_eq!(job.groups.iter().map(|g| g.ops.len()).sum::<usize>(), 3, "{msg}");
            let s = c.project.stock.size;
            for p in job.groups.iter().flat_map(|g| &g.ops).flat_map(|o| o.moves()).map(makercraft_cam::Move::target) {
                assert!((-0.01..=s[0]).contains(&p.x) && (-0.01..=s[1]).contains(&p.y) && p.z > -s[2] - 0.51, "{p:?}");
            }
            m.texte = "Un texte beaucoup trop long pour tenir sur la pièce demandée".into();
            assert!(m.traits().is_err());
        }
    }
}
