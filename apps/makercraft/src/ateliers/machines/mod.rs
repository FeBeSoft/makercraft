//! Atelier Machines : page en onglets (Fiche, Pilotage, Calibrage, Réglages Grbl, Entretien et
//! journal) autour d'une machine Grbl 1.1 / grblHAL pilotée par l'extension `machine` (port
//! série USB ou émulateur intégré).
//!
//! Sûreté : l'émulateur est le port choisi par défaut ; sur une vraie machine, l'envoi d'un
//! programme et la mise en marche de la broche sont confirmés, et sans zéro valable les
//! déplacements manuels longs demandent une ou deux validations (voir `equip`).
//! Le mode d'utilisation (maker, prof, élève) règle ce qui est permis (`equip::Rights`).

mod calibrage;
mod camera;
mod camera_usb;
mod entretien;
pub mod equip;
mod fiche;
pub mod isel;
mod journal;
mod pilotage;
mod procedures;
mod reglages;
mod surete;
mod vue;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, RichText, Ui, vec2};
use makercraft_langue::{n, t, tf};
use makercraft_ext_machine::codes;
use makercraft_ext_machine::program::ProgramText;
use makercraft_ext_machine::transport::{PortInfo, list_ports};
use makercraft_ext_machine::{Controller, ControllerOptions, Event, MachineState, MachineStatus, OnError, Pilote, Progress, TransportConfig};
use makercraft_tooldb::{CutEntry, Profile, ProfileTool, ToolDb};

use self::calibrage::ZeroStep;
use self::equip::{CalResult, Equipment, Procedure, Reference, Rights};
use crate::fichiers_charly::{self, Lecteur};
use crate::icons::Icon;
use crate::prefs::{Mode, Prefs, Units};
use crate::ribbon::{Group, Item, Tab, Tone};
use crate::theme::Palette;
use crate::widgets::{self, Kind};

/// Vitesses série proposées.
pub const BAUDS: [u32; 6] = [9_600, 19_200, 38_400, 57_600, 115_200, 250_000];
/// Pas de déplacement manuel proposés par défaut (mm), modifiables par clic droit.
pub const STEPS: [f64; 4] = [0.1, 1.0, 5.0, 10.0];
/// Les mêmes en pouces (0.001, 0.01, 0.1 et 0.25 in), jamais plus longs que ceux en mm.
pub const STEPS_IN: [f64; 4] = [0.0254, 0.254, 2.54, 6.35];
const LOG_MAX: usize = 400;
/// Libellé du port de l'émulateur dans la liste des ports.
const EMULATOR: &str = n!("Émulateur (essai sans machine)");

/// Entrée de la liste « Machine » qui ouvre Options > Machines.
const ISEL: &str = n!("Isel à carte IMC4 (CPM 2018-TS)...");
const CHARLY: &str = n!("Charly Robot (interface à part)...");

/// Ce que l'atelier demande à l'application.
pub enum Request {
    Status(String),
    /// Mémoriser le port et la vitesse choisis.
    Port(String, u32),
    /// Mémoriser les équipements déclarés d'une machine (identifiant du profil).
    Equipment(String, Box<Equipment>),
    /// Ouvrir la bibliothèque de l'atelier Outils.
    Outils,
    /// Ouvrir Options > Machines (Interface Charly).
    OptionsMachines,
    /// Lancement demandé en mode élève : le mot de passe du prof l'autorise.
    Validation,
}

/// Onglets de la page Machines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Fiche,
    Pilotage,
    Calibrage,
    Reglages,
    Entretien,
}

impl Page {
    /// Rubrique d'aide de la page.
    pub fn help_topic(self) -> &'static str {
        match self {
            Self::Fiche => "machines.fiche",
            Self::Pilotage => "machines.pilotage",
            Self::Calibrage => "machines.calibrage",
            Self::Reglages => "machines.reglages",
            Self::Entretien => "machines.entretien",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Fiche => t!("Fiche"),
            Self::Pilotage => t!("Pilotage"),
            Self::Calibrage => t!("Calibrage"),
            Self::Reglages => t!("Réglages Grbl"),
            Self::Entretien => t!("Entretien et journal"),
        }
    }

    /// Onglet réservé aux réglages (masqué en mode élève).
    fn expert(self) -> bool {
        matches!(self, Self::Calibrage | Self::Reglages | Self::Entretien)
    }

    /// Titre de l'onglet du ruban : le pilotage est l'onglet Accueil.
    fn tab_label(self) -> &'static str {
        match self {
            Self::Pilotage => t!("Accueil"),
            Self::Entretien => t!("Entretien"),
            p => p.label(),
        }
    }

    /// Ordre des onglets du ruban.
    const TABS: [Self; 5] = [Self::Pilotage, Self::Fiche, Self::Calibrage, Self::Reglages, Self::Entretien];
}

struct Program {
    path: PathBuf,
    /// Lignes à envoyer et commentaires des pauses `M0` (rappel d'outil et de pince).
    text: ProgramText,
    /// Programme entier, quand `text` est une reprise en cours de route (t074).
    entier: Option<ProgramText>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    Idle,
    Running,
    Finished,
    Aborted,
}

/// Confirmation demandée avant une action sur une vraie machine.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Confirm {
    Program,
    Spindle,
    /// Reprise après un changement d'outil sans avoir refait le Z.
    SansZ,
    /// Déplacement manuel sans zéro valable : validation `n` sur `of`.
    Jog {
        d: [f64; 3],
        absolute: bool,
        n: u8,
        of: u8,
    },
}

/// Chronomètre d'un programme en cours, pauses déduites (journal de coupe).
#[derive(Debug, Clone, Copy)]
struct RunClock {
    started: Instant,
    paused: Duration,
    pause_from: Option<Instant>,
}

impl RunClock {
    fn new() -> Self {
        Self { started: Instant::now(), paused: Duration::ZERO, pause_from: None }
    }

    /// Suit l'état de pause de la machine (appelé à chaque lecture des événements).
    fn sync(&mut self, paused: bool) {
        match (paused, self.pause_from) {
            (true, None) => self.pause_from = Some(Instant::now()),
            (false, Some(t)) => {
                self.paused += t.elapsed();
                self.pause_from = None;
            }
            _ => {}
        }
    }

    /// Minutes de marche, pauses déduites.
    fn minutes(&self) -> f64 {
        let pause = self.paused + self.pause_from.map_or(Duration::ZERO, |t| t.elapsed());
        self.started.elapsed().saturating_sub(pause).as_secs_f64() / 60.0
    }
}

