//! Fraiseuse Isel à carte IMC4 (t089), dans sa propre fenêtre : la carte ne lit pas de G-code, et
//! n'a ni file d'attente ni état en continu comme Grbl. Programme traduit en trames par
//! `makercraft_ext_machine::isel`, une trame à la fois, arrêt possible à tout moment.
//!
//! Rien ne bouge sans un clic, et sur une vraie machine sans la case de sécurité.

use makercraft_langue::unites;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Style, champs};
use makercraft_ext_machine::isel::protocol::{Axis, AxisMask, Command};
use makercraft_ext_machine::isel::{
    IselMachine, IselPort, IselProgram, IselRun, Placement, RunEvent, RunOptions, RunRequest, emulator::Emulator, port, translate,
};
use makercraft_ext_machine::transport::{PortInfo, list_ports};
use serde::{Deserialize, Serialize};

use crate::theme::Palette;

/// Vitesse la plus forte des déplacements à la main (mm/s).
const JOG_MAX: f64 = 10.0;
/// Une prise d'origine ou un long déplacement peut durer.
const DELAI: Duration = Duration::from_secs(90);

/// Réglages gardés d'une fois sur l'autre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    pub port: String,
    pub baud: u32,
    /// Impulsions par mm, sens inversé, course (mm) de X, Y et Z.
    pub impulsions: [f64; 3],
    pub inverse: [bool; 3],
    pub courses: [[f64; 2]; 3],
    /// Rapides et avance maxi (mm/s).
    pub rapide: f64,
    pub avance_max: f64,
}

impl Default for Reglages {
    fn default() -> Self {
        let m = IselMachine::cpm_2018();
        Self {
            port: String::new(),
            baud: 19_200,
            impulsions: m.axes.map(|a| a.pulses_per_mm),
            inverse: m.axes.map(|a| a.inverted),
            courses: m.axes.map(|a| [a.min_mm, a.max_mm]),
            rapide: m.rapid_mm_s,
            avance_max: m.max_feed_mm_s,
        }
    }
}

impl Reglages {
    fn machine(&self) -> IselMachine {
        let mut m = IselMachine::cpm_2018();
        for (i, a) in m.axes.iter_mut().enumerate() {
            (a.pulses_per_mm, a.inverted) = (self.impulsions[i], self.inverse[i]);
            [a.min_mm, a.max_mm] = self.courses[i];
        }
        (m.rapid_mm_s, m.max_feed_mm_s) = (self.rapide, self.avance_max);
        m
    }
}

/// Ce que fait le fil en cours, pour savoir quoi retenir à la fin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tache {
    Lecture,
    Init,
    Origine,
    Jog,
    Broche(bool),
    Programme,
}

struct Programme {
    chemin: PathBuf,
    texte: String,
    traduit: Result<IselProgram, Vec<String>>,
}

pub struct Isel {
    pub r: Reglages,
    ports: Vec<PortInfo>,
    emulateur: bool,
    /// Port libre, entre deux commandes.
    port: Option<Box<dyn IselPort>>,
    envoi: Option<(IselRun, Tache)>,
    /// Compteur de la carte (impulsions), relu après chaque commande.
    pos: Option<[i32; 3]>,
    initialisee: bool,
    zero_machine: Option<[i32; 3]>,
    zero_piece: Option<[i32; 3]>,
    broche: bool,
    pause: Option<String>,
    avancement: (usize, usize, usize),
    pas: f64,
    vitesse: f64,
    pret: bool,
    programme: Option<Programme>,
    journal: Vec<String>,
    /// Lignes du journal depuis le lancement du programme, écrites à côté du .nc.
    trames: Vec<String>,
    message: Option<Result<String, String>>,
    reglages_ouverts: bool,
}

