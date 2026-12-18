//! `makercraft-send isel` : envoi d'un fichier .nc de MakerCraft à une fraiseuse Isel (IMC4),
//! sans Grbl. Le G-code est traduit en trames `@0A` / `@0B`, chaque trame est journalisée.
//!
//! Avant : dans Isel Jog, « Initialiser », « Zéro machine », amener l'outil sur l'origine pièce
//! et cliquer « XYZ 0 » (le compteur de la carte repart de zéro sur l'origine pièce), puis
//! déconnecter Isel Jog pour libérer le port.

use std::fs::File;
use std::io::{BufRead, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use makercraft_ext_machine::isel::protocol::{Axis, Command, Reply, printable};
use makercraft_ext_machine::isel::{IselMachine, IselPort, IselRun, IselSession, LogLine, Placement, RunEvent, RunOptions, RunRequest, Step, emulator::Emulator, translate};
use makercraft_ext_machine::transport::list_ports;

pub const HELP: &str = "\
makercraft-send isel : fichier .nc vers une fraiseuse Isel (IMC4), sans Grbl

  makercraft-send isel --port COM7 [--baud 19200] fichier.nc
  makercraft-send isel --emulator fichier.nc
  makercraft-send isel --essai fichier.nc        trames affichées, rien n'est envoyé

options : --origine X,Y,Z   origine pièce en mm machine (ligne MACHINE d'Isel Jog) :
                            courses vérifiées et G53 permis
          --ppm X,Y,Z       impulsions par mm (décimales permises, 99,5 ou 99.5)
          --rapide V        vitesse des G0 en mm/s (15 par défaut)
          --avance-max V    avance maxi en mm/s (20 par défaut)

Avant : Isel Jog, Initialiser, Zéro machine, outil sur l'origine pièce, « XYZ 0 »,
puis Déconnecter. Pendant l'envoi : « p » + Entrée = pause en fin de pas,
Entrée = reprise, « stop » + Entrée ou Ctrl-C = arrêt (253 puis 255, broche coupée).";

struct Args {
    port: Option<String>,
    baud: u32,
    emulator: bool,
    dry: bool,
    file: Option<String>,
    origin_mm: Option<[f64; 3]>,
    machine: IselMachine,
}

fn triple(s: Option<&String>, what: &str) -> Result<[f64; 3], String> {
    let s = s.ok_or(format!("{what} attend trois valeurs X,Y,Z"))?;
    // « 99,5;100;100 » ou « 99.5,100,100 »
    let parts: Vec<f64> = if s.contains(';') {
        s.split(';').map(|p| p.trim().replace(',', ".").parse::<f64>()).collect::<Result<_, _>>()
    } else {
        s.split(',').map(|p| p.trim().parse::<f64>()).collect::<Result<_, _>>()
    }
    .map_err(|_| format!("{what} : « {s} » illisible"))?;
    match parts.as_slice() {
        [x, y, z] if parts.iter().all(|v| v.is_finite()) => Ok([*x, *y, *z]),
        _ => Err(format!("{what} attend trois valeurs X,Y,Z (ou X;Y;Z avec virgules décimales)")),
    }
}

fn number(s: Option<&String>, what: &str) -> Result<f64, String> {
    s.and_then(|v| v.replace(',', ".").parse::<f64>().ok()).filter(|v| *v > 0.0 && v.is_finite()).ok_or(format!("{what} attend un nombre positif"))
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args { port: None, baud: 19_200, emulator: false, dry: false, file: None, origin_mm: None, machine: IselMachine::cpm_2018() };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--port" => a.port = Some(it.next().ok_or("--port attend un nom de port (COM7)")?.clone()),
            "--baud" => a.baud = it.next().and_then(|b| b.parse().ok()).ok_or("--baud attend un nombre (19200)")?,
            "--emulator" => a.emulator = true,
            "--essai" => a.dry = true,
            "--origine" => a.origin_mm = Some(triple(it.next(), "--origine")?),
            "--ppm" => {
                let v = triple(it.next(), "--ppm")?;
                for (ax, p) in a.machine.axes.iter_mut().zip(v) {
                    ax.pulses_per_mm = p;
                }
            }
            "--rapide" => a.machine.rapid_mm_s = number(it.next(), "--rapide")?,
            "--avance-max" => a.machine.max_feed_mm_s = number(it.next(), "--avance-max")?,
            s if s.starts_with("--") => return Err(format!("option inconnue : {s}")),
            s => a.file = Some(s.to_owned()),
        }
    }
    let problems = a.machine.problems();
    if !problems.is_empty() {
        return Err(problems.join(" ; "));
    }
    Ok(a)
}

