//! Atelier CNC (fraisage 2,5D), de la machine à l'usinage. Les onglets du ruban suivent la
//! chronologie : Machine > Brut > Dessin > Outils > Parcours > Simulation > Usinage.
//!
//! La fenêtre : à gauche le panneau de l'étape, puis le dessin 2D (moteur de CadCraft :
//! un calque = un contour) et, à droite, la vue 3D en lecture seule (rendu SolidCraft), ou à
//! l'étape Machine le tableau des outils que la machine peut prendre.
//! Le projet s'enregistre en `.mkc` : dessin CadCraft (DXF ou DWG), modèle SolidCraft (.sc)
//! et données MakerCraft (machine, brut, brides, parcours).

mod arbre;
mod calcul;
mod cout;
mod fenetres;
mod fond;
mod gamme;
mod imbrication;
mod import_c2d;
mod matieres;
mod outillage;
mod panels;
mod props;
mod select_frame;
mod simulation;
pub mod sketch_view;
mod table_outils;
mod verif;
mod texte;
pub mod toolpaths;
pub mod view3d;
mod echanges;

use std::path::{Path, PathBuf};

use eframe::egui::{self, CornerRadius, Rect, ScrollArea, Sense, Ui, UiBuilder, pos2, vec2};
use makercraft_assistant_parcours::OutilDispo;
use makercraft_cao::view3d::{Box3, Line3, Scene3};
use makercraft_dao::Sketch;
use makercraft_mkc::{MkcFile, PathKind, Project, Toolpath};
use makercraft_tooldb::ToolDb;

use crate::icons::Icon;
use crate::prefs::{Prefs, Units};
use crate::ribbon::{Group, Item, Tab, Tone, Variant};
use crate::theme::Palette;
use sketch_view::SketchView;
use view3d::View3d;

/// Ce que l'atelier demande à l'application.
pub enum Request {
    OpenDialog,
    Status(String),
    /// Ouvrir ce programme dans l'atelier Machines.
    SendProgram(PathBuf),
    /// Mémoriser ce fichier dans les récents.
    Recent(PathBuf),
}

/// Repères du parcours choisi dans la vue 2D.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Reperes {
    #[default]
    Ponts,
    Departs,
    Coins,
}

/// Étapes, dans l'ordre de la conception à l'usinage (un onglet de ruban chacune).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    Machine,
    #[default]
    Brut,
    Dessin,
    Outils,
    Parcours,
    Imbrication,
    /// Coût de revient (matière, machine, usure des outils), avant la simulation.
    Cout,
    Simulation,
    Usinage,
}

impl Step {
    pub const ALL: [Step; 9] = [Step::Machine, Step::Brut, Step::Dessin, Step::Outils, Step::Parcours, Step::Imbrication, Step::Cout, Step::Simulation, Step::Usinage];

    pub fn label(self) -> &'static str {
        match self {
            Self::Machine => "Machine",
            Self::Brut => "Brut",
            Self::Dessin => "Dessin",
            Self::Outils => "Outils",
            Self::Parcours => "Parcours",
            Self::Imbrication => "Imbrication",
            Self::Cout => "Coût",
            Self::Simulation => "Simulation",
            Self::Usinage => "Usinage",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }
}

/// Fichiers que l'atelier ouvre.
pub fn open_filters() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        ("Tout ce que MakerCraft ouvre", vec!["mkc", "dxf", "dwg", "step", "stp", "c2d", "svg", "nc", "gcode", "ngc", "tap"]),
        ("Projet MakerCraft", vec!["mkc"]),
        ("Projet Carbide Create", vec!["c2d"]),
        ("Dessin CadCraft (DXF, DWG)", vec!["dxf", "dwg"]),
        ("Dessin SVG", vec!["svg"]),
        ("Pièce 3D (STEP)", vec!["step", "stp"]),
    ]
}

/// Largeur du panneau de l'étape.
const PANEL_W: f32 = 312.0;

pub struct Cnc {
    pub project: Project,
    pub sketch: Sketch,
    /// Projet `.mkc` ouvert ou enregistré.
    pub path: Option<PathBuf>,
    /// Nom du dessin dans l'archive : `dessin.dxf` ou `dessin.dwg`.
    drawing_name: String,
    /// Modèle SolidCraft (.sc) conservé tel quel.
    model: Option<Vec<u8>>,
    /// Pièce 3D importée (STEP).
    piece: echanges::Piece3d,
    /// Parties du .mkc que cette version ne lit pas : recopiées telles quelles à l'enregistrement.
    mkc_extra: Vec<makercraft_mkc::Part>,
    /// G-code gardé dans le projet (lu ou produit au dernier enregistrement).
    mkc_gcode: Option<makercraft_mkc::Gcode>,
    /// Option « Garder le G-code dans le projet ».
    keep_gcode: bool,
    /// Enregistrement automatique (t006) : depuis quand le projet est modifié, dernière copie.
    autosave_at: Option<std::time::Instant>,
    saved: (Project, usize),
    pub step: Step,
    view2d: SketchView,
    /// Image de fond du dessin (t282), à décalquer ou à vectoriser.
    fond: fond::ImageFond,
    /// Étape Simulation : matière enlevée, rejeu et coupe (lot 8).
    rejeu: simulation::Rejeu,
    /// Prix pour le coût de revient (t262), gardés dans cout.json.
    cout: cout::Reglages,
    /// Dernière vérification des tracés (t278).
    verif: Option<Vec<verif::Defaut>>,
    /// Réglages des fiches (Options), pour la fiche de gamme.
    fiches_reglages: makercraft_fiches::Reglages,
    /// Fiche de gamme demandée (compilée à l'affichage suivant) et son aperçu.
    gamme_voulue: bool,
    /// Gabarit papier demandé (t270).
    gabarit_voulu: bool,
    apercu_doc: Option<makercraft_assistant_reception::apercu::Apercu>,
    view3d: View3d,
    /// Part du dessin 2D dans la largeur partagée avec la 3D.
    split: f32,
    pub(crate) selected_path: Option<usize>,
    pub(crate) selected_clamp: Option<usize>,
    pub(crate) show_rapids: bool,
    tooldb: Option<Result<ToolDb, String>>,
    /// Ce que montre la vue 2D sur le parcours choisi.
    reperes: Reperes,
    /// Copie choisie à l'étape Imbrication (rang dans `grid.placed`).
    copie: Option<usize>,
    calcul: calcul::Calcul,
    pub(crate) written: Option<Result<PathBuf, String>>,
    /// Panneau de droite de l'étape Dessin : onglet affiché et champs des propriétés.
    side_tab: props::SideTab,
    props: props::PropsState,
    /// Boîte des cotes de la sélection (Entrée) ouverte.
    dims_open: bool,
    /// Contours dépliés dans l'arbre.
    pub(crate) expanded: std::collections::BTreeSet<String>,
    /// « Courant seul » actif : visibilité des contours à rétablir.
    pub(crate) solo: Option<Vec<(String, bool)>>,
    /// Marquer l'origine dans la vue 3D (Options).
    pub origin_3d: bool,
    /// Décomposer un réseau : confirmation demandée (le lien avec la forme d'origine se perd).
    explode_confirm: bool,
    /// Boîte Étoile / Oblong ouverte.
    shape: Option<ShapeDialog>,
    /// Derniers réglages des fenêtres Texte et Boîte à tenons.
    dernier_texte: Option<makercraft_dao::text::TextSpec>,
    derniere_boite: Option<makercraft_dao::fingers::BoxSpec>,
    /// Contour en cours de renommage : (ancien nom, saisie).
    pub(crate) renaming: Option<(String, String)>,
    /// Contour à supprimer, en attente de confirmation.
    pub(crate) delete_contour: Option<String>,
    /// Contour courant à rétablir après une ligne de construction ou une cote.
    restore_layer: Option<String>,
    /// Commande de réseau lancée par ses invites : nombre de réseaux avant elle, pour choisir le
    /// nouveau réseau à la fin (ses paramètres s'affichent alors dans Propriétés).
    arrays_before: Option<usize>,
    /// Boîte des dégagements d'angle : (T-bone, rayon de la fraise).
    relief: Option<(bool, f64)>,
    /// Historique de construction affiché dans la colonne de droite (jusqu'à la prochaine action).
    history: bool,
    /// Fenêtre de parcours, d'outils ou de copies ouverte.
    fenetre: Option<(fenetres::Ouverte, makercraft_assistant_ui::Fenetre)>,
    /// Annulation des changements de parcours.
    historique: fenetres::Historique,
    /// Fiches de la banque, relues en entrant dans l'atelier ou quand la machine ou la matière
    /// changent (les vitesses en dépendent) : (machine, matière) et la liste.
    fiches: Option<((String, String), Vec<OutilDispo>)>,
    /// Tableau des outils de l'étape Machine, pour la même clé que `fiches`.
    table: Option<((String, String), table_outils::Table)>,
    /// Étape Machine : petit cube des courses en 3D (option, décochée au départ).
    pub(crate) cube_courses: bool,
    /// Tableau de l'étape Machine : « Reste de la banque » déplié (replié au départ).
    pub(crate) banque_depliee: bool,
    /// Projet neuf : prendre la machine de l'atelier au premier affichage (la banque n'est pas
    /// ouverte avant).
    machine_auto: bool,
    /// Mode élève : outils ouverts aux élèves seulement, fiches non modifiables.
    eleve: bool,
    /// Réglages communs des assistants (Options).
    assistants: makercraft_assistant_ui::Reglages,
}

/// Boîte des formes paramétrées (étoile, oblong).
#[derive(Debug, Clone, Copy)]
struct ShapeDialog {
    star: bool,
    branches: u32,
    outer: f64,
    inner: f64,
    length: f64,
    width: f64,
    /// Longueur hors tout (sinon entraxe des demi-cercles).
    overall: bool,
    rot: f64,
    cx: f64,
    cy: f64,
}

impl Default for Cnc {
    fn default() -> Self {
        let sketch = Sketch::new();
        let project = Project::default();
        let doc = doc_key(&sketch);
        Self {
            saved: (project.clone(), doc),
            project,
            sketch,
            path: None,
            drawing_name: "dessin.dxf".into(),
            model: None,
            piece: echanges::Piece3d::default(),
            mkc_extra: Vec::new(),
            mkc_gcode: None,
            keep_gcode: false,
            autosave_at: None,
            step: Step::Brut,
            view2d: SketchView::default(),
            fond: fond::ImageFond::default(),
            rejeu: simulation::Rejeu::default(),
            cout: cout::Reglages::ouvrir(),
            verif: None,
            fiches_reglages: makercraft_fiches::Reglages::default(),
            gamme_voulue: false,
            gabarit_voulu: false,
            apercu_doc: None,
            view3d: View3d::default(),
            split: 0.55,
            selected_path: None,
            selected_clamp: None,
            show_rapids: false,
            tooldb: None,
            reperes: Reperes::default(),
            copie: None,
            calcul: calcul::Calcul::default(),
            written: None,
            side_tab: props::SideTab::Props,
            props: props::PropsState::default(),
            dims_open: false,
            expanded: std::collections::BTreeSet::new(),
            solo: None,
            origin_3d: true,
            explode_confirm: false,
            shape: None,
            dernier_texte: None,
            derniere_boite: None,
            renaming: None,
            delete_contour: None,
            restore_layer: None,
            arrays_before: None,
            relief: None,
            history: false,
            fenetre: None,
            historique: fenetres::Historique::default(),
            fiches: None,
            table: None,
            cube_courses: false,
            banque_depliee: false,
            machine_auto: true,
            eleve: false,
            assistants: makercraft_assistant_ui::Reglages::default(),
        }
    }
}

fn doc_key(s: &Sketch) -> usize {
    s.session.state().map_or(0, |st| std::sync::Arc::as_ptr(&st.doc) as usize)
}

