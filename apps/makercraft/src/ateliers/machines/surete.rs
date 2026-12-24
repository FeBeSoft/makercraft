//! Sûreté de l'envoi Grbl : ligne refusée, carte muette ou qui redémarre, pause `M0` pendant
//! laquelle la machine peut bouger, départ refusé si la correction de calibrage ne peut pas
//! s'appliquer.
//!
//! Règle commune : dès qu'on ne sait plus ce que la carte a reçu, plus rien ne part tant que
//! l'opérateur n'a pas appuyé sur ARRÊT.

use eframe::egui::{self, Align2, RichText, vec2};
use makercraft_ext_machine::{Command, Issue, MachineState, Pilote, Progress, codes};
use makercraft_langue::{t, tf};

use super::equip::Reference;
use super::{Confirm, Machines, Run, RunClock, est_changement_outil, journal};
use crate::icons::Icon;
use crate::prefs::Mode;
use crate::theme::Palette;
use crate::widgets::{self, Kind};

/// Hauteur minimale de l'outil au-dessus du martyr pendant un changement d'outil (mm).
const DEGAGEMENT: f64 = 20.0;
/// Vitesse du retour au coin de table (mm/min).
const VITESSE_RETOUR: f64 = 1_000.0;

/// Ce qui ne va plus avec la carte, affiché en rouge jusqu'à ce que ce soit réglé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Panne {
    /// Plus de réponse. `coupee` : l'arrêt a été envoyé, on attend un signe de vie.
    Muette { coupee: bool },
    /// Des réponses se sont perdues.
    Reponses,
    /// La carte a redémarré toute seule.
    Redemarrage,
    /// Liaison coupée alors que la machine travaillait.
    Liaison,
}

impl Panne {
    pub fn texte(self) -> &'static str {
        match self {
            Self::Muette { .. } => {
                t!("La carte ne répond plus et la machine peut encore bouger : couper son alimentation, puis ARRÊT. L'envoi est figé")
            }
            Self::Reponses => t!("Des réponses de la carte se sont perdues : l'envoi est figé. Appuyer sur ARRÊT, vérifier le câble USB, puis reprendre à la ligne voulue"),
            Self::Redemarrage => {
                t!("La carte a redémarré toute seule (alimentation, câble, parasites) : position perdue, zéro table et zéro pièce à refaire")
            }
            Self::Liaison => t!("Liaison perdue pendant que la machine travaillait : couper son alimentation si elle bouge encore ou si la broche tourne"),
        }
    }
}

/// Ligne refusée par Grbl : machine en pause, choix attendu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Refus {
    /// Ligne du fichier, à partir de 1.
    pub n: usize,
    pub ligne: String,
    pub code: u16,
}

/// Machine arrêtée sur un `M0` du programme.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PauseM0 {
    /// Première ligne à envoyer ensuite, dans le programme entier (à partir de 0).
    pub suite: usize,
    pub outil: bool,
    /// Pourquoi la machine ne doit pas bouger : le programme ne saurait pas y revenir.
    pub fixe: Option<String>,
    /// Plus haut Z pièce déjà atteint par le programme (mm).
    haut: Option<f64>,
    /// Position au premier rapport reçu pendant la pause.
    depart: Option<[f64; 3]>,
    /// La machine a bougé, ou un zéro a changé, depuis le début de la pause.
    pub bouge: bool,
    pub z_refait: bool,
    /// Reprise demandée : nombre de rapports « prête » vus depuis.
    repart: Option<u8>,
}

/// D'où part un programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Depart {
    Debut,
    /// Reprise à une ligne du programme entier, après un arrêt.
    Ligne(usize),
    /// Suite du programme après un `M0` pendant lequel la machine a bougé.
    Pause(usize),
}

impl Machines {
    /// L'envoi est figé : seul un arrêt permet de repartir.
    pub(super) fn fige(&self) -> bool {
        matches!(self.panne, Some(Panne::Muette { .. } | Panne::Reponses))
    }

    /// Un programme occupe la machine : ni déplacement, ni zéro. Pendant un `M0` retenu, la carte
    /// est libre et l'opérateur aussi, tant que le programme sait revenir à sa place.
    pub(super) fn occupe(&self) -> bool {
        self.fige()
            || self.stop_demande
            || (self.run == Run::Running && !self.pause_m0.as_ref().is_some_and(|p| p.fixe.is_none() && p.repart.is_none()))
    }

