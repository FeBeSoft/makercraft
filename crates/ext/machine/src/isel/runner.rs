//! Envoi d'un programme traduit ([`super::nc`]) à l'IMC4, dans son propre fil d'exécution.
//!
//! - une trame à la fois : la suivante part après la réponse de la précédente (fin du mouvement) ;
//! - chaque octet émis ou reçu part dans le journal des trames ;
//! - arrêt propre à tout moment : 253, puis 255 juste après le `F` (sinon la CPM 2018 garde la fin
//!   du pas en suspens et répond 5 à tout), broche coupée, position relue ;
//! - pause entre deux pas (jamais au milieu d'un mouvement), et pause du programme (M0).

use makercraft_langue::{t, tf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::axes::IselMachine;
use super::nc::Step;
use super::port::IselPort;
use super::protocol::{CR, Command, ControlByte, ErrorCode, Reply, ReplyKind, ReplyParser, printable};

/// Sens d'une ligne du journal des trames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// émis vers la machine
    Tx,
    /// reçu de la machine
    Rx,
    Info,
    Warn,
}

impl Dir {
    pub fn tag(self) -> &'static str {
        match self {
            Dir::Tx => "S>",
            Dir::Rx => "R<",
            Dir::Info => "--",
            Dir::Warn => "!!",
        }
    }
}

/// Une ligne du journal des trames.
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    /// temps depuis l'ouverture de la liaison
    pub at: Duration,
    pub dir: Dir,
    pub text: String,
}

impl LogLine {
    /// `000:12.345 S> @0A 100,1000,...<0D>`
    pub fn file_line(&self) -> String {
        let ms = self.at.as_millis();
        format!("{:03}:{:02}.{:03} {} {}", ms / 60_000, ms / 1000 % 60, ms % 1000, self.dir.tag(), self.text)
    }
}

/// Erreur d'un échange.
#[derive(Clone, Debug, PartialEq)]
pub enum IselError {
    Timeout,
    Io(String),
    /// écriture inachevée : la trame a pu partir tronquée
    Write(String),
    Frame(String),
    /// réponse autre que `0`
    Code(ErrorCode),
    Malformed(String),
    Stopped,
}

impl std::fmt::Display for IselError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IselError::Timeout => write!(f, "{}", tf!("pas de réponse dans le délai")),
            IselError::Io(e) => write!(f, "{}", tf!("erreur du port : {e}")),
            IselError::Write(e) => write!(f, "{}", tf!("écriture inachevée ({e}) : la trame a pu partir tronquée")),
            IselError::Frame(e) => write!(f, "{}", tf!("trame refusée : {e}")),
            IselError::Code(c) => write!(f, "{}", explain(*c)),
            IselError::Malformed(e) => write!(f, "{}", tf!("réponse illisible : {e}")),
            IselError::Stopped => write!(f, "{}", tf!("arrêt demandé")),
        }
    }
}

/// Explication d'un code de l'IMC4 pour l'opérateur (essais des 03, 08 et 15/12/2026).
pub fn explain(c: ErrorCode) -> String {
    match c.0 {
        b'2' => t!("code 2 : mouvement refusé (fin de course, arrêt d'urgence, STOP ou capot). Sur la CPM 2018, la carte répond \
                 ensuite 2 à tout sauf au zéro machine : refaire le zéro machine.")
            .to_owned(),
        b'4' => t!("code 4 : contrôleur pas initialisé (@07), le faire dans Isel Jog puis refaire le zéro machine").to_owned(),
        b'5' => t!("code 5 : mouvement suspendu (fin d'un pas arrêté) ou trame mal formée ; l'octet 255 abandonne le pas").to_owned(),
        b'8' | b'9' => tf!("code {} : commande numérique inactive ou hors tension (arrêt d'urgence, POWER)", c.char()),
        b'F' => t!("code F : arrêt par l'utilisateur (touche STOP ou octet 253)").to_owned(),
        b'H' => t!("code H : capot ouvert").to_owned(),
        _ => c.to_string(),
    }
}

/// Réglages de l'envoi.
#[derive(Clone, Debug)]
pub struct RunOptions {
    pub machine: IselMachine,
    /// marge ajoutée à la durée estimée d'un mouvement avant de déclarer la machine muette
    pub motion_margin: Duration,
    /// attente d'un acquittement simple
    pub ack_timeout: Duration,
}