impl Isel {
    pub fn new(r: Reglages, programme: Option<PathBuf>) -> Self {
        let mut s = Self {
            emulateur: r.port.is_empty(),
            r,
            ports: list_ports().unwrap_or_default(),
            port: None,
            envoi: None,
            pos: None,
            initialisee: false,
            zero_machine: None,
            zero_piece: None,
            broche: false,
            pause: None,
            avancement: (0, 0, 0),
            pas: 1.0,
            vitesse: 5.0,
            pret: false,
            programme: None,
            journal: Vec::new(),
            trames: Vec::new(),
            message: None,
            reglages_ouverts: false,
        };
        if let Some(p) = programme {
            s.charger(p);
        }
        s
    }

    fn connectee(&self) -> bool {
        self.port.is_some() || self.envoi.is_some()
    }

    /// Un programme ou un déplacement est en cours : la fenêtre ne se ferme pas.
    pub fn occupee(&self) -> bool {
        self.envoi.is_some()
    }

    fn connecter(&mut self) {
        let p: Result<Box<dyn IselPort>, String> = if self.emulateur {
            Ok(Box::new(Emulator::new()))
        } else {
            let adaptateur = self.ports.iter().find(|p| p.name == self.r.port).map(|p| p.description.clone()).unwrap_or_default();
            port::SerialIsel::open(&self.r.port, self.r.baud, &adaptateur).map(|p| Box::new(p) as Box<dyn IselPort>)
        };
        match p {
            Ok(p) => {
                self.port = Some(p);
                (self.message, self.pret) = (None, false);
                self.lancer(Vec::new(), Tache::Lecture);
            }
            Err(e) => self.message = Some(Err(tf!("Ouverture impossible : {e}"))),
        }
    }

    fn deconnecter(&mut self) {
        self.port = None;
        (self.pos, self.zero_machine, self.zero_piece) = (None, None, None);
        (self.initialisee, self.broche, self.pret) = (false, false, false);
    }

    fn lancer(&mut self, c: Vec<Command>, t: Tache) {
        if let Some(p) = self.port.take() {
            self.message = None;
            self.envoi = Some((IselRun::commandes(p, c, RunOptions::new(self.r.machine()), DELAI), t));
        }
    }

    /// Position en mm comptée depuis `zero`.
    fn mm(&self, zero: Option<[i32; 3]>) -> Option<[f64; 3]> {
        let (p, z, m) = (self.pos?, zero?, self.r.machine());
        Some(Axis::ALL.map(|a| m.to_mm(a, p[a.index()] - z[a.index()]) + 0.0))
    }

    /// Déplacement à la main d'un axe, refusé s'il sort des courses connues.
    fn jog(&mut self, axe: Axis, mm: f64) {
        let m = self.r.machine();
        if let Some(mut p) = self.mm(self.zero_machine) {
            p[axe.index()] += mm;
            if let Some((a, _, min, max)) = m.out_of_travel(p) {
                self.message = Some(Err(tf!("{} sortirait de sa course ({min} à {max} mm).", a.name())));
                return;
            }
        }
        let mut pulses = [0; 3];
        pulses[axe.index()] = m.to_pulses(axe, mm);
        let speed = m.speed_pulses(pulses, mm.abs(), self.vitesse.min(JOG_MAX));
        self.lancer(vec![Command::MoveRel { pulses, speed }], Tache::Jog);
    }

    fn broche(&mut self, on: bool) {
        let s = self.r.machine().spindle;
        self.lancer(vec![Command::WriteOutput { port: s.port, value: if on { s.on } else { s.off } }], Tache::Broche(on));
    }

    fn charger(&mut self, chemin: PathBuf) {
        match std::fs::read(&chemin) {
            Ok(b) => {
                self.programme = Some(Programme { chemin, texte: String::from_utf8_lossy(&b).into_owned(), traduit: Err(Vec::new()) });
                self.traduire();
            }
            Err(e) => self.message = Some(Err(format!("{} : {e}", chemin.display()))),
        }
    }