    /// « Reprendre » a un sens maintenant.
    pub(super) fn peut_reprendre(&self) -> bool {
        self.connected() && !self.fige() && !self.stop_demande && self.refus.is_none() && !self.pause_m0.as_ref().is_some_and(|p| p.repart.is_some())
    }

    /// Un geste manuel pendant la pause : le programme devra retrouver sa place avant de continuer.
    pub(super) fn a_bouge(&mut self) {
        if let Some(p) = &mut self.pause_m0 {
            p.bouge = true;
        }
    }

    pub(super) fn probleme(&mut self, i: Issue) {
        self.log(tf!("Attention : {}", i.label()));
        let panne = match i {
            Issue::StopResponding => Panne::Muette { coupee: false },
            Issue::MissingReplies => Panne::Reponses,
            Issue::UnexpectedReset => {
                self.lose_reference(t!("redémarrage de la carte"));
                Panne::Redemarrage
            }
            Issue::MachineAlarm => return,
        };
        self.panne = Some(panne);
        self.noter(journal::Genre::Alarme, i.label().to_owned());
    }

    /// Ligne du programme affiché (à partir de 0) de la ligne envoyée `n` (à partir de 1).
    fn ligne_source(&self, n: usize) -> usize {
        self.source.get(n.saturating_sub(1)).copied().unwrap_or(n.saturating_sub(1))
    }

    /// La même, dans le programme entier : une reprise envoie un programme raccourci.
    fn ligne_entier(&self, k: usize) -> usize {
        self.program.as_ref().map_or(k, |p| p.entier.as_ref().map_or(k, |e| (k + e.lines.len()).saturating_sub(p.text.lines.len())))
    }

    pub(super) fn refusee(&mut self, n: usize, ligne: String, code: u16) {
        let k = self.ligne_source(n);
        self.paused = true;
        if self.refus.is_none() {
            self.refus = Some(Refus { n: self.ligne_entier(k) + 1, ligne, code });
        }
    }

    /// Le programme est arrivé à un `M0`, les axes sont immobiles.
    pub(super) fn pause_programme(&mut self, n: usize) {
        let k = self.ligne_source(n);
        let suite = self.ligne_entier(k) + 1;
        let Some(p) = &self.program else { return };
        let note = p.text.notes.iter().find(|(i, _)| *i == k).map_or_else(|| t!("pause du programme (M0)").to_owned(), |(_, s)| s.clone());
        let entier = p.entier.as_ref().unwrap_or(&p.text);
        let (haut, fixe) = match entier.resume_after_pause(suite) {
            Ok(r) => (r.top_mm, None),
            Err(e) => (None, Some(e)),
        };
        self.log(tf!("Pause programme : {note}  -  Reprise pour continuer"));
        self.pause_m0 =
            Some(PauseM0 { suite, outil: est_changement_outil(&note), fixe, haut, depart: None, bouge: false, z_refait: false, repart: None });
        self.pause_note = Some(note);
        self.paused = true;
        if let Some(c) = &self.ctrl {
            // la position d'arrêt, pour décider du dégagement
            c.read_position();
        }
    }

    /// Suit une pause `M0` à chaque rapport : dégagement au premier, départ quand la machine est
    /// immobile après « Reprendre ».
    pub(super) fn suivre_pause(&mut self) {
        let m = self.status.mpos;
        let pret = self.status.state == MachineState::Idle;
        let Some(p) = &mut self.pause_m0 else { return };
        let Some(depart) = p.depart else {
            p.depart = Some([m.x, m.y, m.z]);
            if p.outil && p.fixe.is_none() {
                self.degager();
            }
            return;
        };
        p.bouge |= [m.x, m.y, m.z].iter().zip(depart).any(|(a, b)| (a - b).abs() > 0.005);
        let Some(vus) = &mut p.repart else { return };
        *vus = if pret { *vus + 1 } else { 0 };
        // le premier rapport a pu partir avant le dernier déplacement
        if *vus >= 2 {
            self.repartir();
        }
    }

