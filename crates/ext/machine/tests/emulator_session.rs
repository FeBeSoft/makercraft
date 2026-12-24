//! Sessions complètes contrôleur ↔ émulateur Grbl : connexion, jog, envoi d'un programme,
//! erreurs, alarme, reset. C'est le filet de sécurité de toute mise à jour (UPSTREAM.md).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use makercraft_ext_machine::transport::emulator::GrblEmulator;
use makercraft_ext_machine::transport::emulator::Pannes;
use makercraft_ext_machine::{Controller, ControllerOptions, Event, Issue, MachineState, MachineStatus, OnError, Origin, Progress, StreamMode};
use makercraft_geom::Vec3;

const TIMEOUT: Duration = Duration::from_secs(20);

fn fast_opts() -> ControllerOptions {
    ControllerOptions { status_interval: Duration::from_millis(20), ..ControllerOptions::default() }
}

/// Attend un événement qui satisfait `pred` ; renvoie aussi tous les événements vus.
fn wait_for(c: &Controller, mut pred: impl FnMut(&Event) -> bool) -> (Option<Event>, Vec<Event>) {
    let start = Instant::now();
    let mut seen = Vec::new();
    while start.elapsed() < TIMEOUT {
        if let Some(e) = c.next_event(Duration::from_millis(50)) {
            if pred(&e) {
                return (Some(e), seen);
            }
            seen.push(e);
        }
    }
    (None, seen)
}

fn connect(emu: GrblEmulator, opts: ControllerOptions) -> Controller {
    let c = Controller::with_transport(Box::new(emu), opts);
    let (ok, seen) = wait_for(&c, |e| matches!(e, Event::Connected { .. }));
    assert!(ok.is_some(), "pas de connexion : {seen:?}");
    c
}

fn wait_status(c: &Controller, pred: impl Fn(&MachineStatus) -> bool) -> MachineStatus {
    let (e, seen) = wait_for(c, |e| matches!(e, Event::Status(s) if pred(s)));
    match e {
        Some(Event::Status(s)) => s,
        _ => panic!("état attendu jamais vu ; derniers événements : {:?}", seen.iter().rev().take(5).collect::<Vec<_>>()),
    }
}

#[test]
fn connect_jog_and_work_zero() {
    let c = connect(GrblEmulator::new(), fast_opts());
    c.jog(10.0, 5.0, 0.0, 1000.0);
    let s = wait_status(&c, |s| s.mpos == Vec3::new(10.0, 5.0, 0.0));
    assert_eq!(s.state, MachineState::Idle);
    c.set_work_zero(true, true, false);
    let s = wait_status(&c, |s| s.wpos == Vec3::ZERO && s.wco == Vec3::new(10.0, 5.0, 0.0));
    assert_eq!(s.mpos, Vec3::new(10.0, 5.0, 0.0));
    c.disconnect();
}

#[test]
fn streams_a_long_program_without_overflow() {
    let emu = GrblEmulator::new();
    let overflows = emu.overflow_counter();
    let c = connect(emu, fast_opts());
    let program: Vec<String> = (0..2000).map(|i| format!("G1 X{:.3} Y{:.3} F1500 ; ligne {i}", (i % 100) as f64 * 0.5, (i / 100) as f64)).collect();
    c.run_program(program);
    let (done, seen) = wait_for(&c, |e| matches!(e, Event::ProgramFinished(_)));
    let Some(Event::ProgramFinished(p)) = done else { panic!("programme non terminé : {:?}", seen.last()) };
    assert_eq!(p, Progress { total: 2000, sent: 2000, acked: 2000, errors: 0 });
    assert_eq!(overflows.load(Ordering::Relaxed), 0, "le tampon de 128 octets de la carte a débordé");
    // le streaming a vraiment rempli le tampon : plusieurs lignes envoyées avant le premier ok
    let mut in_flight = 0usize;
    let mut max_in_flight = 0usize;
    for e in &seen {
        match e {
            Event::Sent { origin: Origin::Program(_), .. } => in_flight += 1,
            Event::Ack { origin: Origin::Program(_), .. } => in_flight = in_flight.saturating_sub(1),
            _ => {}
        }
        max_in_flight = max_in_flight.max(in_flight);
    }
    assert!(max_in_flight >= 4, "le tampon n'a pas été rempli (max {max_in_flight} lignes en vol)");
    let s = wait_status(&c, |s| s.state == MachineState::Idle);
    assert_eq!(s.mpos, Vec3::new(49.5, 19.0, 0.0));
}