impl RunOptions {
    pub fn new(machine: IselMachine) -> Self {
        Self { machine, motion_margin: Duration::from_secs(3), ack_timeout: Duration::from_millis(1500) }
    }
}

/// Demande de l'appelant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunRequest {
    /// arrêt immédiat (253 puis 255), broche coupée
    Stop,
    /// pause à la fin du pas en cours
    Pause,
    /// reprise après une pause (y compris M0)
    Resume,
}

/// Ce que l'envoi publie.
#[derive(Clone, Debug, PartialEq)]
pub enum RunEvent {
    Log(LogLine),
    /// pas `index` (compté depuis 0) commencé, ligne du G-code
    Step { index: usize, total: usize, line: usize },
    /// en pause ; `message` : commentaire avant M0, vide pour une pause demandée
    Paused { line: usize, message: String },
    Resumed,
    /// position lue en fin d'envoi (compteur `@0P`)
    Position([i32; 3]),
    Finished { elapsed: Duration },
    /// programme interrompu ; la broche a été coupée
    Aborted { reason: String },
}

/// Poignée sur un envoi en cours.
pub struct IselRun {
    tx: Sender<RunRequest>,
    events: Receiver<RunEvent>,
    thread: Option<JoinHandle<Box<dyn IselPort>>>,
}

impl IselRun {
    /// Lance l'envoi des `steps` (machine initialisée, origine pièce faite).
    pub fn start(port: Box<dyn IselPort>, steps: Vec<Step>, opts: RunOptions) -> Self {
        let (tx, rx) = channel();
        let (etx, events) = channel();
        let thread = std::thread::Builder::new()
            .name("envoi-imc4".to_owned())
            .spawn(move || {
                let mut link = Link::new(port, etx, Some(rx));
                link.run(&steps, &opts);
                link.port
            })
            .ok();
        Self { tx, events, thread }
    }

    /// Exécute ces commandes l'une après l'autre, arrêtables comme un programme, puis relit la
    /// position (initialisation, prise d'origine, déplacement manuel).
    pub fn commandes(port: Box<dyn IselPort>, commandes: Vec<Command>, opts: RunOptions, delai: Duration) -> Self {
        let (tx, rx) = channel();
        let (etx, events) = channel();
        let thread = std::thread::Builder::new()
            .name("commande-imc4".to_owned())
            .spawn(move || {
                let mut link = Link::new(port, etx, Some(rx));
                link.enchainer(&commandes, &opts, delai);
                link.port
            })
            .ok();
        Self { tx, events, thread }
    }

    pub fn request(&self, r: RunRequest) {
        let _ = self.tx.send(r);
    }

    pub fn stop(&self) {
        self.request(RunRequest::Stop);
    }

    pub fn events(&self) -> &Receiver<RunEvent> {
        &self.events
    }

    /// Attend la fin du fil (après `Finished` ou `Aborted`) et rend le port.
    pub fn join(mut self) -> Option<Box<dyn IselPort>> {
        self.thread.take().and_then(|t| t.join().ok())
    }
}

/// Échanges simples, hors envoi de programme (position de départ, initialisation...).
pub struct IselSession {
    link: Link,
    events: Receiver<RunEvent>,
}

impl IselSession {
    pub fn open(port: Box<dyn IselPort>) -> Self {
        let (etx, events) = channel();
        let link = Link::new(port, etx, None);
        Self { link, events }
    }

    /// Envoie une commande et attend sa réponse.
    pub fn exchange(&mut self, cmd: &Command, timeout: Duration) -> Result<Reply, IselError> {
        self.link.exchange(cmd, timeout)
    }

    /// Lignes du journal produites depuis le dernier appel.
    pub fn take_log(&self) -> Vec<LogLine> {
        self.events
            .try_iter()
            .filter_map(|e| match e {
                RunEvent::Log(l) => Some(l),
                _ => None,
            })
            .collect()
    }

    /// Rend le port (pour lancer un envoi ensuite).
    pub fn into_port(self) -> Box<dyn IselPort> {
        self.link.port
    }
}

