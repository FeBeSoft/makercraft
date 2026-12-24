//! Émulateur Grbl 1.1 en mémoire, pour tester sans machine.
//!
//! Inspiré de LaserGRBL 7.14.1 `GrblEmulator/Grblv11Emulator.cs` (réglages par défaut, `$I`,
//! `$C`, `$H`), avec en plus ce qui sert à tester un envoyeur :
//! - un **tampon de réception de 128 octets** comme une vraie carte : un envoyeur qui le dépasse
//!   est détecté (`overflow_count`) ;
//! - **une ligne exécutée par lecture** : les réponses arrivent avec du retard, le tampon se
//!   remplit vraiment pendant un envoi ;
//! - positions machine/travail (G90/G91, G92, G10 L20, `$J=`), pause `!`/`~`, reset Ctrl-X,
//!   alarme verrouillée jusqu'à `$X` ou `$H`, codes d'erreur réalistes ;
//! - des **pannes à la demande** ([`Pannes`]) : carte muette, « ok » perdus, redémarrage, ligne
//!   lente à exécuter, freinage qui dure ; et `Bf:` annoncé seulement si `$10` le demande.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use makercraft_geom::Vec3;

use super::{Transport, TransportError};
use crate::protocol::rt;

pub const WELCOME: &str = "Grbl 1.1h ['$' for help]";
const PLANNER_BLOCKS: usize = 15;

/// Table de l'émulateur, un peu penchée, pour essayer les palpages (coordonnées machine, mm).
fn table_z(x: f64, y: f64) -> f64 {
    -30.0 + 0.001 * x - 0.0005 * y
}

/// Cale de palpage posée sur la table : coins, dessus, et trou au milieu.
pub const BLOC: [[f64; 2]; 2] = [[40.0, 40.0], [90.0, 90.0]];
pub const BLOC_DESSUS: f64 = -20.0;
pub const TROU: ([f64; 2], f64) = ([65.0, 65.0], 10.0);

/// L'outil touche-t-il la table ou la cale ?
fn touche(p: Vec3) -> bool {
    let dans = |v: f64, i: usize| (BLOC[0][i]..=BLOC[1][i]).contains(&v);
    let (c, r) = TROU;
    p.z <= table_z(p.x, p.y) || (p.z <= BLOC_DESSUS && dans(p.x, 0) && dans(p.y, 1) && (p.x - c[0]).hypot(p.y - c[1]) >= r)
}

/// Pannes à provoquer pendant une session. Partagées : on les déclenche après avoir confié
/// l'émulateur à un contrôleur.
#[derive(Debug, Default)]
pub struct Pannes {
    /// La carte n'écoute plus et ne répond plus (câble débranché, carte figée).
    pub muette: AtomicBool,
    /// Nombre de « ok » à perdre en route : la ligne est exécutée, sa réponse n'arrive pas.
    pub ok_perdus: AtomicUsize,
    /// La carte redémarre d'elle-même (alimentation, parasite) à la prochaine lecture.
    pub redemarre: AtomicBool,
    /// Durée d'exécution d'une ligne, en millisecondes.
    pub ligne_ms: AtomicU64,
    /// Durée du freinage après `!` (`Hold:1`, puis `Hold:0`), en millisecondes.
    pub freinage_ms: AtomicU64,
    /// Octets temps réel et lignes reçus, dans l'ordre (`!`, `~`, `^X`, `G0X1`...), sans les `?`.
    pub recu: Mutex<Vec<String>>,
}

impl Pannes {
    fn noter(&self, quoi: &str) {
        if let Ok(mut r) = self.recu.lock() {
            r.push(quoi.to_owned());
        }
    }

    /// Copie de ce que la carte a reçu jusqu'ici.
    pub fn recu(&self) -> Vec<String> {
        self.recu.lock().map(|r| r.clone()).unwrap_or_default()
    }
}