    /// Changement d'outil : broche coupée, l'outil monte à 20 mm au moins au-dessus du martyr, puis
    /// va au coin de table. Il ne redescend jamais, et passe au-dessus de tout ce que le programme a
    /// survolé. Sans zéro table, on ne sait pas où est ce coin : rien ne bouge tout seul.
    fn degager(&mut self) {
        let Some(p) = &mut self.pause_m0 else { return };
        p.bouge = true;
        let survol = p.haut.map_or(f64::NEG_INFINITY, |h| self.status.wco.z + h);
        let [x, y, z] = self.table_origin;
        let feed = VITESSE_RETOUR.min(self.rights().max_jog_feed);
        let Some(c) = &self.ctrl else { return };
        c.spindle(false, 0.0);
        if self.reference == Reference::TableZero {
            let haut = self.status.mpos.z.max(z + DEGAGEMENT).max(survol);
            c.jog_to_machine(Some(x), Some(y), Some(haut), feed);
            self.log(t!("Changement d'outil : broche arrêtée, retour au coin de table, outil relevé"));
        } else {
            self.log(t!("Changement d'outil : broche arrêtée. Sans zéro table, la machine reste sur place : l'écarter à la main si besoin"));
        }
    }

    /// Bouton « Reprendre » : fin d'une pause demandée, d'un `M0`, ou rien si un choix est attendu.
    pub(super) fn reprise(&mut self) {
        if !self.peut_reprendre() {
            return;
        }
        match &self.pause_m0 {
            Some(p) if p.outil && p.fixe.is_none() && !p.z_refait => self.confirm = Some(Confirm::SansZ),
            Some(_) => self.demander_depart(),
            None => {
                if let Some(c) = &self.ctrl {
                    c.cycle_start();
                    self.paused = false;
                    self.repris = Some(std::time::Instant::now());
                }
            }
        }
    }

    pub(super) fn demander_depart(&mut self) {
        let Some(p) = &mut self.pause_m0 else { return };
        p.repart = Some(0);
        if let Some(c) = &self.ctrl {
            c.read_position();
        }
    }

    fn repartir(&mut self) {
        let Some(p) = self.pause_m0.clone() else { return };
        if p.bouge && p.fixe.is_none() {
            self.partir(Depart::Pause(p.suite), false);
            return;
        }
        // un zéro refait pendant la pause a laissé la carte en mm : un programme en pouces le redit
        let pouces = self.program.as_ref().is_some_and(|q| q.entier.as_ref().unwrap_or(&q.text).en_pouces(p.suite));
        self.fin_pause();
        if let Some(c) = &self.ctrl {
            if pouces {
                c.send("G20");
            }
            c.command(Command::ResumeStream);
        }
    }

    pub(super) fn fin_pause(&mut self) {
        self.pause_m0 = None;
        self.pause_note = None;
        self.paused = false;
    }

    /// Envoie le programme depuis `d`. Une correction de calibrage qui ne peut pas s'appliquer
    /// arrête tout, sauf si l'opérateur a choisi de s'en passer (`sans_correction`).
    pub(super) fn partir(&mut self, d: Depart, sans_correction: bool) {
        let Some(p) = &self.program else { return };
        if !self.connected() || self.fige() {
            return;
        }
        // une reprise a laissé un programme raccourci : on repart toujours de l'entier
        let entier = p.entier.clone().unwrap_or_else(|| p.text.clone());
        let (text, garde) = match d {
            Depart::Debut => (Ok(entier), None),
            Depart::Ligne(k) => (entier.resume(k).map(|r| r.text), Some(entier)),
            Depart::Pause(k) => (entier.resume_after_pause(k).map(|r| r.text), Some(entier)),
        };
        let text = match text {
            Ok(t) => t,
            Err(e) => {
                self.log(tf!("Reprise refusée : {e}"));
                if let Some(p) = &mut self.pause_m0 {
                    p.repart = None;
                }
                return;
            }
        };
        let mut lignes = text.lines.clone();
        let mut source = Vec::new();
        let mut dit = None;
        if let Some(k) = self.correction() {
            match k.appliquer(&text) {
                Ok(r) => {
                    (lignes, source) = (r.lines, r.source);
                    dit = Some(t!("Équerrage et pente du martyr corrigés à l'envoi").to_owned());
                }
                Err(e) if sans_correction => dit = Some(tf!("Attention : programme envoyé sans la correction de calibrage, {e}")),
                Err(e) => {
                    self.log(tf!("Programme non envoyé : la correction de calibrage ne peut pas s'appliquer, {e}"));
                    if let Some(p) = &mut self.pause_m0 {
                        p.repart = None;
                    }
                    self.sans_correction = Some((e, d));
                    return;
                }
            }
        }
        if matches!(d, Depart::Pause(_)) {
            // le temps déjà passé revient aux outils d'avant la pause
            self.finish_run(self.progress.acked, true);
        }
        self.source = source;
        let total = text.lines.len();
        if let Some(p) = &mut self.program {
            (p.text, p.entier) = (text, garde);
        }
        self.fin_pause();
        self.panne = None;
        self.refus = None;
        self.sans_correction = None;
        self.progress = Progress { total, ..Progress::default() };
        self.run = Run::Running;
        self.clock = Some(RunClock::new());
        if let Some(c) = &self.ctrl {
            c.run_program(lignes);
        }
        let name = self.nom_programme();
        self.log(match d {
            Depart::Debut => tf!("Envoi de {name}"),
            Depart::Ligne(k) => tf!("Reprise du programme à la ligne {}", k + 1),
            Depart::Pause(k) => tf!("Suite du programme après la pause, ligne {}", k + 1),
        });
        if let Some(d) = dit {
            self.log(d);
        }
    }