struct Link {
    port: Box<dyn IselPort>,
    events: Sender<RunEvent>,
    requests: Option<Receiver<RunRequest>>,
    opened: Instant,
    rx_buf: Vec<u8>,
    rx_at: Duration,
    last_rx: Instant,
    stop_asked: bool,
    pause_asked: bool,
}

impl Link {
    fn new(port: Box<dyn IselPort>, events: Sender<RunEvent>, requests: Option<Receiver<RunRequest>>) -> Self {
        let l = Self {
            port,
            events,
            requests,
            opened: Instant::now(),
            rx_buf: Vec::new(),
            rx_at: Duration::ZERO,
            last_rx: Instant::now(),
            stop_asked: false,
            pause_asked: false,
        };
        let desc = l.port.describe();
        l.log(Dir::Info, format!("port ouvert : {desc}"));
        l
    }

    fn emit(&self, e: RunEvent) {
        let _ = self.events.send(e);
    }

    fn log(&self, dir: Dir, text: impl Into<String>) {
        self.emit(RunEvent::Log(LogLine { at: self.opened.elapsed(), dir, text: text.into() }));
    }

    fn flush_rx(&mut self) {
        if !self.rx_buf.is_empty() {
            let text = printable(&std::mem::take(&mut self.rx_buf));
            self.emit(RunEvent::Log(LogLine { at: self.rx_at, dir: Dir::Rx, text }));
        }
    }

    fn write(&mut self, data: &[u8]) -> Result<(), IselError> {
        self.flush_rx();
        self.log(Dir::Tx, printable(data));
        self.port.write_all(data).map_err(|e| {
            self.log(Dir::Warn, tf!("écriture inachevée de {} octets : {e}", data.len()));
            IselError::Write(e.to_string())
        })
    }

    /// Lit ce qui arrive, le journalise et le passe au décodeur.
    fn pump(&mut self, parser: Option<&mut ReplyParser>) -> Result<Option<Reply>, IselError> {
        let mut buf = [0u8; 256];
        let n = self.port.read_some(&mut buf).map_err(|e| IselError::Io(e.to_string()))?;
        let mut reply = None;
        let mut parser = parser;
        for &b in buf.get(..n).unwrap_or(&[]) {
            if self.rx_buf.is_empty() {
                self.rx_at = self.opened.elapsed();
            }
            self.rx_buf.push(b);
            self.last_rx = Instant::now();
            if let Some(p) = parser.as_deref_mut()
                && reply.is_none()
                && let Some(r) = p.feed(b)
            {
                reply = Some(r);
            }
            if b == CR {
                self.flush_rx();
            }
        }
        if n == 0 && !self.rx_buf.is_empty() && self.last_rx.elapsed() >= Duration::from_millis(30) {
            self.flush_rx();
        }
        Ok(reply)
    }

    /// Lit les demandes de l'appelant sans attendre.
    fn poll_requests(&mut self) {
        let Some(rx) = &self.requests else { return };
        loop {
            match rx.try_recv() {
                // appelant parti : plus personne pour arrêter la machine, on arrête
                Ok(RunRequest::Stop) | Err(TryRecvError::Disconnected) => {
                    self.stop_asked = true;
                    return;
                }
                Ok(RunRequest::Pause) => self.pause_asked = true,
                Ok(RunRequest::Resume) => self.pause_asked = false,
                Err(TryRecvError::Empty) => return,
            }
        }
    }

    fn exchange(&mut self, cmd: &Command, timeout: Duration) -> Result<Reply, IselError> {
        let frame = cmd.encode().map_err(|e| IselError::Frame(e.to_string()))?;
        // ce qui traîne est journalisé puis ignoré
        for _ in 0..3 {
            self.pump(None)?;
        }
        self.flush_rx();
        self.write(&frame)?;
        let mut parser = ReplyParser::new(cmd.reply_kind());
        let deadline = Instant::now() + timeout;
        let result = loop {
            match self.pump(Some(&mut parser)) {
                Ok(Some(r)) => break Ok(r),
                Ok(None) => {}
                Err(e) => break Err(e),
            }
            if parser.acked()
                && self.last_rx.elapsed() >= Duration::from_millis(150)
                && let Some(r) = parser.finish_on_silence()
            {
                break Ok(r);
            }
            self.poll_requests();
            if self.stop_asked {
                break self.stop_sequence(Some(&mut parser), cmd.is_motion()).and(Err(IselError::Stopped));
            }
            if Instant::now() >= deadline {
                break Err(IselError::Timeout);
            }
        };
        self.flush_rx();
        match result? {
            Reply::Error(c) => Err(IselError::Code(c)),
            Reply::Malformed(m) => Err(IselError::Malformed(m)),
            r => Ok(r),
        }
    }