pub struct GrblEmulator {
    open: bool,
    rx_size: usize,
    /// Octets reçus et pas encore exécutés (lignes complètes + ligne en cours).
    rx_used: usize,
    partial: Vec<u8>,
    queue: VecDeque<String>,
    out: VecDeque<String>,
    overflows: Arc<AtomicUsize>,
    pannes: Arc<Pannes>,
    /// Depuis quand la machine est en pause.
    hold: Option<Instant>,
    /// Fin de la ligne en cours d'exécution.
    occupee: Option<Instant>,
    check: bool,
    alarm: bool,
    absolute: bool,
    mpos: Vec3,
    wco: Vec3,
    feed: f64,
    /// `G20` : les longueurs et les avances reçues sont en pouces.
    pouces: bool,
    /// Vitesse demandée (S), et broche mise en marche (M3 / M4).
    spindle: f64,
    spindle_on: bool,
    ov: [u32; 3],
    settings: BTreeMap<u16, String>,
}

impl Default for GrblEmulator {
    fn default() -> Self {
        Self::new()
    }
}

impl GrblEmulator {
    pub fn new() -> Self {
        Self::with_rx_size(128)
    }

    pub fn with_rx_size(rx_size: usize) -> Self {
        // Réglages par défaut repris de l'émulateur LaserGRBL.
        let defaults: [(u16, &str); 34] = [
            (0, "10"),
            (1, "25"),
            (2, "0"),
            (3, "0"),
            (4, "0"),
            (5, "0"),
            (6, "0"),
            (10, "1"),
            (11, "0.010"),
            (12, "0.002"),
            (13, "0"),
            (20, "0"),
            (21, "0"),
            (22, "0"),
            (23, "0"),
            (24, "25.000"),
            (25, "500.000"),
            (26, "250"),
            (27, "1.000"),
            (30, "1000"),
            (31, "0"),
            (32, "1"),
            (100, "250.000"),
            (101, "250.000"),
            (102, "250.000"),
            (110, "500.000"),
            (111, "500.000"),
            (112, "500.000"),
            (120, "10.000"),
            (121, "10.000"),
            (122, "10.000"),
            (130, "200.000"),
            (131, "200.000"),
            (132, "200.000"),
        ];
        Self {
            open: true,
            rx_size,
            rx_used: 0,
            partial: Vec::new(),
            queue: VecDeque::new(),
            out: VecDeque::from([WELCOME.to_owned()]),
            overflows: Arc::new(AtomicUsize::new(0)),
            pannes: Arc::default(),
            hold: None,
            occupee: None,
            check: false,
            alarm: false,
            absolute: true,
            mpos: Vec3::ZERO,
            wco: Vec3::ZERO,
            feed: 0.0,
            pouces: false,
            spindle: 0.0,
            spindle_on: false,
            ov: [100, 100, 100],
            settings: defaults.iter().map(|(k, v)| (*k, (*v).to_owned())).collect(),
        }
    }