    /// Bouton ARRÊT : la machine freine, puis la carte est réinitialisée. Un second appui coupe
    /// tout de suite.
    pub(super) fn arreter(&mut self) {
        let Some(c) = &self.ctrl else { return };
        c.stop();
        self.log(if self.stop_demande { t!("Second appui : arrêt net") } else { t!("Arrêt demandé : la machine freine, puis la broche est coupée") });
        self.stop_demande = true;
        self.homing = false;
        self.zero_step = None;
        self.refus = None;
        self.confirm = None;
        self.sans_correction = None;
        self.pause_m0 = None;
        self.pause_note = None;
        self.paused = false;
        self.abandonner(t!("arrêt"));
    }

    /// La carte vient d'être réinitialisée. `net` : les axes étaient immobiles, la position reste
    /// bonne.
    pub(super) fn arretee(&mut self, immobile: bool) {
        self.stop_demande = false;
        self.panne = match self.panne {
            Some(Panne::Muette { .. }) => Some(Panne::Muette { coupee: true }),
            Some(Panne::Reponses) => None,
            autre => autre,
        };
        if immobile {
            self.log(t!("Machine arrêtée, broche coupée, position gardée"));
        } else {
            self.log(t!("Machine arrêtée net, broche coupée"));
            self.lose_reference(t!("arrêt"));
        }
    }

    /// Arrête tout avant de quitter l'application : attend que la machine soit immobile.
    pub fn tout_arreter(&mut self) {
        if let Some(i) = &mut self.isel {
            i.arreter_et_attendre();
        }
        self.disconnect();
    }

    /// Fenêtres qui attendent un choix : ligne refusée, correction impossible.
    pub(super) fn surete_ui(&mut self, ctx: &egui::Context, pal: &Palette) {
        self.refus_window(ctx, pal);
        self.sans_correction_window(ctx, pal);
    }