/// Date et heure UTC (sans dépendance de fuseau) : `AAAA-MM-JJ HH:MM:SS`.
fn utc_now() -> (String, String) {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // jours depuis 1970 vers date civile (algorithme de H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (h, mi, s) = (rem / 3600, rem / 60 % 60, rem % 60);
    (format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC"), format!("{y:04}-{m:02}-{d:02}_{h:02}h{mi:02}m{s:02}"))
}

struct Journal {
    path: PathBuf,
    w: Option<BufWriter<File>>,
}

impl Journal {
    fn create(nc: &Path, header: &[String]) -> Self {
        let (_, stamp) = utc_now();
        let stem = nc.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "programme".to_owned());
        let path = nc.with_file_name(format!("{stem}.trames-{stamp}.txt"));
        let w = File::create(&path).ok().map(BufWriter::new);
        let mut j = Self { path, w };
        for h in header {
            j.raw(&format!("# {h}"));
        }
        j.raw("# S> émis vers la machine, R< reçu, -- message, !! avertissement ; temps depuis l'ouverture du port");
        j
    }

    fn raw(&mut self, line: &str) {
        if let Some(w) = &mut self.w
            && writeln!(w, "{line}").is_err()
        {
            self.w = None;
        }
    }

    fn push(&mut self, l: &LogLine) {
        self.raw(&l.file_line());
    }

    fn flush(&mut self) {
        if let Some(w) = &mut self.w {
            let _ = w.flush();
        }
    }
}

fn adapter_of(port: &str) -> String {
    list_ports().ok().and_then(|ps| ps.into_iter().find(|p| p.name == port)).map(|p| p.description).unwrap_or_default()
}

fn open_port(a: &Args) -> Result<(Box<dyn IselPort>, String), String> {
    if a.emulator {
        let mut e = Emulator::new();
        // machine au milieu de la table, outil 30 mm sous le haut de sa course
        e.place([8000, 8000, -3000]);
        e.set_counter([0; 3]);
        return Ok((Box::new(e), "émulateur IMC4 (aucune machine)".to_owned()));
    }
    let Some(name) = &a.port else { return Err("indiquer --port COMx, --emulator ou --essai".to_owned()) };
    let adapter = adapter_of(name);
    let p = makercraft_ext_machine::isel::port::SerialIsel::open(name, a.baud, &adapter)?;
    let desc = format!("{name} - {}", if adapter.is_empty() { "description inconnue" } else { &adapter });
    Ok((Box::new(p), desc))
}