#[test]
fn reports_errors_with_line_numbers_in_sync_mode() {
    let c = connect(GrblEmulator::new(), ControllerOptions { mode: StreamMode::Synchronous, ..fast_opts() });
    c.run_program(vec!["G0 X1".into(), "(commentaire)".into(), "G1 X2 Q5".into(), "G0 X3".into()]);
    let (done, seen) = wait_for(&c, |e| matches!(e, Event::ProgramFinished(_)));
    assert!(matches!(done, Some(Event::ProgramFinished(Progress { total: 3, acked: 3, errors: 1, .. }))), "{done:?}");
    let err = seen.iter().find_map(|e| match e {
        Event::Ack { origin, result: Err(code), .. } => Some((*origin, *code)),
        _ => None,
    });
    assert_eq!(err, Some((Origin::Program(3), 20)), "l'erreur doit pointer la ligne 3 du fichier");
}

#[test]
fn alarm_stops_the_program() {
    let c = connect(GrblEmulator::new().start_in_alarm(), fast_opts());
    c.run_program((0..50).map(|i| format!("G1X{i}F500")).collect());
    // la carte est en alarme : les lignes répondent error:9 ; on débloque puis on relance
    let (done, _) = wait_for(&c, |e| matches!(e, Event::ProgramFinished(_)));
    assert!(matches!(done, Some(Event::ProgramFinished(p)) if p.errors == 50));
    c.unlock();
    c.run_program(vec!["G0X7".into()]);
    let (done, _) = wait_for(&c, |e| matches!(e, Event::ProgramFinished(_)));
    assert!(matches!(done, Some(Event::ProgramFinished(p)) if p.errors == 0));
    wait_status(&c, |s| s.mpos.x == 7.0 && s.state == MachineState::Idle);
}

#[test]
fn hold_resume_and_soft_reset() {
    let c = connect(GrblEmulator::new(), fast_opts());
    c.hold();
    c.run_program((0..20).map(|i| format!("G1X{i}F500")).collect());
    wait_status(&c, |s| s.state == MachineState::Hold);
    c.cycle_start();
    let (done, _) = wait_for(&c, |e| matches!(e, Event::ProgramFinished(_)));
    assert!(done.is_some());

    // reset au milieu d'un travail : programme abandonné, la carte se réannonce
    c.hold();
    c.run_program((0..200).map(|i| format!("G1X{i}F500")).collect());
    wait_status(&c, |s| s.state == MachineState::Hold);
    c.soft_reset();
    let (aborted, seen) = wait_for(&c, |e| matches!(e, Event::ProgramAborted(_)));
    assert!(aborted.is_some(), "{:?}", seen.last());
    let (fw, before_fw) = wait_for(&c, |e| matches!(e, Event::Firmware(_)));
    assert!(fw.is_some());
    assert!(!before_fw.iter().any(|e| matches!(e, Event::Issue(Issue::UnexpectedReset))), "un reset demandé n'est pas « inattendu »");
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(500) {
        let e = c.next_event(Duration::from_millis(20));
        assert!(!matches!(e, Some(Event::Issue(Issue::UnexpectedReset))), "un reset demandé n'est pas « inattendu »");
    }
}

#[test]
fn learns_buffer_size_from_dollar_i() {
    let emu = GrblEmulator::with_rx_size(256);
    let overflows = emu.overflow_counter();
    let c = connect(emu, fast_opts());
    let (opt, _) = wait_for(&c, |e| matches!(e, Event::Line(l) if l.starts_with("[OPT:")));
    assert_eq!(opt, Some(Event::Line("[OPT:V,15,256]".into())));
    c.run_program((0..500).map(|i| format!("G1X{}Y{}F1200", i % 37, i % 11)).collect());
    let (done, _) = wait_for(&c, |e| matches!(e, Event::ProgramFinished(_)));
    assert!(matches!(done, Some(Event::ProgramFinished(p)) if p.acked == 500));
    assert_eq!(overflows.load(Ordering::Relaxed), 0);
}

#[test]
fn connect_timeout_when_nothing_answers() {
    struct Silent;
    impl makercraft_ext_machine::transport::Transport for Silent {
        fn name(&self) -> String {
            "muet".into()
        }
        fn write(&mut self, _: &[u8]) -> Result<(), makercraft_ext_machine::TransportError> {
            Ok(())
        }
        fn read_line(&mut self, t: Duration) -> Result<Option<String>, makercraft_ext_machine::TransportError> {
            std::thread::sleep(t);
            Ok(None)
        }
        fn close(&mut self) {}
    }
    let c = Controller::with_transport(Box::new(Silent), ControllerOptions { connect_timeout: Duration::from_millis(300), ..fast_opts() });
    let (e, _) = wait_for(&c, |e| matches!(e, Event::Disconnected { .. }));
    assert!(matches!(e, Some(Event::Disconnected { reason: Some(_) })), "{e:?}");
}