pub struct Machines {
    /// Fenêtre de la fraiseuse Isel (t089).
    isel: Option<isel::Isel>,
    ports: Vec<PortInfo>,
    /// Fenêtre « Reprendre à une ligne » : ligne choisie (à partir de 0).
    reprise: Option<usize>,
    camera: camera::Camera,
    /// Chronomètre du programme en cours.
    clock: Option<RunClock>,
    /// Temps de coupe des programmes finis, à noter dans le journal du magasin.
    cuts: Vec<CutEntry>,
    pub port: String,
    pub baud: u32,
    /// Émulateur intégré (aucune machine réelle) : port par défaut.
    pub emulator: bool,
    ctrl: Option<Controller>,
    transport: String,
    firmware: Option<String>,
    status: MachineStatus,
    log: VecDeque<String>,
    input: String,
    program: Option<Program>,
    progress: Progress,
    run: Run,
    paused: bool,
    /// Dernière alarme reçue, tant que la machine reste en alarme (bandeau d'état).
    alarm: Option<u16>,
    /// Pause programmée (`M0`) en cours : commentaire qui la précède dans le programme.
    pause_note: Option<String>,
    /// Machine arrêtée sur un `M0` retenu : elle peut bouger pendant ce temps.
    pause_m0: Option<surete::PauseM0>,
    /// Reprise demandée à l'instant : un rapport « en pause » peut encore arriver.
    repris: Option<Instant>,
    /// Ligne refusée par Grbl, choix attendu.
    refus: Option<surete::Refus>,
    panne: Option<surete::Panne>,
    /// ARRÊT demandé, la machine freine.
    stop_demande: bool,
    /// Départ retenu parce que la correction de calibrage ne peut pas s'appliquer : raison, départ.
    sans_correction: Option<(String, surete::Depart)>,
    steps: [f64; 4],
    step: f64,
    /// Pas en cours de modification (clic droit) : index et valeur.
    step_edit: Option<(usize, f64)>,
    feed: f64,
    rpm: f64,
    confirm: Option<Confirm>,
    /// Validations déjà données pour les déplacements sans zéro valable (séance en cours).
    jog_ok: u8,
    // machine et équipements
    profiles: Vec<Profile>,
    profile: usize,
    tools: Vec<ProfileTool>,
    db_error: Option<String>,
    equipment: Equipment,
    reference: Reference,
    /// Prise d'origine `$H` demandée, en attente de la fin du cycle.
    homing: bool,
    mode: Mode,
    page: Page,
    view: vue::View,
    console_open: bool,
    /// Photo de la machine : fichier et texture (aucune si illisible).
    photo_tex: fiche::Picture,
    logo_tex: fiche::Picture,
    /// Adresses du constructeur en cours de modification dans la fiche.
    edit_links: bool,
    /// Page web à ouvrir au prochain affichage.
    open_url: Option<String>,
    /// Zéro table en coordonnées machine : coin avant gauche, Z au dessus du martyr (la cale
    /// glissée sous l'outil est déduite).
    table_origin: [f64; 3],
    /// Épaisseur de la cale (feuille de papier, lame) utilisée pour les prises de Z à la main :
    /// zéro table et « Refaire le Z » (mm).
    shim_mm: f64,
    /// Zéro table guidé en cours : étape (aucune hors de l'assistant).
    zero_step: Option<ZeroStep>,
    /// Pas des déplacements de l'assistant de zéro table (mm).
    zero_jog: f64,
    /// Procédure guidée ouverte, et la suite de palpage qu'elle attend.
    proc: Option<procedures::Ouverte>,
    attente: Option<procedures::Attente>,
    /// Pourquoi le dernier palpage a été abandonné.
    souci: Option<String>,
    /// La sonde a été vue fermée au moins une fois depuis la connexion.
    sonde_vue: bool,
    /// Endroit (X, Y machine) où le Z pièce a été pris, pour la correction de pente.
    z_pris: Option<[f64; 2]>,
    /// Ligne d'origine de chaque ligne envoyée, quand le programme est corrigé à l'envoi.
    source: Vec<usize>,
    /// Réglages `$n` lus sur la carte (onglet Réglages Grbl).
    reglages: reglages::Reglages,
    /// Journal et entretien de la machine choisie.
    journal: journal::Journal,
    journal_filtre: Option<journal::Genre>,
    /// Bilan demandé après un programme terminé.
    bilan: Option<entretien::Bilan>,
    /// Mode élève : le prof peut autoriser un lancement par son mot de passe.
    pub validation: bool,
    /// Interface Charly installée : ouvre les `.pcb` et les `.fao`.
    pub lecteur: Option<Lecteur>,
}

impl Default for Machines {
    fn default() -> Self {
        Self {
            isel: None,
            ports: Vec::new(),
            reprise: None,
            camera: camera::Camera::default(),
            clock: None,
            cuts: Vec::new(),
            port: String::new(),
            baud: 115_200,
            emulator: true,
            ctrl: None,
            transport: String::new(),
            firmware: None,
            status: MachineStatus::default(),
            log: VecDeque::new(),
            input: String::new(),
            program: None,
            progress: Progress::default(),
            run: Run::Idle,
            paused: false,
            alarm: None,
            pause_note: None,
            pause_m0: None,
            repris: None,
            refus: None,
            panne: None,
            stop_demande: false,
            sans_correction: None,
            steps: STEPS,
            step: 1.0,
            step_edit: None,
            feed: 600.0,
            rpm: 10_000.0,
            confirm: None,
            jog_ok: 0,
            profiles: Vec::new(),
            profile: 0,
            tools: Vec::new(),
            db_error: None,
            equipment: Equipment::default(),
            reference: Reference::None,
            homing: false,
            mode: Mode::Maker,
            page: Page::Fiche,
            view: vue::View::Iso,
            console_open: true,
            photo_tex: None,
            logo_tex: None,
            edit_links: false,
            open_url: None,
            table_origin: [0.0; 3],
            shim_mm: 0.10,
            zero_step: None,
            zero_jog: 1.0,
            proc: None,
            attente: None,
            souci: None,
            sonde_vue: false,
            z_pris: None,
            source: Vec::new(),
            reglages: reglages::Reglages::default(),
            journal: journal::Journal::default(),
            journal_filtre: None,
            bilan: None,
            validation: false,
            lecteur: None,
        }
    }
}

/// Lit un programme G-code : seules les lignes que le contrôleur enverra sont gardées (sans les
/// commentaires ni les lignes vides), pour que le compte affiché soit celui de l'envoi ; les
/// commentaires qui précèdent les pauses `M0` sont gardés à part.
pub fn read_program(path: &Path, lecteur: Option<&Lecteur>) -> Result<ProgramText, String> {
    // programmes des Charly (t315) : rendus en G-code par l'Interface Charly
    if fichiers_charly::concerne(path) {
        let lu = lecteur.ok_or(t!(fichiers_charly::ABSENTE))?.lire(path)?;
        return Ok(ProgramText::parse(&lu.gcode.ok_or(t!("ce fichier est un dessin, à importer dans l'atelier CNC"))?));
    }
    let octets = std::fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
    let text = String::from_utf8(octets).map_err(|e| format!("{} : {e}", path.display()))?;
    Ok(ProgramText::parse(&text))
}

impl Machines {
    /// Page Machines selon les préférences : port, mode, machines de la banque et équipements.
    pub fn from_prefs(prefs: &Prefs) -> Self {
        let mut m = Self { port: prefs.port.clone(), baud: prefs.baud, mode: prefs.mode, ..Self::default() };
        match ToolDb::open(&Prefs::dir().join("outils")).and_then(|db| Ok((db.profiles()?, db))) {
            Ok((profiles, db)) => {
                m.profiles = profiles;
                if let Some(p) = m.profiles.first() {
                    m.tools = db.profile_tools(&p.id).unwrap_or_default();
                    m.equipment = prefs.equipment.get(&p.id).cloned().unwrap_or_default();
                    m.journal = journal::Journal::ouvrir(&p.id);
                }
            }
            Err(e) => m.db_error = Some(e.to_string()),
        }
        m
    }

    pub fn connected(&self) -> bool {
        self.ctrl.is_some()
    }