fn fmt_d(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn main(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") || args.is_empty() {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{HELP}");
            return ExitCode::FAILURE;
        }
    };
    let Some(file) = a.file.clone() else {
        eprintln!("Indiquer le fichier .nc.\n\n{HELP}");
        return ExitCode::FAILURE;
    };
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{file} : {e}");
            return ExitCode::FAILURE;
        }
    };
    let m = a.machine.clone();
    // zéro machine dans le compteur remis à zéro sur l'origine pièce
    let machine_zero = a.origin_mm.map(|o| Axis::ALL.map(|ax| -m.to_pulses(ax, o[ax.index()])));

    if a.dry {
        return dry_run(&text, &m, machine_zero);
    }

    let (port, adapter) = match open_port(&a) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Ouverture impossible : {e}");
            return ExitCode::FAILURE;
        }
    };
    let (when, _) = utc_now();
    let ppm = m.axes.map(|x| x.pulses_per_mm);
    let mut journal = Journal::create(
        Path::new(&file),
        &[
            format!("MakerCraft {} - envoi Isel IMC4 (makercraft-send isel), {when}", env!("CARGO_PKG_VERSION")),
            format!("Fichier : {file}"),
            format!("Adaptateur : {adapter}"),
            format!("Machine : {}, {} imp/mm en X, Y, Z ; rapides {} mm/s, avance maxi {} mm/s", m.name, ppm.map(|v| v.to_string()).join(" / "), m.rapid_mm_s, m.max_feed_mm_s),
        ],
    );
    println!("● port : {adapter}");
    println!("● trames enregistrées dans {}", journal.path.display());

    // position de départ : compteur @0P (remis à zéro sur l'origine pièce par « XYZ 0 »)
    let mut session = IselSession::open(port);
    let start = session.exchange(&Command::ReadPosition, Duration::from_secs(3));
    for l in session.take_log() {
        journal.push(&l);
    }
    let start = match start {
        Ok(Reply::Position(p)) => p,
        Ok(other) => {
            eprintln!("Réponse inattendue à @0P : {other:?}");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("Lecture de la position impossible : {e}\nLa machine est-elle sous tension, initialisée (Isel Jog), Isel Jog déconnecté ?");
            journal.flush();
            return ExitCode::FAILURE;
        }
    };
    let place = Placement { start, origin: [0; 3], machine_zero };
    let program = match translate(&text, &m, place) {
        Ok(p) => p,
        Err(errors) => {
            eprintln!("Programme refusé, rien n'est envoyé :");
            for e in errors {
                eprintln!("  {e}");
            }
            return ExitCode::FAILURE;
        }
    };
    // + 0.0 : pas de « -0.000 » affiché
    let here = Axis::ALL.map(|ax| m.to_mm(ax, start[ax.index()]) + 0.0);
    println!("● outil à X{:.3} Y{:.3} Z{:.3} du zéro pièce", here[0], here[1], here[2]);
    summary(&program);
    if machine_zero.is_none() {
        println!("⚠ courses non vérifiées : donner --origine X,Y,Z (mm machine de l'origine pièce, lus dans Isel Jog)");
    }

    // lancement confirmé à la main (sauf émulateur)
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    if !a.emulator {
        println!("Capot fermé, outil serré, main sur l'arrêt d'urgence. Taper « go » puis Entrée pour lancer :");
        match rx.recv() {
            Ok(s) if s.trim().eq_ignore_ascii_case("go") => {}
            _ => {
                println!("Annulé, rien n'est envoyé.");
                return ExitCode::SUCCESS;
            }
        }
    }

    let interrupted = Arc::new(AtomicBool::new(false));
    {
        let flag = Arc::clone(&interrupted);
        if let Err(e) = ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst)) {
            eprintln!("(Ctrl-C non intercepté : {e} ; taper « stop » puis Entrée pour arrêter)");
        }
    }
    let run = IselRun::start(session.into_port(), program.steps, RunOptions::new(m));
    let ok = follow(&run, &rx, &interrupted, &mut journal);
    journal.flush();
    run.join();
    println!("● trames : {}", journal.path.display());
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn summary(p: &makercraft_ext_machine::isel::IselProgram) {
    println!("● {} trames de déplacement, durée estimée {} (sans les pauses)", p.moves(), fmt_d(p.duration()));
    if let Some((lo, hi)) = p.bounds {
        println!("● encombrement (mm pièce) : X {:.2} à {:.2}, Y {:.2} à {:.2}, Z {:.2} à {:.2}", lo[0], hi[0], lo[1], hi[1], lo[2], hi[2]);
    }
    if p.split_moves > 0 {
        println!("● {} mouvements XY+Z coupés en deux (descente : XY puis Z ; montée : Z puis XY)", p.split_moves);
    }
    for n in &p.notes {
        println!("⚠ {n}");
    }
}

