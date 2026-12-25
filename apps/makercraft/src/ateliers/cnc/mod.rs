//! Atelier CNC (fraisage 2,5D), de la machine à l'usinage. Les onglets du ruban suivent la
//! chronologie : Machine > Brut > Dessin > Outils > Parcours > Simulation > Usinage.
//!
//! La fenêtre : à gauche le panneau de l'étape, puis le dessin 2D (moteur de CadCraft :
//! un calque = un contour) et, à droite, la vue 3D en lecture seule (rendu SolidCraft), ou à
//! l'étape Machine le tableau des outils que la machine peut prendre.
//! Le projet s'enregistre en `.mkc` : dessin CadCraft (DXF ou DWG), modèle SolidCraft (.sc)
//! et données MakerCraft (machine, brut, brides, parcours).

mod arbre;
mod bridage;
mod calcul;
mod cote;
mod cout;
mod echanges;
mod ecriture;
mod externes;
mod fenetres;
mod fond;
mod forme;
mod gadgets;
mod marqueterie;
mod piece2d;
mod relief3d;
mod gamme;
mod imbrication;
mod import_c2d;
mod matieres;
mod modeles;
mod onglets;
mod outillage;
mod panels;
mod plateau;
mod props;
mod securite;
mod serie;
mod select_frame;
mod simulation;
pub mod sketch_view;
mod table_outils;
mod texte;
pub mod toolpaths;
mod importer;
mod verif;
pub mod view3d;

use makercraft_assistant_ui::champs::Unite as _;
use std::path::{Path, PathBuf};

use eframe::egui::{self, CornerRadius, Rect, ScrollArea, Sense, Ui, UiBuilder, pos2, vec2};
use makercraft_langue::{t, tc, tf, unites};
use makercraft_assistant_parcours::OutilDispo;
use makercraft_cao::view3d::{Box3, Line3, Scene3};
use makercraft_dao::Sketch;
use makercraft_mkc::{MkcFile, PathKind, Project, Toolpath};
use makercraft_tooldb::ToolDb;

use crate::fichiers_charly::{EXTENSIONS, Lecteur};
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
    /// Mémoriser le format des programmes de chaque machine (t088).
    Sorties(Sorties),
    /// Machines dont le G-code s'écrit en pouces, à retenir dans les préférences.
    SortiesPouces(std::collections::BTreeSet<String>),
    /// Machines sans arcs dans le G-code et finesse de leurs segments, à retenir dans les préférences.
    SortiesSegments(std::collections::BTreeMap<String, f64>),
}

/// Format des programmes, par nom de machine.
pub type Sorties = std::collections::BTreeMap<String, makercraft_cam::gcode::Dialect>;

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
    pub const ALL: [Step; 9] =
        [Step::Machine, Step::Brut, Step::Dessin, Step::Outils, Step::Parcours, Step::Imbrication, Step::Cout, Step::Simulation, Step::Usinage];

    pub fn label(self) -> &'static str {
        match self {
            Self::Machine => t!("Machine"),
            Self::Brut => t!("Brut"),
            Self::Dessin => t!("Dessin"),
            Self::Outils => t!("Outils"),
            Self::Parcours => t!("Parcours"),
            Self::Imbrication => t!("Imbrication"),
            Self::Cout => t!("Coût"),
            Self::Simulation => t!("Simulation"),
            Self::Usinage => t!("Usinage"),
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
        (t!("Tout ce que MakerCraft ouvre"), vec!["mkc", "dxf", "dwg", "step", "stp", "sc", "c2d", "svg", "nc", "gcode", "ngc", "tap"]),
        (t!("Projet MakerCraft"), vec!["mkc"]),
        (t!("Projet Carbide Create"), vec!["c2d"]),
        (t!("Dessin CadCraft (DXF, DWG)"), vec!["dxf", "dwg"]),
        (t!("Dessin SVG"), vec!["svg"]),
        (t!("Pièce 3D (STEP, SolidCraft)"), vec!["step", "stp", "sc"]),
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
    /// Révision du dessin vérifiée.
    verif_revision: u64,
    /// Derniers contrôles de sécurité (lot 4) : pour quel projet, sur un calcul fini ou non.
    planeite: bridage::Planeite,
    nid: bridage::Nid,
    fichiers: externes::Fichiers,
    etroits_faits: Option<(calcul::Cle, Vec<securite::Etroit>)>,
    controles_faits: Option<(calcul::Cle, bool, Vec<securite::Controle>)>,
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
    /// Sortie ISO pour GPilote (t164) : Z0 sur le martyr plutôt que sur le dessus du brut.
    pub(crate) charly_z0_martyr: bool,
    /// Interface Charly installée : lit les `.cao`, `.fao`, `.pcb` et écrit les `.pcb`.
    pub(crate) lecteur: Option<Lecteur>,
    /// Format des programmes retenu pour chaque machine.
    sorties: Sorties,
    /// Machines dont le G-code s'écrit en pouces (G20).
    sorties_pouces: std::collections::BTreeSet<String>,
    /// Machines dont les courbes s'écrivent en petits segments, avec leur finesse (mm).
    sorties_segments: std::collections::BTreeMap<String, f64>,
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
    derniere_touche: Option<makercraft_dao::lutherie::Fretboard>,
    /// Contour en cours de renommage : (ancien nom, saisie).
    pub(crate) renaming: Option<(String, String)>,
    /// Contour à supprimer, en attente de confirmation.
    pub(crate) delete_contour: Option<String>,
    /// Contour courant à rétablir après une ligne de construction ou une cote.
    restore_layer: Option<String>,
    /// Commande de réseau lancée par ses invites : nombre de réseaux avant elle, pour choisir le
    /// nouveau réseau à la fin (ses paramètres s'affichent alors dans Propriétés).
    arrays_before: Option<usize>,
    /// Commande de dessin répétée jusqu'à Échap (double clic dans le ruban).
    verrou: Option<String>,
    /// Commande à fenêtre (texte, étoile, parcours...) rouverte après chaque validation.
    verrou_fenetre: Option<String>,
    /// Trajectoires montrées à l'étape Simulation (cachées d'office : elles couvrent la matière).
    montrer_trajets: bool,
    /// Rayon et chanfrein des prochains rectangles à coins cassés (mm).
    coins: [f64; 2],
    /// Rectangle à coins cassés en cours : rang dans `coins`, objets du dessin avant lui.
    coins_en_cours: Option<(usize, usize)>,
    /// Boîte des dégagements d'angle : (T-bone, rayon de la fraise).
    relief: Option<(bool, f64)>,
    /// Relief 3D déjà mis en triangles : hauteurs, épaisseur du brut, surface.
    relief_vu: Option<(std::sync::Arc<Vec<f32>>, f64, makercraft_cao::view3d::Mesh3)>,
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
    /// Onglets de la bande latérale : un par carte de réglages de l'étape.
    onglets: onglets::Onglets,
    /// Ce que le groupe « Montrer » de l'étape Brut retire des deux vues (t290) : table, brut, brides,
    /// dessin, martyr.
    hors3d: [bool; 5],
    /// Tableau de l'étape Machine : « Reste de la banque » déplié (replié au départ).
    pub(crate) banque_depliee: bool,
    /// Projet neuf : prendre la machine de l'atelier au premier affichage (la banque n'est pas
    /// ouverte avant).
    machine_auto: bool,
    /// Mode élève : outils ouverts aux élèves seulement, fiches non modifiables.
    eleve: bool,
    /// Dossier commun des modèles du prof.
    pub modeles_prof: Option<PathBuf>,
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
            verif_revision: 0,
            planeite: bridage::Planeite::default(),
            nid: bridage::Nid::default(),
            fichiers: externes::Fichiers::default(),
            etroits_faits: None,
            controles_faits: None,
            fiches_reglages: makercraft_fiches::Reglages::default(),
            gamme_voulue: false,
            gabarit_voulu: false,
            apercu_doc: None,
            view3d: View3d::default(),
            split: 0.55,
            selected_path: None,
            selected_clamp: None,
            show_rapids: false,
            charly_z0_martyr: false,
            lecteur: None,
            sorties: Sorties::new(),
            sorties_pouces: Default::default(),
            sorties_segments: Default::default(),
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
            derniere_touche: None,
            renaming: None,
            delete_contour: None,
            restore_layer: None,
            arrays_before: None,
            verrou: None,
            verrou_fenetre: None,
            montrer_trajets: false,
            coins: [5.0, 5.0],
            coins_en_cours: None,
            relief: None,
            relief_vu: None,
            history: false,
            fenetre: None,
            historique: fenetres::Historique::default(),
            fiches: None,
            table: None,
            cube_courses: false,
            onglets: onglets::Onglets::default(),
            hors3d: [false; 5],
            banque_depliee: false,
            machine_auto: true,
            eleve: false,
            modeles_prof: None,
            assistants: makercraft_assistant_ui::Reglages::default(),
        }
    }
}

fn doc_key(s: &Sketch) -> usize {
    s.session.state().map_or(0, |st| std::sync::Arc::as_ptr(&st.doc) as usize)
}