    pub fn state_label(&self) -> &'static str {
        if self.connected() { self.status.state.label() } else { t!("déconnectée") }
    }

    /// Un programme peut partir, tout de suite ou après la validation du prof.
    fn lancement(&self) -> bool {
        self.connected() && self.run != Run::Running && !self.occupe() && self.program.is_some() && (self.rights().run_program || self.validation)
    }

    fn lancer(&mut self) {
        if self.emulator {
            self.start();
        } else {
            self.confirm = Some(Confirm::Program);
        }
    }

    /// Le prof vient de valider : le programme chargé part, une fois.
    pub fn lancer_valide(&mut self) {
        if self.validation && self.lancement() {
            self.lancer();
        }
    }

    /// Un programme est en cours d'envoi.
    pub fn usine(&self) -> bool {
        self.run == Run::Running || self.isel.as_ref().is_some_and(isel::Isel::occupee)
    }

    /// Fenêtre de la fraiseuse Isel, dessinée quel que soit l'atelier : l'arrêt reste sous la main.
    /// Renvoie ses réglages s'ils ont changé.
    pub fn isel_ui(&mut self, ctx: &egui::Context, pal: &Palette, connus: &isel::Reglages) -> Option<isel::Reglages> {
        let i = self.isel.as_mut()?;
        let ouvert = i.show(ctx, pal);
        let r = (i.r != *connus).then(|| i.r.clone());
        if !ouvert {
            self.isel = None;
        }
        r
    }

    pub fn nom_programme(&self) -> String {
        self.program.as_ref().and_then(|p| p.path.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn rights(&self) -> Rights {
        Rights::of(self.mode)
    }

    fn profile(&self) -> Option<&Profile> {
        self.profiles.get(self.profile)
    }

    /// Courses de la machine choisie (300 x 180 x 45 sans profil).
    fn travel(&self) -> [f64; 3] {
        self.profile().map_or([300.0, 180.0, 45.0], |p| p.travel_mm)
    }

    /// Position de l'outil sur la table (mm), si la position machine est connue.
    fn table_pos(&self) -> Option<[f64; 3]> {
        let m = &self.status.mpos;
        match self.reference {
            Reference::None => None,
            Reference::TableZero => Some([m.x - self.table_origin[0], m.y - self.table_origin[1], m.z - self.table_origin[2]]),
            Reference::Homed => Some([m.x, m.y, m.z]),
        }
    }

    /// Résumé pour la barre d'état de l'application.
    pub fn status_summary(&self) -> String {
        if !self.connected() {
            return t!("Déconnectée").to_owned();
        }
        let link = if self.emulator { t!("Émulateur").to_owned() } else { self.port.clone() };
        let buffer = self.status.buffer.map(|(_, rx)| tf!(" · Tampon {rx} octets")).unwrap_or_default();
        let zero = match self.reference {
            Reference::None => t!("Position non référencée"),
            Reference::TableZero => t!("Zéro table valable"),
            Reference::Homed => t!("Axes référencés"),
        };
        tf!("Connecté · {link}{buffer} · {zero}")
    }

    fn rpm_max(&self) -> f64 {
        self.profile().map_or(20_000.0, |p| p.spindle_rpm_max)
    }

    fn log(&mut self, s: impl Into<String>) {
        self.log.push_back(s.into());
        while self.log.len() > LOG_MAX {
            self.log.pop_front();
        }
    }

    /// Prend le zéro table : `origin` est le coin avant gauche en coordonnées machine, Z au dessus
    /// du martyr (cale déjà déduite). Le résultat est daté et enregistré dans la fiche de la
    /// machine ; la ligne du journal tient lieu de journal des calibrages en attendant t026i.
    fn set_table_zero(&mut self, origin: [f64; 3], measure: String, req: &mut Vec<Request>) {
        self.table_origin = origin;
        self.reference = Reference::TableZero;
        self.log(tf!("Zéro table pris pour la séance : {measure}"));
        self.noter(journal::Genre::Calibrage, tf!("Zéro table : {measure}"));
        self.equipment.record(Procedure::TableZero, CalResult::today(measure));
        self.save_equipment(req);
    }

    /// Demande l'enregistrement des équipements et du calibrage de la machine choisie.
    fn save_equipment(&self, req: &mut Vec<Request>) {
        if let Some(p) = self.profile() {
            req.push(Request::Equipment(p.id.clone(), Box::new(self.equipment.clone())));
        }
    }

    /// La position machine n'est plus sûre : zéro table et prise d'origine sont à refaire.
    fn lose_reference(&mut self, why: &str) {
        if self.reference != Reference::None {
            self.log(tf!("Position perdue ({why}) : zéro table ou prise d'origine à refaire"));
        }
        self.reference = Reference::None;
        self.homing = false;
        self.jog_ok = 0;
        if self.zero_step == Some(ZeroStep::Corners) {
            self.zero_step = None;
        }
        self.abandonner(why);
    }

    pub fn refresh_ports(&mut self) {
        match list_ports() {
            Ok(p) => self.ports = p,
            Err(e) => self.log(tf!("Ports série : {e}")),
        }
    }

    pub fn connect(&mut self) -> Result<String, String> {
        let config = if self.emulator { TransportConfig::Emulator } else { TransportConfig::Serial { port: self.port.clone(), baud: self.baud } };
        if !self.emulator && self.port.is_empty() {
            return Err(t!("aucun port série choisi").into());
        }
        let c = Controller::connect(&config, Self::options()).map_err(|e| e.to_string())?;
        self.brancher(c);
        let what = if self.emulator { t!("émulateur").to_owned() } else { tf!("{} à {} bauds", self.port, self.baud) };
        self.log(tf!("Connexion : {what}"));
        Ok(tf!("Connexion à {what}"))
    }

    /// Une ligne refusée met la machine en pause, et les `M0` sont gérés ici.
    fn options() -> ControllerOptions {
        ControllerOptions { on_error: OnError::Pause, hold_m0: true, ..ControllerOptions::default() }
    }

    fn brancher(&mut self, c: Controller) {
        self.ctrl = Some(c);
        self.firmware = None;
        self.debranchee();
        self.panne = None;
        self.lose_reference("connexion");
        self.sonde_vue = false;
        self.z_pris = None;
    }

    /// Remet à zéro ce qui dépend d'une session.
    fn debranchee(&mut self) {
        self.status = MachineStatus::default();
        self.run = Run::Idle;
        self.fin_pause();
        self.refus = None;
        self.sans_correction = None;
        self.stop_demande = false;
        self.repris = None;
    }

    pub fn disconnect(&mut self) {
        if let Some(c) = self.ctrl.take() {
            c.disconnect();
            self.log(t!("Déconnecté"));
        }
        self.debranchee();
        self.lose_reference(t!("déconnexion"));
    }

    /// Lit les événements du contrôleur (à chaque image).
    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.ctrl else { return };
        let events: Vec<Event> = c.events().try_iter().take(500).collect();
        let mut lost = None;
        // programme en cours au début de cette lecture
        let coupe = self.run == Run::Running && !self.stop_demande;
        for ev in events {
            match ev {
                Event::Connected { transport } => {
                    self.transport = transport.clone();
                    self.log(tf!("Connecté ({transport})"));
                }
                Event::Firmware(f) => {
                    self.firmware = Some(format!("{:?} {}", f.firmware, f.version()));
                }
                Event::Status(s) => {
                    self.status = s;
                    self.on_state();
                }
                Event::Sent { .. } => {}
                Event::Ack { line, result: Err(code), .. } => {
                    let d = codes::error(code).map_or_else(|| t!("erreur inconnue").to_owned(), |c| c.explain());
                    self.log(tf!("error:{code} sur « {line} » : {d}"));
                }
                Event::Ack { .. } => {}
                Event::Alarm(code) => {
                    let d = codes::alarm(code).map_or_else(|| t!("alarme inconnue").to_owned(), |c| c.explain());
                    self.log(format!("ALARME {code} : {d}"));
                    if self.alarm != Some(code) {
                        self.noter(journal::Genre::Alarme, format!("{code} : {d}"));
                    }
                    self.alarm = Some(code);
                    // 4 et 5 : palpage raté, la carte sait toujours où elle est
                    match code {
                        4 => self.abandonner(t!("la sonde touchait déjà avant de partir")),
                        5 => self.abandonner(t!("la sonde n'a rien touché")),
                        _ => self.lose_reference("alarme"),
                    }
                }
                Event::Probe { at, contact } => self.contact([at.x, at.y, at.z], contact),
                Event::Line(l) => {
                    if let Some((n, v)) = reglages::ligne(&l) {
                        self.reglages.valeurs.insert(n, v);
                    }
                    self.log(l);
                }
                Event::Progress(p) => self.progress = self.avancement(p),
                Event::ProgramFinished(p) => {
                    let p = self.avancement(p);
                    self.progress = p;
                    let minutes = self.clock.as_ref().map_or(0.0, RunClock::minutes);
                    self.finish_run(p.acked, false);
                    if minutes >= 0.05 {
                        let programme = self
                            .program
                            .as_ref()
                            .and_then(|g| g.path.file_name())
                            .map_or_else(|| t!("Programme").to_owned(), |n| n.to_string_lossy().into_owned());
                        self.bilan = Some(entretien::Bilan { programme, minutes, resultat: None, note: String::new() });
                    }
                    self.run = Run::Finished;
                    self.fin_pause();
                    self.log(tf!("Programme terminé : {} ligne(s), {} erreur(s)", p.acked, p.errors));
                    if p.errors > 0
                        && let Some(c) = &self.ctrl
                    {
                        // la ligne refusée était peut-être le M5 de la fin
                        c.spindle(false, 0.0);
                    }
                }
                Event::ProgramAborted(p) => {
                    let p = self.avancement(p);
                    self.progress = p;
                    self.finish_run(p.acked, false);
                    self.run = Run::Aborted;
                    self.fin_pause();
                    self.refus = None;
                    self.log(tf!("Programme arrêté à la ligne {}", p.acked));
                }
                Event::Issue(i) => self.probleme(i),
                Event::Refused { n, line, code } => self.refusee(n, line, code),
                Event::ProgramPaused { n } => self.pause_programme(n),
                Event::Stopped { clean } => self.arretee(clean),
                Event::Disconnected { reason } => {
                    lost = Some(reason.unwrap_or_else(|| t!("liaison fermée").into()));
                }
            }
        }
        if let Some(k) = &mut self.clock {
            k.sync(self.paused);
        }
        if let Some(r) = lost {
            let active = self.run == Run::Running
                || self.status.spindle > 0.0
                || matches!(self.status.state, MachineState::Run | MachineState::Jog | MachineState::Home);
            self.finish_run(self.progress.acked, false);
            self.log(tf!("Déconnecté : {r}"));
            self.ctrl = None;
            self.debranchee();
            // l'abandon du programme arrive juste avant la fin de la liaison
            self.panne = (active || coupe).then_some(surete::Panne::Liaison);
            self.lose_reference(t!("liaison perdue"));
        }
        if self.ctrl.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Suit l'état reçu : fin d'alarme, fin de prise d'origine, pause programmée (`M0`).
    fn on_state(&mut self) {
        let st = self.status.state;
        if self.panne == Some(surete::Panne::Muette { coupee: true }) {
            self.panne = None;
        }
        self.suivre_pause();
        if self.pause_m0.is_some() {
            return;
        }
        if st != MachineState::Alarm {
            self.alarm = None;
        }
        if self.homing && st == MachineState::Idle {
            self.homing = false;
            self.reference = Reference::Homed;
            self.log(t!("Prise d'origine faite : axes référencés"));
        }
        if st != MachineState::Hold {
            if self.pause_note.take().is_some() {
                self.paused = false;
            }
            return;
        }
        if self.repris.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            return;
        }
        // en pause sans que l'opérateur l'ait demandé : c'est un M0 du programme
        if self.run == Run::Running && !self.paused && self.pause_note.is_none() {
            let note = self.program.as_ref().and_then(|p| p.text.note_before(self.progress.sent)).map(str::to_owned);
            let note = note.unwrap_or_else(|| t!("pause du programme (M0)").to_owned());
            self.log(tf!("Pause programme : {note}  -  Reprise pour continuer"));
            self.pause_note = Some(note);
            self.paused = true;
        }
    }

    /// Message du bandeau d'état : alarme en cours ou rappel de la pause programmée.
    pub fn banner(&self) -> Option<(bool, String)> {
        if let Some(code) = self.alarm {
            let t =
                codes::alarm(code).map_or_else(|| tf!("Alarme {code}"), |c| tf!("Alarme {code} : {} - à faire : {}", c.label(), c.action));
            return Some((true, t));
        }
        if let Some(p) = self.panne {
            return Some((true, p.texte().to_owned()));
        }
        self.pause_note.as_ref().map(|n| {
            let tool = est_changement_outil(n);
            let extra = if tool { t!("  -  Outil changé : refaire le Z (XY conservés)") } else { "" };
            let fixe = self.pause_m0.as_ref().and_then(|p| p.fixe.as_ref()).map(|e| tf!("  -  Ne pas bouger la machine : {e}")).unwrap_or_default();
            (false, tf!("Pause : {n}{extra}") + &fixe)
        })
    }

    /// Fin d'un programme (terminé, arrêté ou liaison perdue) : son temps de marche est réparti
    /// entre ses outils (`T`) au prorata des mouvements d'usinage déjà faits. `outil` : le
    /// programme continue après un changement d'outil.
    fn finish_run(&mut self, acked: usize, outil: bool) {
        let (Some(k), Some(p)) = (self.clock.take(), &self.program) else { return };
        let minutes = k.minutes();
        if minutes < 0.05 {
            return;
        }
        let machine = self.profile().map_or_else(|| t!("Machine").to_owned(), |p| makercraft_langue::banque(&p.name).to_owned());
        let date = equip::today();
        let name = p.path.file_name().map_or_else(|| "programme".to_owned(), |n| n.to_string_lossy().into_owned());
        let mut outils = Vec::new();
        let vitesses = p.text.tool_speeds();
        for (number, share) in p.text.tool_shares(acked) {
            outils.push(format!("T{number}"));
            self.cuts.push(CutEntry {
                date: date.clone(),
                machine: machine.clone(),
                number,
                minutes: minutes * share,
                rpm: vitesses.iter().find(|(t, _)| *t == number).map_or(0.0, |v| v.1),
                material: p.text.material.clone(),
            });
        }
        // journal de la machine : heures de broche et ligne d'usinage, corrections comprises
        let ov = match self.status.overrides {
            (f, r, s) if (f, r, s) != (100, 100, 100) && f > 0 => tf!(", corrections avance {f} % rapides {r} % broche {s} %"),
            _ => String::new(),
        };
        let fin = if outil { t!(", avant la pause").to_owned() } else if acked < p.text.lines.len() { tf!(", arrêté à la ligne {acked}") } else { String::new() };
        let outils = if outils.is_empty() { String::new() } else { tf!(", outils {}", outils.join(" ")) };
        self.journal.broche_minutes += minutes;
        self.noter(journal::Genre::Usinage, format!("{name} : {minutes:.0} min{outils}{ov}{fin}"));
    }

    /// Temps de coupe à noter dans le journal du magasin (vidé à la lecture).
    pub fn take_cuts(&mut self) -> Vec<CutEntry> {
        std::mem::take(&mut self.cuts)
    }

    pub fn load_program(&mut self, path: &Path) -> Result<String, String> {
        let text = read_program(path, self.lecteur.as_ref())?;
        let n = text.lines.len();
        self.program = Some(Program { path: path.to_path_buf(), text, entier: None });
        self.progress = Progress { total: n, ..Progress::default() };
        self.run = Run::Idle;
        Ok(tf!("{n} ligne(s) chargée(s)"))
    }

    /// Reprend le programme à la ligne `line` (t074), après la fenêtre qui en montre le détail.
    fn reprendre(&mut self, line: usize) {
        self.partir(surete::Depart::Ligne(line), false);
    }

    fn start(&mut self) {
        self.partir(surete::Depart::Debut, false);
    }

    /// Avancement compté en lignes du fichier : un arc corrigé part en plusieurs segments.
    fn avancement(&self, p: Progress) -> Progress {
        let (Some(total), false) = (self.program.as_ref().map(|g| g.text.lines.len()), self.source.is_empty()) else { return p };
        let ligne = |n: usize| self.source.get(n).copied().unwrap_or(total);
        Progress { total, sent: ligne(p.sent), acked: ligne(p.acked), errors: p.errors }
    }

    /// Déplacement manuel relatif (`absolute` : retour au zéro pièce en X et Y), après les
    /// validations nécessaires sans zéro valable.
    fn jog(&mut self, d: [f64; 3], absolute: bool) {
        if !self.connected() || self.occupe() {
            return;
        }
        // zéro table : X et Y restent sur la table (course moins 5 mm de chaque côté)
        let mut d = d;
        if self.reference == Reference::TableZero
            && let Some(pos) = self.table_pos()
        {
            let zone = equip::table_zone(self.travel());
            if absolute {
                let w = &self.status.wco;
                let (x, y) = (w.x - self.table_origin[0], w.y - self.table_origin[1]);
                if !(0.0..=zone[0]).contains(&x) || !(0.0..=zone[1]).contains(&y) {
                    self.log(t!("Retour au zéro pièce refusé : il est hors de la table (course moins 5 mm de chaque côté)"));
                    return;
                }
            } else {
                let c = equip::clamp_jog(pos, d, self.travel());
                if c != d {
                    self.log(t!("Déplacement limité au bord de la table (course moins 5 mm de chaque côté)"));
                }
                if c.iter().all(|v| v.abs() < 1e-9) {
                    return;
                }
                d = c;
            }
        }
        let dist = if absolute { self.status.wpos.x.hypot(self.status.wpos.y) } else { d.iter().map(|v| v * v).sum::<f64>().sqrt() };
        let need = equip::jog_validations(self.reference, self.emulator, dist);
        if need > self.jog_ok {
            self.confirm = Some(Confirm::Jog { d, absolute, n: self.jog_ok + 1, of: need });
            return;
        }
        self.do_jog(d, absolute);
    }

    fn do_jog(&mut self, d: [f64; 3], absolute: bool) {
        let feed = self.feed.min(self.rights().max_jog_feed);
        self.a_bouge();
        let Some(c) = &self.ctrl else { return };
        if absolute {
            c.jog_to_work_xy_zero(feed);
        } else {
            c.jog_by(d[0], d[1], d[2], feed);
        }
    }

    fn spindle_on(&mut self) {
        let rpm = self.rpm.clamp(0.0, self.rpm_max());
        if let Some(c) = &self.ctrl {
            c.spindle(true, rpm);
            self.log(tf!("Broche en marche à {rpm:.0} tr/min"));
        }
    }

    /// Choix d'une autre machine de la banque : ses outils et ses équipements déclarés.
    fn select_profile(&mut self, i: usize, prefs_equipment: Option<Equipment>) {
        self.profile = i;
        self.equipment = prefs_equipment.unwrap_or_default();
        self.photo_tex = None;
        self.journal = self.profiles.get(i).map_or_else(journal::Journal::default, |p| journal::Journal::ouvrir(&p.id));
        self.reglages = reglages::Reglages::default();
        self.tools = match ToolDb::open(&Prefs::dir().join("outils")) {
            Ok(db) => self.profiles.get(i).and_then(|p| db.profile_tools(&p.id).ok()).unwrap_or_default(),
            Err(_) => Vec::new(),
        };
    }

    /// Choix fait dans une liste déroulante du ruban.
    pub fn choose(&mut self, id: &str, i: usize, prefs: &Prefs, req: &mut Vec<Request>) {
        if self.connected() {
            return;
        }
        match id {
            "machine.choix.profil" if i < self.profiles.len() => {
                let eq = self.profiles.get(i).and_then(|p| prefs.equipment.get(&p.id).cloned());
                self.select_profile(i, eq);
            }
            "machine.choix.profil" if i == self.profiles.len() && self.mode != Mode::Eleve => {
                self.isel = Some(isel::Isel::new(prefs.isel.clone(), self.program.as_ref().map(|p| p.path.clone())));
            }
            "machine.choix.profil" if i == self.profiles.len() + 1 => req.push(Request::OptionsMachines),
            "machine.choix.port" => {
                if i == 0 {
                    self.emulator = true;
                } else if let Some(p) = self.ports.get(i - 1) {
                    self.emulator = false;
                    self.port = p.name.clone();
                } else {
                    self.refresh_ports();
                    req.push(Request::Status(tf!("{} port(s) série trouvé(s)", self.ports.len())));
                }
            }
            "machine.choix.vitesse" => {
                if let Some(b) = BAUDS.get(i) {
                    self.baud = *b;
                }
            }
            _ => {}
        }
    }

    /// Onglets du ruban de l'atelier.
    pub fn ribbon(&self) -> Vec<Tab> {
        let r = self.rights();
        let connected = self.connected();
        let running = self.run == Run::Running;
        let on = connected && !running && !self.occupe();
        let libre = connected && !self.occupe();
        let link = if connected {
            let tip = if running { t!("Arrêter d'abord le programme en cours") } else { t!("Fermer la liaison avec la machine") };
            Item::large("machine.deconnecter", t!("Déconnecter"), Icon::Unplug).enabled(!running).tip(tip)
        } else {
            let what = if self.emulator {
                t!("l'émulateur").to_owned()
            } else if self.port.is_empty() {
                t!("la machine (aucun port choisi)").to_owned()
            } else {
                tf!("{} à {} bauds", self.port, self.baud)
            };
            Item::large("machine.connecter", t!("Connecter"), Icon::Plug).tone(Tone::Component).tip(tf!("Se connecter à {what}"))
        };
        let home_tip =
            if self.equipment.can_home() { t!("Prise d'origine machine par les fins de course") } else { t!("Fins de course à déclarer dans la fiche") };
        let busy = connected;
        let mut machines: Vec<(String, bool)> = self.profiles.iter().map(|p| (makercraft_langue::banque(&p.name).to_owned(), true)).collect();
        machines.push((t!(ISEL).to_owned(), self.mode != Mode::Eleve));
        machines.push((t!(CHARLY).to_owned(), true));
        let mut ports = vec![(t!(EMULATOR).to_owned(), true)];
        ports.extend(self.ports.iter().map(|p| (format!("{}  {}", p.name, p.description), true)));
        ports.push((t!("Actualiser la liste des ports").to_owned(), true));
        let port_sel = if self.emulator { 0 } else { self.ports.iter().position(|p| p.name == self.port).map_or(0, |i| i + 1) };
        let bauds: Vec<(String, bool)> = BAUDS.iter().map(|b| (format!("{b} bauds"), true)).collect();
        let baud_sel = BAUDS.iter().position(|b| *b == self.baud).unwrap_or(4);
        let accueil = Tab::new(
            Page::Pilotage.tab_label(),
            vec![
                Group {
                    label: t!("Machine"),
                    items: vec![
                        Item::choice("machine.choix.profil", t!("Machine"), Icon::Gantry, machines, self.profile, 240.0)
                            .enabled(!busy)
                            .tip(t!("machine de la banque")),
                        Item::choice("machine.choix.port", t!("Port"), Icon::Plug, ports, port_sel, 240.0)
                            .enabled(!busy)
                            .tip(t!("l'émulateur ne commande aucune machine réelle")),
                        Item::choice("machine.choix.vitesse", t!("Vitesse série"), Icon::Rapids, bauds, baud_sel, 240.0).enabled(!busy && !self.emulator),
                    ],
                },
                Group { label: t!("Connexion"), items: vec![link] },
                Group {
                    label: t!("Programme"),
                    items: vec![
                        Item::large("machine.ouvrir", t!("Ouvrir .nc"), Icon::Open)
                            .tone(Tone::Design)
                            .enabled(!running)
                            .tip(t!("Charger un programme G-code")),
                        Item::large("machine.demarrer", t!("Démarrer"), Icon::Play)
                            .tone(Tone::Component)
                            .enabled(self.lancement())
                            .tip(t!("Envoyer le programme chargé")),
                        Item::small("machine.pause", t!("Pause"), Icon::Pause).enabled(running && !self.paused),
                        Item::small("machine.reprise", t!("Reprise"), Icon::Play).enabled(running && self.paused && self.peut_reprendre()),
                        Item::large("machine.arret", t!("Arrêt"), Icon::Stop)
                            .tone(Tone::Danger)
                            .enabled(connected)
                            .tip(t!("Arrêt logiciel : la machine freine, puis reset de la carte. Un second appui coupe net")),
                    ],
                },
                Group {
                    label: t!("Commandes"),
                    items: vec![
                        Item::small("machine.origine", t!("Origine ($H)"), Icon::Home).enabled(on && self.equipment.can_home()).tip(home_tip),
                        Item::small("machine.deverrouiller", t!("Déverrouiller ($X)"), Icon::Unlock).enabled(on && r.unlock).tip(t!("Lever l'alarme")),
                        Item::small("machine.zero_sonde", t!("Zéro à la sonde"), Icon::Down)
                            .enabled(libre && self.equipment.probe)
                            .tip(if self.equipment.probe { t!("Dessus, bord, coin ou centre d'un trou, trouvés par contact") } else { t!("Sonde à déclarer dans la fiche") }),
                        Item::small("machine.zero", t!("Zéro pièce XYZ"), Icon::Zero).enabled(libre).tip(t!("La position actuelle devient X0 Y0 Z0")),
                    ],
                },
            ],
        );
        let mut accueil = Some(accueil);
        self.pages()
            .into_iter()
            .map(|page| match page {
                Page::Pilotage => accueil.take().unwrap_or_else(|| Tab::new(page.tab_label(), Vec::new())),
                Page::Fiche => Tab::new(
                    page.tab_label(),
                    vec![
                        Group {
                            label: t!("Fiche"),
                            items: vec![
                                Item::large("machine.photo", t!("Changer la photo"), Icon::IdCard)
                                    .enabled(r.edit_fiche)
                                    .tip(t!("Photo de la machine (fichier image)")),
                                Item::small("machine.logo", t!("Logo du constructeur"), Icon::IdCard)
                                    .enabled(r.edit_fiche)
                                    .tip(t!("Image de ton choix, affichée dans la fiche")),
                            ],
                        },
                        Group {
                            label: t!("Constructeur"),
                            items: vec![
                                Item::large("machine.documentation", t!("Page de la machine"), Icon::Book)
                                    .enabled(self.link(true).is_some())
                                    .tip(t!("Notices et logiciels, dans le navigateur")),
                                Item::small("machine.constructeur", t!("Site"), Icon::Info)
                                    .enabled(self.link(false).is_some())
                                    .tip(t!("Site du constructeur, dans le navigateur")),
                                Item::small("machine.liens", t!("Modifier les adresses"), Icon::Sliders).checked(self.edit_links).enabled(r.edit_fiche),
                            ],
                        },
                    ],
                ),
                Page::Calibrage => Tab::new(
                    page.tab_label(),
                    vec![
                        Group {
                            label: t!("Zéro table"),
                            items: vec![
                                Item::large("machine.zero_guide", t!("Zéro table guidé"), Icon::Zero)
                                    .tone(Tone::Component)
                                    .enabled(on && r.edit_fiche)
                                    .tip(t!("Coin avant gauche : X et Y au laser croix ou à l'outil, puis Z à la cale")),
                                Item::small("machine.zero_table", t!("Zéro table ici"), Icon::Jog)
                                    .enabled(on && r.edit_fiche)
                                    .tip(t!("La position actuelle devient le zéro table, cale déduite")),
                            ],
                        },
                        Group {
                            label: t!("Assistants"),
                            items: vec![
                                Item::small("machine.calib.entrees", t!("Test des entrées"), Icon::Plug).enabled(r.edit_fiche && !running).tip(t!("Voyants de la sonde, des fins de course et de l'arrêt")),
                                Item::small("machine.calib.laser", t!("Laser / outil"), Icon::Zero).enabled(r.edit_fiche && !running).tip(t!("Décalage entre le laser croix et la broche")),
                                Item::small("machine.calib.pas", t!("Pas par mm"), Icon::Rapids).enabled(r.edit_fiche && !running).tip(t!("Distance demandée, distance mesurée")),
                                Item::small("machine.calib.equerrage", t!("Équerrage X/Y"), Icon::Rect).enabled(r.edit_fiche && !running).tip(t!("Un rectangle percé, ses côtés et ses diagonales")),
                                Item::small("machine.calib.planeite", t!("Planéité du martyr"), Icon::Stock).enabled(r.edit_fiche && !running).tip(t!("Cinq hauteurs, pente corrigée à l'envoi")),
                            ],
                        },
                    ],
                ),
                Page::Reglages => Tab::new(
                    page.tab_label(),
                    vec![Group {
                        label: t!("Réglages Grbl"),
                        items: vec![
                            Item::large("machine.reglages.lire", t!("Lire ($$)"), Icon::Sliders).enabled(on).tip(t!("Demander les réglages à la carte")),
                            Item::small("machine.reglages.sauver", t!("Sauvegarder"), Icon::Save)
                                .enabled(!self.reglages.valeurs.is_empty())
                                .tip(t!("Enregistrer les réglages lus dans un fichier texte")),
                            Item::small("machine.reglages.restaurer", t!("Restaurer"), Icon::Open)
                                .enabled(on && r.edit_fiche)
                                .tip(t!("Écrire dans la carte les réglages d'un fichier")),
                        ],
                    }],
                ),
                Page::Entretien => Tab::new(
                    page.tab_label(),
                    vec![Group {
                        label: t!("Entretien"),
                        items: vec![
                            Item::large("machine.journal", t!("Exporter le journal"), Icon::Journal)
                                .enabled(!self.journal.entrees.is_empty())
                                .tip(t!("Enregistrer le journal de la machine en texte")),
                        ],
                    }],
                ),
            })
            .collect()
    }

    /// Pages dans l'ordre des onglets du ruban ; les réglages sont masqués en mode élève.
    fn pages(&self) -> Vec<Page> {
        let expert = self.rights().expert_tabs;
        Page::TABS.into_iter().filter(|p| expert || !p.expert()).collect()
    }

    /// Rang de l'onglet du ruban qui montre la page affichée.
    /// Rubrique d'aide de la page affichée.
    pub fn help_topic(&self) -> &'static str {
        self.page.help_topic()
    }

    pub fn tab_index(&self) -> usize {
        self.pages().iter().position(|p| *p == self.page).unwrap_or(0)
    }

    /// L'onglet choisi dans le ruban devient la page affichée.
    pub fn set_tab(&mut self, i: usize) {
        if let Some(p) = self.pages().get(i) {
            self.page = *p;
        }
    }

    /// Page de la machine, ou site du constructeur : adresse de la fiche, sinon celle de la banque.
    fn link(&self, page: bool) -> Option<String> {
        let own = if page { &self.equipment.page_url } else { &self.equipment.maker_url };
        let bank = self.profile().map_or("", |p| if page { &p.page_url } else { &p.maker_url });
        web_address(if own.trim().is_empty() { bank } else { own })
    }

    /// Choisit la photo de la machine (boîte de dialogue) ; vrai si elle a changé.
    pub(super) fn choose_photo(&mut self) -> bool {
        match rfd::FileDialog::new().add_filter(t!("Image"), &["jpg", "jpeg", "png", "webp", "bmp"]).pick_file() {
            Some(f) => {
                self.equipment.photo = Some(f);
                true
            }
            None => false,
        }
    }

    /// Exécute une commande (ruban ou boutons de la page).
    pub fn command(&mut self, id: &str, req: &mut Vec<Request>) {
        let r = self.rights();
        let running = self.run == Run::Running;
        // zéros et sonde restent permis pendant un M0 ; le reste attend la fin du programme
        let occupe = self.occupe();
        let running = running || (occupe && !matches!(id, "machine.pause" | "machine.deconnecter"));
        match id {
            "machine.connecter" if !self.connected() => {
                let res = self.connect();
                if res.is_ok() && !self.emulator {
                    req.push(Request::Port(self.port.clone(), self.baud));
                }
                req.push(Request::Status(res.unwrap_or_else(|e| tf!("Connexion impossible : {e}"))));
            }
            "machine.deconnecter" if running => {
                req.push(Request::Status(t!("Un programme est en cours : l'arrêter avant de déconnecter la machine").into()));
            }
            "machine.deconnecter" => {
                self.disconnect();
                req.push(Request::Status(t!("Machine déconnectée").into()));
            }
            "machine.ouvrir" if !running => {
                let mut ext = vec!["nc", "gcode", "ngc", "tap", "txt"];
                if self.lecteur.is_some() {
                    ext.extend(["pcb", "fao"]);
                }
                if let Some(p) = rfd::FileDialog::new().add_filter(t!("Programmes"), &ext).pick_file() {
                    req.push(Request::Status(self.load_program(&p).unwrap_or_else(|e| tf!("Programme illisible : {e}"))));
                }
            }
            "machine.demarrer" if self.lancement() => {
                if r.run_program {
                    self.lancer();
                } else {
                    req.push(Request::Validation);
                }
            }
            "machine.pause" if running && !self.paused => {
                if let Some(c) = &self.ctrl {
                    c.hold();
                    self.paused = true;
                }
            }
            "machine.reprise" => self.reprise(),
            "machine.arret" => self.arreter(),
            "machine.reset" if !running && r.unlock => {
                if let Some(c) = &self.ctrl {
                    c.soft_reset();
                    self.log(t!("Réinitialisation de Grbl (Ctrl-X)"));
                    self.lose_reference(t!("réinitialisation"));
                }
            }
            "machine.origine" if !running && self.equipment.can_home() => {
                if let Some(c) = &self.ctrl {
                    c.home();
                    self.homing = true;
                }
            }
            "machine.deverrouiller" if !running && r.unlock => {
                if let Some(c) = &self.ctrl {
                    c.unlock();
                }
            }
            "machine.zero_sonde" if !occupe && self.equipment.probe => self.ouvrir_piece(),
            "machine.calib.entrees" | "machine.calib.laser" | "machine.calib.pas" | "machine.calib.equerrage" | "machine.calib.planeite"
                if !running && r.edit_fiche =>
            {
                self.page = Page::Calibrage;
                self.ouvrir_procedure(match id {
                    "machine.calib.entrees" => Procedure::Inputs,
                    "machine.calib.laser" => Procedure::LaserOffset,
                    "machine.calib.pas" => Procedure::StepsPerMm,
                    "machine.calib.equerrage" => Procedure::Squareness,
                    _ => Procedure::Flatness,
                });
            }
            "machine.zero" if !occupe => {
                if let Some(c) = &self.ctrl {
                    c.set_work_zero(true, true, true);
                }
                self.a_bouge();
                self.z_pris_ici();
            }
            "machine.zero.x" | "machine.zero.y" | "machine.zero.z" if !occupe => {
                self.a_bouge();
                if let Some(c) = &self.ctrl {
                    c.set_work_zero(id.ends_with('x'), id.ends_with('y'), id.ends_with('z'));
                }
                if id.ends_with('z') {
                    self.z_pris_ici();
                }
            }
            "machine.photo" if r.edit_fiche => {
                if self.choose_photo() {
                    self.save_equipment(req);
                }
            }
            "machine.logo" if r.edit_fiche => {
                if let Some(f) = rfd::FileDialog::new().add_filter(t!("Image"), &["jpg", "jpeg", "png", "webp", "bmp"]).pick_file() {
                    self.equipment.logo = Some(f);
                    self.save_equipment(req);
                }
            }
            "machine.liens" if r.edit_fiche => self.edit_links = !self.edit_links,
            "machine.documentation" => self.open_url = self.link(true),
            "machine.constructeur" => self.open_url = self.link(false),
            "machine.zero_guide" if !running && r.edit_fiche => {
                self.page = Page::Calibrage;
                self.ouvrir_procedure(Procedure::TableZero);
            }
            "machine.zero_table" if !running && r.edit_fiche => {
                if self.connected() {
                    let m = self.status.mpos;
                    let measure =
                        tf!("position actuelle prise pour le coin avant gauche, cale de {} mm déduite", pilotage::step_label(self.shim_mm));
                    self.set_table_zero([m.x, m.y, m.z - self.shim_mm], measure, req);
                }
            }
            "machine.lire" => {
                if let Some(c) = &self.ctrl {
                    c.read_position();
                }
            }
            "machine.broche.marche" if !running && r.spindle && self.connected() => {
                if self.emulator {
                    self.spindle_on();
                } else {
                    self.confirm = Some(Confirm::Spindle);
                }
            }
            "machine.reglages.lire" => self.reglages_lire(),
            "machine.reglages.sauver" => self.reglages_sauver(req),
            "machine.reglages.restaurer" if r.edit_fiche => self.reglages_restaurer(req),
            "machine.journal" => self.journal_exporter(req),
            "machine.broche.arret" => {
                if let Some(c) = &self.ctrl {
                    c.spindle(false, 0.0);
                    self.log(t!("Broche arrêtée"));
                    self.a_bouge();
                }
            }
            _ => {}
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette, units: Units, prefs: &Prefs, req: &mut Vec<Request>) {
        if self.mode != prefs.mode {
            self.mode = prefs.mode;
        }
        if !self.rights().expert_tabs && self.page.expert() {
            self.page = Page::Pilotage;
        }
        if let Some(u) = self.open_url.take() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(u));
        }
        widgets::titre_page(ui, pal, Icon::Gantry, self.page.label(), self.help_topic(), |ui| {
            if self.mode != Mode::Maker {
                widgets::pill(ui, &format!("mode {}", self.mode.label()), pal.blue_soft, pal.text);
            }
        });
        match self.page {
            Page::Fiche => self.fiche_ui(ui, pal, req),
            Page::Pilotage => self.pilotage_ui(ui, pal, units, req),
            Page::Calibrage => self.calibrage_ui(ui, pal),
            Page::Reglages => self.reglages_ui(ui, pal, req),
            Page::Entretien => self.entretien_ui(ui, pal, req),
        }
        self.surete_ui(ui.ctx(), pal);
        self.procedure_window(ui.ctx(), pal, &prefs.assistants, req);
        if self.confirm.is_some() && self.proc.is_none() {
            self.confirm_window(ui.ctx(), pal);
        }
        if self.bilan.is_some() {
            self.bilan_window(ui.ctx(), pal);
        }
    }

    pub(super) fn confirm_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(what) = self.confirm else { return };
        let (title, text, hint, ok) = match what {
            Confirm::Program => {
                let n = self.program.as_ref().map_or(0, |p| p.text.lines.len());
                (
                    t!("Envoyer à la machine ?"),
                    tf!("{n} lignes vont être envoyées à {} : la machine va bouger.", self.port),
                    t!("Vérifier le zéro pièce, le brut bridé et la zone dégagée.").to_owned(),
                    t!("Envoyer"),
                )
            }
            Confirm::Spindle => (
                t!("Mettre la broche en marche ?"),
                tf!("M3 à {:.0} tr/min sur {}.", self.rpm.min(self.rpm_max()), self.port),
                t!("Outil serré, mains et objets à l'écart, lunettes.").to_owned(),
                t!("Mettre en marche"),
            ),
            Confirm::SansZ => (
                t!("Le Z n'a pas été refait"),
                t!("Un autre outil n'a presque jamais la même longueur : sans refaire le Z, il peut plonger dans la pièce ou passer au-dessus.").to_owned(),
                t!("Annuler, puis « Refaire le Z », ou reprendre si l'outil est le même.").to_owned(),
                t!("Reprendre quand même"),
            ),
            Confirm::Jog { d, absolute, n, of } => {
                let t = if absolute {
                    t!("Retour au zéro pièce en X et Y").to_owned()
                } else {
                    tf!("Déplacement de {:.1} mm", d.iter().map(|v| v * v).sum::<f64>().sqrt())
                };
                (
                    t!("Déplacement sans zéro valable"),
                    tf!("{t} alors que la position machine n'est pas référencée (validation {n} / {of})."),
                    t!("La machine ne connaît pas ses limites : vérifier qu'il y a la place. La validation vaut pour la séance.").to_owned(),
                    t!("Valider"),
                )
            }
        };
        let mut go = false;
        let mut cancel = false;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .fixed_size(vec2(440.0, 150.0))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.add(egui::Label::new(text).wrap());
                ui.add(egui::Label::new(RichText::new(hint).color(pal.weak)).wrap());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    go = widgets::button(ui, pal, Some(Icon::Ok), ok, Kind::Component, true).clicked();
                    cancel = widgets::button(ui, pal, None, t!("Annuler"), Kind::Plain, true).clicked();
                });
            });
        if cancel {
            self.confirm = None;
        } else if go {
            self.confirm_go();
        }
    }

    /// L'action en attente est validée.
    fn confirm_go(&mut self) {
        match self.confirm.take() {
            Some(Confirm::Program) => self.start(),
            Some(Confirm::Spindle) => self.spindle_on(),
            Some(Confirm::SansZ) => self.demander_depart(),
            Some(Confirm::Jog { d, absolute, n, of }) => {
                self.jog_ok = n;
                if n < of {
                    self.confirm = Some(Confirm::Jog { d, absolute, n: n + 1, of });
                } else {
                    self.do_jog(d, absolute);
                }
            }
            None => {}
        }
    }
}

