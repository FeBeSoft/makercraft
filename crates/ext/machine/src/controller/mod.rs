//! Contrôleur Grbl : un thread qui possède le transport, reçoit des [`Command`] et publie des
//! [`Event`]. L'interface ne bloque jamais l'envoi (recommandation de UGS `ICommunicator`).
//!
//! Porté de LaserGRBL 7.14.1 `LaserGRBL/Core/GrblCore.cs` : `OpenCom`/`StartTX` (reset à la
//! connexion, délai de connexion), `ThreadTX`/`ThreadRX`, `QueryPosition`, `ManageRealTimeStatus`
//! (positions, WCO mémorisé), `DetectHang` (machine muette),
//! `OnStartupMessage` (reset inattendu), `AbortProgram` (M5), `JogToDirection` (`$J=`).
//! Actions : UGS 2.1.27 `IController.java`.
//!
//! Écart voulu avec LaserGRBL : `HandleMissingOK` y invente les « ok » perdus et continue. Sur une
//! fraiseuse, une réponse manquante veut dire qu'on ne sait plus ce que la carte a reçu : ici l'envoi
//! se fige, et seul un arrêt permet de repartir.

pub mod stream;

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use makercraft_langue::{t, tf};
use makercraft_geom::Vec3;

use crate::protocol::{FirmwareInfo, MachineState, Response, StatusReport, parse_opt, parse_probe, rt};
use crate::transport::{Transport, TransportConfig, TransportError};
use stream::Streamer;
pub use stream::{OnError, Origin, Progress, StreamMode};

/// Réglages du contrôleur.
#[derive(Debug, Clone)]
pub struct ControllerOptions {
    /// Intervalle des demandes d'état `?` (LaserGRBL « Fast » : 500 ms).
    pub status_interval: Duration,
    /// Envoyer un reset logiciel à la connexion (LaserGRBL « Reset Grbl On Connect »).
    pub reset_on_connect: bool,
    /// Délai maximal pour que la machine se manifeste.
    pub connect_timeout: Duration,
    pub mode: StreamMode,
    pub on_error: OnError,
    /// Retenir les lignes `M0` seules : l'envoi attend, et la machine peut bouger pendant la pause
    /// (Grbl refuse tout déplacement pendant un vrai `M0`).
    pub hold_m0: bool,
    /// Silence de la carte (ou réponse manquante) au bout duquel l'envoi se fige.
    pub silence: Duration,
    /// Interroger `$I` après le message de bienvenue (taille réelle du tampon).
    pub query_info: bool,
}

impl Default for ControllerOptions {
    fn default() -> Self {
        Self {
            status_interval: Duration::from_millis(500),
            reset_on_connect: true,
            connect_timeout: Duration::from_secs(10),
            mode: StreamMode::Buffered,
            on_error: OnError::Continue,
            hold_m0: false,
            silence: Duration::from_secs(5),
            query_info: true,
        }
    }
}

/// État consolidé de la machine (le WCO n'arrive pas dans chaque rapport : on le mémorise).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MachineStatus {
    pub state: MachineState,
    pub mpos: Vec3,
    pub wpos: Vec3,
    pub wco: Vec3,
    pub feed: f64,
    pub spindle: f64,
    /// Avance, rapides, broche/laser (%).
    pub overrides: (u32, u32, u32),
    pub buffer: Option<(u32, u32)>,
    /// Entrées actives (`Pn`) : `P` sonde, `X` `Y` `Z` fins de course, `D` `H` `R` `S` boutons.
    pub pins: String,
}

/// Problèmes détectés pendant un travail (LaserGRBL `DetectedIssue`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    /// Plus de réponse aux demandes d'état alors que la machine travaille. L'envoi est figé.
    StopResponding,
    /// La carte a redémarré sans qu'on le demande (alimentation, câble, bruit) : sa position est
    /// perdue.
    UnexpectedReset,
    /// Alarme pendant le travail : l'envoi du programme est arrêté.
    MachineAlarm,
    /// La machine est à l'arrêt mais des lignes du programme n'ont jamais eu de réponse. L'envoi est
    /// figé.
    MissingReplies,
}