    /// Compteur de débordements du tampon de réception (partagé : lisible après avoir confié
    /// l'émulateur à un contrôleur).
    pub fn overflow_counter(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.overflows)
    }

    /// Pannes à déclencher en cours de session.
    pub fn pannes(&self) -> Arc<Pannes> {
        Arc::clone(&self.pannes)
    }

    /// Une ligne est-elle encore en train de s'exécuter ?
    fn en_route(&self) -> bool {
        self.occupee.is_some_and(|t| Instant::now() < t)
    }

    /// Démarre en alarme, comme une carte avec prise d'origine obligatoire.
    pub fn start_in_alarm(mut self) -> Self {
        self.alarm = true;
        self.out.push_back("[MSG:'$H'|'$X' to unlock]".to_owned());
        self
    }

    fn state(&self) -> &'static str {
        if self.alarm {
            "Alarm"
        } else if self.check {
            "Check"
        } else if let Some(t) = self.hold {
            if t.elapsed() < Duration::from_millis(self.pannes.freinage_ms.load(Ordering::Relaxed)) { "Hold:1" } else { "Hold:0" }
        } else if self.queue.is_empty() && !self.en_route() {
            "Idle"
        } else {
            "Run"
        }
    }

    fn status(&self) -> String {
        let m = self.mpos;
        let w = self.wco;
        // $10 : le bit 1 ajoute la place libre dans les tampons ; il vaut 1 par défaut, donc sans
        let bf = if self.settings.get(&10).and_then(|v| v.parse::<u8>().ok()).is_some_and(|v| v & 2 != 0) {
            format!("|Bf:{},{}", PLANNER_BLOCKS.saturating_sub(self.queue.len()), self.rx_size.saturating_sub(self.rx_used))
        } else {
            String::new()
        };
        format!(
            "<{}|MPos:{:.3},{:.3},{:.3}{bf}|FS:{},{}{}|Ov:{},{},{}|WCO:{:.3},{:.3},{:.3}>",
            self.state(),
            m.x,
            m.y,
            m.z,
            self.feed,
            if self.spindle_on { self.spindle } else { 0.0 },
            if touche(m) { "|Pn:P" } else { "" },
            self.ov[0],
            self.ov[1],
            self.ov[2],
            w.x,
            w.y,
            w.z
        )
    }

    fn reset(&mut self) {
        // reset en plein mouvement : moteurs coupés net, la carte ne sait plus où elle est
        let en_mouvement = matches!(self.state(), "Run" | "Hold:1");
        self.occupee = None;
        self.queue.clear();
        self.partial.clear();
        self.rx_used = 0;
        self.hold = None;
        self.spindle_on = false;
        self.check = false;
        self.absolute = true;
        self.ov = [100, 100, 100];
        self.out.clear();
        if en_mouvement {
            self.alarm = true;
            self.out.push_back("ALARM:3".to_owned());
        }
        self.out.push_back(WELCOME.to_owned());
        if self.alarm {
            self.out.push_back("[MSG:'$H'|'$X' to unlock]".to_owned());
        }
    }

    fn realtime(&mut self, b: u8) {
        match b {
            rt::STATUS => {
                let s = self.status();
                self.out.push_back(s);
                return;
            }
            rt::FEED_HOLD => {
                self.pannes.noter("!");
                self.hold.get_or_insert_with(Instant::now);
            }
            rt::CYCLE_START => {
                self.pannes.noter("~");
                self.hold = None;
            }
            rt::SOFT_RESET => {
                self.pannes.noter("^X");
                self.reset();
            }
            _ => {}
        }
        let ov = &mut self.ov;
        match b {
            rt::FEED_OV_RESET => ov[0] = 100,
            rt::FEED_OV_PLUS_10 => ov[0] = (ov[0] + 10).min(200),
            rt::FEED_OV_MINUS_10 => ov[0] = ov[0].saturating_sub(10).max(10),
            rt::FEED_OV_PLUS_1 => ov[0] = (ov[0] + 1).min(200),
            rt::FEED_OV_MINUS_1 => ov[0] = ov[0].saturating_sub(1).max(10),
            rt::RAPID_OV_100 => ov[1] = 100,
            rt::RAPID_OV_50 => ov[1] = 50,
            rt::RAPID_OV_25 => ov[1] = 25,
            rt::SPINDLE_OV_RESET => ov[2] = 100,
            rt::SPINDLE_OV_PLUS_10 => ov[2] = (ov[2] + 10).min(200),
            rt::SPINDLE_OV_MINUS_10 => ov[2] = ov[2].saturating_sub(10).max(10),
            rt::SPINDLE_OV_PLUS_1 => ov[2] = (ov[2] + 1).min(200),
            rt::SPINDLE_OV_MINUS_1 => ov[2] = ov[2].saturating_sub(1).max(10),
            _ => {}
        }
    }

    /// Exécute une ligne et renvoie ses réponses (la dernière est `ok` ou `error:N`).
    fn execute(&mut self, line: &str) -> Vec<String> {
        let up = line.trim().to_ascii_uppercase();
        let mut out = Vec::new();
        let result: Result<(), u16> = match up.as_str() {
            "" => Ok(()),
            "$$" => {
                out.extend(self.settings.iter().map(|(k, v)| format!("${k}={v}")));
                Ok(())
            }
            "$I" => {
                out.push("[VER:1.1h.20190825:MakerCraft]".to_owned());
                out.push(format!("[OPT:V,{PLANNER_BLOCKS},{}]", self.rx_size));
                Ok(())
            }
            "$G" => {
                out.push(format!("[GC:G0 G54 G17 {} {} G94 M5 M9 T0 F{} S{}]", if self.pouces { "G20" } else { "G21" }, if self.absolute { "G90" } else { "G91" }, self.feed, self.spindle));
                Ok(())
            }
            "$#" => {
                out.push(format!("[G54:{:.3},{:.3},{:.3}]", self.wco.x, self.wco.y, self.wco.z));
                Ok(())
            }
            "$H" => {
                self.mpos = Vec3::ZERO;
                self.alarm = false;
                Ok(())
            }
            "$X" => {
                self.alarm = false;
                out.push("[MSG:Caution: Unlocked]".to_owned());
                Ok(())
            }
            "$C" => {
                self.check = !self.check;
                out.push(if self.check { "[MSG:Enabled]" } else { "[MSG:Disabled]" }.to_owned());
                Ok(())
            }
            _ if up.starts_with("$J=") => {
                if self.alarm {
                    Err(9)
                } else {
                    self.jog(&up[3..])
                }
            }
            _ if up.starts_with('$') => self.set_setting(&up[1..]),
            _ if self.alarm => Err(9),
            _ => match self.gcode(&up) {
                Ok(retour) => {
                    out.extend(retour);
                    Ok(())
                }
                Err(e) => Err(e),
            },
        };
        out.push(match result {
            Ok(()) => "ok".to_owned(),
            Err(code) => format!("error:{code}"),
        });
        out
    }

    fn set_setting(&mut self, s: &str) -> Result<(), u16> {
        let (k, v) = s.split_once('=').ok_or(3u16)?;
        let k: u16 = k.parse().map_err(|_| 3u16)?;
        v.parse::<f64>().map_err(|_| 2u16)?;
        let slot = self.settings.get_mut(&k).ok_or(3u16)?;
        *slot = v.to_owned();
        Ok(())
    }

    fn jog(&mut self, words: &str) -> Result<(), u16> {
        let words = parse_words(words)?;
        if !words.iter().any(|(l, _)| *l == 'F') {
            return Err(22);
        }
        let mut absolute = self.absolute;
        let mut machine = false;
        let words = en_mm(words, &mut self.pouces.clone());
        for (l, v) in &words {
            match (l, code10(*v)) {
                ('G', 900) => absolute = true,
                ('G', 910) => absolute = false,
                ('G', 530) => machine = true,
                ('G', 200 | 210) | ('X' | 'Y' | 'Z' | 'F', _) => {}
                _ => return Err(20),
            }
        }
        self.move_to(&words, absolute, machine);
        Ok(())
    }

    /// Renvoie les lignes à écrire avant le `ok` (contact et alarme d'un palpage).
    fn gcode(&mut self, line: &str) -> Result<Vec<String>, u16> {
        let words = en_mm(parse_words(line)?, &mut self.pouces);
        let palpe = words.iter().find_map(|(l, v)| (*l == 'G' && (382..=383).contains(&code10(*v))).then_some(code10(*v) == 382));
        let direct = words.contains(&('G', 10.0)) && words.contains(&('L', 2.0));
        let (mut set_offset, mut machine, mut absolute) = (false, false, self.absolute);
        let (mut spindle, mut pause) = (self.spindle_on, false);
        for (l, v) in &words {
            match (*l, code10(*v)) {
                ('G', 0 | 10 | 20 | 30 | 40 | 170 | 180 | 190 | 200 | 210 | 400 | 490 | 382 | 383 | 610 | 640 | 800 | 930 | 940 | 540..=590) => {}
                ('G', 900) => absolute = true,
                ('G', 910) => absolute = false,
                ('G', 920 | 100) => set_offset = true,
                ('G', 530) => machine = true,
                ('G', _) => return Err(20),
                ('M', 30 | 40) => spindle = true,
                ('M', 20 | 50 | 300) => spindle = false,
                // pause programmée : la suite attend la reprise (~), comme sur la carte
                ('M', 0) => pause = true,
                ('M', 10 | 70 | 80 | 90) => {}
                ('M', _) => return Err(20),
                ('F', _) => self.feed = *v,
                ('S', _) => self.spindle = *v,
                ('X' | 'Y' | 'Z' | 'I' | 'J' | 'K' | 'R' | 'P' | 'L' | 'N' | 'T', _) => {}
                _ => return Err(20),
            }
        }
        self.absolute = absolute;
        if self.check {
            return Ok(Vec::new());
        }
        self.spindle_on = spindle;
        if pause {
            self.hold.get_or_insert_with(Instant::now);
        }
        if let Some(alarme) = palpe {
            return Ok(self.palper(&words, absolute, alarme));
        }
        if direct {
            // G10 L2 : zéro pièce donné en coordonnées machine
            for (l, v) in &words {
                match l {
                    'X' => self.wco.x = *v,
                    'Y' => self.wco.y = *v,
                    'Z' => self.wco.z = *v,
                    _ => {}
                }
            }
        } else if set_offset {
            // G92 / G10 L20 : la position actuelle prend les coordonnées de travail données.
            for (l, v) in &words {
                match l {
                    'X' => self.wco.x = self.mpos.x - v,
                    'Y' => self.wco.y = self.mpos.y - v,
                    'Z' => self.wco.z = self.mpos.z - v,
                    _ => {}
                }
            }
        } else {
            self.move_to(&words, absolute, machine);
        }
        Ok(Vec::new())
    }

    /// `G38.2` / `G38.3` : avance jusqu'au contact. Comme sur la carte, alarme 4 si la sonde touche
    /// déjà, alarme 5 (`G38.2`) si elle n'a rien touché.
    fn palper(&mut self, words: &[(char, f64)], absolute: bool, alarme: bool) -> Vec<String> {
        const PAS: f64 = 0.005;
        let de = self.mpos;
        if touche(de) {
            self.alarm = true;
            return vec!["ALARM:4".to_owned()];
        }
        self.move_to(words, absolute, false);
        let d = self.mpos - de;
        let n = ((d.x * d.x + d.y * d.y + d.z * d.z).sqrt() / PAS).ceil().clamp(1.0, 200_000.0) as u32;
        let contact = (1..=n).map(|i| de + d * (f64::from(i) / f64::from(n))).find(|p| touche(*p));
        let ici = contact.unwrap_or(self.mpos);
        self.mpos = ici;
        let mut out = vec![format!("[PRB:{:.3},{:.3},{:.3}:{}]", ici.x, ici.y, ici.z, u8::from(contact.is_some()))];
        if contact.is_none() && alarme {
            self.alarm = true;
            out.insert(0, "ALARM:5".to_owned());
        }
        out
    }

    fn move_to(&mut self, words: &[(char, f64)], absolute: bool, machine: bool) {
        let origin = if machine { Vec3::ZERO } else { self.wco };
        for (l, v) in words {
            let (pos, off) = match l {
                'X' => (&mut self.mpos.x, origin.x),
                'Y' => (&mut self.mpos.y, origin.y),
                'Z' => (&mut self.mpos.z, origin.z),
                _ => continue,
            };
            *pos = if absolute { v + off } else { *pos + v };
        }
    }
}