/// Nombre entier avec espace des milliers (20 000).
fn web_address(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    match s.split_once("://") {
        Some(("http" | "https", _)) => Some(s.to_owned()),
        Some(_) => None,
        None => Some(format!("https://{s}")),
    }
}

fn thousands(v: f64) -> String {
    let d = format!("{:.0}", v.abs());
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    if v < 0.0 { format!("-{out}") } else { out }
}

/// Le rappel affiché pendant un `M0` parle-t-il d'un changement d'outil ? Le programme a pu être
/// écrit dans n'importe quelle langue : le numéro d'outil (`T3`) y est toujours, le mot ne l'est
/// que pour un fichier français ou anglais venu d'ailleurs.
fn est_changement_outil(note: &str) -> bool {
    let bas = note.to_lowercase();
    bas.contains("outil")
        || bas.contains("tool")
        || note.split(|c: char| !c.is_ascii_alphanumeric()).any(|m| {
            m.strip_prefix('T').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le bandeau « Refaire le Z » doit venir quelle que soit la langue du programme.
    #[test]
    fn a_tool_change_is_seen_in_any_language() {
        for n in ["Changer outil T3 : fraise plate 3.175", "Change tool T3: flat cutter", "Werkzeug T12 : Fraeser 6", "monter la fraise T2"] {
            assert!(est_changement_outil(n), "{n}");
        }
        for n in ["Controle : mesurer la poche", "Check: measure the pocket", "pause du programme (M0)", "Total TV"] {
            assert!(!est_changement_outil(n), "{n}");
        }
    }

    fn wait_until(m: &mut Machines, ctx: &egui::Context, what: impl Fn(&Machines) -> bool) -> bool {
        for _ in 0..200 {
            m.poll(ctx);
            if what(m) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }

    #[test]
    fn emulator_session_runs_a_program() {
        let ctx = egui::Context::default();
        let mut m = Machines::default();
        assert!(m.emulator, "l'émulateur doit être le choix par défaut");
        assert!(m.connect().is_ok());
        assert!(wait_until(&mut m, &ctx, |m| m.status.state == MachineState::Idle), "pas d'état Idle");
        let dir = std::env::temp_dir().join("makercraft-test-prog");
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("carre.nc");
        let _ = std::fs::write(&f, "G21 G90\nG0 X0 Y0\n\n(carré de 10 mm)\nG1 X10 F600\nG1 Y10\nG1 X0\nG1 Y0\nM2\n");
        assert_eq!(m.load_program(&f).ok().as_deref(), Some("7 ligne(s) chargée(s)"));
        m.start();
        assert!(wait_until(&mut m, &ctx, |m| m.run == Run::Finished), "programme non terminé : {:?}", m.progress);
        assert_eq!(m.progress.acked, 7);
        assert_eq!(m.progress.errors, 0);
        m.disconnect();
        assert!(!m.connected());
    }

    #[test]
    fn emulator_settings_are_read_and_finished_program_asks_for_a_review() {
        let ctx = egui::Context::default();
        let mut m = Machines::default();
        assert!(m.connect().is_ok());
        assert!(wait_until(&mut m, &ctx, |m| m.status.state == MachineState::Idle));
        m.reglages_lire();
        assert!(wait_until(&mut m, &ctx, |m| m.reglages.valeurs.contains_key(&110)), "$$ sans réponse");
        assert!(m.reglages.valeurs.get(&110).is_some_and(|v| v.parse::<f64>().is_ok_and(|x| x > 0.0)));
        assert!(m.reglages.valeurs.len() > 20, "tous les $n de l'émulateur");
        // programme terminé : minutes au journal, bilan proposé
        let dir = std::env::temp_dir().join("makercraft-test-prog");
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("ligne.nc");
        let _ = std::fs::write(&f, "G21 G90\nG1 X5 F600\nM2\n");
        assert!(m.load_program(&f).is_ok());
        m.start();
        if let Some(k) = &mut m.clock {
            k.started -= Duration::from_secs(120);
        }
        assert!(wait_until(&mut m, &ctx, |m| m.run == Run::Finished));
        assert!(m.journal.broche_minutes > 1.9, "{}", m.journal.broche_minutes);
        assert!(m.journal.entrees.iter().any(|e| e.genre == journal::Genre::Usinage && e.texte.contains("ligne.nc")));
        assert!(m.bilan.as_ref().is_some_and(|b| b.programme == "ligne.nc"));
        m.disconnect();
    }

    #[test]
    fn real_port_requires_a_port_name() {
        let mut m = Machines { emulator: false, ..Machines::default() };
        assert!(m.connect().is_err());
        assert!(!m.connected());
    }

    #[test]
    fn long_jog_without_zero_asks_twice_on_a_real_machine() {
        let ctx = egui::Context::default();
        let mut m = Machines::default();
        assert!(m.connect().is_ok());
        assert!(wait_until(&mut m, &ctx, |m| m.status.state == MachineState::Idle));
        // émulateur : aucune validation
        m.jog([10.0, 0.0, 0.0], false);
        assert!(m.confirm.is_none());
        // même liaison vue comme une vraie machine (la garde ne regarde que `emulator`)
        m.emulator = false;
        m.jog([0.5, 0.0, 0.0], false);
        assert!(m.confirm.is_none(), "moins de 1 mm : libre");
        m.jog([10.0, 0.0, 0.0], false);
        assert_eq!(m.confirm, Some(Confirm::Jog { d: [10.0, 0.0, 0.0], absolute: false, n: 1, of: 2 }));
        m.confirm = None;
        m.jog_ok = 1;
        m.jog([3.0, 0.0, 0.0], false);
        assert!(m.confirm.is_none(), "1re validation : jusqu'à 5 mm");
        m.reference = Reference::TableZero;
        m.jog([50.0, 0.0, 0.0], false);
        assert!(m.confirm.is_none(), "zéro table valable : libre");
        m.command("machine.arret", &mut Vec::new());
        assert!(wait_until(&mut m, &ctx, |m| !m.stop_demande));
        assert_eq!(m.reference, Reference::TableZero, "arrêt au repos : la position reste bonne");
        m.disconnect();
    }

    #[test]
    fn pupil_mode_blocks_spindle_unlock_and_expert_tabs() {
        let mut m = Machines { mode: Mode::Eleve, ..Machines::default() };
        assert!(m.connect().is_ok());
        m.command("machine.broche.marche", &mut Vec::new());
        assert!(!m.log.iter().any(|l| l.contains("Broche en marche")), "broche interdite en mode élève");
        m.command("machine.deverrouiller", &mut Vec::new());
        m.command("machine.reset", &mut Vec::new());
        assert!(!m.log.iter().any(|l| l.contains("Réinitialisation")));
        assert!(!m.rights().expert_tabs);
        assert!(Page::Reglages.expert() && !Page::Pilotage.expert());
        m.disconnect();
    }

    #[test]
    fn homing_needs_declared_limit_switches() {
        let mut m = Machines::default();
        assert!(m.connect().is_ok());
        m.command("machine.origine", &mut Vec::new());
        assert!(!m.homing, "sans fins de course : $H refusé");
        m.equipment.limits = [true; 3];
        m.command("machine.origine", &mut Vec::new());
        assert!(m.homing);
        m.disconnect();
    }

    #[test]
    fn table_zero_deducts_the_shim() {
        let mut m = Machines::default();
        assert!(m.connect().is_ok());
        m.status.mpos.z = -30.0;
        m.shim_mm = 0.08;
        m.command("machine.zero_table", &mut Vec::new());
        assert_eq!(m.reference, Reference::TableZero);
        assert!(m.equipment.result(Procedure::TableZero).is_some_and(|r| r.measure.contains("0,08")), "zéro table enregistré avec sa cale");
        assert!((m.table_origin[2] + 30.08).abs() < 1e-9, "dessus du martyr = Z machine moins la cale");
        let z = m.table_pos().map_or(f64::NAN, |p| p[2]);
        assert!((z - 0.08).abs() < 1e-9, "l'outil posé sur la cale est à 0,08 mm du martyr");
        m.disconnect();
    }

    #[test]
    fn guided_table_zero_with_laser_cross() {
        let mut m = Machines::default();
        assert!(m.connect().is_ok());
        m.equipment.laser_cross = true;
        m.equipment.laser_offset_mm = [-20.0, 10.0];
        m.zero_step = Some(ZeroStep::Xy);
        // laser sur la croix : la broche est à côté du coin
        m.status.mpos.x = -230.0;
        m.status.mpos.y = -160.0;
        m.zero_validate_xy();
        assert_eq!(m.zero_step, Some(ZeroStep::Z { xy: [-250.0, -150.0] }));
        // outil descendu sur la feuille de 0,10 mm
        m.status.mpos.z = -30.0;
        m.zero_validate_z(&mut Vec::new());
        assert_eq!(m.zero_step, Some(ZeroStep::Corners));
        assert_eq!(m.reference, Reference::TableZero);
        assert!((m.table_origin[0] + 250.0).abs() < 1e-9 && (m.table_origin[1] + 150.0).abs() < 1e-9);
        assert!((m.table_origin[2] + 30.1).abs() < 1e-9);
        assert!(m.equipment.result(Procedure::TableZero).is_some_and(|r| r.measure.contains("laser")));
        // une alarme ou un arrêt fait sortir de la vérification des coins
        m.command("machine.arret", &mut Vec::new());
        assert_eq!(m.zero_step, None);
        m.disconnect();
    }

    #[test]
    fn only_web_addresses_are_opened() {
        assert_eq!(web_address(" www.exemple.fr/cnc ").as_deref(), Some("https://www.exemple.fr/cnc"));
        assert_eq!(web_address("http://exemple.fr").as_deref(), Some("http://exemple.fr"));
        for s in ["", "file:///C:/x.exe", "deux mots"] {
            assert_eq!(web_address(s), None, "{s}");
        }
        // l'adresse de la fiche passe avant celle de la banque
        let mut m = Machines::from_prefs(&Prefs::default());
        assert!(m.link(true).is_some_and(|u| u.contains("sainsmart")));
        m.equipment.page_url = "exemple.fr".into();
        assert_eq!(m.link(true).as_deref(), Some("https://exemple.fr"));
    }

    #[test]
    fn thousands_separator() {
        assert_eq!(thousands(20_000.0), "20\u{a0}000");
        assert_eq!(thousands(775.0), "775");
        assert_eq!(thousands(1_234_567.0), "1\u{a0}234\u{a0}567");
    }

    #[test]
    fn tool_change_pause_reminds_to_redo_z() {
        let m = Machines { pause_note: Some("Changer outil T2 : fraise plate 3.175 - pince ER11 3.175".into()), ..Machines::default() };
        let (alarm, t) = m.banner().unwrap_or_default();
        assert!(!alarm);
        assert!(t.contains("refaire le Z"));
    }
}