    fn refus_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(r) = self.refus.clone() else { return };
        let quoi = codes::error(r.code).map_or_else(|| t!("erreur inconnue").to_owned(), |c| c.explain());
        let (mut stop, mut suite) = (false, false);
        fenetre(ctx, t!("Ligne refusée par la machine")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.add(egui::Label::new(tf!("Grbl a refusé la ligne {} du programme : « {} »", r.n, r.ligne)).wrap());
            ui.add(egui::Label::new(RichText::new(format!("error:{} - {quoi}", r.code)).color(pal.bad)).wrap());
            ui.add(
                egui::Label::new(
                    RichText::new(t!("La machine est en pause. Continuer saute cette ligne : la suite peut passer au mauvais endroit ou à la mauvaise hauteur."))
                        .color(pal.weak),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                stop = widgets::button(ui, pal, Some(Icon::Stop), t!("Arrêter"), Kind::Danger, true).clicked();
                if self.mode != Mode::Eleve {
                    suite = widgets::button(ui, pal, None, t!("Continuer sans cette ligne"), Kind::Plain, !self.fige()).clicked();
                }
            });
        });
        if stop {
            self.arreter();
        } else if suite {
            self.passer_outre();
        }
    }

    pub(super) fn passer_outre(&mut self) {
        let Some(r) = self.refus.take() else { return };
        self.log(tf!("Ligne {} sautée à la demande de l'opérateur", r.n));
        self.paused = false;
        self.repris = Some(std::time::Instant::now());
        if let Some(c) = &self.ctrl {
            c.cycle_start();
            c.command(Command::ResumeStream);
        }
    }

    fn sans_correction_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some((raison, d)) = self.sans_correction.clone() else { return };
        let permis = self.rights().edit_fiche;
        let (mut go, mut ferme) = (false, false);
        fenetre(ctx, t!("Correction de calibrage impossible")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.add(egui::Label::new(tf!("L'équerrage et la pente de la table ne peuvent pas être corrigés dans ce programme : {raison}.")).wrap());
            ui.add(egui::Label::new(RichText::new(t!("Rien n'est parti. Sans correction, la pièce sera un peu de travers et la profondeur variera d'un côté à l'autre.")).color(pal.weak)).wrap());
            if !permis {
                ui.add(egui::Label::new(RichText::new(t!("Demander au prof.")).color(pal.warn)).wrap());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ferme = widgets::button(ui, pal, None, t!("Annuler"), Kind::Plain, true).clicked();
                if permis {
                    go = widgets::button(ui, pal, Some(Icon::Play), t!("Lancer sans correction"), Kind::Component, true).clicked();
                }
            });
        });
        if go {
            self.partir(d, true);
        } else if ferme {
            self.sans_correction = None;
        }
    }
}