/// Longueurs et avances ramenées en mm. `G20` et `G21` valent pour toute la ligne ; `pouces` garde
/// le mode pour les suivantes.
fn en_mm(mut words: Vec<(char, f64)>, pouces: &mut bool) -> Vec<(char, f64)> {
    for (l, v) in &words {
        match (l, code10(*v)) {
            ('G', 200) => *pouces = true,
            ('G', 210) => *pouces = false,
            _ => {}
        }
    }
    if *pouces {
        for (_, v) in words.iter_mut().filter(|(l, _)| matches!(l, 'X' | 'Y' | 'Z' | 'I' | 'J' | 'K' | 'R' | 'F')) {
            *v *= 25.4;
        }
    }
    words
}

/// G-code × 10 arrondi : G38.2 → 382, G90 → 900 (les sous-codes restent distincts).
fn code10(v: f64) -> i64 {
    (v * 10.0).round() as i64
}

/// `G1X10.5Y-3F1000` → [('G',1), ('X',10.5), …] ; error:1 sans lettre, error:2 nombre invalide.
fn parse_words(s: &str) -> Result<Vec<(char, f64)>, u16> {
    let mut words = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_alphabetic() {
            return Err(1);
        }
        let mut num = String::new();
        while let Some(&d) = chars.peek() {
            if d.is_ascii_digit() || d == '.' || d == '-' || d == '+' {
                num.push(d);
                chars.next();
            } else {
                break;
            }
        }
        let v: f64 = num.parse().map_err(|_| 2u16)?;
        if !v.is_finite() {
            return Err(2);
        }
        words.push((c, v));
    }
    Ok(words)
}