impl Cnc {
    pub fn file_name(&self) -> Option<String> {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| "Sans titre.mkc".to_owned(), |n| n.to_string_lossy().into_owned());
        Some(if self.dirty() { format!("{name} *") } else { name })
    }

    pub fn dirty(&self) -> bool {
        self.saved.0 != self.project || self.saved.1 != doc_key(&self.sketch) || self.piece.changed
    }

    fn mark_saved(&mut self) {
        self.saved = (self.project.clone(), doc_key(&self.sketch));
        self.piece.changed = false;
    }

    /// Banque d'outils (ouverte au premier besoin).
    pub(crate) fn tooldb(&mut self) -> Result<&ToolDb, String> {
        if self.tooldb.is_none() {
            self.tooldb = Some(ToolDb::open(&Prefs::dir().join("outils")).map_err(|e| e.to_string()));
        }
        match &self.tooldb {
            Some(Ok(db)) => Ok(db),
            Some(Err(e)) => Err(e.clone()),
            None => Err("banque d'outils indisponible".into()),
        }
    }

    /// Clé des listes d'outils : les vitesses suivent la machine et la matière.
    fn cle_outils(&self) -> (String, String) {
        (self.project.machine.tooldb_id.clone(), self.project.stock.material.clone())
    }

    fn fiches_outils(&mut self) -> Vec<OutilDispo> {
        let cle = self.cle_outils();
        if self.fiches.as_ref().is_none_or(|(k, _)| *k != cle) {
            let project = self.project.clone();
            let v = self.tooldb().and_then(|db| outillage::liste(db, &project, false)).unwrap_or_default();
            self.fiches = Some((cle, v));
        }
        self.fiches.as_ref().map(|(_, v)| v.clone()).unwrap_or_default()
    }

    /// Tableau des outils de la machine choisie (étape Machine).
    pub(crate) fn table_outils(&mut self) -> &table_outils::Table {
        let cle = self.cle_outils();
        if self.table.as_ref().is_none_or(|(k, _)| *k != cle) {
            let dispo = self.fiches_outils();
            let matiere = !self.project.stock.material.is_empty();
            let projet = self.project.clone();
            let t = self.tooldb().and_then(|db| table_outils::Table::lire(db, &dispo, matiere, &projet));
            self.table = Some((cle, t.unwrap_or_else(table_outils::Table::erreur)));
        }
        match &self.table {
            Some((_, t)) => t,
            None => &table_outils::VIDE,
        }
    }

    pub fn new_project(&mut self) {
        *self = Self { tooldb: self.tooldb.take(), split: self.split, keep_gcode: self.keep_gcode, fiches_reglages: std::mem::take(&mut self.fiches_reglages), ..Self::default() };
    }

    /// Projet neuf : la machine de l'atelier (premier profil de la banque) avec ses courses, sans
    /// que le projet passe pour modifié. Sans profil, le projet garde la machine par défaut.
    fn machine_de_l_atelier(&mut self) {
        let propre = !self.dirty();
        let Some(p) = self.tooldb().ok().and_then(|db| db.profiles().ok()).and_then(|v| v.into_iter().next()) else { return };
        let m = &mut self.project.machine;
        if !m.tooldb_id.is_empty() {
            return;
        }
        (m.tooldb_id, m.name, m.travel, m.controller) = (p.id, p.name, p.travel_mm, p.controller);
        if propre {
            self.saved.0 = self.project.clone();
        }
    }

    /// Ouvre un projet `.mkc` ou un dessin DXF/DWG (nouveau projet autour du dessin).
    pub fn open(&mut self, path: &Path) -> Result<String, String> {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "mkc" => {
                let f = MkcFile::read(path)?;
                let (sketch, name) = match &f.drawing {
                    Some((name, bytes)) => (Sketch::from_bytes(bytes, name)?, name.clone()),
                    None => (Sketch::new(), "dessin.dxf".to_owned()),
                };
                self.new_project();
                // un projet enregistré garde sa machine, même pas choisie
                self.machine_auto = false;
                self.project = f.project;
                self.sketch = sketch;
                self.drawing_name = name;
                self.model = f.model;
                if let Some(b) = f.piece {
                    self.piece.read(b, false)?;
                }
                self.mkc_extra = f.extra;
                self.fond = fond::ImageFond::depuis_projet(f.fond);
                let stale = f.gcode.as_ref().is_some_and(|g| g.stale);
                self.mkc_gcode = f.gcode;
                self.path = Some(path.to_path_buf());
                self.mark_saved();
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let mut msg = if f.source_format == 1 {
                    format!("{name} ouvert (ancien format, converti ; l'original sera gardé en {name}.v1 au prochain enregistrement)")
                } else {
                    format!("{name} ouvert")
                };
                if stale {
                    msg.push_str(" - le G-code rangé dans le projet est périmé (parcours modifiés depuis)");
                }
                if !f.warnings.is_empty() {
                    msg.push_str(&format!(" - attention : {}", f.warnings.join(" ; ")));
                }
                Ok(msg)
            }
            "dxf" | "dwg" => {
                let sketch = Sketch::open(path)?;
                self.new_project();
                self.sketch = sketch;
                self.drawing_name = format!("dessin.{ext}");
                self.fit_stock_to_drawing();
                self.step = Step::Dessin;
                Ok(format!("Dessin {} importé dans un nouveau projet", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
            }
            "step" | "stp" => self.open_step(path),
            "svg" => {
                self.new_project();
                let msg = self.poser_svg(path)?;
                self.fit_stock_to_drawing();
                self.step = Step::Dessin;
                Ok(msg)
            }
            "c2d" => {
                self.new_project();
                let msg = self.poser_c2d(path)?;
                self.step = Step::Parcours;
                Ok(msg)
            }
            _ => Err(format!("format non pris en charge ici : .{ext}")),
        }
    }

    /// Remplace le dessin du projet par un DXF ou un DWG (le reste du projet est gardé).
    fn import_drawing(&mut self, req: &mut Vec<Request>) {
        let Some(p) = rfd::FileDialog::new().set_title("Importer un dessin").add_filter("Dessin CadCraft (DXF, DWG)", &["dxf", "dwg"]).pick_file() else { return };
        match Sketch::open(&p) {
            Ok(s) => {
                self.sketch = s;
                let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "dxf".into());
                self.drawing_name = format!("dessin.{ext}");
                self.view2d.reset();
                req.push(Request::Status(format!("Dessin {} importé ({} objets)", p.display(), self.sketch.objects())));
            }
            Err(e) => req.push(Request::Status(format!("Import impossible : {e}"))),
        }
    }

    fn save(&mut self, ask: bool, req: &mut Vec<Request>) {
        let path = match (&self.path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let Some(mut p) = rfd::FileDialog::new().set_title("Enregistrer le projet").add_filter("Projet MakerCraft", &["mkc"]).set_file_name("projet.mkc").save_file() else {
                    return;
                };
                if p.extension().is_none() {
                    p.set_extension("mkc");
                }
                p
            }
        };
        let f = match self.project_file() {
            Ok(f) => f,
            Err(e) => {
                req.push(Request::Status(e));
                return;
            }
        };
        let gcode = f.gcode.clone();
        match f.write(&path) {
            Ok(()) => {
                crate::reprise::clear(self.path.as_deref());
                crate::reprise::clear(Some(&path));
                self.autosave_at = None;
                self.mkc_gcode = gcode;
                self.path = Some(path.clone());
                self.mark_saved();
                req.push(Request::Status(format!("Projet enregistré : {}", path.display())));
                req.push(Request::Recent(path));
            }
            Err(e) => req.push(Request::Status(format!("Échec de l'enregistrement : {e}"))),
        }
    }

    /// Contenu du .mkc à écrire (enregistrement et copies automatiques).
    fn project_file(&mut self) -> Result<MkcFile, String> {
        let drawing = self.sketch.to_bytes(&self.drawing_name).map_err(|e| format!("Dessin non écrit : {e}"))?;
        let gcode = if self.keep_gcode { self.gcode_for_project() } else { None };
        Ok(MkcFile { project: self.project.clone(), drawing: Some((self.drawing_name.clone(), drawing)), model: self.model.clone(), piece: self.piece.step.clone(), extra: self.mkc_extra.clone(), gcode, fond: self.fond.fichier.clone(), ..MkcFile::default() })
    }

    /// Enregistrement automatique (t006) : copie le projet modifié toutes les 2 minutes. Renvoie
    /// le délai avant la prochaine copie (pour réveiller l'interface), ou `None` si rien à faire.
    pub fn autosave_tick(&mut self) -> Option<std::time::Duration> {
        if !self.dirty() {
            self.autosave_at = None;
            return None;
        }
        let now = std::time::Instant::now();
        let since = *self.autosave_at.get_or_insert(now);
        let elapsed = now.duration_since(since);
        if elapsed < crate::reprise::INTERVAL {
            return Some(crate::reprise::INTERVAL - elapsed);
        }
        self.autosave_at = Some(now);
        if let Ok(f) = self.project_file()
            && let Ok(bytes) = f.to_bytes()
        {
            let _ = crate::reprise::save(&bytes, self.path.as_deref());
        }
        Some(crate::reprise::INTERVAL)
    }

    /// Reprend une copie automatique : le projet garde son chemin d'origine et reste « modifié ».
    pub fn recover(&mut self, r: &crate::reprise::Recovery) -> Result<String, String> {
        let f = MkcFile::read(&r.copy)?;
        let (sketch, name) = match &f.drawing {
            Some((name, bytes)) => (Sketch::from_bytes(bytes, name)?, name.clone()),
            None => (Sketch::new(), "dessin.dxf".to_owned()),
        };
        self.new_project();
        self.machine_auto = false;
        self.project = f.project;
        self.sketch = sketch;
        self.drawing_name = name;
        self.model = f.model;
        if let Some(b) = f.piece {
            self.piece.read(b, false)?;
        }
        self.mkc_extra = f.extra;
        self.fond = fond::ImageFond::depuis_projet(f.fond);
        self.mkc_gcode = f.gcode;
        self.path.clone_from(&r.original);
        self.saved = (Project { safe_z: f64::NAN, ..Project::default() }, usize::MAX);
        Ok(format!("Copie automatique de {} reprise : enregistrez pour la garder", r.name()))
    }

    /// G-code à ranger dans le projet : refait à partir des parcours ; s'il ne peut pas l'être
    /// (passage dans une bride), l'ancien est gardé et sera signalé périmé.
    fn gcode_for_project(&mut self) -> Option<makercraft_mkc::Gcode> {
        let project = self.project.clone();
        let job = self.job().clone();
        if job.groups.is_empty() || !toolpaths::clamp_hits(&project, &job).is_empty() {
            return self.mkc_gcode.clone();
        }
        Some(makercraft_mkc::Gcode::fresh(makercraft_cam::gcode::write_all(&job).into_bytes()))
    }

    /// Brut = encombrement du dessin + 10 mm autour (zéro pièce au coin avant gauche).
    pub(crate) fn fit_stock_to_drawing(&mut self) -> bool {
        let b = self.sketch.bounds();
        if b.is_empty() {
            return false;
        }
        let s = b.size();
        self.project.stock.size[0] = (s.x + 20.0).ceil();
        self.project.stock.size[1] = (s.y + 20.0).ceil();
        self.project.stock.xy_origin = makercraft_mkc::XyOrigin::AvantGauche;
        true
    }

    fn stock_rect(&self) -> [f64; 4] {
        let (ox, oy) = toolpaths::stock_offset(&self.project);
        let s = self.project.stock.size;
        [ox, oy, ox + s[0], oy + s[1]]
    }

    /// Lance une commande de dessin de CadCraft (la commande en cours est annulée).
    fn draw_command(&mut self, name: &str, req: &mut Vec<Request>) {
        self.step = Step::Dessin;
        self.history = false;
        // points de construction : la commande des points multiples, sur le contour Construction
        let (name, construction) = match name.strip_suffix(".construction") {
            Some("point") => ("point.multiple", true),
            _ => (name, false),
        };
        // rectangle simple, chanfreiné ou à coins arrondis : CadCraft garde le dernier mode d'un
        // rectangle à l'autre, on le remet à zéro puis on pose l'option voulue (la distance du
        // chanfrein ou le rayon est demandé avant le premier coin)
        let (name, option) = match name {
            "rectang" | "rectang.chamfer" | "rectang.fillet" => {
                let m = &mut self.sketch.session.last_used.rectang;
                m.chamfer = (0.0, 0.0);
                m.fillet = 0.0;
                ("rectang", match name {
                    "rectang.chamfer" => Some("Chamfer"),
                    "rectang.fillet" => Some("Fillet"),
                    _ => None,
                })
            }
            _ => (name, None),
        };
        let sel = self.sketch.session.selection();
        if name == "explode" && !self.explode_confirm && self.sketch.has_array(&sel) {
            self.explode_confirm = true;
            return;
        }
        if name.starts_with("array") {
            self.sketch.prepare_array();
        }
        // lignes de construction et cotes : sur leur contour de repère, jamais usiné ; le contour
        // courant revient quand la commande est finie
        let reference = if construction || matches!(name, "xline" | "ray") {
            Some("Construction")
        } else if name.starts_with("dim") {
            Some("Cotes")
        } else {
            None
        };
        if let Some(l) = reference {
            let cur = self.sketch.current_layer();
            if cur != l {
                self.restore_layer.get_or_insert(cur);
                self.sketch.set_current_layer(l);
            }
        }
        // réseau rectangulaire sur la sélection : créé tout de suite (2 x 2, pas = taille + 5 mm),
        // puis réglé dans Propriétés, chaque valeur mettant à jour le réseau dans la vue
        if name == "arrayrect"
            && !sel.is_empty()
            && let Some(b) = self.view2d.bbox_of(&self.sketch, &self.sketch.editable(&sel))
        {
            let hs: Vec<String> = self.sketch.editable(&sel).iter().map(|h| h.hex()).collect();
            let p = serde_json::json!({ "handles": hs, "rows": 2, "cols": 2, "colSpacing": (b[2] - b[0]) + 5.0, "rowSpacing": (b[3] - b[1]) + 5.0 });
            match self.sketch.session.execute("arrayrect", &p) {
                Ok(v) => {
                    if let Some(h) = v.get("handle").and_then(|h| h.as_str()).and_then(makercraft_dao::sketch::doc::Handle::parse_hex) {
                        self.sketch.session.set_selection(vec![h]);
                    }
                    self.side_tab = props::SideTab::Props;
                    req.push(Request::Status("Réseau créé : colonnes, rangées et pas se règlent dans Propriétés".into()));
                }
                Err(e) => req.push(Request::Status(e.to_string())),
            }
            return;
        }
        // sans commande en cours, cancel() vide la sélection : on la remet, pour que la commande
        // (réseau, déplacer, tourner...) parte des objets déjà choisis
        if name.starts_with("array") {
            self.arrays_before = Some(self.sketch.arrays().len());
        }
        self.sketch.session.cancel();
        if !sel.is_empty() {
            self.sketch.session.set_selection(sel);
        }
        if let Err(e) = self.sketch.session.cmdline(name) {
            req.push(Request::Status(e.to_string()));
        } else if let Some(k) = option
            && let Err(e) = self.sketch.session.input(makercraft_dao::sketch::engine::Input::Keyword(k.into()))
        {
            req.push(Request::Status(e.to_string()));
        }
    }

    /// Parcours de départ pour un type : calque courant, profondeur habituelle, ponts de la machine.
    fn modele_parcours(&mut self, kind: PathKind) -> Toolpath {
        let n = self.project.toolpaths.iter().filter(|t| t.kind == kind).count() + 1;
        let mut tp = Toolpath { name: format!("{} {n}", kind.label()), kind, layers: vec![self.sketch.current_layer()], ..Toolpath::default() };
        tp.depth = match kind {
            PathKind::Gravure | PathKind::Surfacage => 0.5,
            PathKind::Poche => 2.0,
            // un tracé ouvert est suivi à cette profondeur : jamais à travers une plaque mince
            PathKind::GravureV => (self.project.stock.size[2] / 3.0).clamp(0.2, 3.0),
            PathKind::Chanfrein => 1.5,
            PathKind::Texture => 1.0,
            _ => self.project.stock.size[2],
        };
        if kind == PathKind::Surfacage {
            tp.layers.clear();
        }
        // une pièce détourée reste tenue par ses ponts ; leurs cotes sont celles de la machine
        tp.tabs.enabled = kind == PathKind::ContourExterieur;
        tp.tabs.count = Some(4);
        let projet = self.project.clone();
        if let Ok(p) = self.tooldb().and_then(|db| db.profile(&outillage::machine(db, &projet)).map_err(|e| e.to_string())) {
            if p.tab_height_mm > 0.0 {
                tp.tabs.height = p.tab_height_mm;
            }
            if p.tab_spacing_mm > 0.0 {
                tp.tabs.spacing = p.tab_spacing_mm;
            }
        }
        tp
    }

    /// Parcours choisi s'il peut garder des ponts.
    fn cutout_selected(&self) -> Option<usize> {
        self.selected_path.filter(|i| self.project.toolpaths.get(*i).is_some_and(|t| t.kind.is_cutout()))
    }

    /// Parcours choisi s'il peut avoir des dégagements d'angle.
    fn corners_selected(&self) -> Option<usize> {
        self.selected_path.filter(|i| self.project.toolpaths.get(*i).is_some_and(|t| t.kind.has_corners()))
    }

    /// Ponts du parcours choisi, ou ses points de départ, à montrer et déplacer dans la vue 2D.
    fn tab_marks(&mut self) -> Option<Vec<makercraft_geom::Vec2>> {
        if self.step != Step::Parcours {
            return None;
        }
        if self.reperes == Reperes::Coins {
            let i = self.corners_selected()?;
            return self.apercu().paths.iter().find(|p| p.index == i).map(|p| p.corners.clone());
        }
        let i = self.cutout_selected()?;
        let tp = &self.project.toolpaths[i];
        if !tp.enabled {
            return None;
        }
        if self.reperes == Reperes::Departs {
            return self.apercu().paths.iter().find(|p| p.index == i).map(|p| p.starts.clone());
        }
        let tp = &self.project.toolpaths[i];
        if !tp.tabs.enabled {
            return None;
        }
        self.apercu().paths.iter().find(|p| p.index == i).map(|p| p.tabs.clone())
    }

    /// Ajoute, déplace ou supprime un pont du parcours choisi : ses ponts sont alors placés à la
    /// main, à partir de ceux qui sont affichés.
    fn edit_tab(&mut self, e: sketch_view::MarkEdit, req: &mut Vec<Request>) {
        use sketch_view::MarkEdit;
        // les repères affichés doivent être ceux du parcours choisi
        self.built();
        if let MarkEdit::Click(k) = e {
            if let (Some(i), Some(c)) = (self.corners_selected(), self.tab_marks().and_then(|m| m.get(k).copied())) {
                self.retenir_suivi("dégagements d'angle");
                let kind = self.project.toolpaths[i].relief.next([c.x, c.y]);
                req.push(Request::Status(format!("Dégagement de ce coin : {}", kind.label().to_lowercase())));
            }
            return;
        }
        let (Some(i), Some(mut marks)) = (self.cutout_selected(), self.tab_marks()) else { return };
        let snap = |p: makercraft_dao::sketch::cgeom::Vec2| toolpaths::snap_to_contours(&self.sketch, &self.project.toolpaths[i], makercraft_geom::Vec2::new(p.x, p.y));
        if self.reperes == Reperes::Departs {
            let contour = |q| toolpaths::contour_at(&self.sketch, &self.project.toolpaths[i], q);
            // un seul départ par contour : le nouveau remplace l'ancien
            let (place, pris) = match e {
                MarkEdit::Add(p, reach) => {
                    let Some((q, _)) = snap(p).filter(|(_, d)| *d <= reach) else { return };
                    (contour(q), Some(q))
                }
                MarkEdit::Move(_, p) => {
                    let Some((q, _)) = snap(p) else { return };
                    (contour(q), Some(q))
                }
                MarkEdit::Remove(k) | MarkEdit::Click(k) => (marks.get(k).and_then(|m| contour(*m)), None),
            };
            let mut v: Vec<[f64; 2]> = self.project.toolpaths[i].lead.starts.iter().copied().filter(|s| contour(makercraft_geom::Vec2::new(s[0], s[1])) != place).collect();
            v.extend(pris.map(|q| [q.x, q.y]));
            self.retenir_suivi("point de départ");
            self.project.toolpaths[i].lead.starts = v;
            req.push(Request::Status(if pris.is_some() { "Point de départ choisi".to_owned() } else { "Point de départ choisi d'office".to_owned() }));
            return;
        }
        match e {
            MarkEdit::Add(p, reach) => {
                // clic loin de tout contour : rien à faire
                let Some((q, _)) = snap(p).filter(|(_, d)| *d <= reach) else { return };
                marks.push(q);
            }
            MarkEdit::Move(k, p) => {
                if let (Some(m), Some((q, _))) = (marks.get_mut(k), snap(p)) {
                    *m = q;
                }
            }
            MarkEdit::Remove(k) | MarkEdit::Click(k) => {
                if k < marks.len() {
                    marks.remove(k);
                }
            }
        }
        let n = marks.len();
        self.retenir_suivi("ponts");
        self.project.toolpaths[i].tabs.points = Some(marks.iter().map(|m| [m.x, m.y]).collect());
        req.push(Request::Status(format!("{n} pont(s), placés à la main")));
    }

    /// Autant de copies que le brut en contient à partir de la place du dessin.
    pub(crate) fn fill_plate(&mut self) -> String {
        let project = self.project.clone();
        let (columns, rows) = toolpaths::layout(&project, &self.sketch).fill(&project);
        self.retenir("copies sur la plaque");
        self.project.grid.columns = columns;
        self.project.grid.rows = rows;
        self.project.grid.removed.clear();
        self.project.grid.placed.clear();
        self.copie = None;
        match self.project.grid.count() {
            1 => "Pas de place pour une autre pièce à droite ou au-dessus du dessin".to_owned(),
            n => format!("{n} pièces sur la plaque ({columns} x {rows})"),
        }
    }

    // ------------------------------------------------------------------ ruban

    /// Onglets du ruban : un par étape, dans l'ordre.
    pub fn ribbon(&self) -> Vec<Tab> {
        let busy = self.sketch.session.running.is_some();
        let (undo, redo) = self.historique.peut();
        let has_path = self.selected_path.is_some_and(|i| i < self.project.toolpaths.len());
        let has_clamp = self.selected_clamp.is_some_and(|i| i < self.project.clamps.len());
        let has_paths = self.project.toolpaths.iter().any(|t| t.enabled);
        let has_tabs = self.cutout_selected().is_some_and(|i| self.project.toolpaths[i].tabs.enabled);
        let project = Group {
            label: "Projet",
            items: vec![
                Item::large("cnc.nouveau", "Nouveau", Icon::New).tip("Nouveau projet (Ctrl+N)"),
                Item::large("cnc.ouvrir", "Ouvrir", Icon::Open).tone(Tone::Design).tip("Ouvrir un projet .mkc, un dessin DXF/DWG ou une pièce STEP (Ctrl+O)"),
                Item::large("cnc.enregistrer", "Enregistrer", Icon::Save).tone(Tone::Design).tip("Enregistrer le projet .mkc (Ctrl+S)"),
                Item::small("cnc.enregistrer_sous", "Enregistrer sous", Icon::Save),
            ],
        };
        let view = Group {
            label: "Vue",
            items: vec![
                Item::small("cnc.ajuster", "Ajuster la 2D", Icon::Fit).tip("Cadrer le brut et le dessin"),
                Item::small("cnc.vue3d", "Vue 3D de départ", Icon::Cube),
            ],
        };
        let draw = |id: &'static str, label: &'static str, icon: Icon| Item::large(id, label, icon).tone(Tone::Design);
        let modify = |id: &'static str, label: &'static str, icon: Icon| Item::large(id, label, icon);
        let mut tabs = Vec::new();
        for step in Step::ALL {
            let groups = match step {
                Step::Machine => vec![project_clone(&project), Group { label: "Machine", items: vec![Item::large("cnc.machine.choisir", "Choisir", Icon::Machines).tone(Tone::Component).tip("Machines de l'atelier et modèles de la banque")] }],
                Step::Brut => vec![
                    Group { label: "Brut", items: vec![Item::large("cnc.brut_dessin", "Ajuster au dessin", Icon::Stock).tone(Tone::Component).enabled(self.sketch.objects() > 0).tip("Brut = encombrement du dessin + 10 mm autour")] },
                    Group {
                        label: "Bridage",
                        items: vec![
                            Item::large("cnc.bride_ajouter", "Ajouter une bride", Icon::Clamp).tone(Tone::Component).tip("Zone interdite à l'outil"),
                            Item::small("cnc.bride_supprimer", "Supprimer", Icon::Trash).enabled(has_clamp),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Dessin => vec![
                    Group {
                        label: "Fichier",
                        items: vec![
                            Item::large("cnc.importer", "Importer", Icon::Open).tone(Tone::Design).tip("Importer un dessin : choisir le format").menu().variants(vec![
                            Variant::new("cnc.importer", "DXF ou DWG (AutoCAD, CadCraft...)", "Importer", Icon::Open),
                            Variant::new("cnc.importer_c2d", "Carbide Create (.c2d), avec ses parcours", "c2d", Icon::Open),
                            Variant::new("cnc.importer_gal", "Galaad (.gal)", "gal", Icon::Open).off(),
                            Variant::new("cnc.importer_svg", "SVG (Inkscape...)", "svg", Icon::Open),
                            Variant::new("cnc.importer_step", "Pièce 3D, dans la vue 3D (STEP)", "step", Icon::Cube),
                            if self.piece.present() {
                                Variant::new("cnc.piece_retirer", "Retirer la pièce 3D", "retirer", Icon::Trash)
                            } else {
                                Variant::new("cnc.piece_retirer", "Retirer la pièce 3D", "retirer", Icon::Trash).off()
                            },
                        ]),
                            Item::large("cnc.exporter_dxf", "Exporter", Icon::Export).tone(Tone::Design).tip("Exporter le dessin : choisir le format").menu().variants(vec![
                                Variant::new("cnc.exporter_dxf", "DXF, DWG ou SVG", "Exporter", Icon::Export),
                                Variant::new("cnc.exporter_pdf", "PDF, échelle 1 si la page suffit", "PDF", Icon::Export),
                            ]),
                        ],
                    },
                    Group {
                        label: "Dessiner",
                        items: vec![
                            draw("cnc.cmd.line", "Ligne", Icon::Line),
                            draw("cnc.cmd.pline", "Polyligne", Icon::Polyline),
                            draw("cnc.cmd.rectang", "Rectangle", Icon::Rect).variants(vec![
                                Variant::new("cnc.cmd.rectang", "Deux coins", "Rectangle", Icon::Rect),
                                Variant::new("cnc.cmd.rectang.chamfer", "Coins chanfreinés", "Rect. chanfreiné", Icon::Rect),
                                Variant::new("cnc.cmd.rectang.fillet", "Coins arrondis", "Rect. arrondi", Icon::Rect),
                            ]),
                            draw("cnc.cmd.circle", "Cercle", Icon::Circle).variants(vec![
                                Variant::new("cnc.cmd.circle", "Centre, rayon", "Cercle", Icon::Circle),
                                Variant::new("cnc.cmd.circle.cd", "Centre, diamètre", "Cercle Ø", Icon::CircleCD),
                                Variant::new("cnc.cmd.circle.2p", "2 points (diamètre)", "Cercle 2 pts", Icon::Circle2P),
                                Variant::new("cnc.cmd.circle.3p", "3 points", "Cercle 3 pts", Icon::Circle3P),
                                Variant::new("cnc.cmd.circle.ttr", "Tangent, tangent, rayon", "Cercle TTR", Icon::CircleTTR),
                                Variant::new("cnc.cmd.circle.ttt", "3 tangentes", "Cercle TTT", Icon::CircleTTT),
                            ]),
                            draw("cnc.cmd.arc", "Arc", Icon::Arc).variants(vec![
                                Variant::new("cnc.cmd.arc", "3 points", "Arc", Icon::Arc3P),
                                Variant::new("cnc.cmd.arc.sce", "Départ, centre, fin", "Arc DCF", Icon::ArcSCE),
                                Variant::new("cnc.cmd.arc.sca", "Départ, centre, angle", "Arc DCA", Icon::ArcSCA),
                                Variant::new("cnc.cmd.arc.scl", "Départ, centre, longueur de corde", "Arc DCL", Icon::ArcSCL),
                                Variant::new("cnc.cmd.arc.sea", "Départ, fin, angle", "Arc DFA", Icon::ArcSEA),
                                Variant::new("cnc.cmd.arc.sed", "Départ, fin, direction", "Arc DFD", Icon::ArcSED),
                                Variant::new("cnc.cmd.arc.ser", "Départ, fin, rayon", "Arc DFR", Icon::ArcSER),
                                Variant::new("cnc.cmd.arc.cse", "Centre, départ, fin", "Arc CDF", Icon::ArcCSE),
                                Variant::new("cnc.cmd.arc.csa", "Centre, départ, angle", "Arc CDA", Icon::ArcCSA),
                                Variant::new("cnc.cmd.arc.csl", "Centre, départ, longueur de corde", "Arc CDL", Icon::ArcCSL),
                                Variant::new("cnc.cmd.arc.continue", "Dans la suite du dernier tracé", "Arc suite", Icon::ArcCont),
                            ]),
                            draw("cnc.cmd.ellipse", "Ellipse", Icon::Ellipse).more().variants(vec![
                                Variant::new("cnc.cmd.ellipse", "Centre, axes", "Ellipse", Icon::Ellipse),
                                Variant::new("cnc.cmd.ellipse.axis", "Axe, extrémité", "Ellipse axe", Icon::EllipseAxis),
                                Variant::new("cnc.cmd.ellipse.arc", "Arc d'ellipse", "Arc d'ellipse", Icon::EllipseArc),
                            ]),
                            draw("cnc.cmd.polygon", "Polygone", Icon::Polygon).more(),
                            draw("cnc.cmd.point", "Point", Icon::Point).more().tip("Point : repère de perçage").variants(vec![
                                Variant::new("cnc.cmd.point", "Un point", "Point", Icon::Point),
                                Variant::new("cnc.cmd.point.multiple", "Plusieurs points (Entrée termine)", "Points", Icon::PointMulti),
                            ]),
                            draw("cnc.cmd.spline", "Spline", Icon::Spline).more(),
                            draw("cnc.texte", "Texte", Icon::Text).tip("Texte à graver ou à découper : droit, sur un cercle ou le long d'un tracé"),
                            draw("cnc.boite", "Boîte", Icon::FingerBox).more().tip("Boîte à tenons : panneaux qui s'emboîtent, à l'épaisseur réelle de la plaque"),
                            draw("cnc.etoile", "Étoile", Icon::Star).more().tip("Étoile : branches, rayons, rotation"),
                            draw("cnc.oblong", "Oblong", Icon::Oblong).more().tip("Oblong (rainure, boutonnière) : longueur, largeur"),
                        ],
                    },
                    Group {
                        label: "Modifier",
                        items: vec![
                            modify("cnc.cmd.move", "Déplacer", Icon::Move),
                            modify("cnc.cmd.copy", "Copier", Icon::Copy),
                            modify("cnc.cmd.rotate", "Rotation", Icon::Rotate),
                            modify("cnc.cmd.mirror", "Miroir", Icon::Mirror).variants(vec![
                                Variant::new("cnc.cmd.mirror", "Par deux points (copie ou non)", "Miroir", Icon::Mirror),
                                Variant::new("cnc.retourner_h", "Retourner horizontalement (sur place)", "Retourner H", Icon::FlipH),
                                Variant::new("cnc.retourner_v", "Retourner verticalement (sur place)", "Retourner V", Icon::FlipV),
                            ]),
                            modify("cnc.cmd.offset", "Décaler", Icon::Offset),
                            modify("cnc.cmd.fillet", "Raccord", Icon::Fillet),
                            modify("cnc.cmd.scale", "Échelle", Icon::Scale).more(),
                            modify("cnc.cmd.trim", "Ajuster", Icon::Trim).more(),
                            modify("cnc.cmd.break", "Couper", Icon::Break).more(),
                            modify("cnc.cmd.extend", "Prolonger", Icon::Extend).more(),
                            modify("cnc.cmd.join", "Joindre", Icon::Join).more(),
                            modify("cnc.cmd.explode", "Décomposer", Icon::Explode).more(),
                            modify("cnc.cmd.chamfer", "Chanfrein", Icon::Chamfer).more(),
                            // le long d'un tracé : pas encore associatif dans CadCraft 0.20.1 (copies sans
                            // lien), donc pas proposé tant que le lien avec la forme d'origine ne tient pas
                            modify("cnc.cmd.arrayrect", "Réseau", Icon::Array).more().variants(vec![
                                Variant::new("cnc.cmd.arrayrect", "Rectangulaire", "Réseau", Icon::Array),
                                Variant::new("cnc.cmd.arraypolar", "Circulaire", "Réseau circ.", Icon::ArrayPolar),
                            ]),
                            modify("cnc.cmd.align", "Caler", Icon::AlignPts).more().tip("Caler la sélection : point source puis point cible (deux paires pour tourner, mise à l'échelle au choix)"),
                            modify("cnc.cmd.stretch", "Étirer", Icon::Stretch).more().tip("Étirer : fenêtre de capture (de droite à gauche), puis déplacement"),
                            modify("cnc.remplir_brut", "Remplir le brut", Icon::FillStock).more().tip("Mettre la sélection à l'échelle du brut, sans déformer, et la centrer"),
                            modify("cnc.cmd.pedit", "Polyligne", Icon::Polyline).more().tip("Modifier une polyligne : fermer, ouvrir, joindre, lisser, sommets"),
                            modify("cnc.cmd.divide", "Diviser", Icon::PointMulti).more().tip("Points régulièrement répartis sur un tracé (nombre de parts)"),
                            modify("cnc.cmd.measure", "Jalonner", Icon::PointMulti).more().tip("Points tous les N mm le long d'un tracé"),
                            modify("cnc.cmd.lengthen", "Allonger", Icon::Extend).more().tip("Allonger ou raccourcir un trait ou un arc"),
                            modify("cnc.cmd.reverse", "Inverser le sens", Icon::Redo).more().tip("Inverser le sens de parcours d'un tracé (utile aux parcours d'usinage)"),
                            modify("cnc.cmd.blend", "Raccord lisse", Icon::Spline).more().tip("Courbe de raccord continue entre deux tracés"),
                            modify("cnc.cmd.overkill", "Doublons", Icon::Trash).more().tip("Supprimer les objets en double et les traits superposés"),
                            modify("cnc.reparer", "Réparer", Icon::Repair).more().tip("Fermer les tracés presque fermés (0,05 mm) et joindre ceux qui se touchent"),
                            modify("cnc.degagement", "Dégagements", Icon::Dogbone).more().tip("Dégagements d'angle pour l'assemblage : la fraise atteint le fond des coins").variants(vec![
                                Variant::new("cnc.degagement", "Dogbone (selon la bissectrice)", "Dogbone", Icon::Dogbone),
                                Variant::new("cnc.degagement_t", "T-bone (dans le prolongement d'un côté)", "T-bone", Icon::Dogbone),
                            ]),
                            modify("cnc.cmd.erase", "Effacer", Icon::Trash).more(),
                        ],
                    },
                    Group {
                        label: "Aides",
                        items: vec![
                            modify("cnc.cmd.xline", "Construction", Icon::XLine).tip("Ligne de construction, sur le contour Construction (jamais usiné)").variants(vec![
                                Variant::new("cnc.cmd.xline", "Ligne infinie", "Construction", Icon::XLine),
                                Variant::new("cnc.cmd.ray", "Demi-droite", "Demi-droite", Icon::XLine),
                                Variant::new("cnc.cmd.point.construction", "Points de construction (Entrée termine)", "Points constr.", Icon::PointMulti),
                            ]),
                            modify("cnc.cmd.dimlinear", "Cote", Icon::Dim).tip("Cote, sur le contour Cotes (jamais usiné)").variants(vec![
                                Variant::new("cnc.cmd.dimlinear", "Linéaire (horizontale, verticale)", "Cote", Icon::Dim),
                                Variant::new("cnc.cmd.dimaligned", "Alignée", "Cote alignée", Icon::Dim),
                                Variant::new("cnc.cmd.dimradius", "Rayon", "Cote R", Icon::Dim),
                                Variant::new("cnc.cmd.dimdiameter", "Diamètre", "Cote Ø", Icon::Dim),
                                Variant::new("cnc.cmd.dimangular", "Angle", "Cote angle", Icon::Dim),
                            ]),
                            modify("cnc.cmd.autoconstrain", "Contraintes", Icon::Constraint).tip("Contraintes géométriques et cotes pilotantes de CadCraft").variants(vec![
                                Variant::new("cnc.cmd.autoconstrain", "Automatiques (sur la sélection)", "Contraintes", Icon::Constraint),
                                Variant::new("cnc.cmd.geomconstraint", "Géométrique (parallèle, perpendiculaire...)", "Contrainte", Icon::Constraint),
                                Variant::new("cnc.cmd.dimconstraint", "Cote pilotante", "Cote pilote", Icon::Constraint),
                                Variant::new("cnc.cmd.delconstraint", "Supprimer les contraintes", "Sans contrainte", Icon::Constraint),
                            ]),
                            modify("cnc.cmd.dist", "Mesurer", Icon::Measure).tip("Distance entre deux points ; le résultat s'affiche sous la vue").variants(vec![
                                Variant::new("cnc.cmd.dist", "Distance", "Mesurer", Icon::Measure),
                                Variant::new("cnc.cmd.area", "Aire et périmètre", "Aire", Icon::Measure),
                            ]),
                        ],
                    },
                    Group {
                        label: "Organiser",
                        items: vec![
                            modify("cnc.grouper", "Grouper", Icon::Group).enabled(false).tip("À venir"),
                            modify("cnc.booleens", "Booléens", Icon::Boolean).enabled(false).tip("À venir"),
                            modify("cnc.aligner", "Aligner", Icon::Align).more().enabled(false).tip("À venir"),
                            modify("cnc.repartir", "Répartir", Icon::Distribute).more().enabled(false).tip("À venir"),
                        ],
                    },
                    Group {
                        label: "Contours",
                        items: vec![Item::large("cnc.contour_nouveau", "Nouveau contour", Icon::Layers).tone(Tone::Design).tip("Un calque = un contour à usiner")],
                    },
                    Group {
                        label: "Historique",
                        items: vec![
                            modify("cnc.annuler", "Annuler", Icon::Undo).enabled(!busy),
                            modify("cnc.retablir", "Rétablir", Icon::Redo).enabled(!busy),
                            modify("cnc.historique", "Historique", Icon::Journal).tip("Historique de construction, dans la colonne de droite (caché à la prochaine action)"),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Outils => vec![
                    Group {
                        label: "Outils de la pièce",
                        items: vec![Item::large("cnc.outils", "Bibliothèque", Icon::Library).tone(Tone::Component).tip("Choisir les outils qui serviront à la pièce")],
                    },
                    view_clone(&view),
                ],
                Step::Parcours => vec![
                    Group {
                        label: "Ajouter un parcours",
                        items: vec![
                            Item::large("cnc.parcours.ext", "Contour extérieur", Icon::Rect).tone(Tone::Component),
                            Item::large("cnc.parcours.detourage", "Détourage", Icon::Rect).tone(Tone::Component).tip("Sortir la pièce de la plaque en un clic : contour traversant, ponts conseillés et passe de finition à la cote"),
                            Item::large("cnc.parcours.poche", "Poche", Icon::Pocket).tone(Tone::Component),
                            Item::small("cnc.parcours.int", "Contour intérieur", Icon::Offset),
                            Item::small("cnc.parcours.trait", "Sur le trait", Icon::Line),
                            Item::small("cnc.parcours.gravure", "Gravure", Icon::Engrave),
                            Item::small("cnc.parcours.vcarve", "Gravure en V", Icon::VCarve).tip("Lettres et motifs à la fraise en V : la profondeur suit la largeur du trait, les coins restent vifs"),
                            Item::small("cnc.parcours.chanfrein", "Chanfrein", Icon::Chamfer).tip("Abat l'arête d'une pièce ou d'un trou avec une fraise en V"),
                            Item::small("cnc.parcours.texture", "Texture", Icon::Texture).tip("Remplit une forme de petits coups de gouge"),
                            Item::large("cnc.parcours.percage", "Perçage", Icon::Drill).tone(Tone::Component),
                            Item::large("cnc.parcours.surfacer", "Surfaçage", Icon::Stock).tone(Tone::Component).tip("Dresse le dessus du brut, sans calque à choisir"),
                        ],
                    },
                    Group {
                        label: "Parcours",
                        items: vec![
                            Item::large("cnc.parcours.regler", "Réglages", Icon::Machines).enabled(has_path).tip("Outil, profondeurs, vitesses et ponts (ou double-clic dans l'arbre)"),
                            Item::large("cnc.parcours.ordre", "Ordre conseillé", Icon::Journal).enabled(self.project.toolpaths.len() > 1).tip("Ordre selon la gamme d'usinage, avec la raison de chaque place"),
                            Item::small("cnc.parcours.vitesses", "Proposer les vitesses", Icon::Check).enabled(has_path).tip("Avance, plongée, rotation et passes d'après la banque d'outils"),
                            Item::small("cnc.parcours.dupliquer", "Dupliquer", Icon::Copy).enabled(has_path),
                            Item::small("cnc.parcours.supprimer", "Supprimer", Icon::Trash).enabled(has_path),
                            Item::small("cnc.parcours.modele.enregistrer", "Enregistrer comme modèle", Icon::Save).enabled(has_path).tip("Garder les réglages de ce parcours, sans ses contours, pour un autre projet"),
                            Item::small("cnc.parcours.modele.ouvrir", "Depuis un modèle", Icon::Open).tip("Recharger un parcours enregistré comme modèle, puis choisir ses contours"),
                        ],
                    },
                    Group {
                        label: "Pièces",
                        items: vec![
                            Item::small("cnc.departs", "Points de départ", Icon::Zero)
                                .checked(self.reperes == Reperes::Departs)
                                .enabled(self.cutout_selected().is_some())
                                .tip("Montrer où la fraise entre dans chaque contour, et déplacer ces points dans le dessin"),
                            Item::small("cnc.coins", "Dégagements", Icon::Dogbone)
                                .checked(self.reperes == Reperes::Coins)
                                .enabled(self.corners_selected().is_some())
                                .tip("Montrer les coins que la fraise laisse arrondis ; un clic sur un coin change son dégagement"),
                            Item::small("cnc.ponts", "Ponts d'attache", Icon::Link).checked(has_tabs).enabled(self.cutout_selected().is_some()).tip("Laisser de la matière au fond de la découpe pour retenir la pièce"),
                        ],
                    },
                    Group {
                        label: "Historique",
                        items: vec![
                            Item::small("cnc.annuler", "Annuler", Icon::Undo).enabled(undo).tip("Annuler le dernier changement de parcours (Ctrl+Z)"),
                            Item::small("cnc.retablir", "Rétablir", Icon::Redo).enabled(redo),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Imbrication => {
                    let choisie = self.copie.is_some_and(|k| k + 1 < self.project.grid.count() as usize);
                    vec![
                        Group {
                            label: "Copies",
                            items: vec![
                                Item::large("cnc.imbrication", "Imbriquer", Icon::Nest).tone(Tone::Component).enabled(has_paths).tip("Ranger des copies de la pièce au plus serré, ou en rangées, sur la plaque"),
                                Item::small("cnc.grille", "Grille...", Icon::Copy).enabled(has_paths).tip("Colonnes, rangées et écart des copies sur la plaque"),
                                Item::small("cnc.grille.remplir", "Remplir la plaque", Icon::Array).enabled(has_paths).tip("Répéter la pièce en colonnes et rangées, autant que le brut en contient"),
                                Item::small("cnc.grille.une", "Une seule pièce", Icon::Rect).enabled(self.project.grid.count() > 1).tip("Retirer toutes les copies"),
                            ],
                        },
                        Group {
                            label: "Copie choisie",
                            items: vec![
                                Item::small("cnc.copie.quart", "Tourner de 90°", Icon::Rotate).enabled(choisie).tip("Quart de tour autour de son centre, sens trigonométrique"),
                                Item::small("cnc.copie.demi", "Demi-tour", Icon::Rotate).enabled(choisie).tip("Tourner de 180° par rapport au plateau"),
                                Item::small("cnc.copie.retirer", "Retirer", Icon::Trash).enabled(choisie).tip("Retirer cette copie de la plaque (Suppr dans la vue)"),
                            ],
                        },
                        Group {
                            label: "Historique",
                            items: vec![
                                Item::small("cnc.annuler", "Annuler", Icon::Undo).enabled(undo).tip("Annuler le dernier changement (Ctrl+Z)"),
                                Item::small("cnc.retablir", "Rétablir", Icon::Redo).enabled(redo),
                            ],
                        },
                        view_clone(&view),
                    ]
                }
                Step::Cout => vec![
                    Group {
                        label: "Coût de revient",
                        items: vec![
                            Item::large("cnc.gamme", "Fiche de gamme", Icon::Export).enabled(has_paths).tip("La fiche de gamme reprend les outils et la durée estimée, en PDF à imprimer"),
                            Item::small("cnc.etape.simulation", "Vers la simulation", Icon::Play).tip("Étape suivante : vérifier les parcours et regarder l'enlèvement de matière"),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Simulation => vec![
                    Group { label: "Affichage", items: vec![Item::small("cnc.rapides", "Déplacements rapides", Icon::Rapids).checked(self.show_rapids)] },
                    Group {
                        label: "Atelier",
                        items: vec![
                            Item::large("cnc.gamme", "Fiche de gamme", Icon::Export).enabled(has_paths).tip("Brut, bridage, zéro, outils, parcours dans l'ordre et points de vigilance, en PDF à imprimer"),
                            Item::large("cnc.controle_brut", "Contrôle du brut", Icon::Export).enabled(has_paths).tip("Petit programme sans broche : tour du brut à la hauteur de sécurité, pause à chaque coin"),
                            Item::large("cnc.gabarit", "Gabarit papier", Icon::Export).tip("Contour de la pièce et croix du zéro à l'échelle 1, à poser sur le brut (PDF, plusieurs feuilles si besoin)"),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Usinage => vec![Group {
                    label: "G-code",
                    items: vec![
                        Item::large("cnc.gcode", "Écrire le .nc", Icon::Export).tone(Tone::Component).enabled(has_paths).tip("Programme Grbl, pause M0 aux changements d'outil"),
                        Item::large("cnc.envoyer", "Vers Machines", Icon::Play).tone(Tone::Component).enabled(has_paths).tip("Ouvrir le programme dans l'atelier Machines"),
                    ],
                }],
            };
            tabs.push(Tab::new(step.label(), groups));
        }
        tabs
    }

    /// Exécute une commande du ruban ou de la barre d'accès rapide.
    pub fn command(&mut self, id: &str, req: &mut Vec<Request>) {
        if let Some(name) = id.strip_prefix("cnc.cmd.") {
            self.draw_command(name, req);
            return;
        }
        match id {
            "cnc.nouveau" => {
                self.new_project();
                req.push(Request::Status("Nouveau projet".into()));
            }
            "cnc.ouvrir" => req.push(Request::OpenDialog),
            "cnc.enregistrer" => self.save(false, req),
            "cnc.enregistrer_sous" => self.save(true, req),
            "cnc.ajuster" => self.view2d.reset(),
            "cnc.vue3d" => self.view3d.home(),
            "cnc.machine.choisir" => self.ouvrir_machines(req),
            "cnc.etape.machine" => self.step = Step::Machine,
            "cnc.brut_dessin" => {
                if self.fit_stock_to_drawing() {
                    self.view2d.reset();
                }
            }
            "cnc.bride_ajouter" => {
                let n = self.project.clamps.len() + 1;
                let s = self.project.stock.size;
                let (x, y) = match n % 4 {
                    1 => (-10.0, s[1] / 2.0 - 10.0),
                    2 => (s[0] - 10.0, s[1] / 2.0 - 10.0),
                    3 => (s[0] / 2.0 - 10.0, -10.0),
                    _ => (s[0] / 2.0 - 10.0, s[1] - 10.0),
                };
                self.project.clamps.push(makercraft_mkc::Clamp { name: format!("Bride {n}"), x, y, ..makercraft_mkc::Clamp::default() });
                self.selected_clamp = Some(self.project.clamps.len() - 1);
                self.step = Step::Brut;
            }
            "cnc.bride_supprimer" => {
                if let Some(i) = self.selected_clamp.filter(|i| *i < self.project.clamps.len()) {
                    self.project.clamps.remove(i);
                    self.selected_clamp = None;
                }
            }
            "cnc.importer" => self.import_drawing(req),
            "cnc.importer_step" => self.import_step(req),
            "cnc.importer_c2d" => self.import_c2d(req),
            "cnc.importer_svg" => self.import_svg(req),
            "cnc.piece_retirer" => self.remove_piece(),
            "cnc.exporter_dxf" | "cnc.exporter_pdf" => self.export_drawing(id == "cnc.exporter_pdf", req),
            "cnc.contour_nouveau" => {
                let name = self.sketch.next_contour_name();
                self.sketch.set_current_layer(&name);
                req.push(Request::Status(format!("Calque courant : {name}")));
            }
            // une fenêtre est ouverte : elle a son propre bouton Annuler
            "cnc.annuler" | "cnc.retablir" if self.fenetre.is_some() => {}
            "cnc.annuler" | "cnc.retablir" if matches!(self.step, Step::Outils | Step::Parcours | Step::Imbrication | Step::Cout | Step::Simulation | Step::Usinage) => self.revenir(id == "cnc.annuler", req),
            "cnc.annuler" => {
                if let Err(e) = self.sketch.session.undo() {
                    req.push(Request::Status(e.to_string()));
                }
            }
            "cnc.retablir" => {
                if let Err(e) = self.sketch.session.redo() {
                    req.push(Request::Status(e.to_string()));
                }
            }
            "cnc.parcours.ext" => self.creer_parcours(PathKind::ContourExterieur),
            "cnc.parcours.detourage" => self.creer_detourage(),
            "cnc.parcours.int" => self.creer_parcours(PathKind::ContourInterieur),
            "cnc.parcours.trait" => self.creer_parcours(PathKind::SurLeTrait),
            "cnc.parcours.poche" => self.creer_parcours(PathKind::Poche),
            "cnc.parcours.percage" => self.creer_parcours(PathKind::Percage),
            "cnc.parcours.gravure" => self.creer_parcours(PathKind::Gravure),
            "cnc.parcours.vcarve" => self.creer_parcours(PathKind::GravureV),
            "cnc.parcours.chanfrein" => self.creer_parcours(PathKind::Chanfrein),
            "cnc.parcours.texture" => self.creer_parcours(PathKind::Texture),
            "cnc.parcours.surfacer" => self.creer_parcours(PathKind::Surfacage),
            "cnc.outils" => self.ouvrir_bibliotheque(),
            "cnc.grille" => self.ouvrir_copies(),
            "cnc.parcours.ordre" => self.ouvrir_ordre(),
            "cnc.parcours.regler" => {
                if let Some(i) = self.selected_path {
                    self.regler_parcours(i);
                }
            }
            "cnc.parcours.vitesses" => {
                if let Some(i) = self.selected_path {
                    let msg = panels::suggest_speeds(self, i);
                    req.push(Request::Status(msg));
                }
            }
            "cnc.parcours.dupliquer" => {
                if let Some((i, tp)) = self.selected_path.and_then(|i| Some((i, self.project.toolpaths.get(i)?.clone()))) {
                    self.retenir(&format!("copie de « {} »", tp.name));
                    self.project.toolpaths.insert(i + 1, Toolpath { name: format!("{} (copie)", tp.name), ..tp });
                    self.selected_path = Some(i + 1);
                }
            }
            "cnc.parcours.modele.enregistrer" => self.enregistrer_modele(req),
            "cnc.parcours.modele.ouvrir" => self.ouvrir_modele(req),
            "cnc.parcours.supprimer" => {
                if let Some(i) = self.selected_path {
                    self.demander_suppression(i);
                }
            }
            "cnc.departs" => {
                self.reperes = if self.reperes == Reperes::Departs { Reperes::Ponts } else { Reperes::Departs };
                if self.reperes == Reperes::Departs {
                    req.push(Request::Status("Points de départ : glisse-les, ou clique sur un contour pour en choisir un".to_owned()));
                }
            }
            "cnc.coins" => {
                self.reperes = if self.reperes == Reperes::Coins { Reperes::Ponts } else { Reperes::Coins };
                if self.reperes == Reperes::Coins {
                    req.push(Request::Status("Dégagements : clique sur un coin pour passer de 45° à horizontal, vertical ou aucun".to_owned()));
                }
            }
            "cnc.ponts" => {
                self.reperes = Reperes::Ponts;
                if let Some(i) = self.cutout_selected() {
                    self.retenir("ponts");
                    let t = &mut self.project.toolpaths[i].tabs;
                    t.enabled = !t.enabled;
                }
            }
            "cnc.grille.remplir" => {
                let msg = self.fill_plate();
                req.push(Request::Status(msg));
            }
            "cnc.grille.une" => {
                self.retenir("copies sur la plaque");
                (self.project.grid.columns, self.project.grid.rows) = (1, 1);
                self.project.grid.removed.clear();
                self.project.grid.placed.clear();
                self.copie = None;
            }
            "cnc.copie.quart" | "cnc.copie.demi" => {
                if let Some(k) = self.copie {
                    self.tourner_copie(k, if id == "cnc.copie.quart" { 90.0 } else { 180.0 });
                }
            }
            "cnc.copie.retirer" => {
                if let Some(k) = self.copie {
                    self.retirer_copie(k, req);
                }
            }
            "cnc.retourner_h" | "cnc.retourner_v" => self.flip(id == "cnc.retourner_h", req),
            "cnc.historique" => {
                self.step = Step::Dessin;
                self.history = !self.history;
            }
            "cnc.remplir_brut" => self.fill_stock(req),
            "cnc.reparer" => {
                if let Some((sel, _)) = self.selection_box(req) {
                    match self.sketch.repair(&sel, 0.05) {
                        Ok(n) => req.push(Request::Status(format!("Réparé : {n} tracé(s) fermé(s), tracés qui se touchent joints"))),
                        Err(e) => req.push(Request::Status(e)),
                    }
                }
            }
            "cnc.degagement" | "cnc.degagement_t" => {
                if self.selection_box(req).is_some() {
                    self.relief = Some((id == "cnc.degagement_t", self.relief.map_or(1.5875, |r| r.1)));
                }
            }
            "cnc.texte" => self.ouvrir_texte(),
            "cnc.boite" => self.ouvrir_boite(),
            "cnc.imbrication" => self.ouvrir_imbrication(req),
            "cnc.etoile" | "cnc.oblong" => {
                self.step = Step::Dessin;
                let s = self.stock_rect();
                let (cx, cy) = ((s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0);
                self.shape = Some(ShapeDialog { star: id == "cnc.etoile", branches: 5, outer: 25.0, inner: 10.0, length: 60.0, width: 20.0, overall: true, rot: 0.0, cx, cy });
            }
            "cnc.rapides" => self.show_rapids = !self.show_rapids,
            "cnc.gamme" => self.gamme_voulue = true,
            "cnc.etape.simulation" => self.step = Step::Simulation,
            "cnc.gabarit" => self.gabarit_voulu = true,
            "cnc.controle_brut" => self.ecrire_controle_brut(req),
            "cnc.gcode" => panels::write_gcode(self, req, false),
            "cnc.envoyer" => panels::write_gcode(self, req, true),
            _ => {}
        }
    }

    /// Réglages du dessin choisis dans les Options.
    pub fn apply_prefs(&mut self, p: &Prefs) {
        self.view2d.hide_origin = !p.origin_2d;
        self.view2d.no_commands = !p.cadcraft_commands;
        self.origin_3d = p.origin_3d;
        self.keep_gcode = p.keep_gcode;
        self.eleve = p.mode == crate::prefs::Mode::Eleve;
        self.assistants.clone_from(&p.assistants);
        self.fiches_reglages.clone_from(&p.fiches);
    }

    // ------------------------------------------------------------------ fenêtre

    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette, units: Units, req: &mut Vec<Request>) {
        if std::mem::take(&mut self.machine_auto) {
            self.machine_de_l_atelier();
        }
        let ctx = ui.ctx().clone();
        self.fenetre_ui(&ctx, pal, req);
        self.poll_piece(&ctx, req);
        if self.step == Step::Simulation {
            let job = self.apercu().job.clone();
            let dt = f64::from(ui.input(|i| i.stable_dt));
            if self.rejeu.suivre(&job, dt) {
                ctx.request_repaint();
            }
        }
        if std::mem::take(&mut self.gamme_voulue) {
            self.fiche_gamme(&ctx, req);
        }
        if std::mem::take(&mut self.gabarit_voulu) {
            self.gabarit_papier(&ctx, req);
        }
        let style = if pal.dark { makercraft_assistant_ui::Style::SOMBRE } else { makercraft_assistant_ui::Style::CLAIR };
        if self.apercu_doc.as_mut().is_some_and(|a| !a.show(&ctx, &style)) {
            self.apercu_doc = None;
        }
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let panel = Rect::from_min_size(full.min, vec2(PANEL_W.min(full.width() * 0.3), full.height()));
        let work = Rect::from_min_max(pos2(panel.right() + 14.0, full.top()), full.max);
        let dessin = self.step == Step::Dessin;
        // étape Dessin : colonne de droite à onglets (Propriétés, 3D, Commentaires) ;
        // ailleurs : 2D et 3D côte à côte, séparation déplaçable
        let side_w = PANEL_W.min(work.width() * 0.4);
        let split_x = if dessin { work.right() - side_w - 7.0 } else { work.left() + work.width() * self.split };
        let r2d = Rect::from_min_max(work.min, pos2(split_x - 5.0, work.bottom()));
        let r3d = Rect::from_min_max(pos2(split_x + 5.0, work.top()), work.max);

        // panneau de l'étape
        let mut pui = ui.new_child(UiBuilder::new().max_rect(panel));
        ScrollArea::vertical().id_salt(("cnc-panneau", self.step.index())).auto_shrink([false, false]).show(&mut pui, |ui| {
            ui.set_max_width(panel.width() - 12.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            panels::show(self, ui, pal, units, req);
        });

        // séparation 2D | 3D
        if !dessin {
            let sep = Rect::from_center_size(pos2(split_x, work.center().y), vec2(10.0, work.height()));
            let sresp = ui.interact(sep, ui.scope_id().with("separation-2d-3d"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if sresp.dragged() {
                self.split = ((split_x + sresp.drag_delta().x - work.left()) / work.width()).clamp(0.25, 0.8);
            }
            ui.painter().rect_filled(Rect::from_center_size(sep.center(), vec2(3.0, 40.0)), CornerRadius::same(2), if sresp.hovered() { pal.blue } else { pal.line2 });
        }

        // 2D
        if self.view2d.needs_frame() {
            let mut b = self.stock_rect();
            let d = self.sketch.bounds();
            if !d.is_empty() {
                b = [b[0].min(d.min.x), b[1].min(d.min.y), b[2].max(d.max.x), b[3].max(d.max.y)];
            }
            self.view2d.frame(&mut self.sketch, b, f64::from(r2d.width() / r2d.height().max(1.0)));
        }
        self.view2d.editable = self.step == Step::Dessin;
        self.view2d.free_scale = !self.props.linked;
        self.view2d.stock = self.stock_rect();
        let stock = self.stock_rect();
        let clamps: Vec<[f64; 4]> = {
            let (ox, oy) = toolpaths::stock_offset(&self.project);
            self.project.clamps.iter().map(|c| [c.x + ox, c.y + oy, c.x + ox + c.w, c.y + oy + c.h]).collect()
        };
        let sel_clamp = self.selected_clamp;
        let show_paths = matches!(self.step, Step::Outils | Step::Parcours | Step::Imbrication | Step::Cout | Step::Simulation | Step::Usinage);
        let paths2d: Vec<Vec<[f64; 3]>> = if show_paths { self.feed_lines() } else { Vec::new() };
        let copies: Vec<makercraft_c2d::Contour> = if show_paths { self.apercu().copies.clone() } else { Vec::new() };
        self.view2d.marks_fixed = self.reperes == Reperes::Coins;
        // ponts des copies : mêmes places que sur le dessin, pour les voir seulement
        let copies_ponts: Vec<makercraft_geom::Vec2> = self.tab_marks().filter(|_| self.reperes == Reperes::Ponts).map_or_else(Vec::new, |m| self.apercu().layout.on_copies(&m));
        self.view2d.marks = self.tab_marks().map(|v| v.iter().map(|m| cg(m.x, m.y)).collect());
        let imbrication = self.step == Step::Imbrication;
        let mut cadre_copie = None;
        if imbrication {
            let poignees = self.poignees();
            self.view2d.marks = (!poignees.is_empty()).then(|| poignees.iter().map(|m| cg(m.x, m.y)).collect());
            self.view2d.marks_fixed = false;
            self.view2d.select_mark(self.copie);
            cadre_copie = self.cadre_copie();
        }
        let blue = pal.blue;
        let stock_fill = pal.stock_fill;
        let stock_line = pal.stock_line;
        let (orange, orange_soft) = (pal.orange, pal.orange_soft);
        // image de fond (t282) : posée sur le brut, sous le dessin
        let image_fond = match self.project.fond.clone() {
            Some(f) if f.visible && matches!(self.step, Step::Dessin | Step::Brut) => {
                let h = self.fond.hauteur(f.width);
                self.fond.texture(ui.ctx()).map(|t| (t, [f.x, f.y, f.x + f.width, f.y + h], f.opacity))
            }
            _ => None,
        };
        // étape Simulation : la matière restante remplace le brut uni, l'outil et la ligne de coupe
        let simu = self.step == Step::Simulation;
        let matiere = if simu { self.rejeu.texture(ui.ctx()).zip(self.rejeu.etendue()) } else { None };
        let outil_sim = if simu { self.rejeu.outil() } else { None };
        let ligne_coupe = if simu { self.rejeu.ligne_coupe() } else { None };
        let (rouge, bleu) = (pal.bad, pal.blue);
        let out = self.view2d.show(
            ui,
            r2d,
            pal,
            &mut self.sketch,
            |p, xf| {
                let r = Rect::from_two_pos(xf.to_screen(cg(stock[0], stock[1])), xf.to_screen(cg(stock[2], stock[3])));
                p.rect_filled(r, CornerRadius::ZERO, stock_fill);
                p.rect_stroke(r, CornerRadius::ZERO, egui::Stroke::new(1.2, stock_line), egui::StrokeKind::Middle);
                if let Some((tex, e)) = matiere {
                    let ri = Rect::from_two_pos(xf.to_screen(cg(e[0], e[3])), xf.to_screen(cg(e[2], e[1])));
                    p.image(tex, ri, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
                if let Some((tex, b, opacite)) = image_fond {
                    let ri = Rect::from_two_pos(xf.to_screen(cg(b[0], b[3])), xf.to_screen(cg(b[2], b[1])));
                    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    p.image(tex, ri, uv, egui::Color32::from_white_alpha((opacite.clamp(0.0, 1.0) * 255.0) as u8));
                }
                for (i, c) in clamps.iter().enumerate() {
                    let cr = Rect::from_two_pos(xf.to_screen(cg(c[0], c[1])), xf.to_screen(cg(c[2], c[3])));
                    p.rect_filled(cr, CornerRadius::same(2), orange_soft);
                    let w = if sel_clamp == Some(i) { 2.4 } else { 1.2 };
                    p.rect_stroke(cr, CornerRadius::same(2), egui::Stroke::new(w, orange), egui::StrokeKind::Middle);
                }
            },
            |p, xf| {
                for c in &copies {
                    let mut pts: Vec<egui::Pos2> = c.points.iter().map(|q| xf.to_screen(cg(q.x, q.y))).collect();
                    if c.closed {
                        pts.extend(pts.first().copied());
                    }
                    p.add(egui::Shape::line(pts, egui::Stroke::new(1.0, blue)));
                }
                for l in &paths2d {
                    let pts: Vec<egui::Pos2> = l.iter().map(|q| xf.to_screen(cg(q[0], q[1]))).collect();
                    p.add(egui::Shape::line(pts, egui::Stroke::new(1.2, orange)));
                }
                for m in &copies_ponts {
                    p.circle_filled(xf.to_screen(cg(m.x, m.y)), 3.0, orange);
                }
                if let Some(c) = &cadre_copie {
                    let mut pts: Vec<egui::Pos2> = c.iter().map(|q| xf.to_screen(cg(q.x, q.y))).collect();
                    pts.extend(pts.first().copied());
                    p.add(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.6, orange), 6.0, 4.0));
                }
                if let Some(l) = ligne_coupe {
                    let pts = [xf.to_screen(cg(l[0], l[1])), xf.to_screen(cg(l[2], l[3]))];
                    p.add(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.6, bleu), 8.0, 4.0));
                }
                if let Some((o, r)) = outil_sim {
                    let c = xf.to_screen(cg(o.x, o.y));
                    let rr = (xf.to_screen(cg(o.x + r, o.y)) - c).length().max(3.0);
                    p.circle_filled(c, rr, rouge.gamma_multiply(0.35));
                    p.circle_stroke(c, rr, egui::Stroke::new(1.5, rouge));
                }
            },
        );
        if let Some(s) = out.status {
            req.push(Request::Status(s));
        }
        if let Some(m) = out.mark {
            if imbrication {
                self.geste_copie(m, req);
            } else {
                self.edit_tab(m, req);
            }
        }
        if imbrication && out.mark.is_none() && self.view2d.mark_selected() != self.copie {
            self.copie = self.view2d.mark_selected();
        }
        if show_paths {
            self.bandeau_calcul(&ctx, r2d, pal);
        }
        if dessin {
            if out.open_dims {
                self.dims_open = true;
            }
            if let Some(c) = out.command {
                self.draw_command(c, req);
            }
            // l'historique se cache à la prochaine action dans la vue
            if self.history && (out.changed || ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(r2d)) {
                self.history = false;
            }
            if self.sketch.session.running.is_none()
                && let Some(l) = self.restore_layer.take()
            {
                self.sketch.set_current_layer(&l);
            }
            // fin d'une commande de réseau : le nouveau réseau est choisi, Propriétés le règle
            if self.sketch.session.running.is_none()
                && let Some(n) = self.arrays_before.take()
            {
                let arrays = self.sketch.arrays();
                if arrays.len() > n
                    && let Some(h) = arrays.last()
                {
                    self.sketch.session.set_selection(vec![*h]);
                    self.side_tab = props::SideTab::Props;
                }
            }
            self.explode_window(ui, req);
            self.shape_window(ui, req);
            self.relief_window(ui, req);
            // objets des contours cachés ou verrouillés : hors sélection
            let sel = self.sketch.session.selection();
            let ok = self.sketch.editable(&sel);
            if ok.len() != sel.len() {
                self.sketch.session.set_selection(ok);
            }
            self.side_panel(ui, r3d, pal, req);
            self.dims_window(ui, r2d, pal, req);
            return;
        }

        // étape Machine : les outils que la machine peut prendre, à la place de la 3D
        if self.step == Step::Machine {
            table_outils::show(self, ui, r3d, pal);
            return;
        }

        // 3D
        let scene = self.scene3d(pal);
        let caption = match self.step {
            Step::Machine => "courses de la machine",
            Step::Brut => "brut et brides",
            Step::Dessin => "contours posés sur le brut",
            Step::Outils | Step::Parcours | Step::Imbrication | Step::Cout | Step::Usinage => "trajectoires de l'outil",
            Step::Simulation => "trajectoires (enlèvement de matière : à venir)",
        };
        self.view3d.show(ui, r3d, pal, &scene, caption);
    }

    /// Colonne de droite de l'étape Dessin : un panneau à la fois, onglets en bas.
    fn side_panel(&mut self, ui: &mut Ui, r: Rect, pal: &Palette, req: &mut Vec<Request>) {
        const TABS_H: f32 = 30.0;
        let body = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - TABS_H - 6.0));
        let tabs = Rect::from_min_max(pos2(r.left(), r.bottom() - TABS_H), r.max);
        // historique de construction : remplace le panneau jusqu'à la prochaine action
        if self.history {
            let mut cui = ui.new_child(UiBuilder::new().max_rect(r));
            let mut undo_to = None;
            ScrollArea::vertical().id_salt("cnc-historique").auto_shrink([false, false]).show(&mut cui, |ui| {
                ui.set_max_width(r.width() - 12.0);
                crate::widgets::card(ui, pal, Some("Historique de construction"), |ui| {
                    let steps: Vec<String> = self.sketch.session.state().map(|st| st.undo.iter().map(|s| s.label.clone()).collect()).unwrap_or_default();
                    if steps.is_empty() {
                        ui.label(egui::RichText::new("Aucune étape depuis l'ouverture.").color(pal.weak));
                    }
                    let n = steps.len();
                    for (i, s) in steps.iter().enumerate().rev() {
                        let label = format!("{}. {}", i + 1, props::step_label(s));
                        if ui.selectable_label(i + 1 == n, label).on_hover_text("Revenir juste après cette étape (les suivantes restent en Rétablir)").clicked() {
                            undo_to = Some(n - (i + 1));
                        }
                    }
                    ui.label(egui::RichText::new("Clic sur une étape : revenir juste après. Caché à la prochaine action.").size(12.0).color(pal.weak));
                });
            });
            if let Some(k) = undo_to {
                for _ in 0..k {
                    let _ = self.sketch.session.cmdline("undo");
                }
            }
            return;
        }
        if self.side_tab == props::SideTab::View3d {
            let scene = self.scene3d(pal);
            self.view3d.show(ui, body, pal, &scene, "contours posés sur le brut");
        } else {
            let mut cui = ui.new_child(UiBuilder::new().max_rect(body));
            ScrollArea::vertical().id_salt(("cnc-droite", self.side_tab.label())).auto_shrink([false, false]).show(&mut cui, |ui| {
                ui.set_max_width(body.width() - 12.0);
                if self.side_tab == props::SideTab::Props {
                    crate::widgets::card(ui, pal, Some("Propriétés"), |ui| {
                        let sel = self.sketch.editable(&self.sketch.session.selection());
                        let b = self.view2d.bbox_of(&self.sketch, &sel);
                        if let Some(m) = props::editor(ui, pal, &mut self.props, &mut self.sketch, &sel, b) {
                            req.push(Request::Status(m));
                        }
                    });
                } else {
                    let layer = self.sketch.session.selection().first().and_then(|h| self.sketch.layer_of(*h)).unwrap_or_else(|| self.sketch.current_layer());
                    crate::widgets::card(ui, pal, Some("Commentaires"), |ui| props::comments(ui, pal, &mut self.project.comments, &layer));
                }
            });
        }
        let mut tui = ui.new_child(UiBuilder::new().max_rect(tabs).layout(egui::Layout::left_to_right(egui::Align::Center)));
        for t in props::SideTab::ALL {
            tui.selectable_value(&mut self.side_tab, t, t.label());
        }
    }

    /// Objets choisis modifiables et leur boîte (None et message s'il n'y en a pas).
    fn selection_box(&mut self, req: &mut Vec<Request>) -> Option<(Vec<makercraft_dao::sketch::doc::Handle>, [f64; 4])> {
        self.step = Step::Dessin;
        let sel = self.sketch.editable(&self.sketch.session.selection());
        match self.view2d.bbox_of(&self.sketch, &sel) {
            Some(b) if !sel.is_empty() => Some((sel, b)),
            _ => {
                req.push(Request::Status("Choisir d'abord les objets (clic ou rectangle dans la vue)".into()));
                None
            }
        }
    }

    /// Retourne la sélection sur place (miroir par son axe vertical ou horizontal, sans copie).
    fn flip(&mut self, horizontal: bool, req: &mut Vec<Request>) {
        let Some((sel, b)) = self.selection_box(req) else { return };
        let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let (p1, p2) = if horizontal { ([cx, b[1]], [cx, b[3]]) } else { ([b[0], cy], [b[2], cy]) };
        let hs: Vec<String> = sel.iter().map(|h| h.hex()).collect();
        if let Err(e) = self.sketch.session.execute("mirror", &serde_json::json!({ "handles": hs, "p1": p1, "p2": p2, "erase": true })) {
            req.push(Request::Status(e.to_string()));
        }
    }

    /// Met la sélection à l'échelle du brut sans la déformer, puis la centre dessus.
    fn fill_stock(&mut self, req: &mut Vec<Request>) {
        let Some((sel, b)) = self.selection_box(req) else { return };
        let s = self.stock_rect();
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let k = [(w, s[2] - s[0]), (h, s[3] - s[1])].iter().filter(|(a, _)| *a > 1e-9).map(|(a, t)| t / a).fold(f64::INFINITY, f64::min);
        if !k.is_finite() || k <= 0.0 {
            req.push(Request::Status("Sélection sans largeur ni hauteur".into()));
            return;
        }
        let c = cg((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let target = cg((s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0);
        let r = select_frame::Xform::Scale { base: c, factor: k }
            .execute(&mut self.sketch, &sel)
            .and_then(|()| select_frame::Xform::Move(cg(target.x - c.x, target.y - c.y)).execute(&mut self.sketch, &sel));
        match r {
            Ok(()) => req.push(Request::Status(format!("Sélection mise à l'échelle du brut (x {k:.3}) et centrée"))),
            Err(e) => req.push(Request::Status(e)),
        }
    }

    /// Boîte Étoile / Oblong : valeurs, centre (milieu du brut par défaut), puis Placer.
    fn shape_window(&mut self, ui: &mut Ui, req: &mut Vec<Request>) {
        let Some(mut d) = self.shape else { return };
        let mut open = true;
        let mut place = false;
        let mut cancel = false;
        let title = if d.star { "Étoile" } else { "Oblong" };
        egui::Window::new(title).collapsible(false).resizable(false).open(&mut open).show(ui.ctx(), |ui| {
            let row = |ui: &mut Ui, label: &str, v: &mut f64, min: f64, suffix: &str| {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(140.0, 20.0), egui::Label::new(label));
                    ui.add(egui::DragValue::new(v).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(min..=1e5).speed(0.1).max_decimals(3).suffix(suffix));
                });
            };
            if d.star {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(140.0, 20.0), egui::Label::new("Branches"));
                    ui.add(egui::DragValue::new(&mut d.branches).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(3..=64));
                });
                row(ui, "Rayon extérieur", &mut d.outer, 0.01, " mm");
                row(ui, "Rayon intérieur", &mut d.inner, 0.01, " mm");
            } else {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(140.0, 20.0), egui::Label::new("Longueur"));
                    ui.radio_value(&mut d.overall, true, "hors tout");
                    ui.radio_value(&mut d.overall, false, "entraxe");
                });
                row(ui, "Longueur", &mut d.length, 0.01, " mm");
                row(ui, "Largeur", &mut d.width, 0.01, " mm");
            }
            row(ui, "Rotation", &mut d.rot, -360.0, "°");
            row(ui, "Centre X", &mut d.cx, -1e5, " mm");
            row(ui, "Centre Y", &mut d.cy, -1e5, " mm");
            ui.label(egui::RichText::new("Posée sur le contour courant ; elle se déplace ensuite avec le cadre de sélection ou dans Propriétés.").size(12.0).weak());
            ui.horizontal(|ui| {
                if ui.button("Placer").clicked() {
                    place = true;
                }
                if ui.button("Annuler").clicked() {
                    cancel = true;
                }
            });
        });
        self.shape = Some(d);
        if place {
            let v = if d.star {
                makercraft_dao::shapes::star(d.branches, d.outer, d.inner, (d.cx, d.cy), d.rot)
            } else {
                makercraft_dao::shapes::oblong(d.length, d.width, d.overall, (d.cx, d.cy), d.rot)
            };
            match v.and_then(|v| self.sketch.add_closed_polyline(&v)) {
                Ok(h) => {
                    self.sketch.session.set_selection(h.into_iter().collect());
                    self.side_tab = props::SideTab::Props;
                    open = false;
                }
                Err(e) => req.push(Request::Status(e)),
            }
        }
        if !open || cancel || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.shape = None;
        }
    }

    /// Boîte des dégagements d'angle : rayon de la fraise, puis Appliquer.
    fn relief_window(&mut self, ui: &mut Ui, req: &mut Vec<Request>) {
        let Some((tbone, mut r)) = self.relief else { return };
        let mut go = None;
        egui::Modal::new(egui::Id::unique("degagements")).show(ui.ctx(), |ui| {
            ui.set_width(360.0);
            ui.label(egui::RichText::new(if tbone { "Dégagements T-bone" } else { "Dégagements dogbone" }).strong().size(15.0));
            ui.label("À chaque coin saillant des tracés fermés choisis (poche, trou, mortaise) : une boucle du diamètre de la fraise, pour que la pièce qui s'emboîte aille jusqu'au fond.");
            ui.horizontal(|ui| {
                ui.label("Rayon de la fraise");
                ui.add(egui::DragValue::new(&mut r).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.05..=25.0).speed(0.01).max_decimals(4).suffix(" mm"));
                ui.label(egui::RichText::new(format!("(Ø {})", (r * 2000.0).round() / 1000.0)).weak());
            });
            ui.horizontal(|ui| {
                if ui.button("Appliquer").clicked() {
                    go = Some(true);
                }
                if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    go = Some(false);
                }
            });
        });
        self.relief = Some((tbone, r));
        match go {
            Some(true) => {
                self.relief = None;
                let sel = self.sketch.editable(&self.sketch.session.selection());
                match self.sketch.relieve_corners(&sel, r, tbone) {
                    Ok(0) => req.push(Request::Status("Aucun coin à dégager : il faut des polylignes fermées sans arcs".into())),
                    Ok(n) => req.push(Request::Status(format!("{n} dégagement(s) ajouté(s)"))),
                    Err(e) => req.push(Request::Status(e)),
                }
            }
            Some(false) => self.relief = None,
            None => {}
        }
    }

    /// Confirmation avant de décomposer un réseau.
    fn explode_window(&mut self, ui: &mut Ui, req: &mut Vec<Request>) {
        if !self.explode_confirm {
            return;
        }
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("decomposer-reseau")).show(ui.ctx(), |ui| {
            ui.set_width(380.0);
            ui.label(egui::RichText::new("Décomposer le réseau ?").strong().size(15.0));
            ui.add_space(4.0);
            ui.label("Ses exemplaires deviennent des objets séparés : le réseau ne sera plus modifiable, et la forme d'origine ne le pilotera plus.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Décomposer").clicked() {
                    choice = Some(true);
                }
                if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    choice = Some(false);
                }
            });
        });
        match choice {
            Some(true) => {
                // explode_confirm reste vrai le temps de relancer la commande sans redemander
                self.draw_command("explode", req);
                self.explode_confirm = false;
            }
            Some(false) => self.explode_confirm = false,
            None => {}
        }
    }

    /// Boîte des cotes de la sélection, ouverte par Entrée (à la manière de Galaad).
    fn dims_window(&mut self, ui: &mut Ui, r2d: Rect, pal: &Palette, req: &mut Vec<Request>) {
        if !self.dims_open {
            return;
        }
        let sel = self.sketch.editable(&self.sketch.session.selection());
        let b = self.view2d.bbox_of(&self.sketch, &sel);
        let mut open = true;
        let mut close = false;
        egui::Window::new("Cotes de la sélection")
            .collapsible(false)
            .resizable(false)
            .default_pos(r2d.center() - vec2(150.0, 120.0))
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                ui.set_width(300.0);
                if let Some(m) = props::editor(ui, pal, &mut self.props, &mut self.sketch, &sel, b) {
                    req.push(Request::Status(m));
                }
                if ui.button("Fermer (Échap)").clicked() {
                    close = true;
                }
            });
        if !open || close || sel.is_empty() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dims_open = false;
        }
    }

    /// Trajets en usinage (avance) de tous les parcours actifs, en polylignes 3D.
    fn feed_lines(&mut self) -> Vec<Vec<[f64; 3]>> {
        let start = [0.0, 0.0, self.project.clearance()];
        let job = &self.apercu().job;
        job.groups.iter().flat_map(|g| g.ops.iter()).flat_map(|op| toolpaths::polylines(op, start)).filter(|(_, rapid)| !rapid).map(|(p, _)| p).collect()
    }

    fn scene3d(&mut self, pal: &Palette) -> Scene3 {
        let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
        let mut sc = Scene3::default();
        let s = self.project.stock.size;
        let (ox, oy) = toolpaths::stock_offset(&self.project);
        if matches!(self.step, Step::Machine | Step::Brut) {
            // course de la machine, placée pour que le brut soit à sa position sur la table (t132)
            let t = self.project.machine.travel;
            let [tx, ty] = self.project.stock.on_table(t);
            let (bx, by) = (ox - tx, oy - ty);
            let c = rgb(pal.weak);
            let rect = |z: f64| vec![[bx, by, z], [bx + t[0], by, z], [bx + t[0], by + t[1], z], [bx, by + t[1], z], [bx, by, z]];
            sc.lines.push(Line3 { points: rect(-s[2]), rgb: c, width: 1.5, on_top: false });
            if self.step == Step::Machine {
                sc.lines.push(Line3 { points: rect(t[2] - s[2]), rgb: c, width: 1.0, on_top: false });
                for (x, y) in [(bx, by), (bx + t[0], by), (bx + t[0], by + t[1]), (bx, by + t[1])] {
                    sc.lines.push(Line3 { points: vec![[x, y, -s[2]], [x, y, t[2] - s[2]]], rgb: c, width: 1.0, on_top: false });
                }
            }
        }
        // t266 : flèche du fil du bois sur le dessus du brut
        let fil = match self.project.stock.grain {
            makercraft_mkc::Grain::Aucun => None,
            makercraft_mkc::Grain::X => Some(([ox + s[0] * 0.2, oy + s[1] * 0.5], [ox + s[0] * 0.8, oy + s[1] * 0.5], [0.0, 1.0])),
            makercraft_mkc::Grain::Y => Some(([ox + s[0] * 0.5, oy + s[1] * 0.2], [ox + s[0] * 0.5, oy + s[1] * 0.8], [1.0, 0.0])),
        };
        if let Some((a, b, n)) = fil
            && matches!(self.step, Step::Brut | Step::Dessin)
        {
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]).max(1e-9);
            let (u, k) = ([d[0] / l, d[1] / l], (l * 0.12).min(8.0));
            let z = 0.1;
            let c = rgb(pal.warn);
            sc.lines.push(Line3 { points: vec![[a[0], a[1], z], [b[0], b[1], z]], rgb: c, width: 2.0, on_top: true });
            let pointe = |sgn: f64| [b[0] - u[0] * k + n[0] * k * 0.5 * sgn, b[1] - u[1] * k + n[1] * k * 0.5 * sgn, z];
            sc.lines.push(Line3 { points: vec![pointe(1.0), [b[0], b[1], z], pointe(-1.0)], rgb: c, width: 2.0, on_top: true });
        }
        let see_through = matches!(self.step, Step::Parcours | Step::Imbrication | Step::Cout | Step::Simulation | Step::Usinage);
        // étape Simulation : la matière restante (t062) à la place du brut plein
        let surface = if self.step == Step::Simulation { self.rejeu.surface() } else { None };
        if surface.is_none() {
            sc.boxes.push(Box3 { min: [ox, oy, -s[2]], max: [ox + s[0], oy + s[1], 0.0], rgb: [196, 160, 112], opacity: if self.piece.present() { 0.2 } else if see_through { 0.45 } else { 1.0 } });
        }
        sc.meshes = self.piece_meshes();
        sc.meshes.extend(surface);
        for c in &self.project.clamps {
            sc.boxes.push(Box3 { min: [c.x + ox, c.y + oy, 0.0], max: [c.x + ox + c.w, c.y + oy + c.h, c.height], rgb: rgb(pal.orange), opacity: 1.0 });
        }
        if self.step != Step::Machine {
            for p in self.sketch.all_contours(0.05) {
                let mut pts: Vec<[f64; 3]> = p.points.iter().map(|v| [v.x, v.y, 0.05]).collect();
                if p.closed
                    && let Some(f) = pts.first().copied()
                {
                    pts.push(f);
                }
                sc.lines.push(Line3 { points: pts, rgb: rgb(pal.blue), width: 1.6, on_top: true });
            }
        }
        if see_through {
            let start = [0.0, 0.0, self.project.clearance()];
            let rapids = self.show_rapids;
            let (feed_c, rapid_c, blue_c) = (rgb(pal.orange), rgb(pal.rapid), rgb(pal.blue));
            let built = self.apercu();
            for c in &built.copies {
                let mut pts: Vec<[f64; 3]> = c.points.iter().map(|v| [v.x, v.y, 0.05]).collect();
                if c.closed {
                    pts.extend(pts.first().copied());
                }
                sc.lines.push(Line3 { points: pts, rgb: blue_c, width: 1.0, on_top: true });
            }
            let job = &built.job;
            for op in job.groups.iter().flat_map(|g| g.ops.iter()) {
                for (pts, rapid) in toolpaths::polylines(op, start) {
                    if rapid && !rapids {
                        continue;
                    }
                    sc.lines.push(Line3 { points: pts, rgb: if rapid { rapid_c } else { feed_c }, width: if rapid { 1.0 } else { 1.6 }, on_top: false });
                }
            }
        }
        if self.origin_3d {
            // zéro pièce : X rouge, Y vert, Z bleu
            let k = (s[0].max(s[1]) * 0.12).clamp(5.0, 40.0);
            let a = k * 0.18;
            let axes: [([f64; 3], [f64; 3], [f64; 3], _); 3] = [
                ([k, 0.0, 0.0], [k - a, 0.0, 0.0], [0.0, a * 0.5, 0.0], pal.red),
                ([0.0, k, 0.0], [0.0, k - a, 0.0], [a * 0.5, 0.0, 0.0], pal.green),
                ([0.0, 0.0, k], [0.0, 0.0, k - a], [a * 0.5, 0.0, 0.0], pal.blue),
            ];
            for (end, back, side, c) in axes {
                sc.lines.push(Line3 { points: vec![[0.0, 0.0, 0.0], end], rgb: rgb(c), width: 2.0, on_top: true });
                // pointe de flèche (t311) : deux traits de biais vers l'origine
                for sg in [1.0, -1.0] {
                    let q = [back[0] + sg * side[0], back[1] + sg * side[1], back[2] + sg * side[2]];
                    sc.lines.push(Line3 { points: vec![end, q], rgb: rgb(c), width: 2.0, on_top: true });
                }
            }
            // rond du zéro pièce, à plat sur le dessus du brut
            let r = k * 0.14;
            let ring: Vec<[f64; 3]> = (0..=24).map(|i| {
                let t = std::f64::consts::TAU * i as f64 / 24.0;
                [r * t.cos(), r * t.sin(), 0.0]
            }).collect();
            sc.lines.push(Line3 { points: ring, rgb: rgb(pal.drawing), width: 2.0, on_top: true });
            sc.lines.push(Line3 { points: vec![[-r, 0.0, 0.0], [r, 0.0, 0.0]], rgb: rgb(pal.drawing), width: 1.4, on_top: true });
            sc.lines.push(Line3 { points: vec![[0.0, -r, 0.0], [0.0, r, 0.0]], rgb: rgb(pal.drawing), width: 1.4, on_top: true });
        }
        sc
    }
}