    /// Attend un peu en journalisant ; renvoie la réponse si le décodeur en complète une.
    fn wait(&mut self, ms: u64, mut parser: Option<&mut ReplyParser>) -> Result<Option<Reply>, IselError> {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if let Some(r) = self.pump(parser.as_deref_mut())? {
                return Ok(Some(r));
            }
        }
        Ok(None)
    }

    /// 253 et attente du `F` (500 ms) ; `F` reçu : 255 aussitôt (fin du pas abandonnée) ;
    /// sinon séquence de Galaad (FF CR deux fois).
    fn stop_sequence(&mut self, parser: Option<&mut ReplyParser>, moving: bool) -> Result<(), IselError> {
        self.log(Dir::Info, t!("arrêt : octet 253 (Stop)"));
        self.write(&[ControlByte::Stop.byte()])?;
        let mut local = ReplyParser::new(ReplyKind::Ack);
        let p = match parser {
            Some(p) if !p.is_done() => p,
            _ => &mut local,
        };
        let got_f = matches!(self.wait(500, Some(p))?, Some(Reply::Error(c)) if c.is_user_stop());
        if got_f {
            self.log(Dir::Info, t!("arrêt : octet 255 après « F », fin du pas abandonnée"));
            self.write(&[ControlByte::Break.byte()])?;
            self.wait(50, None)?;
        } else {
            if moving {
                self.log(Dir::Warn, t!("pas de « F » après 253 : repli sur 255"));
            }
            self.write(&[ControlByte::Break.byte(), CR])?;
            self.wait(50, None)?;
            self.write(&[ControlByte::Break.byte(), CR])?;
            self.wait(100, None)?;
        }
        self.flush_rx();
        Ok(())
    }

    /// Fin d'envoi interrompu : broche coupée, position relue.
    fn wind_down(&mut self, opts: &RunOptions, reason: String) {
        self.log(Dir::Warn, format!("envoi interrompu : {reason}"));
        let s = opts.machine.spindle;
        self.stop_asked = false;
        self.requests = None;
        if let Err(e) = self.exchange(&Command::WriteOutput { port: s.port, value: s.off }, opts.ack_timeout) {
            self.log(Dir::Warn, tf!("arrêt de la broche sans réponse ({e}) : la couper à la main"));
        }
        if let Ok(Reply::Position(p)) = self.exchange(&Command::ReadPosition, Duration::from_secs(3)) {
            self.emit(RunEvent::Position(p));
        }
        self.emit(RunEvent::Aborted { reason });
    }

    /// Pause : attend la reprise ou l'arrêt, sans rien envoyer.
    fn hold(&mut self, line: usize, message: String) -> bool {
        self.log(Dir::Info, if message.is_empty() { format!("pause, ligne {line}") } else { format!("pause, ligne {line} : {message}") });
        self.emit(RunEvent::Paused { line, message });
        self.pause_asked = true;
        while self.pause_asked && !self.stop_asked {
            let _ = self.pump(None);
            self.poll_requests();
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.stop_asked {
            return false;
        }
        self.log(Dir::Info, "reprise");
        self.emit(RunEvent::Resumed);
        true
    }

    fn enchainer(&mut self, commandes: &[Command], opts: &RunOptions, delai: Duration) {
        let debut = Instant::now();
        for c in commandes {
            match self.exchange(c, if c.is_motion() { delai } else { opts.ack_timeout }) {
                Ok(_) => {}
                Err(IselError::Stopped) => return self.wind_down(opts, t!("arrêt demandé").to_owned()),
                Err(e) => return self.wind_down(opts, format!("{} : {e}", c.label())),
            }
        }
        match self.exchange(&Command::ReadPosition, Duration::from_secs(3)) {
            Ok(Reply::Position(p)) => self.emit(RunEvent::Position(p)),
            Ok(_) => return self.emit(RunEvent::Aborted { reason: t!("position illisible").to_owned() }),
            Err(e) => return self.emit(RunEvent::Aborted { reason: tf!("lecture de la position : {e}") }),
        }
        self.emit(RunEvent::Finished { elapsed: debut.elapsed() });
    }

    fn run(&mut self, steps: &[Step], opts: &RunOptions) {
        let started = Instant::now();
        let total = steps.len();
        self.log(Dir::Info, tf!("envoi de {total} pas à « {} »", opts.machine.name));
        for (index, step) in steps.iter().enumerate() {
            self.poll_requests();
            if self.pause_asked && !self.stop_asked && !self.hold(step.line(), String::new()) {
                return self.wind_down(opts, t!("arrêt demandé pendant la pause").to_owned());
            }
            if self.stop_asked {
                return self.wind_down(opts, t!("arrêt demandé").to_owned());
            }
            self.emit(RunEvent::Step { index, total, line: step.line() });
            let result = match step {
                Step::Move { .. } | Step::Spindle { .. } => {
                    let timeout = match step {
                        Step::Move { duration, .. } => *duration + *duration / 2 + opts.motion_margin,
                        _ => opts.ack_timeout,
                    };
                    match step.command(&opts.machine) {
                        Some(cmd) => self.exchange(&cmd, timeout).map(|_| ()),
                        None => Ok(()),
                    }
                }
                Step::Dwell { duration, .. } => {
                    let end = Instant::now() + *duration;
                    while Instant::now() < end && !self.stop_asked {
                        let _ = self.pump(None);
                        self.poll_requests();
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Ok(())
                }
                Step::Pause { line, message } => {
                    if self.hold(*line, message.clone()) {
                        Ok(())
                    } else {
                        Err(IselError::Stopped)
                    }
                }
            };
            match result {
                Ok(()) => {}
                Err(IselError::Stopped) => return self.wind_down(opts, tf!("arrêt demandé, ligne {}", step.line())),
                Err(e) => return self.wind_down(opts, tf!("ligne {} : {e}", step.line())),
            }
        }
        self.log(Dir::Info, t!("envoi terminé"));
        if let Ok(Reply::Position(p)) = self.exchange(&Command::ReadPosition, Duration::from_secs(3)) {
            self.emit(RunEvent::Position(p));
        }
        self.emit(RunEvent::Finished { elapsed: started.elapsed() });
    }
}

#[cfg(test)]
mod tests {
    use super::super::emulator::Emulator;
    use super::super::nc::{Placement, translate};
    use super::*;

    fn emulator() -> Emulator {
        let mut e = Emulator::new();
        e.set_speedup(20.0);
        e.set_counter([0; 3]);
        e
    }

    fn collect(run: &IselRun, until: impl Fn(&RunEvent) -> bool, ms: u64) -> Vec<RunEvent> {
        let deadline = Instant::now() + Duration::from_millis(ms);
        let mut out = Vec::new();
        while Instant::now() < deadline {
            if let Ok(e) = run.events().recv_timeout(Duration::from_millis(20)) {
                let stop = until(&e);
                out.push(e);
                if stop {
                    return out;
                }
            }
        }
        panic!("délai dépassé : {out:?}");
    }

    fn tx(events: &[RunEvent]) -> Vec<String> {
        events
            .iter()
            .filter_map(|e| match e {
                RunEvent::Log(l) if l.dir == Dir::Tx => Some(l.text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn programme_envoye_sur_l_emulateur() {
        let m = IselMachine::cpm_2018();
        let p = match translate("G0 Z2\nM3\nG4 P0.05\nG1 X2 Y1 F600\nM5\nG0 X0 Y0\n", &m, Placement::at_origin([0; 3])) {
            Ok(p) => p,
            Err(e) => panic!("{e:?}"),
        };
        let run = IselRun::start(Box::new(emulator()), p.steps, RunOptions::new(m));
        let ev = collect(&run, |e| matches!(e, RunEvent::Finished { .. } | RunEvent::Aborted { .. }), 10_000);
        assert!(matches!(ev.last(), Some(RunEvent::Finished { .. })), "{ev:?}");
        assert!(ev.contains(&RunEvent::Position([0, 0, 200])), "{ev:?}");
        let frames = tx(&ev);
        assert_eq!(
            frames,
            [
                "@0A 0,1500,0,1500,200,1500,0,1500<0D>",
                "@0B2,1<0D>",
                "@0A 200,1000,-100,1000,0,1000,0,1000<0D>",
                "@0B2,0<0D>",
                "@0A -200,1500,100,1500,0,1500,0,1500<0D>",
                "@0P<0D>"
            ]
        );
        run.join();
    }

    #[test]
    fn arret_pendant_un_mouvement() {
        let m = IselMachine::cpm_2018();
        let p = match translate("M3\nG1 X100 F60\nG1 X0\n", &m, Placement::at_origin([0; 3])) {
            Ok(p) => p,
            Err(e) => panic!("{e:?}"),
        };
        let mut emu = Emulator::new();
        emu.set_counter([0; 3]);
        let run = IselRun::start(Box::new(emu), p.steps, RunOptions::new(m));
        let _ = collect(&run, |e| matches!(e, RunEvent::Step { index: 1, .. }), 3000);
        std::thread::sleep(Duration::from_millis(200));
        run.stop();
        let ev = collect(&run, |e| matches!(e, RunEvent::Aborted { .. }), 5000);
        let frames = tx(&ev);
        // 253, puis 255 aussitôt après le F, broche coupée, position relue
        assert_eq!(frames, ["@0A 10000,100,0,100,0,100,0,100<0D>", "<FD>", "<FF>", "@0B2,0<0D>", "@0P<0D>"], "{ev:?}");
        assert!(ev.iter().any(|e| matches!(e, RunEvent::Position(p) if p[0] > 0 && p[0] < 10_000)), "{ev:?}");
        run.join();
    }

    #[test]
    fn pause_m0_puis_reprise() {
        let m = IselMachine::cpm_2018();
        let p = match translate("(changer d'outil)\nM0\nG0 X1\n", &m, Placement::at_origin([0; 3])) {
            Ok(p) => p,
            Err(e) => panic!("{e:?}"),
        };
        let run = IselRun::start(Box::new(emulator()), p.steps, RunOptions::new(m));
        let ev = collect(&run, |e| matches!(e, RunEvent::Paused { .. }), 3000);
        assert!(ev.contains(&RunEvent::Paused { line: 2, message: "changer d'outil".to_owned() }));
        assert!(tx(&ev).is_empty());
        run.request(RunRequest::Resume);
        let ev = collect(&run, |e| matches!(e, RunEvent::Finished { .. }), 5000);
        assert_eq!(tx(&ev).first().map(String::as_str), Some("@0A 100,1500,0,1500,0,1500,0,1500<0D>"));
        run.join();
    }

    #[test]
    fn code_d_erreur_arrete_l_envoi() {
        let m = IselMachine::cpm_2018();
        let p = match translate("M3\nG0 X1\nG0 X2\n", &m, Placement::at_origin([0; 3])) {
            Ok(p) => p,
            Err(e) => panic!("{e:?}"),
        };
        let mut emu = emulator();
        emu.cover_open = true;
        let run = IselRun::start(Box::new(emu), p.steps, RunOptions::new(m));
        let ev = collect(&run, |e| matches!(e, RunEvent::Aborted { .. }), 5000);
        assert!(matches!(ev.last(), Some(RunEvent::Aborted { reason }) if reason.contains("capot")), "{ev:?}");
        assert_eq!(tx(&ev), ["@0B2,1<0D>", "@0A 100,1500,0,1500,0,1500,0,1500<0D>", "@0B2,0<0D>", "@0P<0D>"]);
        run.join();
    }

    #[test]
    fn session_et_journal() {
        let mut s = IselSession::open(Box::new(emulator()));
        assert_eq!(s.exchange(&Command::ReadPosition, Duration::from_secs(1)), Ok(Reply::Position([0; 3])));
        let log = s.take_log();
        assert!(log.iter().any(|l| l.dir == Dir::Tx && l.text == "@0P<0D>"));
        assert!(log.iter().any(|l| l.file_line().contains(" R< 0000000000000000000")), "{log:?}");
        assert_eq!(LogLine { at: Duration::from_millis(61_234), dir: Dir::Tx, text: "x".into() }.file_line(), "001:01.234 S> x");
    }
}