fn dry_run(text: &str, m: &IselMachine, machine_zero: Option<[i32; 3]>) -> ExitCode {
    let place = Placement { start: [0; 3], origin: [0; 3], machine_zero };
    match translate(text, m, place) {
        Ok(p) => {
            println!("(essai : départ supposé sur l'origine pièce, rien n'est envoyé)");
            for s in &p.steps {
                match (s, s.command(m)) {
                    (_, Some(c)) => println!("{:>6}  {}", s.line(), c.encode().map(|f| printable(&f)).unwrap_or_else(|e| e.to_string())),
                    (Step::Pause { message, .. }, None) => println!("{:>6}  pause (M0) {message}", s.line()),
                    (Step::Dwell { duration, .. }, None) => println!("{:>6}  attente {:.1} s", s.line(), duration.as_secs_f64()),
                    _ => {}
                }
            }
            summary(&p);
            ExitCode::SUCCESS
        }
        Err(errors) => {
            eprintln!("Programme refusé :");
            for e in errors {
                eprintln!("  {e}");
            }
            ExitCode::FAILURE
        }
    }
}

fn follow(run: &IselRun, input: &mpsc::Receiver<String>, interrupted: &AtomicBool, journal: &mut Journal) -> bool {
    let mut paused = false;
    loop {
        if interrupted.swap(false, Ordering::SeqCst) {
            println!("\n■ ARRÊT demandé (Ctrl-C) : 253 puis 255, broche coupée");
            run.stop();
        }
        while let Ok(line) = input.try_recv() {
            match line.trim().to_lowercase().as_str() {
                "stop" | "s" => {
                    println!("\n■ ARRÊT demandé : 253 puis 255, broche coupée");
                    run.stop();
                }
                "p" | "pause" if !paused => {
                    println!("\n‖ pause à la fin du pas en cours");
                    run.request(RunRequest::Pause);
                }
                _ if paused => run.request(RunRequest::Resume),
                _ => {}
            }
        }
        let Ok(e) = run.events().recv_timeout(Duration::from_millis(50)) else { continue };
        match e {
            RunEvent::Log(l) => journal.push(&l),
            RunEvent::Step { index, total, line } => {
                print!("\r  pas {}/{}  ligne {line}      ", index + 1, total);
                let _ = std::io::stdout().flush();
            }
            RunEvent::Paused { line, message } => {
                paused = true;
                journal.flush();
                let what = if message.is_empty() { String::new() } else { format!(" : {message}") };
                println!("\n‖ pause ligne {line}{what}. Entrée pour reprendre, « stop » + Entrée pour arrêter.");
            }
            RunEvent::Resumed => {
                paused = false;
                println!("▶ reprise");
            }
            RunEvent::Position(p) => println!("\n● position (compteur) : {p:?} impulsions"),
            RunEvent::Finished { elapsed } => {
                println!("✔ terminé en {}", fmt_d(elapsed));
                return true;
            }
            RunEvent::Aborted { reason } => {
                println!("■ envoi interrompu : {reason}");
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options() {
        let args: Vec<String> = ["--emulator", "--ppm", "99,5;100;100", "--origine", "20,-30,-40", "a.nc"].iter().map(|s| (*s).to_owned()).collect();
        let a = match parse(&args) {
            Ok(a) => a,
            Err(e) => panic!("{e}"),
        };
        assert_eq!(a.machine.axes[0].pulses_per_mm, 99.5);
        assert_eq!(a.origin_mm, Some([20.0, -30.0, -40.0]));
        assert_eq!(a.file.as_deref(), Some("a.nc"));
        assert!(parse(&["--ppm".to_owned(), "0,100,100".to_owned()]).is_err());
    }

    #[test]
    fn date_utc() {
        let (long, short) = utc_now();
        assert!(long.ends_with(" UTC") && long.len() == 23, "{long}");
        assert_eq!(short.len(), 19, "{short}");
    }
}