fn cg(x: f64, y: f64) -> makercraft_dao::sketch::cgeom::Vec2 {
    makercraft_dao::sketch::cgeom::Vec2::new(x, y)
}

fn project_clone(g: &Group) -> Group {
    Group { label: g.label, items: g.items.iter().map(clone_item).collect() }
}

fn view_clone(g: &Group) -> Group {
    project_clone(g)
}

fn clone_item(i: &Item) -> Item {
    Item {
        id: i.id,
        label: i.label,
        icon: i.icon,
        large: i.large,
        enabled: i.enabled,
        more: i.more,
        checked: i.checked,
        tone: i.tone,
        tip: i.tip.clone(),
        choices: i.choices.clone(),
        selected: i.selected,
        width: i.width,
        variants: i.variants.clone(),
        menu: i.menu,
        raised: i.raised,
        cell: i.cell,
        field: i.field.clone(),
    }
}

/// Le cache est toujours rempli juste avant : ce chemin n'est jamais pris.
fn empty_built() -> &'static toolpaths::Built {
    static EMPTY: std::sync::OnceLock<toolpaths::Built> = std::sync::OnceLock::new();
    EMPTY.get_or_init(toolpaths::Built::empty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_follow_the_making_order() {
        let labels: Vec<&str> = Step::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(labels, ["Machine", "Brut", "Dessin", "Outils", "Parcours", "Imbrication", "Coût", "Simulation", "Usinage"]);
        for s in Step::ALL {
            assert_eq!(Step::from_index(s.index()), s);
        }
        let c = Cnc::default();
        assert_eq!(c.ribbon().len(), Step::ALL.len());
    }

    #[test]
    fn new_project_is_clean_and_drawing_marks_it_dirty() {
        let mut c = Cnc::default();
        assert!(!c.dirty());
        let mut req = Vec::new();
        c.command("cnc.cmd.rectang", &mut req);
        for t in ["0,0", "50,30"] {
            if let Err(e) = c.sketch.session.cmdline(t) {
                panic!("{e}");
            }
        }
        assert!(c.dirty());
        assert!(c.fit_stock_to_drawing());
        assert!((c.project.stock.size[0] - 70.0).abs() < 1e-9);
    }

    #[test]
    fn tabs_are_edited_by_hand_from_the_automatic_ones() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.sketch.set_current_layer("Contour 1");
        for t in ["rectang", "20,20", "60,50"] {
            c.sketch.session.cmdline(t).unwrap_or_else(|e| panic!("{e}"));
        }
        c.step = Step::Parcours;
        let tp = c.modele_parcours(PathKind::ContourExterieur);
        c.poser_parcours(tp, None, &mut req);
        // une découpe extérieure garde des ponts d'office
        assert!(c.tab_marks().is_some());
        c.command("cnc.ponts", &mut req);
        assert!(c.tab_marks().is_none());
        c.command("cnc.ponts", &mut req);
        let n = c.tab_marks().map_or(0, |m| m.len());
        assert!(n >= 2);
        // loin de tout contour : rien ne change
        c.edit_tab(sketch_view::MarkEdit::Add(cg(40.0, 35.0), 1.0), &mut req);
        assert!(c.project.toolpaths[0].tabs.points.is_none());
        c.edit_tab(sketch_view::MarkEdit::Add(cg(33.0, 19.5), 1.0), &mut req);
        assert_eq!(c.tab_marks().map_or(0, |m| m.len()), n + 1);
        assert!(c.tab_marks().is_some_and(|m| m.iter().any(|p| (p.x - 33.0).abs() < 1e-6 && (p.y - 20.0).abs() < 1e-6)));
        c.edit_tab(sketch_view::MarkEdit::Remove(0), &mut req);
        assert_eq!(c.tab_marks().map_or(0, |m| m.len()), n);
        c.command("cnc.grille.remplir", &mut req);
        assert!(c.project.grid.count() > 1);
        c.command("cnc.grille.une", &mut req);
        assert_eq!(c.project.grid.count(), 1);
    }

    #[test]
    fn a_text_is_placed_on_its_own_contour() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.command("cnc.texte", &mut req);
        let Some((fenetres::Ouverte::Texte(mut t), _)) = c.fenetre.take() else { panic!("fenêtre") };
        assert!(makercraft_assistant_ui::Assistant::terminer(t.as_mut()).is_err());
        t.spec.text = "Zoé".into();
        assert!(makercraft_assistant_ui::Assistant::terminer(t.as_mut()).is_ok());
        c.poser_texte(*t, &mut req);
        assert_eq!(c.sketch.current_layer(), "Texte Zoé");
        assert!(c.sketch.contours("Texte Zoé", 0.01).len() >= 4);
        assert_eq!(c.dernier_texte.as_ref().map(|t| t.text.as_str()), Some("Zoé"));
    }

    #[test]
    fn a_box_sets_the_stock_and_its_cut() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.project.stock.size = [400.0, 300.0, 5.0];
        c.command("cnc.boite", &mut req);
        let Some((fenetres::Ouverte::Boite(mut b), _)) = c.fenetre.take() else { panic!("fenêtre") };
        assert_eq!(b.spec.thickness, 5.0);
        b.spec.thickness = 5.2;
        assert!(makercraft_assistant_ui::Assistant::terminer(b.as_mut()).is_ok());
        c.poser_boite(*b, &mut req);
        assert_eq!(c.project.stock.size[2], 5.2);
        assert_eq!(c.sketch.contours("Boîte", 0.01).iter().filter(|p| p.closed).count(), 6);
        let Some((fenetres::Ouverte::Parcours(p), _)) = &c.fenetre else { panic!("parcours") };
        assert_eq!((p.tp.kind, p.tp.depth, p.tp.layers.clone()), (PathKind::ContourExterieur, 5.2, vec!["Boîte".to_owned()]));
        assert!(p.tp.tabs.enabled && p.tp.relief.kind != makercraft_mkc::ReliefKind::Aucun);
    }

    #[test]
    fn nesting_places_copies_without_copying_the_drawing() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.command("cnc.imbrication", &mut req);
        assert!(c.fenetre.is_none() && req.len() == 1);
        c.project.stock.size = [300.0, 200.0, 5.0];
        let l = [(500.0, 0.0), (560.0, 0.0), (560.0, 15.0), (515.0, 15.0), (515.0, 50.0), (500.0, 50.0)];
        let t = makercraft_dao::text::Stroke { points: l.iter().map(|p| makercraft_geom::Vec2::new(p.0, p.1)).collect(), closed: true };
        c.sketch.add_strokes("essai", "Pièce", &[t]).unwrap_or_else(|e| panic!("{e}"));
        c.creer_parcours(PathKind::ContourExterieur);
        c.fenetre = None;
        let mut tp = c.modele_parcours(PathKind::ContourExterieur);
        tp.layers = vec!["Pièce".to_owned()];
        tp.tabs.points = Some(vec![[510.0, 0.0]]);
        c.project.toolpaths = vec![tp];
        c.step = Step::Imbrication;
        c.command("cnc.imbrication", &mut req);
        let Some((fenetres::Ouverte::Imbrication(mut i), _)) = c.fenetre.take() else { panic!("fenêtre") };
        assert!(makercraft_assistant_ui::Assistant::terminer(i.as_mut()).is_err());
        i.quantite = 5;
        // rangées imposées : rangement immédiat
        i.rangees = Some(2);
        i.lancer();
        assert!(!i.en_calcul() && makercraft_assistant_ui::Assistant::terminer(i.as_mut()).is_ok());
        // un réglage changé demande un nouveau calcul
        i.quantite = 6;
        assert!(makercraft_assistant_ui::Assistant::terminer(i.as_mut()).is_err());
        i.quantite = 5;
        assert!(makercraft_assistant_ui::Assistant::terminer(i.as_mut()).is_ok());
        c.poser_imbrication(&i, &mut req);
        // le dessin n'est pas recopié : une pièce dans le dessin, quatre copies posées
        assert_eq!(c.sketch.contours("Pièce", 0.01).len(), 1);
        assert_eq!((c.project.grid.placed.len(), c.project.grid.count()), (4, 5));
        assert_eq!(c.step, Step::Imbrication, "on reste dans l'onglet");
        let (b, s) = (c.sketch.bounds(), c.stock_rect());
        assert!(b.min.x > s[0] && b.min.y > s[1] && b.max.x < s[2] && b.max.y < s[3], "{b:?} {s:?}");
        // le point posé à la main suit le dessin
        let p = c.project.toolpaths[0].tabs.points.clone().unwrap_or_default();
        assert!((p[0][0] - 10.0 - b.min.x).abs() < 1e-6 && (p[0][1] - b.min.y).abs() < 1e-6, "{p:?} {b:?}");
        let w = c.apercu().job.warnings.clone();
        assert!(w.iter().all(|w| !w.contains("dépassent")), "{w:?}");
        assert!(c.sketch.session.undo().is_ok());
        assert_eq!(c.sketch.contours("Pièce", 0.01).len(), 1);
        // calcul au plus serré, sans rotation par défaut
        i.rangees = None;
        i.lancer();
        while i.en_calcul() {
            std::thread::sleep(std::time::Duration::from_millis(50));
            i.relever();
        }
        assert!(makercraft_assistant_ui::Assistant::terminer(i.as_mut()).is_ok());
        c.poser_imbrication(&i, &mut req);
        assert_eq!(c.project.grid.count(), 5);
        assert!(c.project.grid.placed.iter().all(|q| q.angle.abs() < 1e-9));
    }

    #[test]
    fn a_copy_turns_moves_and_goes_away() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.project.stock.size = [400.0, 300.0, 5.0];
        let l = [(10.0, 10.0), (70.0, 10.0), (70.0, 30.0), (10.0, 30.0)];
        let t = makercraft_dao::text::Stroke { points: l.iter().map(|p| makercraft_geom::Vec2::new(p.0, p.1)).collect(), closed: true };
        c.sketch.add_strokes("essai", "Pièce", &[t]).unwrap_or_else(|e| panic!("{e}"));
        let mut tp = c.modele_parcours(PathKind::ContourExterieur);
        tp.layers = vec!["Pièce".to_owned()];
        c.project.toolpaths = vec![tp];
        c.project.grid.columns = 3;
        c.step = Step::Imbrication;
        let avant = c.poignees();
        assert_eq!(avant.len(), 2);
        // tourner fige la grille en copies posées, autour du centre de la copie
        c.angle_copie(0, 90.0);
        assert_eq!((c.project.grid.placed.len(), c.project.grid.columns), (2, 1));
        assert!((c.project.grid.placed[0].angle - 90.0).abs() < 1e-9);
        let apres = c.poignees();
        assert!((apres[0] - avant[0]).length() < 1e-6, "{apres:?} {avant:?}");
        assert_eq!(c.copie_sous(apres[0]), Some(0));
        c.tourner_copie(0, 300.0);
        assert!((c.project.grid.placed[0].angle - 30.0).abs() < 1e-9);
        c.deplacer_copie(1, makercraft_geom::Vec2::new(200.0, 150.0));
        assert!((c.poignees()[1] - makercraft_geom::Vec2::new(200.0, 150.0)).length() < 1e-6);
        c.retirer_copie(0, &mut req);
        assert_eq!(c.project.grid.count(), 2);
        c.command("cnc.grille.une", &mut req);
        assert!(c.project.grid.placed.is_empty() && c.project.grid.count() == 1);
    }

    #[test]
    fn the_machine_is_chosen_in_a_window() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.command("cnc.machine.choisir", &mut req);
        assert!(c.fenetre.is_some() && c.step == Step::Machine, "{:?}", req.len());
        c.prendre_machine("genmitsu-3018-pro", &mut req);
        assert_eq!((c.project.machine.tooldb_id.as_str(), c.project.machine.travel), ("genmitsu-3018-pro", [300.0, 180.0, 45.0]));
        // un modèle courant garde les courses du projet
        c.prendre_machine("defonceuse", &mut req);
        assert_eq!((c.project.machine.tooldb_id.as_str(), c.project.machine.travel), ("defonceuse", [300.0, 180.0, 45.0]));
    }

    #[test]
    fn the_machine_step_lists_tools_with_the_speeds_of_the_material() {
        let dir = std::env::temp_dir().join(format!("makercraft-table-outils-{}", std::process::id()));
        let mut c = Cnc { tooldb: Some(ToolDb::open(&dir).map_err(|e| e.to_string())), ..Cnc::default() };
        assert!(!c.cube_courses && !c.banque_depliee, "cube des courses et reste de la banque : repliés au départ");
        c.project.machine.tooldb_id = "genmitsu-3018-pro".into();
        c.project.stock.material.clear();
        let t = c.table_outils().clone();
        assert!(t.erreur.is_none() && !t.lignes.is_empty());
        assert!(t.lignes.iter().all(|(_, o)| o.coupe.is_none() && !o.sans_pince));
        assert!(t.lignes.windows(2).all(|w| w[0].0 <= w[1].0), "magasin, profil, puis banque");
        // la matière choisie à l'étape Machine est celle du brut : le tableau se relit
        let bois = c.tooldb().and_then(|db| db.materials().map_err(|e| e.to_string())).unwrap_or_default().into_iter().find(|m| m.0.contains("bois")).map(|m| m.0).unwrap_or_default();
        c.project.stock.material = bois;
        let t = c.table_outils();
        assert!(!t.lignes.is_empty() && t.lignes.iter().all(|(_, o)| o.coupe.is_some()), "les outils sans vitesses pour la matière sont écartés");
        c.tooldb = None;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_project_starts_on_the_machine_of_the_workshop() {
        let dir = std::env::temp_dir().join(format!("makercraft-machine-defaut-{}", std::process::id()));
        let mut c = Cnc { tooldb: Some(ToolDb::open(&dir).map_err(|e| e.to_string())), ..Cnc::default() };
        let premier = c.tooldb().and_then(|db| db.profiles().map_err(|e| e.to_string())).ok().and_then(|v| v.into_iter().next());
        assert!(c.machine_auto && c.project.machine.tooldb_id.is_empty());
        c.machine_de_l_atelier();
        if let Some(p) = premier {
            assert_eq!((c.project.machine.tooldb_id.as_str(), c.project.machine.name.as_str()), (p.id.as_str(), p.name.as_str()));
        }
        assert!(!c.dirty(), "le projet neuf ne passe pas pour modifié");
        c.tooldb = None;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_click_changes_the_relief_of_one_corner() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.sketch.set_current_layer("Contour 1");
        for t in ["rectang", "20,20", "60,50"] {
            c.sketch.session.cmdline(t).unwrap_or_else(|e| panic!("{e}"));
        }
        c.step = Step::Parcours;
        let tp = c.modele_parcours(PathKind::Poche);
        c.poser_parcours(tp, None, &mut req);
        assert!(c.tab_marks().is_none());
        c.command("cnc.coins", &mut req);
        assert_eq!(c.tab_marks().map_or(0, |m| m.len()), 4);
        c.edit_tab(sketch_view::MarkEdit::Click(2), &mut req);
        let r = &c.project.toolpaths[0].relief;
        assert_eq!((r.kind, r.corners.len()), (makercraft_mkc::ReliefKind::Aucun, 1));
        assert_eq!(r.corners[0].1, makercraft_mkc::ReliefKind::Diagonal);
    }

    #[test]
    fn one_start_per_contour_is_kept() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.sketch.set_current_layer("Contour 1");
        for t in ["rectang", "20,20", "60,50"] {
            c.sketch.session.cmdline(t).unwrap_or_else(|e| panic!("{e}"));
        }
        c.step = Step::Parcours;
        let tp = c.modele_parcours(PathKind::ContourExterieur);
        c.poser_parcours(tp, None, &mut req);
        c.command("cnc.departs", &mut req);
        assert_eq!(c.tab_marks().map_or(0, |m| m.len()), 1);
        for x in [25.0, 27.0] {
            c.edit_tab(sketch_view::MarkEdit::Add(cg(x, 20.2), 1.0), &mut req);
            assert_eq!(c.project.toolpaths[0].lead.starts.len(), 1);
        }
        assert!(c.tab_marks().is_some_and(|m| m.len() == 1 && (m[0].x - 27.0).abs() < 0.5 && (m[0].y - 20.0).abs() < 0.01));
        c.edit_tab(sketch_view::MarkEdit::Remove(0), &mut req);
        assert!(c.project.toolpaths[0].lead.starts.is_empty());
    }

    #[test]
    fn path_changes_can_be_undone() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.step = Step::Parcours;
        for k in [PathKind::ContourExterieur, PathKind::Poche] {
            let tp = c.modele_parcours(k);
            c.poser_parcours(tp, None, &mut req);
        }
        // la poche passe avant le détourage
        let names = |c: &Cnc| c.project.toolpaths.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&c), ["Poche 1", "Contour extérieur 1"]);
        assert_eq!(c.selected_path, Some(0));
        assert_eq!(c.project.tools.len(), 1);
        c.supprimer_parcours(0, &mut req);
        assert_eq!(names(&c), ["Contour extérieur 1"]);
        c.command("cnc.annuler", &mut req);
        assert_eq!(names(&c), ["Poche 1", "Contour extérieur 1"]);
        c.command("cnc.annuler", &mut req);
        c.command("cnc.annuler", &mut req);
        assert!(c.project.toolpaths.is_empty() && c.project.tools.is_empty());
        c.command("cnc.retablir", &mut req);
        assert_eq!(names(&c), ["Contour extérieur 1"]);
        // à l'étape Dessin, Annuler reste celui du dessin
        c.step = Step::Dessin;
        c.command("cnc.annuler", &mut req);
        assert_eq!(c.project.toolpaths.len(), 1);
    }

    #[test]
    fn each_path_type_opens_its_assistant() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.command("cnc.parcours.poche", &mut req);
        assert!(c.fenetre.is_some() && c.project.toolpaths.is_empty() && c.step == Step::Parcours);
    }
}