fn fenetre(ctx: &egui::Context, titre: &str) -> egui::Window<'static> {
    egui::Window::new(titre.to_owned())
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .constrain_to(ctx.content_rect())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::Duration;

    use makercraft_ext_machine::transport::emulator::{GrblEmulator, Pannes};
    use makercraft_ext_machine::{Controller, ControllerOptions};

    use super::*;
    use crate::ateliers::machines::Request;

    fn session() -> (Machines, Arc<Pannes>) {
        let emu = GrblEmulator::new();
        let pannes = emu.pannes();
        let mut m = Machines::default();
        let opts = ControllerOptions { status_interval: Duration::from_millis(20), silence: Duration::from_millis(300), ..Machines::options() };
        m.brancher(Controller::with_transport(Box::new(emu), opts));
        attendre(&mut m, "connexion", |m| m.status.state == MachineState::Idle);
        std::thread::sleep(Duration::from_millis(50));
        (m, pannes)
    }

    fn attendre(m: &mut Machines, quoi: &str, f: impl Fn(&Machines) -> bool) {
        let ctx = egui::Context::default();
        for _ in 0..1500 {
            m.poll(&ctx);
            if f(m) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("{quoi} : jamais vu. {:?} {:?} {:?} {:?}\n{:#?}", m.run, m.status, m.panne, m.pause_m0, m.log);
    }

    fn charger(m: &mut Machines, nom: &str, g: &str) {
        let f = std::env::temp_dir().join(format!("makercraft-surete-{nom}.nc"));
        let _ = std::fs::write(&f, g);
        assert!(m.load_program(&f).is_ok());
    }

    fn long() -> String {
        (0..400).fold("G21 G90\nM3 S9000\nG0 X0 Y0 Z5\n".to_owned(), |s, i| s + &format!("G1 X{} F600\n", i % 50))
    }

    fn cmd(m: &mut Machines, id: &str) -> Vec<Request> {
        let mut req = Vec::new();
        m.command(id, &mut req);
        req
    }

    const DEUX_OUTILS: &str = "G21 G90\nT1\nG0 Z35\nM3 S9000\nG0 X50 Y40\nG1 Z-1 F150\nX60 F600\nG0 Z35\nM5\n(CHANGEMENT D'OUTIL)\n(Changer outil T2 : fraise 3.175)\nM0\nT2\nM3 S12000\nG0 Z5\nG1 Z-2 F150\nX70 F600\nG0 Z35\nM5\nM30\n";

    /// Machine au zéro table (martyr à Z -30) avec un zéro pièce à 10 mm au-dessus.
    fn sur_table() -> (Machines, Arc<Pannes>) {
        let (mut m, p) = session();
        m.table_origin = [2.0, 3.0, -30.0];
        m.reference = Reference::TableZero;
        if let Some(c) = &m.ctrl {
            c.send("G10L2P1X10Y10Z-20");
        }
        attendre(&mut m, "zéro pièce", |m| m.status.wco.z == -20.0);
        (m, p)
    }

    #[test]
    fn a_refused_line_asks_before_going_on() {
        let (mut m, p) = session();
        p.ligne_ms.store(3, Relaxed);
        charger(&mut m, "refus", &long().replace("G1 X30 F600\nG1 X31 F600", "G1 X30 F600\nG1 X31 Q5"));
        m.start();
        attendre(&mut m, "refus", |m| m.refus.is_some());
        assert_eq!(m.refus.as_ref().map(|r| (r.n, r.code)), Some((35, 20)));
        attendre(&mut m, "pause", |m| m.status.state == MachineState::Hold);
        assert!(m.paused && m.occupe());
        // « Reprendre » ne passe pas par-dessus la question
        cmd(&mut m, "machine.reprise");
        assert!(m.refus.is_some() && !p.recu().contains(&"~".to_owned()));
        m.passer_outre();
        assert!(!m.paused);
        attendre(&mut m, "refus suivant", |m| m.refus.is_some());
        m.arreter();
        attendre(&mut m, "arrêt", |m| !m.stop_demande);
        assert_eq!(m.run, Run::Aborted);
        assert!(m.refus.is_none());
    }

    #[test]
    fn a_silent_card_only_leaves_the_stop_button() {
        let (mut m, p) = session();
        p.ligne_ms.store(3, Relaxed);
        charger(&mut m, "muette", &long());
        m.start();
        attendre(&mut m, "départ", |m| m.progress.acked > 5);
        p.muette.store(true, Relaxed);
        attendre(&mut m, "panne", |m| m.panne == Some(Panne::Muette { coupee: false }));
        assert!(m.fige() && !m.peut_reprendre() && !m.lancement());
        assert!(m.banner().is_some_and(|(rouge, t)| rouge && t.contains("alimentation")));
        m.arreter();
        attendre(&mut m, "arrêt", |m| !m.stop_demande);
        assert_eq!((m.run, m.panne), (Run::Aborted, Some(Panne::Muette { coupee: true })));
        p.muette.store(false, Relaxed);
        attendre(&mut m, "retour de la carte", |m| m.panne.is_none());
    }

    #[test]
    fn a_restart_or_a_lost_reply_is_shown_and_blocks_the_program() {
        let (mut m, p) = sur_table();
        charger(&mut m, "redemarre", &long());
        p.ligne_ms.store(3, Relaxed);
        m.start();
        attendre(&mut m, "départ", |m| m.progress.acked > 5);
        p.redemarre.store(true, Relaxed);
        attendre(&mut m, "redémarrage", |m| m.panne == Some(Panne::Redemarrage));
        assert_eq!(m.reference, Reference::None);
        attendre(&mut m, "abandon", |m| m.run == Run::Aborted);
        p.ligne_ms.store(0, Relaxed);
        charger(&mut m, "perdu", "G21 G90\nG0 X1\nG0 X2\n");
        m.start();
        assert_eq!(m.panne, None);
        p.ok_perdus.store(1, Relaxed);
        attendre(&mut m, "réponse perdue", |m| m.panne == Some(Panne::Reponses));
        assert!(m.occupe());
        m.arreter();
        attendre(&mut m, "arrêt", |m| !m.stop_demande);
        assert!(!m.occupe() && m.panne.is_none());
    }

    #[test]
    fn a_braked_stop_keeps_the_table_zero_a_hard_one_does_not() {
        let (mut m, p) = sur_table();
        p.ligne_ms.store(10, Relaxed);
        p.freinage_ms.store(150, Relaxed);
        charger(&mut m, "arret", &long());
        m.start();
        attendre(&mut m, "départ", |m| m.progress.acked > 5);
        cmd(&mut m, "machine.arret");
        assert!(m.occupe());
        attendre(&mut m, "arrêt", |m| !m.stop_demande && m.run == Run::Aborted);
        assert_eq!(m.reference, Reference::TableZero);
        p.freinage_ms.store(3000, Relaxed);
        m.start();
        attendre(&mut m, "départ", |m| m.progress.acked > 5);
        cmd(&mut m, "machine.arret");
        cmd(&mut m, "machine.arret");
        attendre(&mut m, "arrêt net", |m| !m.stop_demande && m.run == Run::Aborted);
        assert_eq!(m.reference, Reference::None);
    }

    #[test]
    fn a_running_program_cannot_be_disconnected() {
        let (mut m, p) = session();
        p.ligne_ms.store(10, Relaxed);
        charger(&mut m, "deconnexion", &long());
        m.start();
        attendre(&mut m, "départ", |m| m.progress.acked > 5);
        let req = cmd(&mut m, "machine.deconnecter");
        assert!(m.connected() && matches!(&req[..], [Request::Status(s)] if s.contains("arrêter")));
        // quitter l'application : la machine est arrêtée avant de lâcher la liaison
        m.tout_arreter();
        let recu = p.recu();
        assert_eq!(recu[recu.len() - 2..], ["!", "^X"]);
    }

    #[test]
    fn a_tool_change_goes_back_to_the_table_corner_and_finds_its_place_again() {
        let (mut m, p) = sur_table();
        charger(&mut m, "outils", DEUX_OUTILS);
        m.start();
        attendre(&mut m, "pause", |m| m.pause_m0.is_some());
        // Z 35 au-dessus de la pièce = 15 en machine : plus haut que le martyr + 20, on y reste
        attendre(&mut m, "coin de table", |m| m.status.mpos.x == 2.0 && m.status.mpos.y == 3.0);
        assert_eq!(m.status.mpos.z, 15.0);
        assert!(m.paused && !m.occupe());
        attendre(&mut m, "machine libre", Machines::libre);
        assert!(m.banner().is_some_and(|(_, t)| t.contains("T2")));
        // l'opérateur revient sur la pièce et refait le Z, 1 mm plus bas (outil plus court)
        m.jog([20.0, 20.0, 0.0], false);
        m.jog([0.0, 0.0, -36.0], false);
        attendre(&mut m, "outil sur la pièce", |m| m.status.mpos.z == -21.0);
        cmd(&mut m, "machine.zero.z");
        attendre(&mut m, "Z refait", |m| m.status.wco.z == -21.0);
        cmd(&mut m, "machine.reprise");
        assert!(m.confirm.is_none(), "Z refait : pas de question");
        attendre(&mut m, "fin", |m| m.run == Run::Finished);
        let recu = p.recu();
        let i = recu.iter().rposition(|l| l == "$J=G91G21Z-36F600").unwrap_or_default();
        let suite: Vec<&str> = recu[i..].iter().map(String::as_str).filter(|l| !l.starts_with("G10")).skip(1).collect();
        assert_eq!(suite[..8], ["G21G90G17G94", "T1", "G0Z35", "G0X60Y40", "F600", "G0", "T2", "M3S12000"], "{suite:?}");
        assert!(!recu.contains(&"M0".to_owned()));
        attendre(&mut m, "position finale", |m| m.status.wpos.x == 70.0 && m.status.wpos.z == 35.0);
        assert_eq!(m.progress.errors, 0);
    }

    /// Le même programme en pouces (t195) : mêmes positions, l'unité redite après chaque pause.
    #[test]
    fn a_program_in_inches_goes_through_a_tool_change_like_one_in_mm() {
        let (mut m, p) = sur_table();
        let deux = "G20 G90\nT1\nG0 Z1\nM3 S9000\nG0 X2 Y1\nG1 Z-0.04 F6\nX3 F24\nG0 Z1\nM5\n(Changer outil T2)\nM0\nT2\nM3 S12000\nG0 Z0.5\nX4\nG0 Z1\nM5\nM30\n";
        charger(&mut m, "pouces", deux);
        m.start();
        attendre(&mut m, "coin de table", |m| m.pause_m0.is_some() && m.status.mpos.x == 2.0);
        attendre(&mut m, "machine libre", Machines::libre);
        // 1 pouce au-dessus de la pièce = 5,4 mm en machine
        assert!((m.status.mpos.z - 5.4).abs() < 1e-3, "{}", m.status.mpos.z);
        cmd(&mut m, "machine.zero.z");
        attendre(&mut m, "Z refait", |m| (m.status.wco.z - 5.4).abs() < 1e-3);
        cmd(&mut m, "machine.reprise");
        attendre(&mut m, "fin", |m| m.run == Run::Finished);
        attendre(&mut m, "position finale", |m| (m.status.wpos.x - 101.6).abs() < 2e-3 && (m.status.wpos.z - 25.4).abs() < 2e-3);
        assert!(p.recu().iter().any(|l| l == "G20G90G17G94"));
        assert_eq!(m.progress.errors, 0);

        // pause sans déplacement : l'unité est redite avant la suite
        charger(&mut m, "controle-pouces", "G20 G90\nG0 X1 Y1 Z1\n(Controle : mesurer)\nM0\nG0 X2\n");
        m.start();
        attendre(&mut m, "pause", |m| m.pause_m0.as_ref().is_some_and(|p| p.depart.is_some()));
        if let Some(c) = &m.ctrl {
            c.send("G21");
        }
        cmd(&mut m, "machine.reprise");
        attendre(&mut m, "fin", |m| m.run == Run::Finished && (m.status.wpos.x - 50.8).abs() < 2e-3);
    }

    #[test]
    fn the_tool_is_raised_to_twenty_above_the_board_and_never_lowered() {
        let (mut m, _p) = sur_table();
        // Z 5 au-dessus de la pièce : -15 en machine, à relever jusqu'à -10
        charger(&mut m, "bas", "G21 G90\nG0 Z5\nG0 X50 Y40\n(Changer outil T2)\nM0\nG0 X1\n");
        m.start();
        attendre(&mut m, "coin de table", |m| m.pause_m0.is_some() && m.status.mpos.x == 2.0);
        assert_eq!(m.status.mpos.z, -10.0);
        // sans refaire le Z : la question est posée
        cmd(&mut m, "machine.reprise");
        assert_eq!(m.confirm, Some(Confirm::SansZ));
        m.confirm_go();
        attendre(&mut m, "fin", |m| m.run == Run::Finished && m.status.wpos.x == 1.0);
        assert_eq!((m.status.wpos.y, m.status.wpos.z), (40.0, 5.0));
    }

    #[test]
    fn without_a_table_zero_nothing_moves_by_itself() {
        let (mut m, p) = session();
        charger(&mut m, "sans-zero", DEUX_OUTILS);
        m.start();
        attendre(&mut m, "pause", |m| m.pause_m0.as_ref().is_some_and(|p| p.depart.is_some()) && m.libre());
        std::thread::sleep(Duration::from_millis(100));
        assert!(!p.recu().iter().any(|l| l.starts_with("$J")));
        assert_eq!(p.recu().last().map(String::as_str), Some("M5"));
    }

    #[test]
    fn an_untouched_pause_just_goes_on_and_a_relative_program_keeps_the_machine_still() {
        let (mut m, p) = session();
        charger(&mut m, "controle", "G21 G90\nG0 X1 Y1 Z5\n(Controle : mesurer la poche)\nM0\nG0 X9\n");
        m.start();
        attendre(&mut m, "pause", |m| m.pause_m0.as_ref().is_some_and(|p| p.depart.is_some()));
        cmd(&mut m, "machine.reprise");
        attendre(&mut m, "fin", |m| m.run == Run::Finished);
        assert_eq!(p.recu().iter().filter(|l| l.starts_with("G21G90")).count(), 1, "rien de renvoyé");

        charger(&mut m, "relatif", "G21 G91\nG0 X1 Y1 Z5\n(Changer outil T2)\nM0\nG0 X9\n");
        m.start();
        attendre(&mut m, "pause", |m| m.pause_m0.as_ref().is_some_and(|p| p.depart.is_some()));
        assert!(m.occupe(), "la machine ne doit pas bouger");
        let avant = m.status.mpos;
        m.jog([5.0, 0.0, 0.0], false);
        cmd(&mut m, "machine.reprise");
        attendre(&mut m, "fin", |m| m.run == Run::Finished && m.status.mpos.x == avant.x + 9.0);
    }

    #[test]
    fn a_program_that_cannot_be_corrected_does_not_leave() {
        let (mut m, p) = session();
        m.equipment.corrections = true;
        m.equipment.slope = [0.001, 0.0];
        charger(&mut m, "g92", "G21 G90\nG92 X0\nG0 X5\n");
        m.start();
        assert_eq!(m.run, Run::Idle);
        assert_eq!(m.sans_correction.as_ref().map(|s| s.1), Some(Depart::Debut));
        std::thread::sleep(Duration::from_millis(60));
        assert!(!p.recu().iter().any(|l| l.starts_with("G92")));
        m.partir(Depart::Debut, true);
        attendre(&mut m, "fin", |m| m.run == Run::Finished);
        assert!(m.sans_correction.is_none());
    }
}