impl Cnc {
    pub fn file_name(&self) -> Option<String> {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| t!("Sans titre.mkc").to_owned(), |n| n.to_string_lossy().into_owned());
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
            None => Err(t!("banque d'outils indisponible").into()),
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
        *self = Self {
            tooldb: self.tooldb.take(),
            split: self.split,
            keep_gcode: self.keep_gcode,
            sorties: std::mem::take(&mut self.sorties),
            sorties_pouces: std::mem::take(&mut self.sorties_pouces),
            sorties_segments: std::mem::take(&mut self.sorties_segments),
            lecteur: self.lecteur.take(),
            eleve: self.eleve,
            modeles_prof: self.modeles_prof.take(),
            fiches_reglages: std::mem::take(&mut self.fiches_reglages),
            ..Self::default()
        };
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
        bridage::reprendre_table(&mut self.project);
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
                    tf!("{name} ouvert (ancien format, converti ; l'original sera gardé en {name}.v1 au prochain enregistrement)")
                } else {
                    tf!("{name} ouvert")
                };
                if stale {
                    msg.push_str(t!(" - le G-code rangé dans le projet est périmé (parcours modifiés depuis)"));
                }
                if !f.warnings.is_empty() {
                    msg.push_str(&tf!(" - attention : {}", f.warnings.join(" ; ")));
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
                Ok(tf!(
                    "Dessin {} importé dans un nouveau projet",
                    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                ))
            }
            "step" | "stp" | "sc" => self.open_step(path),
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
            _ => Err(tf!("format non pris en charge ici : .{ext}")),
        }
    }

    fn save(&mut self, ask: bool, req: &mut Vec<Request>) {
        let path = match (&self.path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let Some(mut p) = rfd::FileDialog::new()
                    .set_title(t!("Enregistrer le projet"))
                    .add_filter(t!("Projet MakerCraft"), &["mkc"])
                    .set_file_name("projet.mkc")
                    .save_file()
                else {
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
                req.push(Request::Status(tf!("Projet enregistré : {}", path.display())));
                req.push(Request::Recent(path));
            }
            Err(e) => req.push(Request::Status(tf!("Échec de l'enregistrement : {e}"))),
        }
    }

    /// Contenu du .mkc à écrire (enregistrement et copies automatiques).
    fn project_file(&mut self) -> Result<MkcFile, String> {
        let drawing = self.sketch.to_bytes(&self.drawing_name).map_err(|e| tf!("Dessin non écrit : {e}"))?;
        let gcode = if self.keep_gcode { self.gcode_for_project() } else { None };
        Ok(MkcFile {
            project: self.project.clone(),
            drawing: Some((self.drawing_name.clone(), drawing)),
            model: self.model.clone(),
            piece: self.piece.step.clone(),
            extra: self.mkc_extra.clone(),
            gcode,
            fond: self.fond.fichier.clone(),
            ..MkcFile::default()
        })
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

    /// Projet ouvert, au format .mkc, sans l'enregistrer.
    pub fn octets(&mut self) -> Result<Vec<u8>, String> {
        self.project_file()?.to_bytes().map_err(|e| e.to_string())
    }

    /// Projet à remettre au prof, avec ce que sa file d'attente affiche.
    pub fn travail(&mut self) -> Result<crate::classe::Travail, String> {
        if self.sketch.objects() == 0 {
            return Err(t!("Rien à remettre : le dessin est vide").into());
        }
        let contenu = self.octets()?;
        let job = self.job().clone();
        let start = makercraft_geom::Vec3::new(0.0, 0.0, job.heights.safe_z);
        let duree_s = makercraft_cam::stats(job.groups.iter().flat_map(|g| &g.ops).flat_map(|o| o.moves()), start).seconds;
        let depot = makercraft_classe::depot::Depot {
            projet: self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            duree_s,
            machine: self.project.machine.name.clone(),
            matiere: self.project.stock.material.clone(),
            outils: outillage::de_la_piece(&self.project).into_iter().map(|t| t.name).collect(),
            ..Default::default()
        };
        Ok(crate::classe::Travail { contenu, depot })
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
        Ok(tf!("Copie automatique de {} reprise : enregistrez pour la garder", r.name()))
    }

    /// G-code à ranger dans le projet : refait à partir des parcours ; s'il ne peut pas l'être
    /// (passage dans une bride), l'ancien est gardé et sera signalé périmé.
    fn gcode_for_project(&mut self) -> Option<makercraft_mkc::Gcode> {
        let job = self.job().clone();
        let (project, _) = self.projet_deplie();
        if job.groups.is_empty() || !project.grid.externes.is_empty() || !toolpaths::clamp_hits(&project, &job).is_empty() {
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

    /// Brut vu dans le dessin, quel que soit le montage affiché.
    fn stock_rect(&self) -> [f64; 4] {
        let (ox, oy) = toolpaths::Montage::de(&self.project).coin_dessin();
        let s = self.project.stock.size;
        [ox, oy, ox + s[0], oy + s[1]]
    }

    /// Rubrique d'aide : la commande de dessin en cours si elle a sa section, sinon l'étape.
    pub fn help_topic(&self) -> String {
        if self.step == Step::Dessin
            && let Some(r) = &self.sketch.session.running
        {
            let t = format!("{}{}", crate::aide::COMMANDE, r.id.to_lowercase());
            if crate::aide_contexte::markdown(&t).is_some() {
                return t;
            }
        }
        format!("cnc.{}", self.step.label().to_lowercase())
    }

    /// Lance une commande de dessin de CadCraft (la commande en cours est annulée).
    fn draw_command(&mut self, name: &str, req: &mut Vec<Request>) {
        self.step = Step::Dessin;
        self.history = false;
        if self.verrou.as_deref().is_some_and(|v| v != name) {
            self.verrou = None;
        }
        // points de construction : la commande des points multiples, sur le contour Construction
        let (name, construction) = match name.strip_suffix(".construction") {
            Some("point") => ("point.multiple", true),
            _ => (name, false),
        };
        // rectangle simple, chanfreiné ou à coins arrondis : CadCraft part du dernier mode d'un
        // rectangle. On y pose la valeur voulue, réglable dans la barre de commande : deux clics
        // suffisent, sans question avant le premier coin
        self.coins_en_cours = None;
        let name = match name {
            "rectang" | "rectang.chamfer" | "rectang.fillet" => {
                let m = &mut self.sketch.session.last_used.rectang;
                m.chamfer = (0.0, 0.0);
                m.fillet = 0.0;
                match name {
                    "rectang.fillet" => {
                        m.fillet = self.coins[0];
                        self.coins_en_cours = Some((0, self.sketch.objects()));
                    }
                    "rectang.chamfer" => {
                        m.chamfer = (self.coins[1], self.coins[1]);
                        self.coins_en_cours = Some((1, self.sketch.objects()));
                    }
                    _ => {}
                }
                "rectang"
            }
            _ => name,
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
            Some(t!("Construction"))
        } else if name.starts_with("dim") {
            Some(t!("Cotes"))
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
                    req.push(Request::Status(t!("Réseau créé : colonnes, rangées et pas se règlent dans Propriétés").into()));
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
        }
    }

    /// Double clic sur un outil de dessin : il se relance après chaque tracé, jusqu'à Échap.
    pub fn verrouiller(&mut self, id: &str, req: &mut Vec<Request>) {
        // une commande qui s'exécute d'un coup (décomposer...) n'a rien à répéter
        if let Some(name) = id.strip_prefix("cnc.cmd.")
            && self.sketch.session.running.is_some()
        {
            self.verrou = Some(name.to_owned());
            req.push(Request::Status(t!("Outil verrouillé : il se répète jusqu'à Échap").into()));
        } else if REPETABLES.contains(&id) && (self.fenetre.is_some() || self.shape.is_some()) {
            self.verrou_fenetre = Some(id.to_owned());
            req.push(Request::Status(t!("Commande verrouillée : sa fenêtre revient après chaque validation, jusqu'à Annuler ou Échap").into()));
        }
    }

    /// Suite d'une fenêtre fermée : rouverte si sa commande est verrouillée et qu'elle a été validée.
    fn suite_fenetre(&mut self, validee: bool, req: &mut Vec<Request>) {
        let Some(id) = self.verrou_fenetre.clone() else { return };
        // une autre fenêtre a pris la suite, ou l'étape a changé : on ne s'impose pas
        if validee && self.fenetre.is_none() && self.shape.is_none() {
            self.command(&id, req);
        }
        if !validee || (self.fenetre.is_none() && self.shape.is_none()) {
            self.verrou_fenetre = None;
        }
    }

    /// Suite d'une commande de dessin finie : coins trop grands signalés, outil verrouillé relancé.
    fn suite_commande(&mut self, req: &mut Vec<Request>) {
        if self.sketch.session.running.is_some() {
            return;
        }
        if let Some((i, avant)) = self.coins_en_cours.take()
            && self.sketch.objects() > avant
            && self.sketch.all_contours(0.05).last().is_some_and(|c| c.points.len() <= 4)
        {
            let quoi = [t!("Rayon"), t!("Chanfrein")][i];
            req.push(Request::Status(tf!("{quoi} de {} mm trop grand pour ce rectangle : coins laissés droits", makercraft_langue::decimale(&self.coins[i].to_string()))));
        }
        if let Some(name) = self.verrou.clone() {
            // objets suivants à choisir : on ne repart pas de la sélection précédente
            self.sketch.session.set_selection(Vec::new());
            if sketch_view::Reprises::concerne(&name) {
                self.view2d.reprises.tour();
            }
            self.draw_command(&name, req);
            if self.sketch.session.running.is_none() {
                self.verrou = None;
            }
        }
    }

    /// Change le rayon ou le chanfrein du rectangle en cours, sans perdre son premier coin.
    fn changer_coins(&mut self, v: f64, req: &mut Vec<Request>) {
        let Some((i, _)) = self.coins_en_cours else { return };
        self.coins[i] = v.max(0.1);
        let premier = self.sketch.session.current_prompt().and_then(|p| p.base);
        self.draw_command(["rectang.fillet", "rectang.chamfer"][i], req);
        if let Some(p) = premier
            && let Err(e) = self.sketch.session.input(makercraft_dao::sketch::engine::Input::Point(p))
        {
            req.push(Request::Status(e.to_string()));
        }
    }

    /// Parcours de départ pour un type : calque courant, profondeur habituelle, ponts de la machine.
    fn modele_parcours(&mut self, kind: PathKind) -> Toolpath {
        let n = self.project.toolpaths.iter().filter(|t| t.kind == kind).count() + 1;
        let mut tp = Toolpath { name: format!("{} {n}", kind.label()), kind, layers: vec![self.sketch.current_layer()], ..Toolpath::default() };
        let usuelle = makercraft_assistant_parcours::profondeur_usuelle(kind, self.project.stock.size[2]);
        tp.depth = match (&self.project.relief, kind) {
            (Some(c), PathKind::Relief3d) => c.depth(),
            _ => usuelle,
        };
        if matches!(kind, PathKind::Surfacage | PathKind::Relief3d) {
            tp.layers.clear();
        }
        // une pièce détourée reste tenue par ses ponts ; sans conseil, leurs cotes sont celles de la machine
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
                self.retenir_suivi(t!("dégagements d'angle"));
                let kind = self.project.toolpaths[i].relief.next([c.x, c.y]);
                req.push(Request::Status(tf!("Dégagement de ce coin : {}", kind.label().to_lowercase())));
            }
            return;
        }
        let (Some(i), Some(mut marks)) = (self.cutout_selected(), self.tab_marks()) else { return };
        let snap = |p: makercraft_dao::sketch::cgeom::Vec2| {
            toolpaths::snap_to_contours(&self.sketch, &self.project.toolpaths[i], makercraft_geom::Vec2::new(p.x, p.y))
        };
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
            let mut v: Vec<[f64; 2]> =
                self.project.toolpaths[i].lead.starts.iter().copied().filter(|s| contour(makercraft_geom::Vec2::new(s[0], s[1])) != place).collect();
            v.extend(pris.map(|q| [q.x, q.y]));
            self.retenir_suivi(t!("point de départ"));
            self.project.toolpaths[i].lead.starts = v;
            req.push(Request::Status(if pris.is_some() {
                t!("Point de départ choisi").to_owned()
            } else {
                t!("Point de départ choisi d'office").to_owned()
            }));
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
        req.push(Request::Status(tf!("{n} pont(s), placés à la main")));
    }

    /// Autant de copies que le brut en contient à partir de la place du dessin.
    pub(crate) fn fill_plate(&mut self) -> String {
        let project = self.project.clone();
        let (columns, rows) = toolpaths::layout(&project, &self.sketch).fill(&project);
        self.retenir(t!("copies sur la plaque"));
        self.project.grid.columns = columns;
        self.project.grid.rows = rows;
        self.project.grid.removed.clear();
        self.project.grid.placed.clear();
        self.copie = None;
        match self.project.grid.count() {
            1 => t!("Pas de place pour une autre pièce à droite ou au-dessus du dessin").to_owned(),
            n => tf!("{n} pièces sur la plaque ({columns} x {rows})"),
        }
    }

    // ------------------------------------------------------------------ ruban

    /// Onglets du ruban : un par étape, dans l'ordre.
    pub fn ribbon(&self) -> Vec<Tab> {
        let busy = self.sketch.session.running.is_some();
        let (undo, redo) = self.historique.peut();
        let has_path = self.selected_path.is_some_and(|i| i < self.project.toolpaths.len());
        let has_clamp = self.selected_clamp.is_some_and(|i| i < self.project.clamps.len());
        let externes = !self.project.grid.externes.is_empty();
        let propres = self.project.toolpaths.iter().any(|t| t.enabled);
        let has_paths = propres || externes;
        // des copies du dessin et des pièces d'autres fichiers ne se mélangent pas
        let copiable = propres && !externes;
        let has_tabs = self.cutout_selected().is_some_and(|i| self.project.toolpaths[i].tabs.enabled);
        let project = Group {
            label: t!("Projet"),
            items: vec![
                Item::large("cnc.nouveau", t!("Nouveau"), Icon::New).tip(t!("Nouveau projet (Ctrl+N)")),
                Item::large("cnc.ouvrir", t!("Ouvrir"), Icon::Open)
                    .tone(Tone::Design)
                    .tip(t!("Ouvrir un projet .mkc, un dessin DXF/DWG ou une pièce STEP (Ctrl+O)")),
                Item::large("cnc.enregistrer", t!("Enregistrer"), Icon::Save).tone(Tone::Design).tip(t!("Enregistrer le projet .mkc (Ctrl+S)")),
                Item::small("cnc.enregistrer_sous", t!("Enregistrer sous"), Icon::Save),
                Item::small("cnc.projet.modele", t!("Modèles..."), Icon::Copy).tip(t!("Projet prêt à usiner : porte-clés, badge, et vos propres modèles")),
                Item::small("cnc.projet.modele.garder", t!("Garder comme modèle"), Icon::Library).tip(t!("Ajouter ce projet à la liste des modèles")),
            ],
        };
        let view = Group {
            label: t!("Vue"),
            items: vec![
                Item::small("cnc.ajuster", t!("Ajuster la 2D"), Icon::Fit).tip(t!("Cadrer le brut et le dessin")),
                Item::small("cnc.vue3d", t!("Vue 3D de départ"), Icon::Cube),
            ],
        };
        let montre = |id: &'static str, label: &'static str, icon: Icon, k: usize| Item::small(id, label, icon).checked(!self.hors3d[k]).tip(t!("Montrer ou masquer dans les deux vues, à cette étape seulement"));
        let montrer = Group {
            label: t!("Montrer"),
            items: vec![
                montre("cnc.montrer.table", t!("Table"), Icon::Machines, 0),
                montre("cnc.montrer.martyr", t!("Martyr"), Icon::Layers, 4),
                montre("cnc.montrer.brut", t!("Brut"), Icon::Stock, 1),
                montre("cnc.montrer.brides", t!("Brides"), Icon::Clamp, 2),
                montre("cnc.montrer.dessin", t!("Dessin"), Icon::Rect, 3),
            ],
        };
        let draw = |id: &'static str, label: &'static str, icon: Icon| Item::large(id, label, icon).tone(Tone::Design);
        let modify = |id: &'static str, label: &'static str, icon: Icon| Item::large(id, label, icon);
        let mut tabs = Vec::new();
        for step in Step::ALL {
            let groups = match step {
                Step::Machine => vec![project_clone(&project), Group { label: t!("Machine"), items: vec![Item::large("cnc.machine.choisir", t!("Choisir"), Icon::Machines).tone(Tone::Component).tip(t!("Machines de l'atelier et modèles de la banque"))] }],
                Step::Brut => vec![
                    Group { label: t!("Brut"), items: vec![Item::large("cnc.brut_dessin", t!("Ajuster au dessin"), Icon::Stock).tone(Tone::Component).enabled(self.sketch.objects() > 0).tip(t!("Brut = encombrement du dessin + 10 mm autour"))] },
                    Group {
                        label: t!("Bridage"),
                        items: vec![
                            Item::large("cnc.bride_ajouter", t!("Ajouter une bride"), Icon::Clamp).tone(Tone::Component).tip(t!("Zone interdite à l'outil")),
                            Item::small("cnc.bride_supprimer", t!("Supprimer"), Icon::Trash).enabled(has_clamp),
                        ],
                    },
                    view_clone(&montrer),
                    view_clone(&view),
                ],
                Step::Dessin => vec![
                    Group {
                        label: t!("Fichier"),
                        items: vec![
                            Item::large("cnc.importer", t!("Importer"), Icon::Open).tone(Tone::Design).tip(t!("Importer un dessin : choisir le format")).menu().variants(vec![
                            Variant::new("cnc.importer", t!("DXF ou DWG (AutoCAD, CadCraft...)"), t!("Importer"), Icon::Open),
                            Variant::new("cnc.importer_c2d", t!("Carbide Create (.c2d), avec ses parcours"), "c2d", Icon::Open),
                            if self.lecteur.is_some() {
                                Variant::new("cnc.importer_charly", t!("Charly Robot (.cao, .fao, .pcb)"), t!("Charly"), Icon::Open)
                            } else {
                                Variant::new("cnc.importer_charly", t!("Charly Robot (.cao, .fao, .pcb), avec l'Interface Charly"), t!("Charly"), Icon::Open).off()
                            },
                            Variant::new("cnc.importer_gal", t!("Galaad (.gal)"), "gal", Icon::Open).off(),
                            Variant::new("cnc.importer_svg", t!("SVG (Inkscape...)"), "svg", Icon::Open),
                            Variant::new("cnc.importer_step", t!("Pièce 3D, dans la vue 3D (STEP, SolidCraft)"), "step", Icon::Cube),
                            Variant::new("cnc.importer_stl", t!("Pièce 3D et son contour à une hauteur (STL)"), "stl", Icon::Cube),
                            if self.piece.present() {
                                Variant::new("cnc.piece_usinages", t!("Usinages de la pièce 3D : contours et parcours..."), "usinages", Icon::Cube)
                            } else {
                                Variant::new("cnc.piece_usinages", t!("Usinages de la pièce 3D : contours et parcours..."), "usinages", Icon::Cube).off()
                            },
                            if self.piece.present() {
                                Variant::new("cnc.piece_retirer", t!("Retirer la pièce 3D"), "retirer", Icon::Trash)
                            } else {
                                Variant::new("cnc.piece_retirer", t!("Retirer la pièce 3D"), "retirer", Icon::Trash).off()
                            },
                        ]),
                            Item::large("cnc.exporter_dxf", t!("Exporter"), Icon::Export).tone(Tone::Design).tip(t!("Exporter le dessin : choisir le format")).menu().variants(vec![
                                Variant::new("cnc.exporter_dxf", t!("DXF, DWG ou SVG"), t!("Exporter"), Icon::Export),
                                Variant::new("cnc.exporter_pdf", t!("PDF, échelle 1 si la page suffit"), "PDF", Icon::Export),
                            ]),
                        ],
                    },
                    Group {
                        label: t!("Dessiner"),
                        items: vec![
                            draw("cnc.cmd.line", t!("Ligne"), Icon::Line),
                            draw("cnc.cmd.pline", t!("Polyligne"), Icon::Polyline),
                            draw("cnc.cmd.rectang", t!("Rectangle"), Icon::Rect).variants(vec![
                                Variant::new("cnc.cmd.rectang", t!("Deux coins"), t!("Rectangle"), Icon::Rect),
                                Variant::new("cnc.cmd.rectang.chamfer", t!("Coins chanfreinés"), t!("Rect. chanfreiné"), Icon::Rect),
                                Variant::new("cnc.cmd.rectang.fillet", t!("Coins arrondis"), t!("Rect. arrondi"), Icon::Rect),
                            ]),
                            draw("cnc.cmd.circle", t!("Cercle"), Icon::Circle).variants(vec![
                                Variant::new("cnc.cmd.circle", t!("Centre, rayon"), t!("Cercle"), Icon::Circle),
                                Variant::new("cnc.cmd.circle.cd", t!("Centre, diamètre"), t!("Cercle Ø"), Icon::CircleCD),
                                Variant::new("cnc.cmd.circle.2p", t!("2 points (diamètre)"), t!("Cercle 2 pts"), Icon::Circle2P),
                                Variant::new("cnc.cmd.circle.3p", "3 points", t!("Cercle 3 pts"), Icon::Circle3P),
                                Variant::new("cnc.cmd.circle.ttr", t!("Tangent, tangent, rayon"), t!("Cercle TTR"), Icon::CircleTTR),
                                Variant::new("cnc.cmd.circle.ttt", "3 tangentes", t!("Cercle TTT"), Icon::CircleTTT),
                            ]),
                            draw("cnc.cmd.arc", t!("Arc"), Icon::Arc).variants(vec![
                                Variant::new("cnc.cmd.arc", "3 points", t!("Arc"), Icon::Arc3P),
                                Variant::new("cnc.cmd.arc.sce", t!("Départ, centre, fin"), t!("Arc DCF"), Icon::ArcSCE),
                                Variant::new("cnc.cmd.arc.sca", t!("Départ, centre, angle"), t!("Arc DCA"), Icon::ArcSCA),
                                Variant::new("cnc.cmd.arc.scl", t!("Départ, centre, longueur de corde"), t!("Arc DCL"), Icon::ArcSCL),
                                Variant::new("cnc.cmd.arc.sea", t!("Départ, fin, angle"), t!("Arc DFA"), Icon::ArcSEA),
                                Variant::new("cnc.cmd.arc.sed", t!("Départ, fin, direction"), t!("Arc DFD"), Icon::ArcSED),
                                Variant::new("cnc.cmd.arc.ser", t!("Départ, fin, rayon"), t!("Arc DFR"), Icon::ArcSER),
                                Variant::new("cnc.cmd.arc.cse", t!("Centre, départ, fin"), t!("Arc CDF"), Icon::ArcCSE),
                                Variant::new("cnc.cmd.arc.csa", t!("Centre, départ, angle"), t!("Arc CDA"), Icon::ArcCSA),
                                Variant::new("cnc.cmd.arc.csl", t!("Centre, départ, longueur de corde"), t!("Arc CDL"), Icon::ArcCSL),
                                Variant::new("cnc.cmd.arc.continue", t!("Dans la suite du dernier tracé"), t!("Arc suite"), Icon::ArcCont),
                            ]),
                            draw("cnc.cmd.ellipse", t!("Ellipse"), Icon::Ellipse).more().variants(vec![
                                Variant::new("cnc.cmd.ellipse", t!("Centre, axes"), t!("Ellipse"), Icon::Ellipse),
                                Variant::new("cnc.cmd.ellipse.axis", t!("Axe, extrémité"), t!("Ellipse axe"), Icon::EllipseAxis),
                                Variant::new("cnc.cmd.ellipse.arc", t!("Arc d'ellipse"), t!("Arc d'ellipse"), Icon::EllipseArc),
                            ]),
                            draw("cnc.cmd.polygon", t!("Polygone"), Icon::Polygon).more(),
                            draw("cnc.cmd.point", t!("Point"), Icon::Point).more().tip(t!("Point : repère de perçage")).variants(vec![
                                Variant::new("cnc.cmd.point", t!("Un point"), t!("Point"), Icon::Point),
                                Variant::new("cnc.cmd.point.multiple", t!("Plusieurs points (Entrée termine)"), t!("Points"), Icon::PointMulti),
                            ]),
                            draw("cnc.cmd.spline", t!("Spline"), Icon::Spline).more(),
                            draw("cnc.texte", t!("Texte"), Icon::Text).tip(t!("Texte à graver ou à découper : droit, sur un cercle ou le long d'un tracé")),
                            draw("cnc.boite", t!("Boîte"), Icon::FingerBox).more().tip(t!("Boîte à tenons : panneaux qui s'emboîtent, à l'épaisseur réelle de la plaque")),
                            draw("cnc.incrustation", t!("Incruster"), Icon::Inlay).more().tip(t!("Incrustation : un creux et une pièce qui s'emboîtent, à partir du motif sélectionné")).variants(vec![
                                Variant::new("cnc.incrustation", t!("Fraise en V : bords fins, joint invisible"), t!("Incruster"), Icon::Inlay),
                                Variant::new("cnc.marqueterie", t!("Fraise droite : deux pièces à plat"), t!("Incruster droit"), Icon::Pocket),
                            ]),
                            draw("cnc.relief", t!("Relief"), Icon::Texture).more().tip(t!("Relief : dôme, image, couleurs ou pièce 3D, avec son ébauche et sa finition")).variants(vec![
                                Variant::new("cnc.relief", t!("Créer ou compléter un relief..."), t!("Relief"), Icon::Texture),
                                Variant::new("cnc.relief.stl", t!("Exporter le relief en STL..."), t!("Relief STL"), Icon::Export),
                                Variant::new("cnc.relief.retirer", t!("Retirer le relief et ses parcours"), t!("Sans relief"), Icon::Trash),
                            ]),
                            draw("cnc.touche", t!("Touche"), Icon::Frets).more().tip(t!("Touche de guitare : tour, frettes et repères d'après le diapason")),
                            draw("cnc.etoile", t!("Étoile"), Icon::Star).more().tip(t!("Étoile : branches, rayons, rotation")),
                            draw("cnc.oblong", t!("Oblong"), Icon::Oblong).more().tip(t!("Oblong (rainure, boutonnière) : longueur, largeur")),
                        ],
                    },
                    Group {
                        label: t!("Modifier"),
                        items: vec![
                            modify("cnc.cmd.move", t!("Déplacer"), Icon::Move),
                            modify("cnc.cmd.copy", t!("Copier"), Icon::Copy),
                            modify("cnc.cmd.rotate", t!("Rotation"), Icon::Rotate),
                            modify("cnc.cmd.mirror", t!("Miroir"), Icon::Mirror).variants(vec![
                                Variant::new("cnc.cmd.mirror", t!("Par deux points (copie ou non)"), t!("Miroir"), Icon::Mirror),
                                Variant::new("cnc.retourner_h", t!("Retourner horizontalement (sur place)"), t!("Retourner H"), Icon::FlipH),
                                Variant::new("cnc.retourner_v", t!("Retourner verticalement (sur place)"), t!("Retourner V"), Icon::FlipV),
                            ]),
                            modify("cnc.cmd.offset", t!("Décaler"), Icon::Offset),
                            modify("cnc.cmd.fillet", t!("Raccord"), Icon::Fillet),
                            modify("cnc.cmd.scale", t!("Échelle"), Icon::Scale).more(),
                            modify("cnc.cmd.trim", t!("Ajuster"), Icon::Trim).more(),
                            modify("cnc.cmd.break", t!("Couper"), Icon::Break).more(),
                            modify("cnc.cmd.extend", t!("Prolonger"), Icon::Extend).more(),
                            modify("cnc.cmd.join", t!("Joindre"), Icon::Join).more(),
                            modify("cnc.cmd.explode", t!("Décomposer"), Icon::Explode).more(),
                            modify("cnc.cmd.chamfer", t!("Chanfrein"), Icon::Chamfer).more(),
                            // le long d'un tracé : pas encore associatif dans CadCraft 0.20.1 (copies sans
                            // lien), donc pas proposé tant que le lien avec la forme d'origine ne tient pas
                            modify("cnc.cmd.arrayrect", t!("Réseau"), Icon::Array).more().variants(vec![
                                Variant::new("cnc.cmd.arrayrect", t!("Rectangulaire"), t!("Réseau"), Icon::Array),
                                Variant::new("cnc.cmd.arraypolar", t!("Circulaire"), t!("Réseau circ."), Icon::ArrayPolar),
                            ]),
                            modify("cnc.cmd.align", t!("Caler"), Icon::AlignPts).more().tip(t!("Caler la sélection : point source puis point cible (deux paires pour tourner, mise à l'échelle au choix)")),
                            modify("cnc.cmd.stretch", t!("Étirer"), Icon::Stretch).more().tip(t!("Étirer : fenêtre de capture (de droite à gauche), puis déplacement")),
                            modify("cnc.remplir_brut", t!("Remplir le brut"), Icon::FillStock).more().tip(t!("Mettre la sélection à l'échelle du brut, sans déformer, et la centrer")),
                            modify("cnc.cmd.pedit", t!("Polyligne"), Icon::Polyline).more().tip(t!("Modifier une polyligne : fermer, ouvrir, joindre, lisser, sommets")),
                            modify("cnc.cmd.divide", t!("Diviser"), Icon::PointMulti).more().tip(t!("Points régulièrement répartis sur un tracé (nombre de parts)")),
                            modify("cnc.cmd.measure", t!("Jalonner"), Icon::PointMulti).more().tip(t!("Points tous les N mm le long d'un tracé")),
                            modify("cnc.cmd.lengthen", t!("Allonger"), Icon::Extend).more().tip(t!("Allonger ou raccourcir un trait ou un arc")),
                            modify("cnc.cmd.reverse", t!("Inverser le sens"), Icon::Redo).more().tip(t!("Inverser le sens de parcours d'un tracé (utile aux parcours d'usinage)")),
                            modify("cnc.cmd.blend", t!("Raccord lisse"), Icon::Spline).more().tip(t!("Courbe de raccord continue entre deux tracés")),
                            modify("cnc.cmd.overkill", t!("Doublons"), Icon::Trash).more().tip(t!("Supprimer les objets en double et les traits superposés")),
                            modify("cnc.reparer", t!("Réparer"), Icon::Repair).more().tip(t!("Fermer les tracés presque fermés (0,05 mm) et joindre ceux qui se touchent")),
                            modify("cnc.degagement", t!("Dégagements"), Icon::Dogbone).more().tip(t!("Dégagements d'angle pour l'assemblage : la fraise atteint le fond des coins")).variants(vec![
                                Variant::new("cnc.degagement", t!("Dogbone (selon la bissectrice)"), t!("Dogbone"), Icon::Dogbone),
                                Variant::new("cnc.degagement_t", t!("T-bone (dans le prolongement d'un côté)"), t!("T-bone"), Icon::Dogbone),
                            ]),
                            modify("cnc.cmd.erase", t!("Effacer"), Icon::Trash).more(),
                        ],
                    },
                    Group {
                        label: t!("Aides"),
                        items: vec![
                            modify("cnc.cmd.xline", t!("Construction"), Icon::XLine).tip(t!("Ligne de construction, sur le contour Construction (jamais usiné)")).variants(vec![
                                Variant::new("cnc.cmd.xline", t!("Ligne infinie"), t!("Construction"), Icon::XLine),
                                Variant::new("cnc.cmd.ray", t!("Demi-droite"), t!("Demi-droite"), Icon::XLine),
                                Variant::new("cnc.cmd.point.construction", t!("Points de construction (Entrée termine)"), t!("Points constr."), Icon::PointMulti),
                            ]),
                            modify("cnc.cmd.dimlinear", t!("Cote"), Icon::Dim).tip(t!("Cote, sur le contour Cotes (jamais usiné)")).variants(vec![
                                Variant::new("cnc.cmd.dimlinear", t!("Linéaire (horizontale, verticale)"), t!("Cote"), Icon::Dim),
                                Variant::new("cnc.cmd.dimaligned", t!("Alignée"), t!("Cote alignée"), Icon::Dim),
                                Variant::new("cnc.cmd.dimradius", t!("Rayon"), t!("Cote R"), Icon::Dim),
                                Variant::new("cnc.cmd.dimdiameter", t!("Diamètre"), t!("Cote Ø"), Icon::Dim),
                                Variant::new("cnc.cmd.dimangular", t!("Angle"), t!("Cote angle"), Icon::Dim),
                            ]),
                            modify("cnc.cmd.autoconstrain", t!("Contraintes"), Icon::Constraint).tip(t!("Contraintes géométriques et cotes pilotantes de CadCraft")).variants(vec![
                                Variant::new("cnc.cmd.autoconstrain", t!("Automatiques (sur la sélection)"), t!("Contraintes"), Icon::Constraint),
                                Variant::new("cnc.cmd.geomconstraint", t!("Géométrique (parallèle, perpendiculaire...)"), t!("Contrainte"), Icon::Constraint),
                                Variant::new("cnc.cmd.dimconstraint", t!("Cote pilotante"), t!("Cote pilote"), Icon::Constraint),
                                Variant::new("cnc.cmd.delconstraint", t!("Supprimer les contraintes"), t!("Sans contrainte"), Icon::Constraint),
                            ]),
                            modify("cnc.cmd.dist", t!("Mesurer"), Icon::Measure).tip(t!("Distance entre deux points ; le résultat s'affiche sous la vue")).variants(vec![
                                Variant::new("cnc.cmd.dist", t!("Distance"), t!("Mesurer"), Icon::Measure),
                                Variant::new("cnc.cmd.area", t!("Aire et périmètre"), t!("Aire"), Icon::Measure),
                            ]),
                        ],
                    },
                    Group {
                        label: t!("Organiser"),
                        items: vec![
                            modify("cnc.grouper", t!("Grouper"), Icon::Group).enabled(false).tip(t!("À venir")),
                            modify("cnc.booleens", t!("Booléens"), Icon::Boolean).enabled(false).tip(t!("À venir")),
                            modify("cnc.aligner", t!("Aligner"), Icon::Align).more().enabled(false).tip(t!("À venir")),
                            modify("cnc.repartir", t!("Répartir"), Icon::Distribute).more().enabled(false).tip(t!("À venir")),
                        ],
                    },
                    Group {
                        label: t!("Contours"),
                        items: vec![Item::large("cnc.contour_nouveau", t!("Nouveau contour"), Icon::Layers).tone(Tone::Design).tip(t!("Un calque = un contour à usiner"))],
                    },
                    Group {
                        label: t!("Historique"),
                        items: vec![
                            modify("cnc.annuler", tc!("historique", "Annuler"), Icon::Undo).enabled(!busy),
                            modify("cnc.retablir", t!("Rétablir"), Icon::Redo).enabled(!busy),
                            modify("cnc.historique", t!("Historique"), Icon::Journal).tip(t!("Historique de construction, dans la colonne de droite (caché à la prochaine action)")),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Outils => vec![
                    Group {
                        label: t!("Outils de la pièce"),
                        items: vec![Item::large("cnc.outils", t!("Bibliothèque"), Icon::Library).tone(Tone::Component).tip(t!("Choisir les outils qui serviront à la pièce")),
                            Item::large("cnc.forme", t!("Outil de forme"), Icon::Chamfer).tone(Tone::Component).tip(t!("Fraise à moulurer ou à profil spécial, d'après un demi-profil dessiné")),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Parcours => vec![
                    Group {
                        label: t!("Ajouter un parcours"),
                        items: vec![
                            Item::large("cnc.parcours.ext", t!("Contour extérieur"), Icon::Rect).tone(Tone::Component),
                            Item::large("cnc.parcours.detourage", t!("Détourage"), Icon::Rect).tone(Tone::Component).tip(t!("Sortir la pièce de la plaque en un clic : contour traversant, ponts conseillés et passe de finition à la cote")),
                            Item::large("cnc.parcours.poche", t!("Poche"), Icon::Pocket).tone(Tone::Component),
                            Item::small("cnc.parcours.int", t!("Contour intérieur"), Icon::Offset),
                            Item::small("cnc.parcours.trait", t!("Sur le trait"), Icon::Line),
                            Item::small("cnc.parcours.gravure", t!("Gravure"), Icon::Engrave),
                            Item::small("cnc.parcours.vcarve", t!("Gravure en V"), Icon::VCarve).tip(t!("Lettres et motifs à la fraise en V : la profondeur suit la largeur du trait, les coins restent vifs")),
                            Item::small("cnc.parcours.chanfrein", t!("Chanfrein"), Icon::Chamfer).tip(t!("Abat l'arête d'une pièce ou d'un trou avec une fraise en V")),
                            Item::small("cnc.parcours.texture", t!("Texture"), Icon::Texture).tip(t!("Remplit une forme de petits coups de gouge")),
                            Item::large("cnc.parcours.percage", t!("Perçage"), Icon::Drill).tone(Tone::Component),
                            Item::large("cnc.parcours.surfacer", t!("Surfaçage"), Icon::Stock).tone(Tone::Component).tip(t!("Dresse le dessus du brut, sans calque à choisir")),
                            Item::small("cnc.piece_usinages", t!("Pièce 3D"), Icon::Cube).enabled(self.piece.present()).tip(t!("Trouve les usinages de la pièce 3D : tour, poches, trous et chanfreins, à valider un par un")),
                        ],
                    },
                    Group {
                        label: t!("Parcours"),
                        items: vec![
                            Item::large("cnc.parcours.regler", t!("Réglages"), Icon::Machines).enabled(has_path).tip(t!("Outil, profondeurs, vitesses et ponts (ou double-clic dans l'arbre)")),
                            Item::large("cnc.parcours.ordre", t!("Ordre conseillé"), Icon::Journal).enabled(self.project.toolpaths.len() > 1).tip(t!("Ordre selon la gamme d'usinage, avec la raison de chaque place")),
                            Item::small("cnc.parcours.vitesses", t!("Proposer les vitesses"), Icon::Check).enabled(has_path).tip(t!("Avance, plongée, rotation et passes d'après la banque d'outils")),
                            Item::small("cnc.parcours.cote", t!("Corriger la cote..."), Icon::Check).enabled(has_path).tip(t!("Mesurer la pièce usinée : MakerCraft en déduit le diamètre réel de la fraise")),
                            Item::small("cnc.parcours.dupliquer", t!("Dupliquer"), Icon::Copy).enabled(has_path),
                            Item::small("cnc.parcours.supprimer", t!("Supprimer"), Icon::Trash).enabled(has_path),
                            Item::small("cnc.parcours.modele.enregistrer", t!("Enregistrer comme modèle"), Icon::Save).enabled(has_path).tip(t!("Garder les réglages de ce parcours, sans ses contours, pour un autre projet")),
                            Item::small("cnc.parcours.modele.tous", t!("Tous en un modèle"), Icon::Save).enabled(self.project.toolpaths.len() > 1).tip(t!("Garder tous les parcours du projet ; ils se recalent sur les contours du même nom")),
                            Item::small("cnc.parcours.modele.ouvrir", t!("Depuis un modèle"), Icon::Open).tip(t!("Recharger un parcours enregistré comme modèle, puis choisir ses contours")),
                        ],
                    },
                    Group {
                        label: t!("Pièces"),
                        items: vec![
                            Item::small("cnc.departs", t!("Points de départ"), Icon::Zero)
                                .checked(self.reperes == Reperes::Departs)
                                .enabled(self.cutout_selected().is_some())
                                .tip(t!("Montrer où la fraise entre dans chaque contour, et déplacer ces points dans le dessin")),
                            Item::small("cnc.coins", t!("Dégagements"), Icon::Dogbone)
                                .checked(self.reperes == Reperes::Coins)
                                .enabled(self.corners_selected().is_some())
                                .tip(t!("Montrer les coins que la fraise laisse arrondis ; un clic sur un coin change son dégagement")),
                            Item::small("cnc.ponts", t!("Ponts d'attache"), Icon::Link).checked(has_tabs).enabled(self.cutout_selected().is_some()).tip(t!("Laisser de la matière au fond de la découpe pour retenir la pièce")),
                        ],
                    },
                    Group {
                        label: t!("Historique"),
                        items: vec![
                            Item::small("cnc.annuler", tc!("historique", "Annuler"), Icon::Undo).enabled(undo).tip(t!("Annuler le dernier changement de parcours (Ctrl+Z)")),
                            Item::small("cnc.retablir", t!("Rétablir"), Icon::Redo).enabled(redo),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Imbrication => {
                    let choisie = self.copie.is_some_and(|k| k + 1 < self.project.grid.count() as usize);
                    vec![
                        Group {
                            label: t!("Copies"),
                            items: vec![
                                Item::large("cnc.imbrication", t!("Imbriquer"), Icon::Nest).tone(Tone::Component).enabled(copiable).tip(t!("Ranger des copies de la pièce au plus serré, ou en rangées, sur la plaque")),
                                Item::large("cnc.imbrication.fichiers", t!("Fichiers .mkc"), Icon::Open).enabled(!propres).tip(t!("Ranger sur la plaque les pièces d'autres projets, sans rien dessiner ici")),
                                Item::small("cnc.grille", t!("Grille..."), Icon::Copy).enabled(copiable).tip(t!("Colonnes, rangées et écart des copies sur la plaque")),
                                Item::small("cnc.grille.remplir", t!("Remplir la plaque"), Icon::Array).enabled(copiable).tip(t!("Répéter la pièce en colonnes et rangées, autant que le brut en contient")),
                                Item::small("cnc.grille.centrer", t!("Recentrer"), Icon::Fit).enabled(copiable).tip(t!("Mettre l'ensemble des pièces au milieu du brut, sans changer leur disposition")),
                                Item::small("cnc.grille.une", t!("Une seule pièce"), Icon::Rect).enabled(self.project.grid.count() > 1).tip(t!("Retirer toutes les copies")),
                            ],
                        },
                        Group {
                            label: t!("Copie choisie"),
                            items: vec![
                                Item::small("cnc.copie.quart", t!("Tourner de 90°"), Icon::Rotate).enabled(choisie).tip(t!("Quart de tour autour de son centre, sens trigonométrique")),
                                Item::small("cnc.copie.demi", t!("Demi-tour"), Icon::Rotate).enabled(choisie).tip(t!("Tourner de 180° par rapport au plateau")),
                                Item::small("cnc.copie.retirer", t!("Retirer"), Icon::Trash).enabled(choisie).tip(t!("Retirer cette copie de la plaque (Suppr dans la vue)")),
                            ],
                        },
                        Group {
                            label: t!("Historique"),
                            items: vec![
                                Item::small("cnc.annuler", tc!("historique", "Annuler"), Icon::Undo).enabled(undo).tip(t!("Annuler le dernier changement (Ctrl+Z)")),
                                Item::small("cnc.retablir", t!("Rétablir"), Icon::Redo).enabled(redo),
                            ],
                        },
                        view_clone(&view),
                    ]
                }
                Step::Cout => vec![
                    Group {
                        label: t!("Coût de revient"),
                        items: vec![
                            Item::large("cnc.gamme", t!("Fiche de gamme"), Icon::Export).enabled(has_paths).tip(t!("La fiche de gamme reprend les outils et la durée estimée, en PDF à imprimer")),
                            Item::small("cnc.etape.simulation", t!("Vers la simulation"), Icon::Play).tip(t!("Étape suivante : vérifier les parcours et regarder l'enlèvement de matière")),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Simulation => vec![
                    Group { label: t!("Affichage"), items: vec![
                            Item::small("cnc.trajets", t!("Trajectoires"), Icon::Spline).checked(self.montrer_trajets).tip(t!("Chemin du centre de la fraise, du clair en surface au foncé au fond")),
                            Item::small("cnc.rapides", t!("Déplacements rapides"), Icon::Rapids).checked(self.show_rapids),
                        ] },
                    Group {
                        label: t!("Atelier"),
                        items: vec![
                            Item::large("cnc.gamme", t!("Fiche de gamme"), Icon::Export).enabled(has_paths).tip(t!("Brut, bridage, zéro, outils, parcours dans l'ordre et points de vigilance, en PDF à imprimer")),
                            Item::large("cnc.controle_brut", t!("Contrôle du brut"), Icon::Export).enabled(has_paths).tip(t!("Petit programme sans broche : tour du brut à la hauteur de sécurité, pause à chaque coin")),
                            Item::large("cnc.gabarit", t!("Gabarit papier"), Icon::Export).tip(t!("Contour de la pièce et croix du zéro à l'échelle 1, à poser sur le brut (PDF, plusieurs feuilles si besoin)")),
                        ],
                    },
                    view_clone(&view),
                ],
                Step::Usinage => vec![Group {
                    label: t!("G-code"),
                    items: vec![
                        Item::large("cnc.gcode", t!("Écrire le .nc"), Icon::Export).tone(Tone::Component).enabled(has_paths).tip(t!("Programme Grbl, pause M0 aux changements d'outil")),
                        Item::large("cnc.envoyer", t!("Vers Machines"), Icon::Play).tone(Tone::Component).enabled(has_paths).tip(t!("Ouvrir le programme dans l'atelier Machines")),
                        Item::large("cnc.gcode.charly", t!("Pour GPilote"), Icon::Export).enabled(has_paths).tip(t!("Charly Robot, expérimental et sans garantie : fichier .iso pour GPilote, ou .pcb avec l'Interface Charly")),
                        Item::small("cnc.charly.martyr", t!("Z0 sur le martyr"), Icon::Export).checked(self.charly_z0_martyr).tip(t!("ISO GPilote : coché, tout remonte de l'épaisseur du brut (saisir 0 dans GPilote) ; décoché, Z0 = dessus du brut (saisir l'épaisseur dans GPilote)")),
                    ],
                }],
            };
            tabs.push(Tab::new(step.label(), groups));
        }
        if self.eleve { simplifier(tabs) } else { tabs }
    }

    /// Exécute une commande du ruban ou de la barre d'accès rapide.
    pub fn command(&mut self, id: &str, req: &mut Vec<Request>) {
        if self.eleve && RESERVEES.contains(&id) {
            req.push(Request::Status(t!("Commande réservée au professeur").into()));
            return;
        }
        if self.verrou_fenetre.as_deref().is_some_and(|v| v != id) {
            self.verrou_fenetre = None;
        }
        if let Some(name) = id.strip_prefix("cnc.cmd.") {
            self.draw_command(name, req);
            return;
        }
        match id {
            "cnc.nouveau" => {
                self.new_project();
                req.push(Request::Status(t!("Nouveau projet").into()));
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
                self.step = Step::Brut;
                self.ouvrir_bride();
            }
            "cnc.bride_supprimer" => {
                if let Some(i) = self.selected_clamp.filter(|i| *i < self.project.clamps.len()) {
                    self.project.clamps.remove(i);
                    self.selected_clamp = None;
                }
            }
            "cnc.importer" => self.ouvrir_import(t!("Importer un dessin"), t!("Dessin CadCraft (DXF, DWG)"), &["dxf", "dwg"], req),
            "cnc.montrer.table" => self.hors3d[0] ^= true,
            "cnc.montrer.martyr" => self.hors3d[4] ^= true,
            "cnc.montrer.brut" => self.hors3d[1] ^= true,
            "cnc.montrer.brides" => self.hors3d[2] ^= true,
            "cnc.montrer.dessin" => self.hors3d[3] ^= true,
            "cnc.importer_charly" => self.ouvrir_import(t!("Importer un fichier de Charly Robot"), t!("Charly Robot"), &EXTENSIONS, req),
            "cnc.importer_step" => self.import_step(req),
            "cnc.importer_c2d" => self.import_c2d(req),
            "cnc.importer_svg" => self.ouvrir_import(t!("Importer un dessin SVG"), t!("Dessin SVG"), &["svg"], req),
            "cnc.importer_stl" => self.ouvrir_import(t!("Importer une pièce STL"), t!("Pièce en triangles (STL)"), &["stl"], req),
            "cnc.piece_retirer" => self.remove_piece(),
            "cnc.piece_usinages" => self.ouvrir_usinages(req),
            "cnc.exporter_dxf" | "cnc.exporter_pdf" => self.ouvrir_export(id == "cnc.exporter_pdf", req),
            "cnc.contour_nouveau" => {
                let name = self.sketch.next_contour_name();
                self.sketch.set_current_layer(&name);
                req.push(Request::Status(tf!("Calque courant : {name}")));
            }
            // une fenêtre est ouverte : elle a son propre bouton Annuler
            "cnc.annuler" | "cnc.retablir" if self.fenetre.is_some() => {}
            "cnc.annuler" | "cnc.retablir"
                if matches!(self.step, Step::Outils | Step::Parcours | Step::Imbrication | Step::Cout | Step::Simulation | Step::Usinage) =>
            {
                self.revenir(id == "cnc.annuler", req)
            }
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
            "cnc.parcours.cote" => self.ouvrir_cote(),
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
                    self.retenir(&tf!("copie de « {} »", tp.name));
                    self.project.toolpaths.insert(i + 1, Toolpath { name: tf!("{} (copie)", tp.name), ..tp });
                    self.selected_path = Some(i + 1);
                }
            }
            "cnc.parcours.modele.enregistrer" => self.enregistrer_modele(false, req),
            "cnc.parcours.modele.tous" => self.enregistrer_modele(true, req),
            "cnc.projet.modele" => self.ouvrir_projet_modele(),
            "cnc.projet.modele.garder" => self.enregistrer_projet_modele(req),
            "cnc.parcours.modele.ouvrir" => self.ouvrir_modele(req),
            "cnc.parcours.supprimer" => {
                if let Some(i) = self.selected_path {
                    self.demander_suppression(i);
                }
            }
            "cnc.departs" => {
                self.reperes = if self.reperes == Reperes::Departs { Reperes::Ponts } else { Reperes::Departs };
                if self.reperes == Reperes::Departs {
                    req.push(Request::Status(t!("Points de départ : glisse-les, ou clique sur un contour pour en choisir un").to_owned()));
                }
            }
            "cnc.coins" => {
                self.reperes = if self.reperes == Reperes::Coins { Reperes::Ponts } else { Reperes::Coins };
                if self.reperes == Reperes::Coins {
                    req.push(Request::Status(t!("Dégagements : clique sur un coin pour passer de 45° à horizontal, vertical ou aucun").to_owned()));
                }
            }
            "cnc.ponts" => {
                self.reperes = Reperes::Ponts;
                if let Some(i) = self.cutout_selected() {
                    self.retenir("ponts");
                    let mut tp = self.project.toolpaths[i].clone();
                    tp.tabs.enabled = !tp.tabs.enabled;
                    // jamais réglés : la taille conseillée
                    let t = &tp.tabs;
                    if t.points.is_none() && (t.width, t.height) == (4.0, 2.0) {
                        self.conseiller_ponts(&mut tp);
                    }
                    self.project.toolpaths[i] = tp;
                }
            }
            "cnc.grille.remplir" => {
                let msg = self.fill_plate();
                req.push(Request::Status(msg));
            }
            "cnc.grille.centrer" => self.recentrer_pieces(req),
            "cnc.grille.une" => {
                self.retenir(t!("copies sur la plaque"));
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
                        Ok(n) => req.push(Request::Status(tf!("Réparé : {n} tracé(s) fermé(s), tracés qui se touchent joints"))),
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
            "cnc.touche" => self.ouvrir_touche(),
            "cnc.forme" => self.ouvrir_forme(),
            "cnc.relief" => self.ouvrir_relief(),
            "cnc.relief.stl" => self.exporter_relief(req),
            "cnc.relief.retirer" => self.retirer_relief(req),
            "cnc.incrustation" => self.ouvrir_incrustation(req),
            "cnc.marqueterie" => self.ouvrir_marqueterie(req),
            "cnc.imbrication" => self.ouvrir_imbrication(req),
            "cnc.imbrication.fichiers" => self.ouvrir_fichiers(req),
            "cnc.etoile" | "cnc.oblong" => {
                self.step = Step::Dessin;
                let s = self.stock_rect();
                let (cx, cy) = ((s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0);
                self.shape = Some(ShapeDialog {
                    star: id == "cnc.etoile",
                    branches: 5,
                    outer: 25.0,
                    inner: 10.0,
                    length: 60.0,
                    width: 20.0,
                    overall: true,
                    rot: 0.0,
                    cx,
                    cy,
                });
            }
            "cnc.trajets" => self.montrer_trajets = !self.montrer_trajets,
            "cnc.rapides" => self.show_rapids = !self.show_rapids,
            "cnc.gamme" => self.gamme_voulue = true,
            "cnc.etape.simulation" => self.step = Step::Simulation,
            "cnc.gabarit" => self.gabarit_voulu = true,
            "cnc.controle_brut" => self.ecrire_controle_brut(req),
            "cnc.gcode" => panels::write_gcode(self, req, false),
            "cnc.envoyer" => panels::write_gcode(self, req, true),
            "cnc.gcode.charly" => panels::write_charly(self, req),
            "cnc.charly.martyr" => self.charly_z0_martyr = !self.charly_z0_martyr,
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
        self.sorties.clone_from(&p.sorties);
        self.sorties_pouces.clone_from(&p.sorties_pouces);
        self.sorties_segments.clone_from(&p.sorties_segments);
    }

    // ------------------------------------------------------------------ fenêtre

    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette, units: Units, req: &mut Vec<Request>) {
        if std::mem::take(&mut self.machine_auto) {
            self.machine_de_l_atelier();
        }
        let ctx = ui.ctx().clone();
        self.suivre_fichiers(false);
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
        // étape Simulation : le code sous une vue 2D réduite (t070)
        let mut r2d = r2d;
        if self.step == Step::Simulation && !self.rejeu.sans_code && self.rejeu.total() > 0 {
            let h = (r2d.height() * 0.3).clamp(90.0, 240.0);
            let zone = Rect::from_min_max(pos2(r2d.left(), r2d.bottom() - h), r2d.max);
            r2d.max.y = zone.top() - 8.0;
            ui.painter().rect_filled(zone, CornerRadius::same(6), pal.panel);
            let mut cui = ui.new_child(UiBuilder::new().max_rect(zone.shrink(8.0)));
            simulation::zone_code(&mut self.rejeu, &mut cui, pal);
        }

        // panneau de l'étape
        let mut pui = ui.new_child(UiBuilder::new().max_rect(panel));
        panels::entete(self, &mut pui, pal);
        let reste = Rect::from_min_max(pos2(panel.left(), pui.min_rect().bottom() + 10.0), panel.max);
        let mut onglets = std::mem::take(&mut self.onglets);
        onglets.show(ui, reste, pal, self.step.index(), |ui| panels::show(self, ui, pal, units, req));
        self.onglets = onglets;

        // séparation 2D | 3D
        if !dessin {
            let sep = Rect::from_center_size(pos2(split_x, work.center().y), vec2(10.0, work.height()));
            let sresp = ui.interact(sep, ui.scope_id().with("separation-2d-3d"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if sresp.dragged() {
                self.split = ((split_x + sresp.drag_delta().x - work.left()) / work.width()).clamp(0.25, 0.8);
            }
            ui.painter().rect_filled(
                Rect::from_center_size(sep.center(), vec2(3.0, 40.0)),
                CornerRadius::same(2),
                if sresp.hovered() { pal.blue } else { pal.line2 },
            );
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
        if self.verrou.is_some() && (self.step != Step::Dessin || ui.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.verrou = None;
            self.coins_en_cours = None;
            self.sketch.session.cancel();
        }
        let en_cours = self.sketch.session.running.is_some();
        self.view2d.sans_dessin = self.cache(3);
        self.view2d.verrou = self.verrou.is_some();
        if !en_cours && self.verrou.is_none() {
            self.view2d.reprises = sketch_view::Reprises::default();
        }
        self.view2d.coins = self.coins_en_cours.filter(|_| en_cours).map(|(i, _)| (i == 1, self.coins[i]));
        self.view2d.free_scale = !self.props.linked;
        self.view2d.stock = self.stock_rect();
        let stock = self.stock_rect();
        // brides (jeu compris à part) et zones de la table, dans le repère du dessin
        let montage = toolpaths::Montage::de(&self.project);
        let clamps: Vec<([f64; 4], f64, bool)> = {
            let (ox, oy) = toolpaths::stock_offset(&self.project);
            let cadre = |x: f64, y: f64, c: &makercraft_mkc::Clamp| {
                let a = montage.vers_dessin(makercraft_geom::Vec2::new(x, y));
                let b = montage.vers_dessin(makercraft_geom::Vec2::new(x + c.w, y + c.h));
                ([a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)], c.margin.max(0.0), c.round)
            };
            let [tx, ty] = self.project.stock.on_table(self.project.machine.travel);
            let brides = self.project.clamps.iter().filter(|_| !self.cache(2)).map(|c| cadre(c.x + ox, c.y + oy, c));
            brides.chain(self.project.machine.zones.iter().filter(|_| !self.cache(4)).map(|z| cadre(z.x + ox - tx, z.y + oy - ty, z))).collect()
        };
        let table2d = matches!(self.step, Step::Machine | Step::Brut).then(|| bridage::cadres2d(&self.project));
        let etroits = if matches!(self.step, Step::Parcours | Step::Simulation) { self.zones_etroites() } else { Vec::new() };
        let defauts: Vec<(makercraft_geom::Vec2, Option<makercraft_geom::Vec2>)> = match &self.verif {
            Some(v) if self.step == Step::Dessin && self.verif_revision == self.sketch.revision() => v.iter().map(|d| (d.ou, d.fin)).collect(),
            _ => Vec::new(),
        };
        let sel_clamp = self.selected_clamp.filter(|_| !self.cache(2));
        let [sans_table, sans_brut, sans_martyr] = [0, 1, 4].map(|k| self.cache(k));
        let show_paths = matches!(self.step, Step::Outils | Step::Parcours | Step::Imbrication | Step::Cout | Step::Simulation | Step::Usinage);
        let mut paths2d: Vec<Vec<[f64; 3]>> = if show_paths { self.feed_lines() } else { Vec::new() };
        if !montage.neutre() {
            for q in paths2d.iter_mut().flatten() {
                let v = montage.vers_dessin(makercraft_geom::Vec2::new(q[0], q[1]));
                (q[0], q[1]) = (v.x, v.y);
            }
        }
        // copies d'une seule couleur, qui n'est pas celle du dessin (t398) ; à l'étape Imbrication,
        // une couleur par copie (t400)
        let par_copie = self.step == Step::Imbrication;
        let copies: Vec<(makercraft_c2d::Contour, egui::Color32)> = if show_paths {
            let b = self.apercu();
            b.copies.iter().cloned().zip(b.rangs.iter().map(|k| couleur_copie(pal, par_copie, *k))).collect()
        } else {
            Vec::new()
        };
        let trait_copie = if par_copie { 2.0 } else { 1.2 };
        self.view2d.marks_fixed = self.reperes == Reperes::Coins;
        // ponts des copies : mêmes places que sur le dessin, pour les voir seulement
        let copies_ponts: Vec<makercraft_geom::Vec2> =
            if self.step == Step::Imbrication { self.ponts_partout() } else { self.tab_marks().filter(|_| self.reperes == Reperes::Ponts).map_or_else(Vec::new, |m| self.apercu().layout.on_copies(&m)) };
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
        let stock_fill = pal.stock_fill;
        let stock_line = pal.stock_line;
        let orange = pal.orange;
        // image de fond (t282) : posée sur le brut, sous le dessin
        let image_fond = match self.project.fond.clone() {
            Some(f) if f.visible && matches!(self.step, Step::Dessin | Step::Brut) && !self.cache(3) => {
                let h = self.fond.hauteur(f.width);
                self.fond.texture(ui.ctx()).map(|t| (t, [f.x, f.y, f.x + f.width, f.y + h], f.opacity))
            }
            _ => None,
        };
        // étape Simulation : la matière restante remplace le brut uni, l'outil et la ligne de coupe
        let simu = self.step == Step::Simulation;
        let matiere = if simu { self.rejeu.texture(ui.ctx()).zip(self.rejeu.etendue()) } else { None };
        let outil_sim = if simu { self.rejeu.outil() } else { None };
        let lignes_coupe = if simu { self.rejeu.lignes_coupe() } else { Vec::new() };
        let (rouge, bleu) = (pal.bad, pal.blue);
        let out = self.view2d.show(
            ui,
            r2d,
            pal,
            &mut self.sketch,
            |p, xf| {
                let r = Rect::from_two_pos(xf.to_screen(cg(stock[0], stock[1])), xf.to_screen(cg(stock[2], stock[3])));
                if !sans_brut {
                    p.rect_filled(r, CornerRadius::ZERO, stock_fill);
                    p.rect_stroke(r, CornerRadius::ZERO, egui::Stroke::new(1.2, stock_line), egui::StrokeKind::Middle);
                }
                if let Some((tex, e)) = matiere {
                    let ri = Rect::from_two_pos(xf.to_screen(cg(e[0], e[3])), xf.to_screen(cg(e[2], e[1])));
                    p.image(tex, ri, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
                if let Some((tex, b, opacite)) = image_fond {
                    let ri = Rect::from_two_pos(xf.to_screen(cg(b[0], b[3])), xf.to_screen(cg(b[2], b[1])));
                    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    p.image(tex, ri, uv, egui::Color32::from_white_alpha((opacite.clamp(0.0, 1.0) * 255.0) as u8));
                }
                if let Some((table, martyr)) = &table2d {
                    let pts = |v: &[[f64; 2]]| -> Vec<egui::Pos2> { v.iter().map(|q| xf.to_screen(cg(q[0], q[1]))).collect() };
                    // t033 : table en trait mixte, martyr en pointillé
                    if !sans_table {
                        p.extend(egui::Shape::dashed_line_with_offset(&pts(table), egui::Stroke::new(1.4, stock_line), &[14.0, 2.0], &[4.0, 4.0], 0.0));
                    }
                    if let Some(m) = martyr.as_ref().filter(|_| !sans_martyr) {
                        p.extend(egui::Shape::dashed_line(&pts(m), egui::Stroke::new(1.2, orange), 4.0, 4.0));
                    }
                }
                for (i, (c, jeu, rond)) in clamps.iter().enumerate() {
                    let cr = Rect::from_two_pos(xf.to_screen(cg(c[0], c[1])), xf.to_screen(cg(c[2], c[3])));
                    let grand = Rect::from_two_pos(xf.to_screen(cg(c[0] - jeu, c[1] - jeu)), xf.to_screen(cg(c[2] + jeu, c[3] + jeu)));
                    let w = if sel_clamp == Some(i) { 3.0 } else { 1.8 };
                    let coin = |r: Rect| if *rond { CornerRadius::same((r.width() / 2.0).clamp(0.0, 255.0) as u8) } else { CornerRadius::same(2) };
                    // zone interdite (jeu compris) en rouge, bride ou tête de vis en orange plein
                    p.rect_filled(grand, coin(grand), rouge.gamma_multiply(0.28));
                    p.rect_stroke(grand, coin(grand), egui::Stroke::new(w, rouge), egui::StrokeKind::Inside);
                    p.rect_filled(cr, coin(cr), orange.gamma_multiply(0.75));
                }
            },
            |p, xf| {
                for (c, coul) in &copies {
                    let mut pts: Vec<egui::Pos2> = c.points.iter().map(|q| xf.to_screen(cg(q.x, q.y))).collect();
                    if c.closed {
                        pts.extend(pts.first().copied());
                    }
                    p.add(egui::Shape::line(pts, egui::Stroke::new(trait_copie, *coul)));
                }
                for l in &paths2d {
                    let pts: Vec<egui::Pos2> = l.iter().map(|q| xf.to_screen(cg(q[0], q[1]))).collect();
                    p.add(egui::Shape::line(pts, egui::Stroke::new(1.2, orange)));
                }
                // t253 : ce que la fraise ne peut pas atteindre
                for z in &etroits {
                    let mut pts: Vec<egui::Pos2> = z.contour.iter().map(|q| xf.to_screen(cg(q.x, q.y))).collect();
                    pts.extend(pts.first().copied());
                    p.add(egui::Shape::line(pts, egui::Stroke::new(3.0, rouge)));
                }
                // t278 : défauts trouvés par la vérification
                for (a, b) in &defauts {
                    let c = xf.to_screen(cg(a.x, a.y));
                    match b {
                        Some(b) => drop(p.line_segment([c, xf.to_screen(cg(b.x, b.y))], egui::Stroke::new(4.0, rouge))),
                        None => drop(p.circle_stroke(c, 7.0, egui::Stroke::new(2.0, rouge))),
                    }
                }
                for m in &copies_ponts {
                    p.circle_filled(xf.to_screen(cg(m.x, m.y)), 3.0, orange);
                }
                if let Some(c) = &cadre_copie {
                    let mut pts: Vec<egui::Pos2> = c.iter().map(|q| xf.to_screen(cg(q.x, q.y))).collect();
                    pts.extend(pts.first().copied());
                    p.add(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.6, orange), 6.0, 4.0));
                }
                for l in &lignes_coupe {
                    let v = |x: f64, y: f64| {
                        let q = montage.vers_dessin(makercraft_geom::Vec2::new(x, y));
                        xf.to_screen(cg(q.x, q.y))
                    };
                    let pts = [v(l[0], l[1]), v(l[2], l[3])];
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
            if let Some(v) = out.coins {
                self.changer_coins(v, req);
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
            self.suite_commande(req);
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
            Step::Machine => t!("courses de la machine"),
            Step::Brut => t!("brut et brides"),
            Step::Dessin => t!("contours posés sur le brut"),
            Step::Outils | Step::Parcours | Step::Imbrication | Step::Cout | Step::Usinage => t!("trajectoires de l'outil"),
            Step::Simulation if self.montrer_trajets => t!("matière restante et trajectoires"),
            Step::Simulation => t!("matière restante"),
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
                crate::widgets::card(ui, pal, Some(t!("Historique de construction")), |ui| {
                    let steps: Vec<String> =
                        self.sketch.session.state().map(|st| st.undo.iter().map(|s| s.label.clone()).collect()).unwrap_or_default();
                    if steps.is_empty() {
                        ui.label(egui::RichText::new(t!("Aucune étape depuis l'ouverture.")).color(pal.weak));
                    }
                    let n = steps.len();
                    for (i, s) in steps.iter().enumerate().rev() {
                        let label = format!("{}. {}", i + 1, props::step_label(s));
                        if ui
                            .selectable_label(i + 1 == n, label)
                            .on_hover_text(t!("Revenir juste après cette étape (les suivantes restent en Rétablir)"))
                            .clicked()
                        {
                            undo_to = Some(n - (i + 1));
                        }
                    }
                    ui.label(
                        egui::RichText::new(t!("Clic sur une étape : revenir juste après. Caché à la prochaine action.")).size(12.0).color(pal.weak),
                    );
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
            self.view3d.show(ui, body, pal, &scene, t!("contours posés sur le brut"));
        } else {
            let mut cui = ui.new_child(UiBuilder::new().max_rect(body));
            ScrollArea::vertical().id_salt(("cnc-droite", self.side_tab.label())).auto_shrink([false, false]).show(&mut cui, |ui| {
                ui.set_max_width(body.width() - 12.0);
                if self.side_tab == props::SideTab::Props {
                    crate::widgets::card(ui, pal, Some(t!("Propriétés")), |ui| {
                        let sel = self.sketch.editable(&self.sketch.session.selection());
                        let b = self.view2d.bbox_of(&self.sketch, &sel);
                        if let Some(m) = props::editor(ui, pal, &mut self.props, &mut self.sketch, &sel, b) {
                            req.push(Request::Status(m));
                        }
                    });
                } else {
                    let layer =
                        self.sketch.session.selection().first().and_then(|h| self.sketch.layer_of(*h)).unwrap_or_else(|| self.sketch.current_layer());
                    crate::widgets::card(ui, pal, Some(t!("Commentaires")), |ui| props::comments(ui, pal, &mut self.project.comments, &layer));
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
                req.push(Request::Status(t!("Choisir d'abord les objets (clic ou rectangle dans la vue)").into()));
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
            req.push(Request::Status(t!("Sélection sans largeur ni hauteur").into()));
            return;
        }
        let c = cg((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let target = cg((s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0);
        let r = select_frame::Xform::Scale { base: c, factor: k }
            .execute(&mut self.sketch, &sel)
            .and_then(|()| select_frame::Xform::Move(cg(target.x - c.x, target.y - c.y)).execute(&mut self.sketch, &sel));
        match r {
            Ok(()) => req.push(Request::Status(tf!("Sélection mise à l'échelle du brut (x {k:.3}) et centrée"))),
            Err(e) => req.push(Request::Status(e)),
        }
    }

    /// Boîte Étoile / Oblong : valeurs, centre (milieu du brut par défaut), puis Placer.
    fn shape_window(&mut self, ui: &mut Ui, req: &mut Vec<Request>) {
        let Some(mut d) = self.shape else { return };
        let mut open = true;
        let mut place = false;
        let mut cancel = false;
        let title = if d.star { t!("Étoile") } else { t!("Oblong") };
        egui::Window::new(title).collapsible(false).resizable(false).open(&mut open).show(ui.ctx(), |ui| {
            let row = |ui: &mut Ui, label: &str, v: &mut f64, min: f64, suffix: &str| {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(140.0, 20.0), egui::Label::new(label));
                    ui.add(
                        egui::DragValue::new(v)
                            .custom_parser(makercraft_assistant_ui::champs::lire_nombre)
                            .range(min..=1e5)
                            .speed(0.1)
                            .max_decimals(3)
                            .unite(suffix),
                    );
                });
            };
            if d.star {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(140.0, 20.0), egui::Label::new(t!("Branches")));
                    ui.add(egui::DragValue::new(&mut d.branches).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(3..=64));
                });
                row(ui, t!("Rayon extérieur"), &mut d.outer, 0.01, " mm");
                row(ui, t!("Rayon intérieur"), &mut d.inner, 0.01, " mm");
            } else {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(140.0, 20.0), egui::Label::new(t!("Longueur")));
                    ui.radio_value(&mut d.overall, true, t!("hors tout"));
                    ui.radio_value(&mut d.overall, false, t!("entraxe"));
                });
                row(ui, t!("Longueur"), &mut d.length, 0.01, " mm");
                row(ui, t!("Largeur"), &mut d.width, 0.01, " mm");
            }
            row(ui, t!("Rotation"), &mut d.rot, -360.0, "°");
            row(ui, t!("Centre X"), &mut d.cx, -1e5, " mm");
            row(ui, t!("Centre Y"), &mut d.cy, -1e5, " mm");
            ui.label(
                egui::RichText::new(t!("Posée sur le contour courant ; elle se déplace ensuite avec le cadre de sélection ou dans Propriétés."))
                    .size(12.0)
                    .weak(),
            );
            ui.horizontal(|ui| {
                if ui.button(t!("Placer")).clicked() {
                    place = true;
                }
                if ui.button(t!("Annuler")).clicked() {
                    cancel = true;
                }
            });
        });
        self.shape = Some(d);
        let mut pose = false;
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
                    (open, pose) = (false, true);
                }
                Err(e) => req.push(Request::Status(e)),
            }
        }
        if !open || cancel || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.shape = None;
            self.suite_fenetre(pose, req);
        }
    }

    /// Boîte des dégagements d'angle : rayon de la fraise, puis Appliquer.
    fn relief_window(&mut self, ui: &mut Ui, req: &mut Vec<Request>) {
        let Some((tbone, mut r)) = self.relief else { return };
        let mut go = None;
        egui::Modal::new(egui::Id::unique("degagements")).show(ui.ctx(), |ui| {
            ui.set_width(360.0);
            ui.label(egui::RichText::new(if tbone { t!("Dégagements T-bone") } else { t!("Dégagements dogbone") }).strong().size(15.0));
            ui.label(t!("À chaque coin saillant des tracés fermés choisis (poche, trou, mortaise) : une boucle du diamètre de la fraise, pour que la pièce qui s'emboîte aille jusqu'au fond."));
            ui.horizontal(|ui| {
                ui.label(t!("Rayon de la fraise"));
                ui.add(egui::DragValue::new(&mut r).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.05..=25.0).speed(0.01).max_decimals(4).unite(" mm"));
                ui.label(egui::RichText::new(format!("(Ø {})", unites::nombre(r * 2.0))).weak());
            });
            ui.horizontal(|ui| {
                if ui.button(t!("Appliquer")).clicked() {
                    go = Some(true);
                }
                if ui.button(t!("Annuler")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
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
                    Ok(0) => req.push(Request::Status(t!("Aucun coin à dégager : il faut des polylignes fermées sans arcs").into())),
                    Ok(n) => req.push(Request::Status(tf!("{n} dégagement(s) ajouté(s)"))),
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
            ui.label(egui::RichText::new(t!("Décomposer le réseau ?")).strong().size(15.0));
            ui.add_space(4.0);
            ui.label(t!("Ses exemplaires deviennent des objets séparés : le réseau ne sera plus modifiable, et la forme d'origine ne le pilotera plus."));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t!("Décomposer")).clicked() {
                    choice = Some(true);
                }
                if ui.button(t!("Annuler")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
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
        egui::Window::new(t!("Cotes de la sélection"))
            .collapsible(false)
            .resizable(false)
            .default_pos(r2d.center() - vec2(150.0, 120.0))
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                ui.set_width(300.0);
                if let Some(m) = props::editor(ui, pal, &mut self.props, &mut self.sketch, &sel, b) {
                    req.push(Request::Status(m));
                }
                if ui.button(t!("Fermer (Échap)")).clicked() {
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
        job.groups
            .iter()
            .flat_map(|g| g.ops.iter())
            .flat_map(|op| toolpaths::polylines(op, start))
            .filter(|(_, rapid)| !rapid)
            .map(|(p, _)| p)
            .collect()
    }

    /// Élément retiré des vues par le groupe « Montrer ». Ses boutons n'existent qu'à l'étape Brut :
    /// ailleurs, tout se voit.
    fn cache(&self, k: usize) -> bool {
        self.step == Step::Brut && self.hors3d[k]
    }

    fn scene3d(&mut self, pal: &Palette) -> Scene3 {
        let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
        let mut sc = Scene3::default();
        let s = self.project.stock.size;
        let (ox, oy) = toolpaths::stock_offset(&self.project);
        let montage = toolpaths::Montage::de(&self.project);
        if matches!(self.step, Step::Machine | Step::Brut) {
            bridage::scene(&self.project, pal, &mut sc, [0, 4, 1].map(|k| !self.cache(k)));
            // course de la machine, placée pour que le brut soit à sa position sur la table (t132)
            let t = self.project.machine.travel;
            let [tx, ty] = self.project.stock.on_table(t);
            let (bx, by) = (ox - tx, oy - ty);
            let c = rgb(pal.weak);
            let rect = |z: f64| vec![[bx, by, z], [bx + t[0], by, z], [bx + t[0], by + t[1], z], [bx, by + t[1], z], [bx, by, z]];
            if !self.cache(0) {
                sc.lines.push(Line3 { points: rect(-s[2]), rgb: c, width: 1.5, on_top: false });
            }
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
            && !self.cache(1)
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
        let see_through = matches!(self.step, Step::Outils | Step::Parcours | Step::Imbrication | Step::Cout | Step::Simulation | Step::Usinage);
        // étape Simulation : la matière restante (t062) à la place du brut plein
        let surface = if self.step == Step::Simulation { self.rejeu.surface(self.view3d.bouge) } else { None };
        if surface.is_none() && !self.cache(1) {
            sc.boxes.push(Box3 {
                min: [ox, oy, -s[2]],
                max: [ox + s[0], oy + s[1], 0.0],
                rgb: [196, 160, 112],
                opacity: if self.piece.present() || self.project.relief.is_some() {
                    0.2
                } else if see_through || self.step == Step::Brut {
                    0.45
                } else {
                    1.0
                },
            });
        }
        // la pièce importée va avec le dessin, le relief avec le brut
        if !self.cache(3) {
            sc.meshes.extend(self.piece_meshes());
        }
        if surface.is_none() && !self.cache(1) {
            sc.meshes.extend(self.relief_mesh());
        }
        sc.meshes.extend(surface.clone());
        for c in self.project.clamps.iter().filter(|_| !self.cache(2)) {
            bridage::bride3d(c, (ox, oy), rgb(pal.orange), rgb(pal.bad), &mut sc);
        }
        if self.step != Step::Machine && !self.cache(3) {
            for p in self.sketch.all_contours(0.05) {
                let mut pts: Vec<[f64; 3]> = p.points.iter().map(|v| montage.vers_machine(*v)).map(|v| [v.x, v.y, 0.05]).collect();
                if p.closed
                    && let Some(f) = pts.first().copied()
                {
                    pts.push(f);
                }
                sc.lines.push(Line3 { points: pts, rgb: rgb(pal.blue), width: 1.6, on_top: surface.is_none() });
            }
        }
        if see_through {
            let start = [0.0, 0.0, self.project.clearance()];
            let rapids = self.show_rapids;
            let en_simulation = surface.is_some();
            let trajets = !en_simulation || self.montrer_trajets;
            let par_copie = self.step == Step::Imbrication;
            let (feed_c, rapid_c) = (rgb(pal.orange), rgb(pal.rapid));
            let built = self.apercu();
            for (c, k) in built.copies.iter().zip(&built.rangs) {
                let mut pts: Vec<[f64; 3]> = c.points.iter().map(|v| [v.x, v.y, 0.05]).collect();
                if c.closed {
                    pts.extend(pts.first().copied());
                }
                sc.lines.push(Line3 { points: pts, rgb: rgb(couleur_copie(pal, par_copie, *k)), width: if par_copie { 2.0 } else { 1.2 }, on_top: !en_simulation });
            }
            let job = &built.job;
            for op in job.groups.iter().flat_map(|g| g.ops.iter()) {
                for (pts, rapid) in toolpaths::polylines(op, start) {
                    if if rapid { !rapids } else { !trajets } {
                        continue;
                    }
                    if en_simulation && !rapid {
                        sc.lines.extend(par_profondeur(&pts, s[2]));
                        continue;
                    }
                    sc.lines.push(Line3 {
                        points: pts,
                        rgb: if rapid { rapid_c } else { feed_c },
                        width: if rapid { 1.0 } else { 1.6 },
                        on_top: false,
                    });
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
            let ring: Vec<[f64; 3]> = (0..=24)
                .map(|i| {
                    let t = std::f64::consts::TAU * i as f64 / 24.0;
                    [r * t.cos(), r * t.sin(), 0.0]
                })
                .collect();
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

/// Commandes du prof et du maker, absentes en mode élève.
const RESERVEES: [&str; 8] = [
    "cnc.machine.choisir",
    "cnc.projet.modele.garder",
    "cnc.parcours.vitesses",
    "cnc.parcours.cote",
    "cnc.parcours.modele.enregistrer",
    "cnc.parcours.modele.tous",
    "cnc.gcode.charly",
    "cnc.charly.martyr",
];

/// Commandes permises mais retirées du ruban de l'élève, pour ne garder que l'utile.
const RARES: [&str; 22] = [
    "cnc.cmd.spline",
    "cnc.incrustation",
    "cnc.touche",
    "cnc.forme",
    "cnc.relief",
    "cnc.cmd.align",
    "cnc.cmd.stretch",
    "cnc.cmd.pedit",
    "cnc.cmd.divide",
    "cnc.cmd.measure",
    "cnc.cmd.lengthen",
    "cnc.cmd.reverse",
    "cnc.cmd.blend",
    "cnc.cmd.overkill",
    "cnc.cmd.autoconstrain",
    "cnc.grouper",
    "cnc.booleens",
    "cnc.aligner",
    "cnc.repartir",
    "cnc.parcours.texture",
    "cnc.gabarit",
    "cnc.departs",
];

/// Ruban de l'élève (t103).
fn simplifier(mut tabs: Vec<Tab>) -> Vec<Tab> {
    for t in &mut tabs {
        for g in &mut t.groups {
            g.items.retain(|i| !RESERVEES.contains(&i.id) && !RARES.contains(&i.id));
        }
        t.groups.retain(|g| !g.items.is_empty());
    }
    tabs
}

/// Commandes à fenêtre que le double clic répète.
const REPETABLES: [&str; 16] = [
    "cnc.texte",
    "cnc.etoile",
    "cnc.oblong",
    "cnc.boite",
    "cnc.touche",
    "cnc.bride_ajouter",
    "cnc.parcours.ext",
    "cnc.parcours.detourage",
    "cnc.parcours.int",
    "cnc.parcours.trait",
    "cnc.parcours.poche",
    "cnc.parcours.gravure",
    "cnc.parcours.vcarve",
    "cnc.parcours.chanfrein",
    "cnc.parcours.texture",
    "cnc.parcours.percage",
];

/// Trajectoire en traits fins, du clair (dessus du brut) au foncé (fond) : une teinte par passe.
fn par_profondeur(pts: &[[f64; 3]], epaisseur: f64) -> Vec<Line3> {
    const CLAIR: [f64; 3] = [255.0, 214.0, 120.0];
    const FONCE: [f64; 3] = [214.0, 60.0, 20.0];
    let teinte = |z: f64| {
        let t = (-z / epaisseur.max(0.01)).clamp(0.0, 1.0);
        // huit teintes au plus : une plongée ne fait pas mille traits
        let t = (t * 8.0).round() / 8.0;
        [0, 1, 2].map(|k| (CLAIR[k] + (FONCE[k] - CLAIR[k]) * t) as u8)
    };
    let mut v: Vec<Line3> = Vec::new();
    for w in pts.windows(2) {
        let rgb = teinte(w[0][2].min(w[1][2]));
        match v.last_mut() {
            Some(l) if l.rgb == rgb => l.points.push(w[1]),
            _ => v.push(Line3 { points: w.to_vec(), rgb, width: 1.0, on_top: false }),
        }
    }
    v
}

/// Couleur d'une copie : la même pour toutes, ou la sienne à l'étape Imbrication.
fn couleur_copie(pal: &Palette, par_copie: bool, k: usize) -> egui::Color32 {
    if par_copie { crate::theme::couleur_copie(k, pal.dark) } else { pal.copie }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_pupil_gets_a_shorter_ribbon() {
        let mut c = Cnc::default();
        let n = |c: &Cnc| c.ribbon().iter().flat_map(|t| &t.groups).map(|g| g.items.len()).sum::<usize>();
        let avant = n(&c);
        c.eleve = true;
        assert!(n(&c) + 25 < avant);
        assert!(c.ribbon().iter().all(|t| t.groups.iter().all(|g| !g.items.is_empty())));
        let mut req = Vec::new();
        c.command("cnc.machine.choisir", &mut req);
        assert!(c.fenetre.is_none() && matches!(req.as_slice(), [Request::Status(s)] if s.contains("professeur")));
    }

    use super::*;

    /// Table, martyr et ses vis restent dans la vue 3D du brut, à côté du reste.
    #[test]
    fn the_table_and_the_screws_are_in_the_3d_view() {
        let mut c = Cnc { step: Step::Brut, ..Cnc::default() };
        // la 3018 arrive avec son martyr, sans rien cocher
        bridage::reprendre_table(&mut c.project);
        let m = c.project.machine.martyr.clone();
        assert!(m.is_some_and(|m| m.size[2] == 12.0 && m.grille.is_some()) && c.project.machine.zones.len() == 6);
        assert_eq!(c.scene3d(&crate::theme::DARK).meshes.len(), 8);
        // tout masqué : il ne reste ni pièce, ni bloc, ni trait oublié ; à l'étape suivante tout revient
        c.origin_3d = false;
        c.hors3d = [true; 5];
        let sc = c.scene3d(&crate::theme::DARK);
        assert_eq!((sc.meshes.len(), sc.boxes.len(), sc.lines.len()), (0, 0, 0));
        c.step = Step::Dessin;
        assert!(!c.scene3d(&crate::theme::DARK).boxes.is_empty());
        c.step = Step::Brut;
        // une autre machine ne garde ni ce martyr ni ses vis
        (c.project.machine.tooldb_id, c.project.machine.name) = ("isel".into(), "Isel CPM 2018".into());
        bridage::reprendre_table(&mut c.project);
        assert!(c.project.machine.martyr.is_none() && c.project.machine.zones.is_empty());
    }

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
        t.contour = None;
        c.poser_texte(*t, &mut req);
        assert_eq!(c.sketch.current_layer(), "Texte Zoé");
        assert!(c.sketch.contours("Texte Zoé", 0.01).len() >= 4);
        assert_eq!(c.dernier_texte.as_ref().map(|t| t.text.as_str()), Some("Zoé"));
        // une police à trait unique appelle une gravure, sur le contour du texte
        let Some((fenetres::Ouverte::Parcours(p), _)) = c.fenetre.take() else { panic!("parcours") };
        assert_eq!((p.tp.kind, p.tp.layers.as_slice()), (PathKind::Gravure, ["Texte Zoé".to_owned()].as_slice()));
        assert_eq!(c.step, Step::Parcours);
    }

    #[test]
    fn a_text_goes_on_the_selected_contour_first() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        let points = vec![makercraft_geom::Vec2::new(0.0, 0.0), makercraft_geom::Vec2::new(120.0, 0.0)];
        let h = c.sketch.add_strokes("essai", "Plaque", &[makercraft_dao::text::Stroke { points, closed: false }]).unwrap_or_else(|e| panic!("{e}"));
        c.sketch.session.set_selection(h);
        let avant = c.sketch.layers().len();
        c.command("cnc.texte", &mut req);
        let Some((fenetres::Ouverte::Texte(mut t), _)) = c.fenetre.take() else { panic!("fenêtre") };
        assert_eq!(t.contour.as_deref(), Some("Plaque"));
        t.spec.text = "Zoé".into();
        assert!(makercraft_assistant_ui::Assistant::terminer(t.as_mut()).is_ok());
        c.poser_texte(*t, &mut req);
        assert_eq!(c.sketch.layers().len(), avant);
        assert!(c.sketch.contours("Plaque", 0.01).len() >= 5);
    }

    #[test]
    fn a_text_per_copy_is_kept_and_reopened() {
        use makercraft_assistant_ui::Assistant;
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.command("cnc.texte", &mut req);
        let Some((fenetres::Ouverte::Texte(mut t), _)) = c.fenetre.take() else { panic!("fenêtre") };
        (t.spec.text, t.par_copie) = ("!!nom!!".into(), true);
        assert!(t.terminer().is_err() && t.bloque("texte").is_none() && t.bloque("liste").is_some());
        t.liste = "Zoé\nLéo\nInès".into();
        assert!(t.terminer().is_ok() && t.bloque("liste").is_none());
        c.poser_texte(*t, &mut req);
        assert_eq!((c.sketch.current_layer().as_str(), c.project.grid.series[0].rows.len()), ("Texte nom", 3));
        // le texte est encore sélectionné : il se rouvre avec sa liste, à la place où il a été poussé
        let h = c.sketch.session.selection();
        c.sketch.place("déplacer", &[(h, vec![(0.0, makercraft_geom::Vec2::new(7.0, 0.0))])]).unwrap_or_else(|e| panic!("{e}"));
        let h = c.sketch.objects_on("Texte nom");
        c.sketch.session.set_selection(h);
        let centre = c.project.grid.series[0].center;
        c.command("cnc.texte", &mut req);
        let Some((fenetres::Ouverte::Texte(mut t), _)) = c.fenetre.take() else { panic!("fenêtre") };
        assert!((t.spec.center.x - centre[0] - 7.0).abs() < 0.01, "{:?}", t.spec.center);
        assert_eq!(t.table().1, vec![vec!["Zoé"], vec!["Léo"], vec!["Inès"]]);
        t.debut = 2;
        assert!(t.terminer().is_ok());
        c.poser_texte(*t, &mut req);
        assert_eq!((c.project.grid.series.len(), c.project.grid.series[0].first), (1, 1));
        // revenu à un texte simple, la série disparaît
        c.command("cnc.texte", &mut req);
        let Some((fenetres::Ouverte::Texte(mut t), _)) = c.fenetre.take() else { panic!("fenêtre") };
        (t.spec.text, t.par_copie) = ("Atelier".into(), false);
        assert!(t.terminer().is_ok());
        c.poser_texte(*t, &mut req);
        assert!(c.project.grid.series.is_empty());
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
    fn an_inlay_makes_a_pocket_and_its_plug() {
        use makercraft_assistant_ui::Assistant;
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.project.stock.size = [200.0, 100.0, 12.0];
        c.command("cnc.incrustation", &mut req);
        assert!(c.fenetre.is_none() && req.len() == 1);
        // un L : le miroir se voit
        let l = [(20.0, 20.0), (50.0, 20.0), (50.0, 30.0), (30.0, 30.0), (30.0, 60.0), (20.0, 60.0)];
        let t = makercraft_dao::text::Stroke { points: l.iter().map(|p| makercraft_geom::Vec2::new(p.0, p.1)).collect(), closed: true };
        let h = c.sketch.add_strokes("essai", "Motif", &[t]).unwrap_or_else(|e| panic!("{e}"));
        c.sketch.session.set_selection(h);
        c.command("cnc.incrustation", &mut req);
        let Some((fenetres::Ouverte::Incrustation(mut i), _)) = c.fenetre.take() else { panic!("fenêtre") };
        i.creux = 40.0;
        assert!(i.terminer().is_err());
        (i.creux, i.colle, i.scie) = (3.0, 0.3, 1.5);
        assert_eq!(i.terminer(), Ok(()));
        c.poser_incrustation(&i, &mut req);
        let v = &c.project.toolpaths;
        assert_eq!((v.len(), v[0].layers.clone(), v[1].plug), (2, vec!["Motif".to_owned()], true));
        assert!((v[1].start_depth - 2.7).abs() < 1e-9 && (v[1].depth - 4.2).abs() < 1e-9);
        // la barre du L passe de l'autre côté, sans toucher le dessin d'origine
        let k = c.sketch.contours("Incrustation tampon", 0.01);
        assert_eq!(k.len(), 2);
        let coin = k.iter().flat_map(|p| &p.points).filter(|p| (p.y - 30.0).abs() < 1e-6).map(|p| p.x).fold(f64::MAX, f64::min);
        assert!((coin - 68.0).abs() < 1e-6, "{coin}");
        let b = c.built();
        assert!(b.paths.iter().all(|p| p.warnings.is_empty()), "{:?}", b.paths);
        c.command("cnc.touche", &mut req);
        let Some((fenetres::Ouverte::Touche(mut t), _)) = c.fenetre.take() else { panic!("fenêtre") };
        assert_eq!(t.terminer(), Ok(()));
        c.poser_touche(&t, &mut req);
        assert_eq!((c.sketch.contours("Touche frettes", 0.01).len(), c.sketch.contours("Touche repères", 0.01).len()), (22, 10));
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

    /// t337 : ponts montrés sur le dessin et sur chaque copie à l'étape Imbrication.
    #[test]
    fn nesting_shows_the_tabs_of_every_piece() {
        let mut c = Cnc::default();
        c.project.stock.size = [400.0, 300.0, 3.0];
        c.project.stock.material = "mousse".into();
        let l = [(10.0, 10.0), (70.0, 10.0), (70.0, 30.0), (10.0, 30.0)];
        let t = makercraft_dao::text::Stroke { points: l.iter().map(|p| makercraft_geom::Vec2::new(p.0, p.1)).collect(), closed: true };
        c.sketch.add_strokes("essai", "Pièce", &[t]).unwrap_or_else(|e| panic!("{e}"));
        let mut tp = c.modele_parcours(PathKind::ContourExterieur);
        tp.layers = vec!["Pièce".to_owned()];
        tp.tool.diameter = 2.0;
        c.conseiller_ponts(&mut tp);
        assert_eq!((tp.tabs.count, tp.tabs.width, tp.tabs.height), (Some(4), 3.0, 0.5));
        c.project.toolpaths = vec![tp];
        c.project.grid.columns = 3;
        c.step = Step::Imbrication;
        assert_eq!(c.ponts_partout().len(), 12);
        // six par pièce : les deux de plus sur les grands côtés (y 10 et 30)
        c.project.toolpaths[0].tabs.count = Some(6);
        let v = c.ponts_partout();
        assert_eq!(v.len(), 18);
        assert_eq!(v[..6].iter().filter(|p| p.x > 10.5 && p.x < 69.5).count(), 4, "{v:?}");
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
        let bois = c
            .tooldb()
            .and_then(|db| db.materials().map_err(|e| e.to_string()))
            .unwrap_or_default()
            .into_iter()
            .find(|m| m.0.contains("bois"))
            .map(|m| m.0)
            .unwrap_or_default();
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

    /// Un clic dans la vue pendant la question du rayon ne doit pas l'effacer.
    #[test]
    fn a_rounded_rectangle_is_rounded_with_two_clicks() {
        use makercraft_dao::sketch::engine::Input;
        for (nom, coins) in [("rectang", 4), ("rectang.fillet", 8), ("rectang.chamfer", 8)] {
            let mut c = Cnc::default();
            let mut req = Vec::new();
            c.command(&format!("cnc.cmd.{nom}"), &mut req);
            for (x, y) in [(10.0, 10.0), (60.0, 50.0)] {
                let _ = c.sketch.session.input(Input::Point(makercraft_dao::sketch::cgeom::Vec2::new(x, y)));
            }
            let v = c.sketch.all_contours(0.0);
            assert_eq!(v.len(), 1, "{nom}");
            assert!(v[0].points.len() >= coins, "{nom} : {} points", v[0].points.len());
        }
    }

    /// Les trois rectangles du ruban se relisent, changent de coins et s'annulent.
    #[test]
    fn the_corners_of_a_drawn_rectangle_can_be_edited() {
        use makercraft_dao::coins::Taille;
        use makercraft_dao::sketch::engine::Input;
        for nom in ["rectang", "rectang.fillet", "rectang.chamfer"] {
            let mut c = Cnc::default();
            c.command(&format!("cnc.cmd.{nom}"), &mut Vec::new());
            for (x, y) in [(10.0, 10.0), (60.0, 50.0)] {
                let _ = c.sketch.session.input(Input::Point(makercraft_dao::sketch::cgeom::Vec2::new(x, y)));
            }
            let couche = c.sketch.all_contours(0.1).first().map(|k| k.layer.clone()).unwrap_or_default();
            let Some(&h) = c.sketch.objects_on(&couche).first() else { panic!("{nom} : rien de dessiné") };
            let lu = |c: &Cnc| c.sketch.coins_de(h).unwrap_or_else(|| panic!("{nom} : coins non reconnus"));
            let avant = lu(&c);
            assert!(avant.rectangle, "{nom}");
            c.sketch.changer_coins(h, Taille::Chanfrein(8.0, 3.0)).unwrap_or_else(|e| panic!("{e}"));
            assert!(matches!(lu(&c).taille, Taille::Chanfrein(x, y) if (x - 8.0).abs() < 1e-6 && (y - 3.0).abs() < 1e-6), "{:?}", lu(&c).taille);
            assert!(c.sketch.session.undo().is_ok());
            assert_eq!(lu(&c).taille, avant.taille, "{nom}");
        }
    }

    /// Cercles en boucle : le rayon tapé une fois sert aux suivants, d'un clic chacun (t385).
    #[test]
    fn a_locked_tool_keeps_the_typed_size() {
        use makercraft_dao::sketch::engine::Input;
        let mut c = Cnc::default();
        let mut req = Vec::new();
        let centre = |k: f64| Input::Point(makercraft_dao::sketch::cgeom::Vec2::new(k * 40.0, 0.0));
        c.command("cnc.cmd.circle", &mut req);
        c.verrouiller("cnc.cmd.circle", &mut req);
        c.sketch.session.input(centre(0.0)).unwrap_or_else(|e| panic!("{e}"));
        c.view2d.reprises.repondre(&mut c.sketch.session, sketch_view::Reponse::Texte("7.5".into())).unwrap_or_else(|e| panic!("{e}"));
        c.suite_commande(&mut req);
        for k in 1..3 {
            c.sketch.session.input(centre(f64::from(k))).unwrap_or_else(|e| panic!("{e}"));
            c.view2d.reprises.appliquer(&mut c.sketch.session).unwrap_or_else(|e| panic!("{e}"));
            c.suite_commande(&mut req);
        }
        let couche = c.sketch.current_layer();
        let rayons: Vec<f64> = c.sketch.objects_on(&couche).into_iter().filter_map(|h| c.sketch.radius_of(h)).collect();
        assert_eq!(rayons, [7.5, 7.5, 7.5]);
    }

    #[test]
    fn a_locked_tool_starts_again_until_it_is_released() {
        use makercraft_dao::sketch::engine::Input;
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.command("cnc.cmd.rectang.fillet", &mut req);
        c.verrouiller("cnc.cmd.rectang.fillet", &mut req);
        for k in 0..3 {
            for d in [0.0, 30.0] {
                let p = makercraft_dao::sketch::cgeom::Vec2::new(f64::from(k) * 40.0 + d, d);
                c.sketch.session.input(Input::Point(p)).unwrap_or_else(|e| panic!("{e}"));
            }
            c.suite_commande(&mut req);
            assert!(c.sketch.session.running.is_some());
        }
        assert_eq!(c.sketch.objects(), 3);
        // le rayon change en cours de route, le premier coin reste
        let p = |x: f64, y: f64| Input::Point(makercraft_dao::sketch::cgeom::Vec2::new(x, y));
        c.sketch.session.input(p(0.0, 50.0)).unwrap_or_else(|e| panic!("{e}"));
        c.changer_coins(40.0, &mut req);
        c.sketch.session.input(p(30.0, 80.0)).unwrap_or_else(|e| panic!("{e}"));
        req.clear();
        c.suite_commande(&mut req);
        assert_eq!(c.sketch.objects(), 4);
        assert!(matches!(req.first(), Some(Request::Status(s)) if s.contains("trop grand")));
        // un autre outil libère le verrou
        c.command("cnc.cmd.line", &mut req);
        assert!(c.verrou.is_none());
    }

    #[test]
    fn the_pieces_go_to_the_middle_together() {
        let mut c = Cnc::default();
        c.project.stock.size = [200.0, 100.0, 3.0];
        let points = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)].map(|(x, y)| makercraft_geom::Vec2::new(x, y)).to_vec();
        if let Err(e) = c.sketch.add_strokes("essai", "Plaque", &[makercraft_dao::text::Stroke { points, closed: true }]) {
            panic!("{e}");
        }
        c.project.toolpaths.push(makercraft_mkc::Toolpath { kind: PathKind::ContourExterieur, layers: vec!["Plaque".into()], enabled: true, ..Default::default() });
        // une copie tournée d'un quart de tour, 40 mm plus loin
        c.project.grid.placed = vec![makercraft_mkc::Placed { x: 60.0, y: 0.0, angle: 90.0 }];
        let boite = |c: &Cnc| {
            let piece = toolpaths::silhouette(&c.project, &c.sketch);
            let v: Vec<_> = toolpaths::layout(&c.project, &c.sketch).offsets.iter().flat_map(|o| piece.iter().map(|p| o.apply(*p)).collect::<Vec<_>>()).collect();
            let f = |k: fn(f64, f64) -> f64, d: f64| (v.iter().map(|p| p.x).fold(d, k), v.iter().map(|p| p.y).fold(d, k));
            (f(f64::min, f64::MAX), f(f64::max, f64::MIN))
        };
        let (a, b) = boite(&c);
        let mut req = Vec::new();
        c.command("cnc.grille.centrer", &mut req);
        let (a2, b2) = boite(&c);
        let s = c.stock_rect();
        assert!((a2.0 + b2.0 - s[0] - s[2]).abs() < 1e-6 && (a2.1 + b2.1 - s[1] - s[3]).abs() < 1e-6, "{a2:?} {b2:?}");
        // même encombrement : la disposition n'a pas bougé
        assert!((b2.0 - a2.0 - b.0 + a.0).abs() < 1e-6 && (b2.1 - a2.1 - b.1 + a.1).abs() < 1e-6);
        // annuler remet le dessin et les copies, rétablir les recentre
        let pareil = |c: &Cnc, x: (f64, f64)| (boite(c).0.0 - x.0).abs() < 1e-6 && (boite(c).0.1 - x.1).abs() < 1e-6;
        c.revenir(true, &mut req);
        assert!(pareil(&c, a), "{:?}", boite(&c));
        c.revenir(false, &mut req);
        assert!(pareil(&c, a2), "{:?}", boite(&c));
        // déplacement déjà annulé à l'étape Dessin : pas de second recul
        assert!(c.sketch.session.undo().is_ok());
        assert!(c.sketch.session.undo().is_ok());
        assert!(c.sketch.session.undo().is_ok());
        c.revenir(true, &mut req);
        assert!(pareil(&c, a), "{:?}", boite(&c));
    }

    #[test]
    fn the_section_opens_the_material_in_3d() {
        let mut c = Cnc::default();
        c.project.stock.size = [60.0, 40.0, 5.0];
        let job = c.apercu().job.clone();
        c.rejeu.suivre(&job, 0.0);
        let haut = |c: &mut Cnc| c.rejeu.surface(false).map_or(0, |m| m.mesh.positions.len());
        let entier = haut(&mut c);
        c.rejeu.coupes[0].montrer = true;
        let coupe = haut(&mut c);
        assert!(coupe > 0 && coupe < entier * 3 / 4, "{coupe} / {entier}");
        // les deux coupes ensemble : il reste un quart de la pièce
        c.rejeu.coupes[1].montrer = true;
        let quart = haut(&mut c);
        assert!(quart > 0 && quart < coupe * 3 / 4, "{quart} / {coupe}");
        assert_eq!(c.rejeu.lignes_coupe().len(), 2);
        c.rejeu.coupes = Default::default();
        assert_eq!(haut(&mut c), entier);
    }

    #[test]
    fn a_window_tool_comes_back_until_cancelled() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.command("cnc.etoile", &mut req);
        c.verrouiller("cnc.etoile", &mut req);
        for _ in 0..3 {
            c.shape = None;
            c.suite_fenetre(true, &mut req);
            assert!(c.shape.is_some());
        }
        c.shape = None;
        c.suite_fenetre(false, &mut req);
        assert!(c.shape.is_none() && c.verrou_fenetre.is_none());
        // les points de construction gardent aussi leur verrou
        c.command("cnc.cmd.point.construction", &mut req);
        c.verrouiller("cnc.cmd.point.construction", &mut req);
        assert_eq!(c.verrou.as_deref(), Some("point.construction"));
        c.sketch.session.cancel();
        c.suite_commande(&mut req);
        assert!(c.verrou.is_some() && c.sketch.session.running.is_some());
    }
}