impl Issue {
    pub fn label(self) -> &'static str {
        match self {
            Self::StopResponding => t!("la machine ne répond plus"),
            Self::UnexpectedReset => t!("redémarrage inattendu de la carte"),
            Self::MachineAlarm => t!("alarme pendant le travail"),
            Self::MissingReplies => t!("réponses de la carte perdues, envoi figé"),
        }
    }
}

/// Ordres envoyés au thread du contrôleur.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Ligne G-code ou commande `$` (file manuelle, prioritaire sur le programme).
    Send(String),
    /// Octet temps réel, écrit immédiatement.
    Realtime(u8),
    /// Charge et démarre un programme.
    Run(Vec<String>),
    /// Reprend l'envoi du programme suspendu (`M0` retenu, ou erreur en mode `OnError::Pause`).
    ResumeStream,
    /// Arrêt en deux temps : freiner (`!`), attendre l'arrêt des axes, puis reset. La position est
    /// gardée quand la machine a eu le temps de s'arrêter. Répond par [`Event::Stopped`].
    Stop,
    /// Abandonne le reste du programme et éteint le laser/la broche (`M5`).
    Abort,
    SetMode(StreamMode),
    Disconnect,
}

/// Ce que le contrôleur publie.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connected {
        transport: String,
    },
    Firmware(FirmwareInfo),
    Status(MachineStatus),
    /// Ligne écrite vers la machine.
    Sent {
        id: u64,
        line: String,
        origin: Origin,
    },
    /// Réponse `ok`/`error:N` associée à sa ligne.
    Ack {
        id: u64,
        line: String,
        origin: Origin,
        result: Result<(), u16>,
    },
    Alarm(u16),
    /// Fin d'un palpage : position machine du contact, et s'il a eu lieu.
    Probe {
        at: Vec3,
        contact: bool,
    },
    /// Toute autre ligne reçue (messages `[MSG:…]`, réglages `$n=…`, bienvenue…), pour la console.
    Line(String),
    Progress(Progress),
    ProgramFinished(Progress),
    ProgramAborted(Progress),
    /// Grbl a refusé une ligne du programme en mode `OnError::Pause` : machine freinée, envoi
    /// suspendu.
    Refused {
        /// Ligne du programme, à partir de 1.
        n: usize,
        line: String,
        code: u16,
    },
    /// Machine arrêtée sur un `M0` retenu (ligne du programme, à partir de 1).
    ProgramPaused {
        n: usize,
    },
    /// Fin d'un [`Command::Stop`]. `clean` : les axes étaient immobiles au moment du reset, la
    /// position reste bonne.
    Stopped {
        clean: bool,
    },
    Issue(Issue),
    Disconnected {
        reason: Option<String>,
    },
}

/// Poignée sur un contrôleur en marche. Le fermer (ou le lâcher) déconnecte proprement.
pub struct Controller {
    tx: Sender<Command>,
    events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Controller {
    /// Ouvre le transport et démarre le contrôleur.
    pub fn connect(config: &TransportConfig, opts: ControllerOptions) -> Result<Self, TransportError> {
        Ok(Self::with_transport(config.open()?, opts))
    }

    /// Démarre sur un transport déjà ouvert (tests, transports sur mesure).
    pub fn with_transport(transport: Box<dyn Transport>, opts: ControllerOptions) -> Self {
        let (tx, rx_cmd) = mpsc::channel();
        let (tx_ev, events) = mpsc::channel();
        let thread =
            std::thread::Builder::new().name("makercraft-controller".into()).spawn(move || Worker::new(transport, opts, rx_cmd, tx_ev).run()).ok();
        Self { tx, events, thread }
    }

    /// File des événements (à vider régulièrement par l'interface).
    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }

    /// Attend le prochain événement.
    pub fn next_event(&self, timeout: Duration) -> Option<Event> {
        self.events.recv_timeout(timeout).ok()
    }

    pub fn command(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }

    pub fn send(&self, line: impl Into<String>) {
        self.command(Command::Send(line.into()));
    }

    pub fn realtime(&self, b: u8) {
        self.command(Command::Realtime(b));
    }

    pub fn run_program(&self, lines: Vec<String>) {
        self.command(Command::Run(lines));
    }