    /// Le programme dépend de la position, de l'origine et des réglages : refait à chaque changement.
    fn traduire(&mut self) {
        let m = self.r.machine();
        let place = Placement {
            start: self.pos.unwrap_or_default(),
            origin: self.zero_piece.or(self.pos).unwrap_or_default(),
            machine_zero: if self.zero_piece.is_some() { self.zero_machine } else { None },
        };
        if let Some(p) = &mut self.programme {
            p.traduit = translate(&p.texte, &m, place).map_err(|v| v.iter().map(ToString::to_string).collect());
        }
    }

    /// Ce qui manque avant de lancer le programme.
    fn manque(&self) -> Option<&'static str> {
        if self.port.is_none() {
            return Some(t!("connecter la machine"));
        }
        if !self.initialisee {
            return Some(t!("initialiser la carte"));
        }
        if self.zero_piece.is_none() {
            return Some(t!("amener l'outil sur l'origine de la pièce, puis « Zéro pièce ici »"));
        }
        match &self.programme {
            None => Some(t!("ouvrir un programme")),
            Some(p) if p.traduit.is_err() => Some(t!("corriger le programme refusé")),
            _ => (!self.emulateur && !self.pret).then_some(t!("cocher la vérification de sécurité")),
        }
    }

    fn demarrer(&mut self) {
        self.traduire();
        if self.manque().is_some() {
            return;
        }
        let Some(Ok(p)) = self.programme.as_ref().map(|p| p.traduit.as_ref()) else { return };
        let etapes = p.steps.clone();
        if let Some(port) = self.port.take() {
            self.trames.clear();
            self.avancement = (0, etapes.len(), 0);
            self.envoi = Some((IselRun::start(port, etapes, RunOptions::new(self.r.machine())), Tache::Programme));
            // à cocher de nouveau à chaque lancement
            self.pret = false;
        }
    }

    pub fn arreter(&self) {
        if let Some((e, _)) = &self.envoi {
            e.stop();
        }
    }

    /// Arrête et attend que la carte ait reçu l'arrêt (3 s au plus), avant de quitter.
    pub fn arreter_et_attendre(&mut self) {
        self.arreter();
        let debut = Instant::now();
        while self.suivre() && debut.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Lit ce que le fil a publié ; vrai tant qu'il travaille.
    pub fn suivre(&mut self) -> bool {
        let Some((envoi, tache)) = &self.envoi else { return false };
        let tache = *tache;
        let mut fin = None;
        for e in envoi.events().try_iter() {
            match e {
                RunEvent::Log(l) => {
                    let l = l.file_line();
                    if tache == Tache::Programme {
                        self.trames.push(l.clone());
                    }
                    self.journal.push(l);
                }
                RunEvent::Step { index, total, line } => self.avancement = (index, total, line),
                RunEvent::Paused { line, message } => {
                    self.pause = Some(if message.is_empty() { tf!("En pause, ligne {line}") } else { message });
                }
                RunEvent::Resumed => self.pause = None,
                RunEvent::Position(p) => self.pos = Some(p),
                RunEvent::Finished { .. } => fin = Some(Ok(())),
                RunEvent::Aborted { reason } => fin = Some(Err(reason)),
            }
        }
        let n = self.journal.len().saturating_sub(2000);
        self.journal.drain(..n);
        let Some(fin) = fin else { return true };
        let Some((envoi, _)) = self.envoi.take() else { return false };
        self.port = envoi.join();
        self.pause = None;
        match (&fin, tache) {
            (Ok(()), Tache::Init) => self.initialisee = true,
            (Ok(()), Tache::Origine) => self.zero_machine = self.pos,
            (Ok(()), Tache::Broche(on)) => self.broche = on,
            // l'arrêt coupe la broche
            (Err(_), _) | (_, Tache::Programme) => self.broche = false,
            _ => {}
        }
        if tache == Tache::Origine {
            // la prise d'origine remet le compteur à zéro : l'ancien zéro pièce ne vaut plus rien
            self.zero_piece = None;
        }
        self.message = match (fin, tache) {
            (Ok(()), Tache::Programme) => Some(Ok(t!("Programme terminé.").into())),
            (Ok(()), _) => None,
            (Err(e), Tache::Lecture) => {
                self.deconnecter();
                Some(Err(tf!("Pas de réponse utilisable ({e}). La machine est-elle sous tension, Isel Jog fermé ?")))
            }
            (Err(e), _) => Some(Err(tf!("Interrompu : {e}. Broche coupée."))),
        };
        if tache == Tache::Programme {
            self.garder_les_trames();
        }
        self.traduire();
        false
    }

    /// Journal des trames à côté du programme : c'est lui qu'on relit quand un essai tourne mal.
    fn garder_les_trames(&mut self) {
        if self.emulateur {
            return;
        }
        let Some(p) = &self.programme else { return };
        let q = p.chemin.with_extension(format!("trames-{}.txt", makercraft_classe::maintenant()));
        let r = std::fs::File::create(&q).and_then(|mut f| self.trames.iter().try_for_each(|l| writeln!(f, "{l}")));
        self.journal.push(match r {
            Ok(()) => tf!("-- trames enregistrées : {}", q.display()),
            Err(e) => tf!("!! trames non enregistrées : {e}"),
        });
    }

    /// Dessine la fenêtre ; renvoie faux quand on la ferme.
    pub fn show(&mut self, ctx: &egui::Context, pal: &Palette) -> bool {
        if self.suivre() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        let st = if ctx.global_style().visuals.dark_mode { Style::SOMBRE } else { Style::CLAIR };
        let mut ouvert = true;
        // Échap arrête la machine au lieu de fermer
        if self.occupee() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.arreter();
        }
        let ecran = ctx.content_rect();
        egui::Window::new(t!("Fraiseuse Isel (carte IMC4)"))
            .collapsible(false)
            .resizable(true)
            .default_size(vec2(780.0, (ecran.height() - 120.0).min(660.0)))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                self.entete(ui, &st, pal, &mut ouvert);
                ui.separator();
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.corps(ui, &st));
            });
        if !ouvert && !self.occupee() {
            self.deconnecter();
            return false;
        }
        true
    }

    /// Liaison et arrêt, toujours visibles.
    fn entete(&mut self, ui: &mut Ui, st: &Style, pal: &Palette, ouvert: &mut bool) {
        ui.horizontal(|ui| {
            let libre = !self.connectee();
            let nom = if self.emulateur { t!("Émulateur (aucune machine)").to_owned() } else { self.r.port.clone() };
            ui.add_enabled_ui(libre, |ui| {
                egui::ComboBox::from_id_salt("isel-port").width(230.0).selected_text(nom).show_ui(ui, |ui| {
                    if ui.selectable_label(self.emulateur, t!("Émulateur (aucune machine)")).clicked() {
                        self.emulateur = true;
                    }
                    for p in &self.ports {
                        if ui.selectable_label(!self.emulateur && p.name == self.r.port, format!("{}  {}", p.name, p.description)).clicked() {
                            self.emulateur = false;
                            self.r.port.clone_from(&p.name);
                        }
                    }
                });
            });
            if libre {
                if champs::bouton(ui, st, t!("Connecter"), true, self.emulateur || !self.r.port.is_empty()).clicked() {
                    self.connecter();
                }
                if champs::bouton(ui, st, t!("Relire les ports"), false, true).clicked() {
                    self.ports = list_ports().unwrap_or_default();
                }
            } else if champs::bouton(ui, st, t!("Déconnecter"), false, !self.occupee()).clicked() {
                self.deconnecter();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                *ouvert &= !champs::bouton(ui, st, t!("Fermer"), false, !self.occupee()).clicked();
                if crate::widgets::button(ui, pal, Some(crate::icons::Icon::Stop), t!("Arrêt (Échap)"), crate::widgets::Kind::Danger, self.occupee())
                    .clicked()
                {
                    self.arreter();
                }
            });
        });
        crate::espace::dire(ui, st, self.message.as_ref());
    }

    fn corps(&mut self, ui: &mut Ui, st: &Style) {
        champs::alerte(
            ui,
            st,
            t!("Le programme n'a encore jamais été envoyé à une vraie Isel par MakerCraft. Premier essai : passage à vide, avance réduite, main sur l'arrêt d'urgence."),
        );
        let libre = self.port.is_some();
        champs::groupe(ui, st, t!("Machine"), |ui| {
            ui.horizontal(|ui| {
                if champs::bouton(ui, st, "1. Initialiser", !self.initialisee, libre).clicked() {
                    let tous = AxisMask::new(7).map(Command::Init);
                    if let Ok(c) = tous {
                        self.lancer(vec![c], Tache::Init);
                    }
                }
                if champs::bouton(ui, st, t!("2. Zéro machine"), self.initialisee && self.zero_machine.is_none(), libre && self.initialisee)
                    .on_hover_text(t!("Les trois axes vont chercher leurs contacts : dégager la table et l'outil avant de cliquer"))
                    .clicked()
                    && let Ok(m) = AxisMask::new(7)
                {
                    self.lancer(vec![Command::Reference(m)], Tache::Origine);
                }
                if champs::bouton(ui, st, t!("3. Zéro pièce ici"), self.initialisee && self.zero_piece.is_none(), libre && self.initialisee)
                    .on_hover_text(t!("La position de l'outil devient X0 Y0 Z0 du programme"))
                    .clicked()
                {
                    self.zero_piece = self.pos;
                    self.traduire();
                }
                let t = if self.broche { t!("Arrêter la broche") } else { t!("Broche en marche") };
                if champs::bouton(ui, st, t, false, libre && self.initialisee && (self.broche || self.emulateur || self.pret))
                    .on_disabled_hover_text(t!("Cocher d'abord la vérification de sécurité"))
                    .clicked()
                {
                    self.broche(!self.broche);
                }
            });
            let xyz = |p: Option<[f64; 3]>| {
                p.map_or_else(|| t!("inconnue").to_owned(), |p| makercraft_langue::decimale(&unites::texte(format!("X {:.2}   Y {:.2}   Z {:.2} mm", p[0], p[1], p[2]))))
            };
            champs::ligne(ui, st, t!("Position sur la pièce"), |ui| ui.monospace(xyz(self.mm(self.zero_piece))));
            champs::ligne(ui, st, t!("Position machine"), |ui| ui.monospace(xyz(self.mm(self.zero_machine))));
            champs::ligne(ui, st, t!("Déplacer de"), |ui| {
                for p in [0.1, 1.0, 10.0].map(super::pilotage::pas_rond) {
                    ui.selectable_value(&mut self.pas, p, makercraft_langue::decimale(&unites::texte(format!("{p} mm"))));
                }
                ui.label(t!("à"));
                champs::nombre(ui, &mut self.vitesse, 0.5, JOG_MAX, "mm/s");
            });
            champs::ligne(ui, st, "", |ui| {
                for a in Axis::ALL {
                    for (s, t) in [(-1.0, "-"), (1.0, "+")] {
                        if champs::bouton(ui, st, &format!("{} {t}", a.name()), false, libre && self.initialisee).clicked() {
                            self.jog(a, s * self.pas);
                        }
                    }
                }
            });
            if self.initialisee && self.zero_machine.is_none() {
                champs::note(ui, st, t!("Sans zéro machine, les courses ne sont pas surveillées."));
            }
        });
        champs::groupe(ui, st, t!("Programme"), |ui| self.programme_ui(ui, st));
        egui::CollapsingHeader::new(t!("Réglages de la machine")).open(Some(self.reglages_ouverts)).show(ui, |ui| self.reglages_ui(ui, st));
        if champs::bouton(ui, st, if self.reglages_ouverts { t!("Fermer les réglages") } else { t!("Régler la machine") }, false, true).clicked() {
            self.reglages_ouverts = !self.reglages_ouverts;
        }
        egui::CollapsingHeader::new(t!("Trames échangées")).show(ui, |ui| {
            for l in self.journal.iter().rev().take(60) {
                ui.label(RichText::new(l).monospace().size(12.0).color(st.faible));
            }
        });
    }

    fn programme_ui(&mut self, ui: &mut Ui, st: &Style) {
        let libre = self.envoi.is_none();
        ui.horizontal(|ui| {
            if champs::bouton(ui, st, t!("Ouvrir .nc..."), false, libre).clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter(t!("G-code de MakerCraft"), &["nc"]).pick_file()
            {
                self.charger(p);
            }
            if let Some(p) = &self.programme {
                ui.label(p.chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            }
        });
        match self.programme.as_ref().map(|p| &p.traduit) {
            Some(Ok(p)) => {
                let d = p.duration().as_secs();
                let taille = p.bounds.map_or_else(String::new, |(a, b)| {
                    makercraft_langue::decimale(&tf!(", X {:.1} à {:.1}, Y {:.1} à {:.1}, Z {:.1} à {:.1} mm", a[0], b[0], a[1], b[1], a[2], b[2]))
                });
                champs::note(ui, st, &tf!("{} déplacements, {} min {:02} s environ{taille}.", p.moves(), d / 60, d % 60));
                if p.split_moves > 0 {
                    champs::note(ui, st, &tf!("{} descentes en biais seront faites en deux temps.", p.split_moves));
                }
                for n in &p.notes {
                    champs::note(ui, st, n);
                }
            }
            Some(Err(v)) => {
                for e in v.iter().take(6) {
                    champs::alerte(ui, st, e);
                }
            }
            None => {}
        }
        if !self.emulateur && libre {
            ui.checkbox(&mut self.pret, t!("Capot fermé, outil serré, brut bridé, main sur l'arrêt d'urgence"));
        }
        if matches!(self.envoi, Some((_, Tache::Programme))) {
            let (i, n, l) = self.avancement;
            ui.add(egui::ProgressBar::new(i as f32 / n.max(1) as f32).text(tf!("ligne {l}")));
            if let Some(m) = self.pause.clone() {
                champs::alerte(ui, st, &m);
                if champs::bouton(ui, st, t!("Reprendre"), true, true).clicked()
                    && let Some((e, _)) = &self.envoi
                {
                    e.request(RunRequest::Resume);
                }
            } else if champs::bouton(ui, st, t!("Pause à la fin du mouvement"), false, true).clicked()
                && let Some((e, _)) = &self.envoi
            {
                e.request(RunRequest::Pause);
            }
            return;
        }
        let manque = self.manque();
        if champs::bouton(ui, st, t!("Démarrer"), true, manque.is_none()).clicked() {
            self.demarrer();
        }
        if let Some(m) = manque {
            champs::note(ui, st, &tf!("Avant de démarrer : {m}."));
        }
    }

    fn reglages_ui(&mut self, ui: &mut Ui, st: &Style) {
        let avant = self.r.clone();
        ui.add_enabled_ui(!self.occupee(), |ui| {
            for a in Axis::ALL {
                let i = a.index();
                champs::ligne(ui, st, a.name(), |ui| {
                    champs::nombre(ui, &mut self.r.impulsions[i], 1.0, 2000.0, t!("imp/mm"));
                    ui.checkbox(&mut self.r.inverse[i], t!("inversé"));
                    ui.label(t!("course de"));
                    champs::nombre(ui, &mut self.r.courses[i][0], -2000.0, 0.0, "mm");
                    ui.label(t!("à"));
                    champs::nombre(ui, &mut self.r.courses[i][1], 0.0, 2000.0, "mm");
                });
            }
            champs::ligne(ui, st, t!("Rapides"), |ui| champs::nombre(ui, &mut self.r.rapide, 1.0, 100.0, "mm/s"));
            champs::ligne(ui, st, t!("Avance la plus forte"), |ui| champs::nombre(ui, &mut self.r.avance_max, 1.0, 100.0, "mm/s"));
        });
        champs::note(ui, st, t!("Valeurs d'origine : celles mesurées sur la CPM 2018-TS le 15/12/2026."));
        if self.r != avant {
            // une position en mm calculée avec d'autres réglages serait fausse
            self.zero_piece = None;
            self.traduire();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn attendre(s: &mut Isel) {
        let fin = Instant::now() + Duration::from_secs(20);
        while s.suivre() {
            assert!(Instant::now() < fin, "{:?}", s.journal);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_emulator_is_homed_moved_and_runs_a_program() {
        let f = std::env::temp_dir().join(format!("mc-isel-{}.nc", std::process::id()));
        std::fs::write(&f, "G90 G21\nG0 Z2\nM3 S10000\nG1 X3 Y-1 F1200\nM5\nG0 X0 Y0\nM2\n").unwrap_or_else(|e| panic!("{e}"));
        let mut s = Isel::new(Reglages::default(), Some(f.clone()));
        let _ = std::fs::remove_file(f);
        assert_eq!(s.manque(), Some("connecter la machine"));
        let mut e = Emulator::new();
        e.set_speedup(50.0);
        s.port = Some(Box::new(e));
        s.lancer(Vec::new(), Tache::Lecture);
        attendre(&mut s);
        assert!(s.pos.is_some());
        s.lancer(AxisMask::new(7).map(Command::Init).into_iter().collect(), Tache::Init);
        attendre(&mut s);
        s.lancer(AxisMask::new(7).map(Command::Reference).into_iter().collect(), Tache::Origine);
        attendre(&mut s);
        assert_eq!(s.mm(s.zero_machine), Some([0.0; 3]));
        // Z est en haut de sa course : monter encore est refusé sans rien envoyer
        s.jog(Axis::Z, 1.0);
        assert!(!s.occupee() && matches!(&s.message, Some(Err(m)) if m.contains("course")), "{:?}", s.message);
        for (a, d) in [(Axis::X, 50.0), (Axis::Y, -50.0), (Axis::Z, -20.0)] {
            s.jog(a, d);
            attendre(&mut s);
            assert!(s.message.is_none(), "{:?}", s.message);
        }
        assert_eq!(s.mm(s.zero_machine), Some([50.0, -50.0, -20.0]));
        s.zero_piece = s.pos;
        assert_eq!(s.manque(), None);
        s.demarrer();
        attendre(&mut s);
        assert!(matches!(&s.message, Some(Ok(_))), "{:?}", s.message);
        assert_eq!(s.mm(s.zero_piece), Some([0.0, 0.0, 2.0]));
        assert!(s.trames.iter().any(|l| l.contains("@0B2,1")), "{:?}", s.trames);
        // sur un vrai port, la case de sécurité est exigée
        s.emulateur = false;
        assert!(s.manque().is_some());
    }

    #[test]
    fn a_program_can_be_stopped() {
        let mut s = Isel::new(Reglages::default(), None);
        let mut e = Emulator::new();
        e.set_counter([0; 3]);
        s.port = Some(Box::new(e));
        s.lancer(Vec::new(), Tache::Lecture);
        attendre(&mut s);
        s.jog(Axis::X, 50.0);
        std::thread::sleep(Duration::from_millis(250));
        s.arreter();
        attendre(&mut s);
        let x = s.pos.map_or(0, |p| p[0]);
        assert!((1..5000).contains(&x) && s.port.is_some(), "{x}");
        assert!(matches!(&s.message, Some(Err(_))));
    }
}