/// Options d'une session de panne : silence repéré en 300 ms au lieu de 5 s.
fn panne_opts() -> ControllerOptions {
    ControllerOptions { on_error: OnError::Pause, hold_m0: true, silence: Duration::from_millis(300), ..fast_opts() }
}

fn session(opts: ControllerOptions) -> (Controller, Arc<Pannes>) {
    let emu = GrblEmulator::new();
    let pannes = emu.pannes();
    let c = connect(emu, opts);
    // laisser passer $I
    wait_for(&c, |e| matches!(e, Event::Line(l) if l.starts_with("[OPT:")));
    std::thread::sleep(Duration::from_millis(50));
    (c, pannes)
}

/// Vide les événements pendant `ms`.
fn events_during(c: &Controller, ms: u64) -> Vec<Event> {
    let start = Instant::now();
    let mut v = Vec::new();
    while start.elapsed() < Duration::from_millis(ms) {
        v.extend(c.next_event(Duration::from_millis(10)));
    }
    v
}

fn pas(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("G1X{i}F500")).collect()
}

#[test]
fn a_refused_line_holds_the_machine() {
    let (c, p) = session(panne_opts());
    p.ligne_ms.store(5, Ordering::Relaxed);
    let mut prog = pas(100);
    prog[20] = "G1X21Q5".into();
    c.run_program(prog);
    let (e, _) = wait_for(&c, |e| matches!(e, Event::Refused { .. }));
    assert_eq!(e, Some(Event::Refused { n: 21, line: "G1X21Q5".into(), code: 20 }));
    let s = wait_status(&c, |s| s.state == MachineState::Hold);
    let envoyees = p.recu().iter().filter(|l| l.starts_with("G1")).count();
    assert!(envoyees < 60, "{envoyees} lignes parties");
    let vu = events_during(&c, 200);
    assert!(!vu.iter().any(|e| matches!(e, Event::Sent { .. })), "{vu:?}");
    // le choix « continuer » : reprise des mouvements et de l'envoi
    c.cycle_start();
    c.command(makercraft_ext_machine::Command::ResumeStream);
    let (done, _) = wait_for(&c, |e| matches!(e, Event::ProgramFinished(_)));
    assert!(matches!(done, Some(Event::ProgramFinished(p)) if p.acked == 100 && p.errors == 1), "{done:?} {s:?}");
}

#[test]
fn a_silent_card_freezes_the_stream() {
    let (c, p) = session(panne_opts());
    p.ligne_ms.store(5, Ordering::Relaxed);
    c.run_program(pas(500));
    wait_for(&c, |e| matches!(e, Event::Progress(p) if p.acked > 10));
    p.muette.store(true, Ordering::Relaxed);
    let (e, _) = wait_for(&c, |e| matches!(e, Event::Issue(Issue::StopResponding)));
    assert!(e.is_some());
    let vu = events_during(&c, 800);
    assert!(!vu.iter().any(|e| matches!(e, Event::Sent { .. } | Event::ProgramFinished(_))), "{vu:?}");
    // la carte revient : toujours rien, il faut un arrêt
    p.muette.store(false, Ordering::Relaxed);
    let vu = events_during(&c, 200);
    assert!(!vu.iter().any(|e| matches!(e, Event::Sent { .. })), "{vu:?}");
    c.stop();
    let (e, vu) = wait_for(&c, |e| matches!(e, Event::Stopped { .. }));
    assert!(e.is_some() && vu.iter().any(|e| matches!(e, Event::ProgramAborted(_))));
    c.jog(1.0, 0.0, 0.0, 100.0);
    assert!(wait_for(&c, |e| matches!(e, Event::Sent { line, .. } if line.starts_with("$J"))).0.is_some());
}

#[test]
fn a_lost_ok_freezes_instead_of_guessing() {
    let (c, p) = session(panne_opts());
    c.run_program(pas(20));
    p.ok_perdus.store(1, Ordering::Relaxed);
    let (e, vu) = wait_for(&c, |e| matches!(e, Event::Issue(_) | Event::ProgramFinished(_)));
    assert_eq!(e, Some(Event::Issue(Issue::MissingReplies)), "{:?}", vu.last());
    // hors programme : la ligne est oubliée, la suite passe
    let (c, p) = session(panne_opts());
    p.ok_perdus.store(1, Ordering::Relaxed);
    c.send("G0X1");
    assert!(wait_for(&c, |e| matches!(e, Event::Line(l) if l.starts_with("1 ligne"))).0.is_some());
    c.send("G0X2");
    assert!(wait_for(&c, |e| matches!(e, Event::Ack { line, .. } if line == "G0X2")).0.is_some());
}