    /// Pause immédiate (`!`) : la machine ralentit et s'arrête, le programme reste chargé.
    pub fn hold(&self) {
        self.realtime(rt::FEED_HOLD);
    }

    /// Reprise après pause (`~`).
    pub fn cycle_start(&self) {
        self.realtime(rt::CYCLE_START);
    }

    /// Reset logiciel (Ctrl-X) : arrêt net, tout ce qui était en attente est perdu.
    pub fn soft_reset(&self) {
        self.realtime(rt::SOFT_RESET);
    }

    /// Arrêt en deux temps, qui garde la position (voir [`Command::Stop`]).
    pub fn stop(&self) {
        self.command(Command::Stop);
    }

    /// Arrêt d'urgence logiciel : pause puis reset (comme UGS `cancelSend` pour Grbl).
    pub fn emergency_stop(&self) {
        self.realtime(rt::FEED_HOLD);
        self.realtime(rt::SOFT_RESET);
    }

    /// Abandon en douceur : plus de nouvelles lignes, puis `M5`.
    pub fn abort(&self) {
        self.command(Command::Abort);
    }

    pub fn home(&self) {
        self.send("$H");
    }

    pub fn unlock(&self) {
        self.send("$X");
        // une suite de palpage interrompue laisse Grbl en coordonnées relatives
        self.send("G90");
    }

    /// Déplacement manuel relatif (mm, mm/min) ; un axe à 0 n'est pas déplacé.
    pub fn jog(&self, dx: f64, dy: f64, dz: f64, feed: f64) {
        if let Some(line) = jog_line(dx, dy, dz, feed) {
            self.send(line);
        }
    }

    pub fn jog_cancel(&self) {
        self.realtime(rt::JOG_CANCEL);
    }

    /// Fixe le zéro pièce à la position actuelle sur les axes choisis (`G10 L20 P0`).
    pub fn set_work_zero(&self, x: bool, y: bool, z: bool) {
        let mut line = String::from("G10L20P0");
        for (on, axis) in [(x, 'X'), (y, 'Y'), (z, 'Z')] {
            if on {
                line.push(axis);
                line.push('0');
            }
        }
        if x || y || z {
            self.send(line);
        }
    }