impl Transport for GrblEmulator {
    fn name(&self) -> String {
        "émulateur Grbl 1.1".to_owned()
    }

    fn write(&mut self, data: &[u8]) -> Result<(), TransportError> {
        if !self.open {
            return Err(TransportError::Closed);
        }
        if self.pannes.muette.load(Ordering::Relaxed) {
            return Ok(());
        }
        for &b in data {
            if rt::is_realtime(b) {
                self.realtime(b);
                continue;
            }
            self.rx_used += 1;
            if self.rx_used > self.rx_size {
                self.overflows.fetch_add(1, Ordering::Relaxed);
            }
            if b == b'\n' {
                let line = String::from_utf8_lossy(&self.partial).trim_end_matches('\r').to_owned();
                self.partial.clear();
                self.pannes.noter(&line);
                self.queue.push_back(line);
            } else {
                self.partial.push(b);
            }
        }
        Ok(())
    }

    fn read_line(&mut self, timeout: Duration) -> Result<Option<String>, TransportError> {
        if !self.open {
            return Err(TransportError::Closed);
        }
        if self.pannes.muette.load(Ordering::Relaxed) {
            self.out.clear();
            std::thread::sleep(timeout.min(Duration::from_millis(1)));
            return Ok(None);
        }
        if self.pannes.redemarre.swap(false, Ordering::Relaxed) {
            self.hold = Some(Instant::now());
            self.reset();
            self.mpos = Vec3::ZERO;
        }
        if self.out.is_empty()
            && self.hold.is_none()
            && !self.en_route()
            && let Some(line) = self.queue.pop_front()
        {
            self.rx_used = self.rx_used.saturating_sub(line.len() + 1);
            let mut responses = self.execute(&line);
            let ms = self.pannes.ligne_ms.load(Ordering::Relaxed);
            if ms > 0 {
                self.occupee = Some(Instant::now() + Duration::from_millis(ms));
            }
            let perdus = &self.pannes.ok_perdus;
            if responses.last().is_some_and(|r| r == "ok") && perdus.load(Ordering::Relaxed) > 0 {
                perdus.fetch_sub(1, Ordering::Relaxed);
                responses.pop();
            }
            self.out.extend(responses);
        }
        match self.out.pop_front() {
            Some(l) => Ok(Some(l)),
            None => {
                std::thread::sleep(timeout.min(Duration::from_millis(1)));
                Ok(None)
            }
        }
    }