#[test]
fn a_dwell_is_not_a_lost_reply() {
    let (c, p) = session(panne_opts());
    // l'émulateur ne temporise pas : la réponse se perd, mais le délai doit compter les 0,8 s de G4
    p.ok_perdus.store(1, Ordering::Relaxed);
    let t = Instant::now();
    c.run_program(vec!["G4P0.8".into()]);
    assert!(wait_for(&c, |e| matches!(e, Event::Issue(Issue::MissingReplies))).0.is_some());
    assert!(t.elapsed() > Duration::from_millis(1100), "{:?}", t.elapsed());
}

#[test]
fn a_restart_of_the_card_is_reported_even_between_programs() {
    let (c, p) = session(panne_opts());
    c.run_program(pas(5000));
    p.redemarre.store(true, Ordering::Relaxed);
    let (e, _) = wait_for(&c, |e| matches!(e, Event::Issue(_)));
    assert_eq!(e, Some(Event::Issue(Issue::UnexpectedReset)));
    events_during(&c, 3100);
    p.redemarre.store(true, Ordering::Relaxed);
    let (e, _) = wait_for(&c, |e| matches!(e, Event::Issue(_)));
    assert_eq!(e, Some(Event::Issue(Issue::UnexpectedReset)));
}

#[test]
fn stopping_waits_for_the_axes_then_resets() {
    let (c, p) = session(panne_opts());
    p.ligne_ms.store(20, Ordering::Relaxed);
    p.freinage_ms.store(400, Ordering::Relaxed);
    c.run_program(pas(500));
    wait_for(&c, |e| matches!(e, Event::Progress(p) if p.acked > 5));
    let t = Instant::now();
    c.stop();
    let (e, vu) = wait_for(&c, |e| matches!(e, Event::Stopped { .. }));
    assert_eq!(e, Some(Event::Stopped { clean: true }));
    assert!(t.elapsed() >= Duration::from_millis(400), "{:?}", t.elapsed());
    assert!(vu.iter().any(|e| matches!(e, Event::ProgramAborted(_))));
    let s = wait_status(&c, |s| s.state != MachineState::Hold);
    assert_eq!(s.state, MachineState::Idle, "pas d'alarme : la position est gardée");

    // second appui : reset immédiat, position perdue
    p.freinage_ms.store(3000, Ordering::Relaxed);
    c.run_program(pas(500));
    wait_for(&c, |e| matches!(e, Event::Progress(p) if p.acked > 5));
    let t = Instant::now();
    c.stop();
    events_during(&c, 100);
    c.stop();
    let (e, _) = wait_for(&c, |e| matches!(e, Event::Stopped { .. }));
    assert_eq!(e, Some(Event::Stopped { clean: false }));
    assert!(t.elapsed() < Duration::from_millis(1000));
}

#[test]
fn stopping_a_silent_card_does_not_wait_forever() {
    let (c, p) = session(panne_opts());
    p.muette.store(true, Ordering::Relaxed);
    let t = Instant::now();
    c.stop();
    let (e, _) = wait_for(&c, |e| matches!(e, Event::Stopped { .. }));
    assert_eq!(e, Some(Event::Stopped { clean: false }));
    assert!(t.elapsed() < Duration::from_millis(1500));
}

#[test]
fn disconnecting_stops_the_machine_first() {
    let (c, p) = session(panne_opts());
    p.ligne_ms.store(20, Ordering::Relaxed);
    c.send("M3S9000");
    c.run_program(pas(500));
    wait_for(&c, |e| matches!(e, Event::Progress(p) if p.acked > 5));
    c.disconnect();
    let recu = p.recu();
    assert_eq!(recu[recu.len() - 2..], ["!", "^X"], "{recu:?}");
    // au repos, on part sans rien envoyer
    let (c, p) = session(panne_opts());
    let avant = p.recu().len();
    c.disconnect();
    assert_eq!(p.recu().len(), avant);
}

#[test]
fn a_held_m0_leaves_the_machine_free_to_move() {
    let (c, p) = session(panne_opts());
    c.run_program(vec!["G0X5".into(), "M0".into(), "G0X9".into()]);
    let (e, _) = wait_for(&c, |e| matches!(e, Event::ProgramPaused { .. }));
    assert_eq!(e, Some(Event::ProgramPaused { n: 2 }));
    let s = wait_status(&c, |s| s.state == MachineState::Idle);
    assert_eq!(s.mpos.x, 5.0);
    c.jog(0.0, 0.0, 3.0, 500.0);
    wait_status(&c, |s| s.mpos.z == 3.0);
    assert!(!p.recu().contains(&"G0X9".to_owned()) && !p.recu().contains(&"M0".to_owned()));
    c.command(makercraft_ext_machine::Command::ResumeStream);
    assert!(wait_for(&c, |e| matches!(e, Event::ProgramFinished(_))).0.is_some());
    wait_status(&c, |s| s.mpos.x == 9.0);
}