    pub fn disconnect(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let _ = self.tx.send(Command::Disconnect);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl crate::pilote::Pilote for Controller {
    fn jog_by(&self, dx: f64, dy: f64, dz: f64, feed: f64) {
        self.jog(dx, dy, dz, feed);
    }

    fn jog_to_work_xy_zero(&self, feed: f64) {
        self.send(crate::pilote::grbl::jog_to_work_xy_zero(feed));
    }

    fn jog_to_machine(&self, x: Option<f64>, y: Option<f64>, z: Option<f64>, feed: f64) {
        for line in crate::pilote::grbl::jog_to_machine(x, y, z, feed) {
            self.send(line);
        }
    }

    fn jog_stop(&self) {
        self.jog_cancel();
    }

    fn home(&self) {
        Controller::home(self);
    }

    fn unlock(&self) {
        Controller::unlock(self);
    }

    fn set_work_zero(&self, x: bool, y: bool, z: bool) {
        Controller::set_work_zero(self, x, y, z);
    }

    fn set_work_z(&self, z: f64) {
        self.send(crate::pilote::grbl::set_work_z(z));
    }

    fn read_position(&self) {
        self.realtime(b'?');
    }

    fn spindle(&self, on: bool, rpm: f64) {
        self.send(crate::pilote::grbl::spindle(on, rpm));
    }

    fn enchainer(&self, gestes: &[crate::pilote::Geste]) {
        for line in crate::pilote::grbl::enchainer(gestes) {
            self.send(line);
        }
    }

    fn set_work_origin(&self, x: Option<f64>, y: Option<f64>, z: Option<f64>) {
        if let Some(line) = crate::pilote::grbl::set_work_origin(x, y, z) {
            self.send(line);
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn fmt_num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".to_owned() } else { s.to_owned() }
}

/// `$J=G91G21X10Y-5F1000`, ou `None` si aucun déplacement ou avance invalide.
pub fn jog_line(dx: f64, dy: f64, dz: f64, feed: f64) -> Option<String> {
    if !(feed > 0.0 && feed.is_finite()) {
        return None;
    }
    let mut line = String::from("$J=G91G21");
    for (v, axis) in [(dx, 'X'), (dy, 'Y'), (dz, 'Z')] {
        if v != 0.0 && v.is_finite() {
            line.push(axis);
            line.push_str(&fmt_num(v));
        }
    }
    (line.len() > 9).then(|| format!("{line}F{}", fmt_num(feed)))
}

/// Freinage : sans nouvelle de la machine, on n'attend pas plus pour couper.
const STOP_BLIND: Duration = Duration::from_secs(1);
/// Freinage : tant que la carte dit qu'elle ralentit, on lui laisse ce temps.
const STOP_MAX: Duration = Duration::from_secs(4);
/// Un message de bienvenue dans ce délai répond au reset qu'on vient d'envoyer (ou à l'ouverture
/// du port, qui redémarre les cartes Arduino).
const RESET_ECHO: Duration = Duration::from_secs(3);
const READ_SLICE: Duration = Duration::from_millis(5);

/// Arrêt en cours : `!` envoyé, on attend l'immobilité.
struct Stopping {
    since: Instant,
    /// Rapports reçus depuis : le premier a pu partir avant le `!`.
    reports: u32,
    braking: bool,
    /// La machine avance toujours : le `!` s'est peut-être perdu, on le répète.
    again: bool,
}

struct Worker {
    transport: Box<dyn Transport>,
    opts: ControllerOptions,
    commands: Receiver<Command>,
    events: Sender<Event>,
    streamer: Streamer,
    status: MachineStatus,
    connected: bool,
    started: Instant,
    last_query: Option<Instant>,
    last_status: Instant,
    /// Dernier état annoncé par la carte, tel quel, et depuis quand elle se dit immobile sans que
    /// rien d'autre ne se passe.
    raw: MachineState,
    idle_since: Option<Instant>,
    last_reset: Instant,
    stopping: Option<Stopping>,
    hang_reported: bool,
}

impl Worker {
    fn new(transport: Box<dyn Transport>, opts: ControllerOptions, commands: Receiver<Command>, events: Sender<Event>) -> Self {
        let now = Instant::now();
        let mut streamer = Streamer::new(opts.mode, opts.on_error);
        streamer.set_hold_m0(opts.hold_m0);
        Self {
            transport,
            opts,
            commands,
            events,
            streamer,
            status: MachineStatus { state: MachineState::Connecting, overrides: (100, 100, 100), ..MachineStatus::default() },
            connected: false,
            started: now,
            last_query: None,
            last_status: now,
            raw: MachineState::Unknown,
            idle_since: None,
            last_reset: now,
            stopping: None,
            hang_reported: false,
        }
    }

    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
    }

    fn run(mut self) {
        let reason = self.main_loop().err();
        if reason.is_none() && self.connected && self.busy() {
            // on ne lâche pas une machine qui tourne : elle finirait seule, broche en marche
            let _ = self.stop_and_wait();
        }
        self.transport.close();
        if self.streamer.job_active() {
            self.emit(Event::ProgramAborted(self.streamer.progress()));
        }
        self.emit(Event::Disconnected { reason });
    }

    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        self.transport.write(data).map_err(|e| e.to_string())
    }

    /// La machine travaille, bouge ou a sa broche en marche.
    fn busy(&self) -> bool {
        self.streamer.job_active()
            || self.streamer.in_flight() > 0
            || self.status.spindle > 0.0
            || matches!(self.raw, MachineState::Run | MachineState::Jog | MachineState::Hold | MachineState::Home | MachineState::Door)
    }

    fn soft_reset(&mut self) -> Result<(), String> {
        self.write(&[rt::SOFT_RESET])?;
        self.last_reset = Instant::now();
        self.after_reset();
        Ok(())
    }

    fn start_stop(&mut self) -> Result<(), String> {
        self.streamer.freeze();
        self.write(&[rt::FEED_HOLD, rt::STATUS])?;
        self.last_query = Some(Instant::now());
        self.stopping = Some(Stopping { since: Instant::now(), reports: 0, braking: false, again: false });
        Ok(())
    }

    /// Arrêt avant de fermer la liaison : le même qu'à l'écran, sans rendre la main.
    fn stop_and_wait(&mut self) -> Result<(), String> {
        if self.stopping.is_none() {
            self.start_stop()?;
        }
        while self.stopping.is_some() {
            self.query()?;
            if let Some(line) = self.transport.read_line(READ_SLICE).map_err(|e| e.to_string())? {
                self.handle_line(&line);
            }
            self.advance_stop()?;
        }
        // laisser partir le reset avant de fermer le port
        std::thread::sleep(Duration::from_millis(50));
        Ok(())
    }

    /// Demande d'état périodique, serrée pendant un arrêt.
    fn query(&mut self) -> Result<(), String> {
        let every = if self.stopping.is_some() { self.opts.status_interval.min(Duration::from_millis(50)) } else { self.opts.status_interval };
        if self.last_query.is_none_or(|t| t.elapsed() >= every) {
            self.write(&[rt::STATUS])?;
            self.last_query = Some(Instant::now());
        }
        Ok(())
    }

    /// Fait avancer un arrêt en deux temps : reset dès que les axes sont immobiles.
    fn advance_stop(&mut self) -> Result<(), String> {
        let Some(s) = &mut self.stopping else { return Ok(()) };
        if std::mem::take(&mut s.again) {
            self.transport.write(&[rt::FEED_HOLD]).map_err(|e| e.to_string())?;
        }
        let still = matches!(self.raw, MachineState::Idle | MachineState::Alarm | MachineState::Check | MachineState::Sleep)
            || (matches!(self.raw, MachineState::Hold | MachineState::Door) && !s.braking);
        let stopped = s.reports >= 2 && still;
        let limit = if s.braking { STOP_MAX } else { STOP_BLIND };
        if stopped || s.since.elapsed() > limit {
            let clean = stopped && self.raw != MachineState::Alarm;
            self.stopping = None;
            self.soft_reset()?;
            self.emit(Event::Stopped { clean });
        }
        Ok(())
    }

    fn main_loop(&mut self) -> Result<(), String> {
        if self.opts.reset_on_connect {
            self.write(&[rt::SOFT_RESET])?;
            self.last_reset = Instant::now();
        }
        loop {
            // 1. ordres de l'interface
            loop {
                match self.commands.try_recv() {
                    Ok(Command::Disconnect) | Err(TryRecvError::Disconnected) => return Ok(()),
                    Ok(cmd) => self.handle_command(cmd)?,
                    Err(TryRecvError::Empty) => break,
                }
            }
            // 2. envoyer tout ce qui tient dans le tampon de la carte
            if self.connected {
                while let Some(q) = self.streamer.next_to_send() {
                    let mut data = q.line.clone().into_bytes();
                    data.push(b'\n');
                    self.write(&data)?;
                    self.idle_since = None;
                    self.emit(Event::Sent { id: q.id, line: q.line, origin: q.origin });
                }
            }
            // 3. demande d'état périodique
            self.query()?;
            // 4. réception
            match self.transport.read_line(READ_SLICE) {
                Ok(Some(line)) => self.handle_line(&line),
                Ok(None) => {}
                Err(e) => return Err(e.to_string()),
            }
            // 5. sûreté
            if !self.connected && self.started.elapsed() > self.opts.connect_timeout {
                return Err(t!("la machine ne répond pas (pas de message Grbl)").into());
            }
            self.advance_stop()?;
            self.detect_hang()?;
            self.detect_missing_replies();
        }
    }

    fn handle_command(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::Send(line) => {
                self.streamer.push_manual(&line);
            }
            Command::Realtime(rt::SOFT_RESET) => {
                let stopping = self.stopping.take().is_some();
                self.soft_reset()?;
                if stopping {
                    self.emit(Event::Stopped { clean: false });
                }
            }
            Command::Realtime(b) => self.write(&[b])?,
            // un second appui pendant le freinage coupe tout de suite
            Command::Stop if self.stopping.take().is_some() => {
                self.soft_reset()?;
                self.emit(Event::Stopped { clean: false });
            }
            Command::Stop => self.start_stop()?,
            Command::Run(lines) => {
                let n = self.streamer.start_program(lines);
                self.hang_reported = false;
                self.emit(Event::Progress(self.streamer.progress()));
                if n == 0 {
                    self.emit(Event::ProgramFinished(self.streamer.progress()));
                }
            }
            Command::ResumeStream => self.streamer.resume(),
            Command::Abort => {
                if self.streamer.job_active() {
                    let p = self.streamer.abort_program();
                    self.streamer.push_manual("M5");
                    self.emit(Event::ProgramAborted(p));
                }
            }
            Command::SetMode(m) => self.streamer.set_mode(m),
            Command::Disconnect => {}
        }
        Ok(())
    }

    /// Après un reset (demandé ou non) : tout ce qui était en attente est perdu.
    fn after_reset(&mut self) {
        if self.streamer.job_active() {
            self.emit(Event::ProgramAborted(self.streamer.progress()));
        }
        self.streamer.reset();
        self.idle_since = None;
        self.status.overrides = (100, 100, 100);
    }

    fn handle_line(&mut self, line: &str) {
        match Response::parse(line) {
            Response::Ok => self.ack(Ok(()), line),
            Response::Error(code) => self.ack(Err(code), line),
            Response::Status(r) => self.on_status(r),
            Response::Welcome(info) => {
                let ours = self.last_reset.elapsed() < RESET_ECHO;
                if self.streamer.job_active() || (self.connected && !ours) {
                    self.emit(Event::Issue(Issue::UnexpectedReset));
                }
                self.last_reset = Instant::now();
                self.after_reset();
                self.mark_connected();
                self.emit(Event::Line(line.to_owned()));
                if self.opts.query_info && info.supports_v11() {
                    self.streamer.push_manual("$I");
                }
                self.emit(Event::Firmware(info));
            }
            Response::Alarm(code) => {
                if self.streamer.job_active() {
                    // Sécurité : on n'envoie plus rien du programme après une alarme.
                    let p = self.streamer.abort_program();
                    self.emit(Event::Issue(Issue::MachineAlarm));
                    self.emit(Event::ProgramAborted(p));
                }
                self.emit(Event::Alarm(code));
            }
            Response::Feedback(f) => {
                if let Some((_, rx)) = parse_opt(&f) {
                    self.streamer.set_capacity_from_opt(rx as usize);
                }
                if let Some((at, contact)) = parse_probe(&f) {
                    self.emit(Event::Probe { at, contact });
                }
                self.emit(Event::Line(line.to_owned()));
            }
            Response::Setting { .. } | Response::Other(_) => self.emit(Event::Line(line.to_owned())),
        }
    }

    fn mark_connected(&mut self) {
        if !self.connected {
            self.connected = true;
            self.emit(Event::Connected { transport: self.transport.name() });
        }
    }

    fn ack(&mut self, result: Result<(), u16>, raw: &str) {
        self.idle_since = None;
        match self.streamer.on_response(result) {
            Some(a) => {
                let is_program = matches!(a.item.origin, Origin::Program(_));
                let refused = match (a.item.origin, a.result) {
                    // ligne refusée : la suite est déjà en partie dans la carte, on freine tout de suite
                    (Origin::Program(n), Err(code)) if !a.at_pause && self.streamer.is_paused() && self.streamer.job_active() && self.opts.on_error == OnError::Pause => {
                        Some(Event::Refused { n, line: a.item.line.clone(), code })
                    }
                    _ => None,
                };
                let paused = match a.item.origin {
                    Origin::Program(n) if a.at_pause => Some(Event::ProgramPaused { n }),
                    _ => None,
                };
                self.emit(Event::Ack { id: a.item.id, line: a.item.line, origin: a.item.origin, result: a.result });
                if is_program {
                    self.emit(Event::Progress(self.streamer.progress()));
                }
                if a.program_finished {
                    self.emit(Event::ProgramFinished(self.streamer.progress()));
                }
                if let Some(e) = refused {
                    let _ = self.write(&[rt::FEED_HOLD]);
                    self.emit(e);
                }
                if let Some(e) = paused {
                    self.emit(e);
                }
            }
            None => self.emit(Event::Line(raw.to_owned())),
        }
    }

    fn on_status(&mut self, r: StatusReport) {
        self.last_status = Instant::now();
        self.hang_reported = false;
        self.mark_connected();
        self.raw = r.state;
        match r.state {
            MachineState::Idle => _ = self.idle_since.get_or_insert_with(Instant::now),
            _ => self.idle_since = None,
        }
        if let Some(st) = &mut self.stopping {
            st.reports += 1;
            // Hold:1, Door:2 et Door:3 : la machine ralentit encore
            st.braking = match r.state {
                MachineState::Hold => r.sub_state.is_some_and(|n| n > 0),
                MachineState::Door => r.sub_state.is_some_and(|n| n > 1),
                // un déplacement manuel freine sans changer d'état
                MachineState::Jog => true,
                _ => false,
            };
            st.again = st.reports >= 2 && matches!(r.state, MachineState::Run | MachineState::Jog);
        }
        let s = &mut self.status;
        // LaserGRBL : Grbl répond « Idle » pendant un G4 (temporisation) au milieu d'un travail.
        let working = self.streamer.job_active() && !self.streamer.at_pause();
        s.state = if r.state == MachineState::Idle && working { MachineState::Run } else { r.state };
        if let Some(wco) = r.wco {
            s.wco = wco;
        }
        match (r.mpos, r.wpos) {
            (Some(m), _) => {
                s.mpos = m;
                s.wpos = m - s.wco;
            }
            (None, Some(w)) => {
                s.wpos = w;
                s.mpos = w + s.wco;
            }
            (None, None) => {}
        }
        if let Some(f) = r.feed {
            s.feed = f;
        }
        if let Some(sp) = r.spindle {
            s.spindle = sp;
        }
        if let Some(ov) = r.overrides {
            s.overrides = ov;
        }
        s.buffer = r.buffer;
        s.pins = r.pins.unwrap_or_default();
        if let Some((_, rx_free)) = r.buffer {
            self.streamer.observe_free_rx(rx_free as usize);
        }
        let snapshot = self.status.clone();
        self.emit(Event::Status(snapshot));
    }

    /// LaserGRBL `DetectHang` : plus de rapport d'état depuis 10 intervalles (au moins 5 s). On ne
    /// sait plus rien de la machine : l'envoi se fige, et `!` part au cas où elle écouterait encore.
    fn detect_hang(&mut self) -> Result<(), String> {
        let limit = (self.opts.status_interval * 10).max(self.opts.silence);
        if self.connected && self.busy() && !self.hang_reported && self.last_status.elapsed() > limit {
            self.hang_reported = true;
            self.streamer.freeze();
            self.write(&[rt::FEED_HOLD])?;
            self.emit(Event::Issue(Issue::StopResponding));
        }
        Ok(())
    }

    /// La carte répond, se dit immobile, et des lignes attendent toujours leur réponse : des « ok »
    /// (ou des lignes) se sont perdus. Pendant un `G4`, Grbl se dit immobile lui aussi : on ajoute
    /// la durée des temporisations en cours.
    fn detect_missing_replies(&mut self) {
        if self.streamer.in_flight() == 0 || self.streamer.is_frozen() || self.raw != MachineState::Idle {
            return;
        }
        let limit = self.opts.silence + Duration::from_secs_f64(self.streamer.dwell().min(3600.0));
        if self.idle_since.is_none_or(|t| t.elapsed() <= limit) {
            return;
        }
        if self.streamer.job_active() {
            self.streamer.freeze();
            self.emit(Event::Issue(Issue::MissingReplies));
        } else {
            let n = self.streamer.forget_in_flight();
            self.emit(Event::Line(tf!("{n} ligne(s) restée(s) sans réponse de la carte")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jog_lines() {
        assert_eq!(jog_line(10.0, -5.5, 0.0, 1000.0).as_deref(), Some("$J=G91G21X10Y-5.5F1000"));
        assert_eq!(jog_line(0.0, 0.0, 0.1, 300.0).as_deref(), Some("$J=G91G21Z0.1F300"));
        assert_eq!(jog_line(0.0, 0.0, 0.0, 300.0), None);
        assert_eq!(jog_line(1.0, 0.0, 0.0, 0.0), None);
        assert_eq!(jog_line(f64::NAN, 0.0, 0.0, 100.0), None);
    }
}