    fn close(&mut self) {
        self.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(e: &mut GrblEmulator) -> Vec<String> {
        let mut v = Vec::new();
        while let Ok(Some(l)) = e.read_line(Duration::ZERO) {
            v.push(l);
        }
        v
    }

    fn send(e: &mut GrblEmulator, line: &str) -> Vec<String> {
        let _ = e.write(format!("{line}\n").as_bytes());
        drain(e)
    }

    #[test]
    fn welcome_moves_and_offsets() {
        let mut e = GrblEmulator::new();
        assert_eq!(drain(&mut e), [WELCOME]);
        assert_eq!(send(&mut e, "G0X10Y5"), ["ok"]);
        assert_eq!(send(&mut e, "G91G1X1F100"), ["ok"]);
        assert_eq!(e.mpos, Vec3::new(11.0, 5.0, 0.0));
        assert_eq!(send(&mut e, "G10L20P0X0Y0"), ["ok"]);
        assert_eq!(send(&mut e, "G90G0X2"), ["ok"]);
        assert_eq!(e.mpos.x, 13.0);
        assert_eq!(send(&mut e, "$J=G91X-3F500"), ["ok"]);
        assert_eq!(e.mpos.x, 10.0);
        let _ = e.write(b"?");
        let status = drain(&mut e);
        assert!(status[0].starts_with("<Idle|MPos:10.000,5.000,0.000|FS:"), "{status:?}");
        // $10=3 : la carte ajoute la place libre dans ses tampons
        assert_eq!(send(&mut e, "$10=3"), ["ok"]);
        assert!(e.status().contains("|Bf:15,128|"), "{}", e.status());
    }

    #[test]
    fn probing_stops_at_the_table_or_raises_an_alarm() {
        let mut e = GrblEmulator::new();
        drain(&mut e);
        assert_eq!(send(&mut e, "G91G21G38.2Z-40F60"), ["[PRB:0.000,0.000,-30.000:1]", "ok"]);
        assert!(e.status().contains("|Pn:P|"), "{}", e.status());
        assert_eq!(send(&mut e, "G91G1Z5F300"), ["ok"]);
        assert_eq!(send(&mut e, "G38.2Z-2F60"), ["ALARM:5", "[PRB:0.000,0.000,-27.000:0]", "ok"]);
        assert_eq!(send(&mut e, "G1Z1F60"), ["error:9"]);
        send(&mut e, "$X");
        assert_eq!(send(&mut e, "G10L2P1Z-30"), ["ok"]);
        assert_eq!(e.wco.z, -30.0);
        // la cale : bord gauche à X 40
        send(&mut e, "G90G53G1X30Y65Z-25F600");
        assert_eq!(send(&mut e, "G91G38.2X20F60"), ["[PRB:40.000,65.000,-25.000:1]", "ok"]);
    }

    #[test]
    fn realistic_errors_and_alarm() {
        let mut e = GrblEmulator::new().start_in_alarm();
        drain(&mut e);
        assert_eq!(send(&mut e, "G0X1"), ["error:9"]);
        assert_eq!(send(&mut e, "$X"), ["[MSG:Caution: Unlocked]", "ok"]);
        assert_eq!(send(&mut e, "G1X1Q2"), ["error:20"]);
        assert_eq!(send(&mut e, "G1XA"), ["error:2"]);
        assert_eq!(send(&mut e, "$J=G91X1"), ["error:22"]);
        assert_eq!(send(&mut e, "$999=1"), ["error:3"]);
        assert_eq!(send(&mut e, "$110=800"), ["ok"]);
        assert!(send(&mut e, "$$").contains(&"$110=800".to_owned()));
    }

    #[test]
    fn detects_rx_overflow_and_reset_clears() {
        let mut e = GrblEmulator::new();
        drain(&mut e);
        let _ = e.write(&[b'G'; 200]);
        assert!(e.overflow_counter().load(Ordering::Relaxed) > 0);
        let _ = e.write(&[rt::SOFT_RESET]);
        assert_eq!(drain(&mut e), [WELCOME]);
        assert_eq!(e.rx_used, 0);
    }

    #[test]
    fn hold_stops_execution() {
        let mut e = GrblEmulator::new();
        drain(&mut e);
        let _ = e.write(b"!G0X5\n");
        assert_eq!(drain(&mut e), Vec::<String>::new());
        let _ = e.write(b"~");
        assert_eq!(drain(&mut e), ["ok"]);
    }

    #[test]
    fn a_reset_while_moving_loses_the_position() {
        let mut e = GrblEmulator::new();
        drain(&mut e);
        let p = e.pannes();
        p.ligne_ms.store(10_000, Ordering::Relaxed);
        p.freinage_ms.store(10_000, Ordering::Relaxed);
        assert_eq!(send(&mut e, "G0X5"), ["ok"]);
        assert_eq!(e.state(), "Run");
        let _ = e.write(b"!");
        assert_eq!(e.state(), "Hold:1");
        p.freinage_ms.store(0, Ordering::Relaxed);
        assert_eq!(e.state(), "Hold:0");
        let _ = e.write(&[rt::SOFT_RESET]);
        assert_eq!(drain(&mut e), [WELCOME]);
        send(&mut e, "G0X6");
        let _ = e.write(&[rt::SOFT_RESET]);
        assert_eq!(drain(&mut e)[0], "ALARM:3");
        assert_eq!(e.state(), "Alarm");
        assert_eq!(p.recu(), ["G0X5", "!", "^X", "G0X6", "^X"]);
    }

    #[test]
    fn spindle_and_programmed_pause_follow_the_program() {
        let mut e = GrblEmulator::new();
        drain(&mut e);
        let _ = e.write(b"M3S9000\n");
        drain(&mut e);
        assert!(e.status().contains("|FS:0,9000|"), "{}", e.status());
        let _ = e.write(b"M5\nM0\nG0X5\n");
        assert_eq!(drain(&mut e), ["ok", "ok"]);
        assert!(e.status().starts_with("<Hold:0|") && e.status().contains("|FS:0,0|"), "{}", e.status());
        let _ = e.write(b"~");
        assert_eq!(drain(&mut e), ["ok"]);
        assert_eq!(e.mpos.x, 5.0);
    }
}
