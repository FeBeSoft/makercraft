//! Procédures guidées de l'atelier Machines, dans la fenêtre standard des assistants : zéro table
//! (t026j), test des entrées, laser, pas par mm, équerrage, planéité, broche, sonde (t026g),
//! « Refaire le Z » (t206, t079) et zéro pièce à la sonde (t025, t258).
//!
//! Un palpage est une suite de gestes envoyée d'un bloc ([`Machines::palper`]). Les contacts
//! reviennent par [`Machines::contacts`], qui les donne à la procédure ouverte. Une alarme, un arrêt
//! ou une coupure abandonne la suite.

use makercraft_langue::unites;
use eframe::egui::{self, Align2, FontId, Sense, Stroke, Ui, Vec2, pos2, vec2};
use makercraft_langue::{n, t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Fenetre, Issue, Reglages, Style, champs};
use makercraft_ext_machine::{Geste, MachineState, Pilote, correct};

use super::calibrage::ZeroStep;
use super::equip::{self, CalResult, Procedure, Reference};
use super::pilotage::step_label;
use super::{Confirm, Machines, Request, journal};
use crate::theme::Palette;

/// Première approche, puis seconde touche plus lente (mm/min).
const VITE: f64 = 100.0;
const LENT: f64 = 30.0;
/// Déplacements entre deux points (mm/min).
const TRAJET: f64 = 600.0;
/// Hauteur de passage au-dessus du martyr ou de la sonde (mm).
const DEGAGE: f64 = 10.0;
const AXES: [&str; 3] = ["X", "Y", "Z"];
const COINS: [&str; 5] = [n!("Avant gauche"), n!("Avant droit"), n!("Arrière droit"), n!("Arrière gauche"), n!("Centre")];

/// Suite de palpage envoyée, en attente de ses contacts.
#[derive(Debug, Default)]
pub(super) struct Attente {
    attendus: usize,
    points: Vec<[f64; 3]>,
}

/// Ce que la sonde cherche pour le zéro pièce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cible {
    Dessus,
    /// Un bord : axe (0 ou 1) et sens du palpage.
    Bord(usize, bool),
    Coin,
    Trou,
}

impl Cible {
    const TOUTES: [(Self, &'static str); 7] = [
        (Self::Dessus, n!("Dessus de la pièce (Z)")),
        (Self::Coin, n!("Coin avant gauche (X, Y et Z)")),
        (Self::Trou, n!("Centre d'un trou (X et Y)")),
        (Self::Bord(0, true), n!("Bord gauche (X)")),
        (Self::Bord(0, false), n!("Bord droit (X)")),
        (Self::Bord(1, true), n!("Bord avant (Y)")),
        (Self::Bord(1, false), n!("Bord arrière (Y)")),
    ];
}

/// Zéro pièce à la sonde : réglages, avancement et zéro trouvé (coordonnées machine).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    pub cible: Cible,
    pub outil_mm: f64,
    /// Épaisseur de la cale entre l'outil et la pièce, sur les côtés.
    pub cote_mm: f64,
    /// Course d'un palpage sur le côté.
    pub course_mm: f64,
    phase: u8,
    depart: [f64; 3],
    pub zero: [Option<f64>; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Proc {
    ZeroTable,
    /// Entrées déjà vues actives (P, X, Y, Z, puis arrêt), et celles actives dès l'ouverture.
    Entrees {
        vues: [bool; 5],
        collees: Option<String>,
    },
    Laser {
        broche: Option<[f64; 2]>,
    },
    Pas {
        axe: usize,
        distance: f64,
        mesure: f64,
    },
    Equerrage {
        prof: f64,
        rpm: f64,
        marge: f64,
        /// Avant, arrière, gauche, droite, puis diagonales avant gauche et avant droite.
        mesures: [f64; 6],
        ecrire: bool,
    },
    Planeite {
        marge: f64,
        sonde: bool,
        z: [Option<f64>; 5],
        point: usize,
    },
    Broche {
        diametre: f64,
        ecarts: [f64; 2],
    },
    Sonde {
        plateau: Option<f64>,
        contact: Option<f64>,
    },
    Jeu([f64; 3]),
    RefaireZ {
        sonde: bool,
        contact: Option<f64>,
    },
    Piece(Piece),
}

impl Proc {
    /// Procédure du calibrage, à son état de départ.
    fn calibrage(p: Procedure, m: &Machines) -> Self {
        match p {
            Procedure::TableZero => Self::ZeroTable,
            Procedure::Inputs => Self::Entrees { vues: [false; 5], collees: None },
            Procedure::LaserOffset => Self::Laser { broche: None },
            Procedure::StepsPerMm => Self::Pas { axe: 0, distance: 100.0, mesure: 100.0 },
            Procedure::Squareness => {
                let marge = 20.0;
                let [l, h] = rectangle(m.travel(), marge);
                let d = l.hypot(h);
                Self::Equerrage { prof: 0.5, rpm: m.rpm.min(m.rpm_max()), marge, mesures: [l, l, h, h, d, d], ecrire: false }
            }
            Procedure::Flatness => Self::Planeite { marge: 20.0, sonde: m.equipment.probe, z: [None; 5], point: 0 },
            Procedure::SpindleSquare => Self::Broche { diametre: 100.0, ecarts: [0.0; 2] },
            Procedure::ProbeHeight => Self::Sonde { plateau: None, contact: None },
            Procedure::Backlash => Self::Jeu([0.0; 3]),
        }
    }

    fn procedure(&self) -> Option<Procedure> {
        Some(match self {
            Self::ZeroTable => Procedure::TableZero,
            Self::Entrees { .. } => Procedure::Inputs,
            Self::Laser { .. } => Procedure::LaserOffset,
            Self::Pas { .. } => Procedure::StepsPerMm,
            Self::Equerrage { .. } => Procedure::Squareness,
            Self::Planeite { .. } => Procedure::Flatness,
            Self::Broche { .. } => Procedure::SpindleSquare,
            Self::Sonde { .. } => Procedure::ProbeHeight,
            Self::Jeu(_) => Procedure::Backlash,
            Self::RefaireZ { .. } | Self::Piece(_) => return None,
        })
    }
}

/// Procédure ouverte et sa fenêtre.
pub(super) struct Ouverte {
    fenetre: Fenetre,
    pub proc: Proc,
}

/// Côtés du rectangle de mesure : la course moins la marge de chaque côté.
fn rectangle(travel: [f64; 3], marge: f64) -> [f64; 2] {
    [travel[0] - 2.0 * marge, travel[1] - 2.0 * marge].map(|v| v.max(10.0))
}

/// Les quatre coins du rectangle de mesure puis son centre, en coordonnées table.
fn points(travel: [f64; 3], marge: f64) -> [[f64; 2]; 5] {
    let [l, h] = rectangle(travel, marge);
    let zone = equip::table_zone(travel);
    let (x, y) = (((zone[0] - l) / 2.0).max(0.0), ((zone[1] - h) / 2.0).max(0.0));
    [[x, y], [x + l, y], [x + l, y + h], [x, y + h], [x + l / 2.0, y + h / 2.0]]
}

/// Deux touches sur un axe : approche, recul d'un millimètre, touche lente, dégagement.
fn deux_touches(axe: usize, sens: f64, course: f64, degage: f64) -> [Geste; 4] {
    let d = |v: f64| {
        let mut o = [0.0; 3];
        o[axe] = v;
        o
    };
    [
        Geste::Palper { d: d(sens * course), feed: VITE },
        Geste::Relatif { d: d(-sens), feed: 300.0 },
        Geste::Palper { d: d(sens * 2.5), feed: LENT },
        Geste::Relatif { d: d(-sens * degage), feed: 300.0 },
    ]
}

fn mm(v: f64) -> String {
    step_label((v * 1000.0).round() / 1000.0)
}

impl Machines {
    /// Ouvre la procédure `p`, à la place de celle qui serait ouverte.
    pub(super) fn ouvrir_procedure(&mut self, p: Procedure) {
        let proc = Proc::calibrage(p, self);
        self.zero_step = (p == Procedure::TableZero).then_some(ZeroStep::Xy);
        if matches!(p, Procedure::StepsPerMm | Procedure::Squareness) && self.reglages.valeurs.is_empty() {
            self.reglages_lire();
        }
        self.ouvrir(proc);
    }

    pub(super) fn ouvrir_refaire_z(&mut self) {
        self.ouvrir(Proc::RefaireZ { sonde: self.equipment.probe, contact: None });
    }

    pub(super) fn ouvrir_piece(&mut self) {
        self.ouvrir(Proc::Piece(Piece {
            cible: Cible::Dessus,
            outil_mm: 3.175,
            cote_mm: 0.0,
            course_mm: 15.0,
            phase: 0,
            depart: [0.0; 3],
            zero: [None; 3],
        }));
    }

    fn ouvrir(&mut self, proc: Proc) {
        self.souci = None;
        self.attente = None;
        self.proc = Some(Ouverte { fenetre: Fenetre::new("machine-procedure"), proc });
    }

    /// Rien en cours sur la machine : une procédure peut la faire bouger.
    pub(super) fn libre(&self) -> bool {
        self.connected() && !self.occupe() && self.attente.is_none() && self.status.state == MachineState::Idle
    }

    /// Enchaîne des gestes qui comptent `attendus` contacts.
    fn palper(&mut self, gestes: &[Geste]) {
        self.a_bouge();
        let attendus = gestes.iter().filter(|g| matches!(g, Geste::Palper { .. })).count();
        let Some(c) = &self.ctrl else { return };
        c.enchainer(gestes);
        self.souci = None;
        if attendus > 0 {
            self.attente = Some(Attente { attendus, points: Vec::new() });
        }
    }

    /// Un contact est arrivé ; le dernier de la suite fait avancer la procédure.
    pub(super) fn contact(&mut self, at: [f64; 3], touche: bool) {
        let Some(a) = &mut self.attente else { return };
        if !touche {
            self.abandonner(t!("la sonde n'a rien touché"));
            return;
        }
        a.points.push(at);
        if a.points.len() == a.attendus {
            let p = std::mem::take(&mut a.points);
            self.attente = None;
            self.contacts(&p);
        }
    }

    /// Abandonne la suite en cours (alarme, arrêt, liaison coupée).
    pub(super) fn abandonner(&mut self, pourquoi: &str) {
        if self.attente.take().is_some() {
            self.log(tf!("Palpage abandonné : {pourquoi}"));
            self.souci =
                Some(tf!("Palpage abandonné : {pourquoi}. Remonter l'outil, déverrouiller si la machine est en alarme, puis recommencer."));
            if let Some(Ouverte { proc: Proc::Piece(p), .. }) = &mut self.proc {
                p.phase = 0;
                p.zero = [None; 3];
            }
        }
    }

    /// Range les contacts d'une suite terminée dans la procédure ouverte.
    fn contacts(&mut self, pts: &[[f64; 3]]) {
        let Some(&dernier) = pts.last() else { return };
        let hauteur = self.equipment.probe_height_mm;
        let Some(o) = &mut self.proc else { return };
        match &mut o.proc {
            Proc::RefaireZ { contact, .. } | Proc::Sonde { contact, .. } => *contact = Some(dernier[2]),
            Proc::Planeite { z, point, .. } => {
                z[*point] = Some(dernier[2] - hauteur);
                *point = z.iter().position(Option::is_none).unwrap_or(*point);
            }
            Proc::Piece(p) => {
                let suite = p.avancer(pts, hauteur);
                if !suite.is_empty() {
                    self.palper(&suite);
                }
            }
            _ => {}
        }
    }

    /// Correction à appliquer au prochain envoi, si elle est mesurée et voulue.
    pub(super) fn correction(&self) -> Option<correct::Correction> {
        let e = &self.equipment;
        let w = &self.status.wco;
        let z0 = self.z_pris.map_or([0.0; 2], |p| [p[0] - w.x, p[1] - w.y]);
        let c = correct::Correction { equerrage: e.skew, pente: e.slope, z0 };
        (e.corrections && !c.nulle()).then_some(c)
    }

    /// Fenêtre de la procédure ouverte.
    pub(super) fn procedure_window(&mut self, ctx: &egui::Context, pal: &Palette, reglages: &Reglages, req: &mut Vec<Request>) {
        // les voyants se suivent même quand la fenêtre est la seule à regarder
        let (pins, arret) = (self.status.pins.clone(), self.alarm.is_some());
        let connectee = self.connected() && self.status.state != MachineState::Connecting;
        let Some(mut o) = self.proc.take() else { return };
        if let Proc::Entrees { vues, collees } = &mut o.proc
            && connectee
        {
            let colle = collees.get_or_insert_with(|| pins.clone()).clone();
            for (i, l) in ['P', 'X', 'Y', 'Z'].into_iter().enumerate() {
                vues[i] |= pins.contains(l) && !colle.contains(l);
            }
            vues[4] |= arret || ['D', 'H', 'R'].iter().any(|l| pins.contains(*l) && !colle.contains(*l));
        }
        if pins.contains('P') {
            self.sonde_vue = true;
        }
        let st = if pal.dark { Style::SOMBRE } else { Style::CLAIR };
        let mut vue = Vue { m: self, proc: &mut o.proc, pal, req };
        match o.fenetre.show(ctx, &mut vue, &st, reglages) {
            Issue::EnCours => self.proc = Some(o),
            Issue::Annule | Issue::Termine => {
                if self.attente.is_some() {
                    // fenêtre fermée pendant un palpage : on arrête la machine
                    self.command("machine.arret", req);
                }
                self.zero_step = None;
                self.souci = None;
                self.confirm = None;
            }
        }
    }

    fn noter_mesure(&mut self, p: Procedure, measure: String, correction: Option<String>, req: &mut Vec<Request>) {
        self.noter(journal::Genre::Calibrage, format!("{} : {measure}", p.label()));
        let mut r = CalResult::today(measure);
        r.correction = correction;
        self.equipment.record(p, r);
        self.save_equipment(req);
    }
}

impl Piece {
    /// Première suite de gestes ; la machine est au-dessus du point de départ.
    pub fn debut(&mut self, depart: [f64; 3], course_z: f64) -> Vec<Geste> {
        self.phase = 1;
        self.zero = [None; 3];
        self.depart = depart;
        match self.cible {
            Cible::Dessus | Cible::Coin => deux_touches(2, -1.0, course_z, 5.0).to_vec(),
            Cible::Bord(axe, plus) => deux_touches(axe, if plus { 1.0 } else { -1.0 }, self.course_mm, 3.0).to_vec(),
            Cible::Trou => self.traverser(0),
        }
    }

    /// Les deux bords opposés d'un trou, l'un après l'autre.
    fn traverser(&self, axe: usize) -> Vec<Geste> {
        let mut v = deux_touches(axe, -1.0, self.course_mm, 1.0).to_vec();
        v.extend(deux_touches(axe, 1.0, 2.0 * self.course_mm, 1.0));
        v
    }

    /// Du dessus de la cale au côté `axe` : reculer hors de la pièce, descendre, palper, revenir.
    fn contourner(&self, axe: usize, dessus: f64) -> Vec<Geste> {
        let recul = self.depart[axe] - self.course_mm - self.outil_mm;
        let en = |v: f64| if axe == 0 { (Some(v), None) } else { (None, Some(v)) };
        let vers = |v: f64| {
            let (x, y) = en(v);
            Geste::Machine { x, y, z: None, feed: TRAJET }
        };
        let haut = |z: f64| Geste::Machine { x: None, y: None, z: Some(z), feed: 300.0 };
        let mut v = vec![vers(recul), haut(dessus - 5.0)];
        v.extend(deux_touches(axe, 1.0, self.course_mm + self.outil_mm, 3.0));
        v.extend([haut(dessus + 5.0), vers(self.depart[axe])]);
        v
    }

    /// Range les contacts et donne la suite des gestes (vide : fini).
    fn avancer(&mut self, pts: &[[f64; 3]], hauteur: f64) -> Vec<Geste> {
        let Some(&p) = pts.last() else { return Vec::new() };
        let bord = |axe: usize, sens: f64| p[axe] + sens * (self.outil_mm / 2.0 + self.cote_mm);
        let phase = self.phase;
        self.phase += 1;
        match (self.cible, phase) {
            (Cible::Dessus, _) => self.zero[2] = Some(p[2] - hauteur),
            (Cible::Bord(axe, plus), _) => self.zero[axe] = Some(bord(axe, if plus { 1.0 } else { -1.0 })),
            (Cible::Coin, 1) => {
                self.zero[2] = Some(p[2] - hauteur);
                (self.depart[0], self.depart[1], self.depart[2]) = (p[0], p[1], p[2]);
                return self.contourner(0, p[2]);
            }
            (Cible::Coin, 2) => {
                self.zero[0] = Some(bord(0, 1.0));
                return self.contourner(1, self.depart[2]);
            }
            (Cible::Coin, _) => self.zero[1] = Some(bord(1, 1.0)),
            (Cible::Trou, n) => {
                // deux touches par bord : la seconde et la quatrième comptent
                let axe = usize::from(n > 1);
                let milieu = (pts.get(1).map_or(p[axe], |a| a[axe]) + p[axe]) / 2.0;
                self.zero[axe] = Some(milieu);
                let mut v = vec![Geste::Machine { x: (axe == 0).then_some(milieu), y: (axe == 1).then_some(milieu), z: None, feed: 300.0 }];
                if axe == 0 {
                    v.extend(self.traverser(1));
                }
                return v;
            }
        }
        Vec::new()
    }

    fn fini(&self) -> bool {
        match self.cible {
            Cible::Dessus => self.zero[2].is_some(),
            Cible::Bord(axe, _) => self.zero[axe].is_some(),
            Cible::Coin => self.zero.iter().all(Option::is_some),
            Cible::Trou => self.zero[0].is_some() && self.zero[1].is_some(),
        }
    }
}

/// Ce que la fenêtre standard voit d'une procédure.
struct Vue<'a> {
    m: &'a mut Machines,
    proc: &'a mut Proc,
    pal: &'a Palette,
    req: &'a mut Vec<Request>,
}

impl Vue<'_> {
    /// Bouton qui fait bouger la machine : grisé tant qu'elle est occupée.
    fn agir(&self, ui: &mut Ui, st: &Style, texte: &str, si: bool) -> bool {
        champs::bouton(ui, st, texte, false, si && self.m.libre()).clicked()
    }

    /// Avant tout palpage sur une vraie machine, la sonde doit avoir été vue au moins une fois :
    /// une pince oubliée, et l'outil s'enfonce dans la cale.
    fn sonde_prete(&self, ui: &mut Ui, st: &Style) -> bool {
        if self.m.emulator || self.m.sonde_vue {
            champs::note(
                ui,
                st,
                t!("La machine descend lentement jusqu'au contact, remonte d'un millimètre et touche une seconde fois. La broche doit être arrêtée, la main près de l'arrêt."),
            );
            return true;
        }
        champs::alerte(
            ui,
            st,
            t!("Relier la pince à l'outil, puis toucher l'outil avec la sonde, à la main. Le palpage s'ouvre quand MakerCraft a vu ce contact."),
        );
        false
    }

    fn pas_a_pas(&mut self, ui: &mut Ui, st: &Style, pas: &[f64], xy: bool) {
        champs::groupe(ui, st, t!("Déplacer"), |ui| self.m.wizard_jog(ui, self.pal, pas, xy));
    }

    fn table_sue(&self, ui: &mut Ui, st: &Style) -> bool {
        let ok = self.m.reference == Reference::TableZero;
        if !ok {
            champs::alerte(ui, st, t!("Cette procédure se déplace sur toute la table : faire d'abord le zéro table."));
        }
        ok
    }

    /// Repères percés par la machine : `ou` en coordonnées table, à `prof` mm dans le martyr.
    fn percer(&mut self, ou: &[[f64; 2]], prof: f64, rpm: f64) {
        let o = self.m.table_origin;
        let haut = o[2] + 5.0;
        let mut v = vec![Geste::Machine { x: None, y: None, z: Some(haut), feed: 300.0 }, Geste::Attendre(3.0)];
        for p in ou {
            v.push(Geste::Machine { x: Some(o[0] + p[0]), y: Some(o[1] + p[1]), z: None, feed: TRAJET });
            v.push(Geste::Machine { x: None, y: None, z: Some(o[2] - prof), feed: 100.0 });
            v.push(Geste::Machine { x: None, y: None, z: Some(haut), feed: 300.0 });
        }
        if let Some(c) = &self.m.ctrl {
            c.spindle(true, rpm);
        }
        self.m.palper(&v);
        if let Some(c) = &self.m.ctrl {
            c.spindle(false, 0.0);
        }
        self.m.log(tf!("{} repère(s) percé(s) à {} mm dans le martyr", ou.len(), mm(prof)));
    }

    /// Validation d'un déplacement sans zéro valable, à la place du contenu.
    fn confirmer(&mut self, ui: &mut Ui, st: &Style) -> bool {
        let Some(Confirm::Jog { n, of, .. }) = self.m.confirm else { return false };
        champs::alerte(
            ui,
            st,
            &tf!(
                "La position machine n'est pas référencée : vérifier qu'il y a la place pour ce déplacement (validation {n} sur {of}, valable pour la séance)."
            ),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if champs::bouton(ui, st, t!("Valider"), true, true).clicked() {
                self.m.confirm_go();
            }
            if champs::bouton(ui, st, t!("Ne pas bouger"), false, true).clicked() {
                self.m.confirm = None;
            }
        });
        true
    }

    fn zero_table(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let can = self.m.libre() && self.m.rights().edit_fiche;
        match etape {
            "xy" => {
                self.pas_a_pas(ui, st, &[0.1, 1.0, 5.0], true);
                ui.horizontal(|ui| {
                    if champs::bouton(ui, st, t!("Retenir X et Y"), false, can).clicked() {
                        self.m.zero_validate_xy();
                    }
                    if let Some(ZeroStep::Z { xy }) = self.m.zero_step {
                        ui.label(tf!("Retenu : X {}, Y {} (machine)", unites::nombre(xy[0]), unites::nombre(xy[1])));
                    }
                });
            }
            "z" => {
                self.m.shim_row(ui);
                self.pas_a_pas(ui, st, &[0.1, 0.01], false);
                if champs::bouton(ui, st, t!("Prendre le zéro table"), false, can && matches!(self.m.zero_step, Some(ZeroStep::Z { .. }))).clicked() {
                    self.m.zero_validate_z(self.req);
                }
                if self.m.zero_step == Some(ZeroStep::Corners) {
                    champs::note(ui, st, t!("Zéro table pris."));
                }
            }
            _ => {
                let on = can && self.table_sue(ui, st);
                ui.horizontal_wrapped(|ui| {
                    for (name, at) in equip::check_corners(self.m.travel()) {
                        if champs::bouton(ui, st, name, false, on).clicked() {
                            self.m.zero_goto_corner(name, at);
                        }
                    }
                    if champs::bouton(ui, st, t!("Coin de départ"), false, on).clicked() {
                        self.m.zero_goto_corner(t!("de départ"), [0.0, 0.0]);
                    }
                });
            }
        }
    }

    fn entrees(&mut self, ui: &mut Ui, st: &Style) {
        let Proc::Entrees { vues, collees } = &*self.proc else { return };
        let e = &self.m.equipment;
        let lignes = [
            (t!("Sonde"), 'P', e.probe),
            (t!("Fin de course X"), 'X', e.limits[0]),
            (t!("Fin de course Y"), 'Y', e.limits[1]),
            (t!("Fin de course Z"), 'Z', e.limits[2]),
            (t!("Arrêt d'urgence"), ' ', e.estop),
        ];
        for (i, (nom, lettre, declare)) in lignes.into_iter().enumerate() {
            champs::ligne(ui, st, nom, |ui| {
                let actif = self.m.status.pins.contains(lettre) || (i == 4 && self.m.alarm.is_some());
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 7.0, if actif { st.accent } else { st.filet });
                let colle = collees.as_ref().is_some_and(|c| c.contains(lettre));
                let (t, c) = if colle {
                    (t!("déjà actif sans y toucher : contact inversé ou en court-circuit"), st.mauvais)
                } else if vues[i] {
                    ("vu", st.ok)
                } else if declare {
                    (t!("à actionner"), st.texte)
                } else {
                    (t!("absent de la fiche"), st.faible)
                };
                ui.colored_label(c, t);
            });
        }
        ui.add_space(6.0);
        champs::note(
            ui,
            st,
            t!("Actionner chaque contact à la main, une seconde au moins : la carte donne l'état de ses entrées deux fois par seconde. L'arrêt d'urgence peut aussi couper la carte ou la redémarrer ; dans ce cas la liaison tombe, et c'est bon signe."),
        );
    }

    fn laser(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let m = self.m.status.mpos;
        if etape == "repere" {
            let table = self.m.reference == Reference::TableZero;
            champs::note(
                ui,
                st,
                t!("Avec une fraise conique ou un foret fin, la machine perce cinq points en croix, espacés de 5 mm, à 0,5 mm de profondeur. Une chute vissée sur le martyr évite de le marquer."),
            );
            let rpm = self.m.rpm.min(self.m.rpm_max());
            let clic = self.agir(ui, st, t!("Percer la croix ici"), table);
            if !table {
                champs::note(ui, st, t!("Le perçage demande le zéro table. Sans lui, poser la pointe de l'outil sur un repère tracé au crayon."));
            }
            self.pas_a_pas(ui, st, &[0.1, 1.0, 5.0], true);
            if clic {
                let o = self.m.table_origin;
                let c = [m.x - o[0], m.y - o[1]];
                self.percer(&[[c[0] - 5.0, c[1]], [c[0] + 5.0, c[1]], [c[0], c[1] - 5.0], [c[0], c[1] + 5.0], c], 0.5, rpm);
                *self.proc = Proc::Laser { broche: Some([m.x, m.y]) };
            }
            if self.agir(ui, st, t!("L'outil est sur le repère"), true) {
                *self.proc = Proc::Laser { broche: Some([m.x, m.y]) };
            }
        } else {
            champs::alerte(
                ui,
                st,
                t!("Un laser croix à 5 mW est de classe 3R : ne jamais regarder le faisceau ni son reflet. En classe, il se manipule par le professeur."),
            );
            self.pas_a_pas(ui, st, &[0.1, 1.0, 5.0], true);
        }
        if let Proc::Laser { broche: Some(b) } = &*self.proc {
            champs::note(ui, st, &tf!("Repère retenu. Décalage actuel : X {}, Y {} mm", mm(b[0] - m.x), mm(b[1] - m.y)));
        }
    }

    fn pas(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let Proc::Pas { mut axe, mut distance, mut mesure } = *self.proc else { return };
        if etape == "bouger" {
            champs::ligne(ui, st, t!("Axe"), |ui| {
                for (i, a) in AXES.iter().enumerate() {
                    ui.selectable_value(&mut axe, i, *a);
                }
            });
            champs::ligne(ui, st, t!("Distance"), |ui| champs::nombre(ui, &mut distance, 5.0, 250.0, "mm"));
            champs::note(
                ui,
                st,
                t!("Avancer d'abord de 2 mm dans le même sens rattrape le jeu de la vis. Mesurer ensuite entre deux positions, au pied à coulisse ou au réglet, sur la plus grande distance possible."),
            );
            let sens = if axe == 2 { 1.0 } else { distance.signum() };
            let mut d = [0.0; 3];
            ui.horizontal(|ui| {
                if self.agir(ui, st, t!("Rattraper le jeu (2 mm)"), true) {
                    d[axe] = 2.0 * sens;
                }
                if self.agir(ui, st, &tf!("Avancer de {} mm", mm(distance)), true) {
                    d[axe] = distance * sens;
                }
            });
            if d != [0.0; 3] {
                mesure = distance;
                self.m.jog(d, false);
            }
        } else {
            champs::ligne(ui, st, t!("Distance demandée"), |ui| ui.label(tf!("{} mm sur {}", mm(distance), AXES[axe])));
            champs::ligne(ui, st, t!("Distance mesurée"), |ui| champs::nombre(ui, &mut mesure, 1.0, 300.0, "mm"));
            ui.add_space(6.0);
            let n = 100 + axe as u16;
            match self.m.pas_corriges(axe, distance, mesure) {
                Ok((avant, apres)) => champs::note(
                    ui,
                    st,
                    &tf!(
                        "${n} passe de {} à {} pas par mm. La valeur s'écrit dans la carte en terminant ; le zéro table sera à refaire.",
                        mm(avant),
                        mm(apres)
                    ),
                ),
                Err(e) => champs::alerte(ui, st, &e),
            }
        }
        *self.proc = Proc::Pas { axe, distance, mesure };
    }

    fn equerrage(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let Proc::Equerrage { mut prof, mut rpm, mut marge, mut mesures, mut ecrire } = *self.proc else { return };
        let [l, h] = rectangle(self.m.travel(), marge);
        if etape == "reperes" {
            champs::ligne(ui, st, t!("Marge au bord"), |ui| {
                for v in [20.0, 25.0] {
                    ui.selectable_value(&mut marge, v, unites::texte(format!("{v} mm")));
                }
            });
            let [l2, h2] = rectangle(self.m.travel(), marge);
            if (l2, h2) != (l, h) {
                let d = l2.hypot(h2);
                mesures = [l2, l2, h2, h2, d, d];
            }
            champs::ligne(ui, st, t!("Profondeur"), |ui| champs::nombre(ui, &mut prof, 0.2, 6.0, "mm"));
            champs::ligne(ui, st, t!("Broche"), |ui| champs::nombre(ui, &mut rpm, 1000.0, self.m.rpm_max(), t!("tr/min")));
            champs::note(
                ui,
                st,
                &tf!(
                    "Quatre coins d'un rectangle de {} x {} mm et son centre. Une fraise conique à 0,5 mm laisse des points fins. Un foret de 4 mm à 6 mm de profondeur accepte des goupilles, plus faciles à mesurer.",
                    mm(l2),
                    mm(h2)
                ),
            );
            let ok = self.table_sue(ui, st);
            if ok {
                champs::note(ui, st, t!("L'outil monté doit être celui du zéro table : la profondeur se compte depuis lui."));
            }
            if self.agir(ui, st, t!("Percer les cinq repères"), ok) {
                self.percer(&points(self.m.travel(), marge), prof, rpm);
            }
        } else if etape == "mesures" {
            let noms = [t!("Côté avant"), t!("Côté arrière"), t!("Côté gauche"), t!("Côté droit"), t!("Diagonale avant gauche"), t!("Diagonale avant droite")];
            for (nom, v) in noms.into_iter().zip(&mut mesures) {
                champs::ligne(ui, st, nom, |ui| champs::nombre(ui, v, 1.0, 5000.0, "mm"));
            }
            champs::note(ui, st, t!("La diagonale avant gauche part du coin avant gauche et rejoint l'arrière droit. Mesurer de centre à centre."));
        } else {
            let (k, sx, sy) = bilan_equerrage(&mesures, l, h);
            champs::ligne(ui, st, t!("Équerrage"), |ui| ui.label(tf!("Y dévie de {} mm vers X sur 100 mm", mm(k * 100.0))));
            champs::ligne(ui, st, t!("Longueur en X"), |ui| ui.label(tf!("{} mm pour {}", mm((mesures[0] + mesures[1]) / 2.0), unites::nombre(l))));
            champs::ligne(ui, st, t!("Longueur en Y"), |ui| ui.label(tf!("{} mm pour {}", mm((mesures[2] + mesures[3]) / 2.0), unites::nombre(h))));
            if k.abs() > correct::LIMITE {
                champs::alerte(
                    ui,
                    st,
                    t!("Un tel écart ne se corrige pas par le calcul : desserrer le portique, le remettre d'équerre, puis recommencer."),
                );
            } else {
                champs::note(
                    ui,
                    st,
                    t!("L'équerrage est corrigé dans chaque programme envoyé, sans toucher au fichier. L'interrupteur est dans la fiche de la machine."),
                );
            }
            if (sx - 1.0).abs() > 1e-4 || (sy - 1.0).abs() > 1e-4 {
                champs::coche(ui, st, &mut ecrire, t!("Corriger aussi les pas par mm ($100 et $101)"), t!("Ne pas toucher aux pas par mm"));
                if ecrire && self.m.valeur_reglage(100).is_none() {
                    champs::alerte(ui, st, t!("Les réglages de la carte n'ont pas été lus : les pas par mm ne seront pas corrigés."));
                }
            }
        }
        *self.proc = Proc::Equerrage { prof, rpm, marge, mesures, ecrire };
    }

    fn planeite(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let Proc::Planeite { mut marge, mut sonde, mut z, mut point } = *self.proc else { return };
        if etape == "reglages" {
            champs::ligne(ui, st, t!("Mesurer avec"), |ui| {
                ui.add_enabled_ui(self.m.equipment.probe, |ui| ui.selectable_value(&mut sonde, true, t!("La sonde")));
                ui.selectable_value(&mut sonde, false, t!("L'outil et une cale"));
            });
            let avant = marge;
            champs::ligne(ui, st, t!("Marge au bord"), |ui| {
                for v in [20.0, 25.0] {
                    ui.selectable_value(&mut marge, v, unites::texte(format!("{v} mm")));
                }
            });
            if (marge - avant).abs() > 1e-9 {
                (z, point) = ([None; 5], 0);
            }
            self.table_sue(ui, st);
            if !sonde {
                self.m.shim_row(ui);
            }
            champs::note(
                ui,
                st,
                t!("Un gabarit en L calé dans chaque coin, puis tourné de 90° au suivant, place la sonde toujours à la même distance des bords. Mesurer une première fois sur la table nue, puis avec le martyr, dit lequel des deux est en cause."),
            );
        } else if etape == "points" {
            let on = self.table_sue(ui, st) && self.m.equipment.probe_height_mm > 0.0;
            for (i, nom) in COINS.into_iter().enumerate() {
                champs::ligne(ui, st, t!(nom), |ui| {
                    ui.selectable_value(
                        &mut point,
                        i,
                        z[i].map_or_else(|| t!("à mesurer").to_owned(), |v| unites::texte(format!("{} mm", mm(v - self.m.table_origin[2])))),
                    );
                    if self.agir(ui, st, t!("Y aller"), on) {
                        point = i;
                        let (o, p) = (self.m.table_origin, points(self.m.travel(), marge)[i]);
                        let dessus = o[2] + DEGAGE + if sonde { self.m.equipment.probe_height_mm } else { 0.0 };
                        let haut = dessus.max(self.m.status.mpos.z);
                        self.m.palper(&[
                            Geste::Machine { x: None, y: None, z: Some(haut), feed: 300.0 },
                            Geste::Machine { x: Some(o[0] + p[0]), y: Some(o[1] + p[1]), z: None, feed: TRAJET },
                        ]);
                    }
                });
            }
            ui.add_space(4.0);
            if sonde {
                let pret = self.sonde_prete(ui, st);
                if self.agir(ui, st, &tf!("Palper : {}", t!(COINS[point]).to_lowercase()), pret) {
                    self.m.palper(&deux_touches(2, -1.0, DEGAGE + 10.0, DEGAGE));
                }
            } else {
                self.pas_a_pas(ui, st, &[1.0, 0.1, 0.01], false);
                if self.agir(ui, st, &tf!("Relever ici : {}", t!(COINS[point]).to_lowercase()), true) {
                    z[point] = Some(self.m.status.mpos.z - self.m.shim_mm);
                    point = z.iter().position(Option::is_none).unwrap_or(point);
                }
            }
        } else if let Some(b) = self.m.bilan_planeite(marge, &z) {
            champs::ligne(ui, st, t!("Du plus bas au plus haut"), |ui| ui.label(unites::texte(format!("{} mm", mm(b.ecart)))));
            champs::ligne(ui, st, t!("Pente"), |ui| ui.label(tf!("{} mm sur 100 mm en X, {} en Y", mm(b.pente[0] * 100.0), unites::nombre(b.pente[1] * 100.0))));
            champs::ligne(ui, st, t!("Reste après correction"), |ui| ui.label(unites::texte(format!("{} mm", mm(b.reste)))));
            if b.reste > 0.1 {
                champs::alerte(
                    ui,
                    st,
                    t!("Le martyr est creux ou bombé : aucune pente ne le corrige. Le surfacer sur 0,3 à 0,5 mm avec un parcours Surfaçage, puis mesurer de nouveau."),
                );
            } else if b.ecart > 0.05 {
                champs::note(
                    ui,
                    st,
                    t!("La pente sera suivie dans chaque programme envoyé. Après un surfaçage du martyr par cette machine, refaire la mesure : elle ramène la correction à zéro."),
                );
            } else {
                champs::note(ui, st, t!("Le martyr est plan à l'échelle de la machine, il n'y a rien à corriger."));
            }
        }
        // un palpage arrivé pendant cette image est rangé dans la procédure à la prochaine lecture
        *self.proc = Proc::Planeite { marge, sonde, z, point };
    }

    fn refaire_z(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let Proc::RefaireZ { sonde, contact } = self.proc else { return };
        match etape {
            "methode" => {
                ui.add_enabled_ui(self.m.equipment.probe, |ui| ui.selectable_value(sonde, true, t!("Avec la sonde de Z")));
                ui.selectable_value(sonde, false, t!("Avec une cale (papier ou lame)"));
                ui.add_space(6.0);
                champs::note(
                    ui,
                    st,
                    t!("Un outil neuf n'a jamais la même longueur que le précédent. Seul le Z change ici : X et Y restent ceux de la pièce."),
                );
            }
            "cale" => {
                self.m.shim_row(ui);
                self.pas_a_pas(ui, st, &[1.0, 0.1, 0.01], false);
            }
            _ => {
                let vu = *contact;
                champs::ligne(ui, st, t!("Hauteur de la sonde"), |ui| champs::nombre(ui, &mut self.m.equipment.probe_height_mm, 0.5, 60.0, "mm"));
                let pret = self.sonde_prete(ui, st);
                self.pas_a_pas(ui, st, &[0.1, 1.0, 5.0], true);
                if self.agir(ui, st, t!("Palper"), pret) {
                    self.m.palper(&deux_touches(2, -1.0, 20.0, 5.0));
                }
                if let Some(z) = vu {
                    champs::note(
                        ui,
                        st,
                        &tf!("Contact à Z {} (machine). Le dessus de la pièce est {} mm plus bas.", unites::nombre(z), mm(self.m.equipment.probe_height_mm)),
                    );
                }
            }
        }
    }

    fn piece(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let Proc::Piece(p) = &mut *self.proc else { return };
        if etape == "cible" {
            let avant = p.cible;
            for (c, nom) in Cible::TOUTES {
                ui.radio_value(&mut p.cible, c, t!(nom));
            }
            if p.cible != avant {
                (p.phase, p.zero) = (0, [None; 3]);
            }
            return;
        }
        if etape == "sonde" {
            if p.cible != Cible::Dessus {
                champs::ligne(ui, st, t!("Diamètre de l'outil"), |ui| champs::nombre(ui, &mut p.outil_mm, 0.1, 25.0, "mm"));
                champs::ligne(ui, st, t!("Course sur le côté"), |ui| champs::nombre(ui, &mut p.course_mm, 3.0, 40.0, "mm"));
            }
            if matches!(p.cible, Cible::Coin | Cible::Bord(..)) {
                champs::ligne(ui, st, t!("Épaisseur sur les côtés"), |ui| champs::nombre(ui, &mut p.cote_mm, 0.0, 30.0, "mm"));
                champs::note(
                    ui,
                    st,
                    t!("Épaisseur de la sonde entre l'outil et le bord de la pièce ; 0 si l'outil touche directement une pièce en métal reliée à la pince."),
                );
            }
            if matches!(p.cible, Cible::Dessus | Cible::Coin) {
                champs::ligne(ui, st, t!("Épaisseur en Z"), |ui| champs::nombre(ui, &mut self.m.equipment.probe_height_mm, 0.0, 60.0, "mm"));
            }
            champs::note(ui, st, t!("Une queue cylindrique ou un pion lisse donne une mesure plus juste que des dents de fraise."));
            return;
        }
        let (quoi, zero, fini) = (p.cible, p.zero, p.fini());
        champs::note(
            ui,
            st,
            match quoi {
                Cible::Dessus => t!("Sonde posée à plat sur la pièce, outil au-dessus."),
                Cible::Coin => {
                    t!("Sonde calée sur le coin avant gauche, outil au-dessus d'elle et à moins de 10 mm de ses deux bords. La machine palpe le dessus, puis passe à gauche, puis devant : dégager 25 mm de ces deux côtés.")
                }
                Cible::Trou => t!("Outil descendu dans le trou, à peu près au milieu. Il touche quatre fois la paroi et revient au centre."),
                Cible::Bord(..) => t!("Outil descendu à côté du bord, plus bas que le dessus de la pièce, à moins de la course choisie."),
            },
        );
        let pret = self.sonde_prete(ui, st);
        self.pas_a_pas(ui, st, &[0.1, 1.0, 5.0], true);
        if self.agir(ui, st, t!("Palper"), pret) {
            let m = self.m.status.mpos;
            if let Proc::Piece(p) = &mut *self.proc {
                let g = p.debut([m.x, m.y, m.z], 20.0);
                self.m.palper(&g);
            }
        }
        for (a, v) in AXES.iter().zip(zero) {
            if let Some(v) = v {
                champs::note(ui, st, &tf!("Zéro {a} trouvé à {} (machine)", mm(v)));
            }
        }
        if fini && self.m.attente.is_none() {
            champs::note(ui, st, t!("Terminer pose ce zéro ; les autres axes ne changent pas."));
        }
    }
}

/// Écart, pente et reste d'une mesure de planéité.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Planeite {
    ecart: f64,
    pente: [f64; 2],
    reste: f64,
}

/// Défaut d'équerrage, puis longueurs demandées sur mesurées en X et en Y.
fn bilan_equerrage(m: &[f64; 6], l: f64, h: f64) -> (f64, f64, f64) {
    let (lx, ly) = ((m[0] + m[1]) / 2.0, (m[2] + m[3]) / 2.0);
    let k = correct::equerrage(lx, ly, m[4], m[5]).unwrap_or(0.0);
    (if k.abs() < 1e-5 { 0.0 } else { k }, l / lx.max(1.0), h / ly.max(1.0))
}

impl Machines {
    fn valeur_reglage(&self, n: u16) -> Option<f64> {
        self.reglages.valeurs.get(&n).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.0)
    }

    /// Pas par mm d'un axe, avant et après la mesure.
    fn pas_corriges(&self, axe: usize, demande: f64, mesure: f64) -> Result<(f64, f64), String> {
        let avant =
            self.valeur_reglage(100 + axe as u16).ok_or(t!("Les réglages de la carte n'ont pas été lus : se connecter, puis rouvrir cette fenêtre."))?;
        let k = demande / mesure;
        if !(0.2..=5.0).contains(&k) {
            return Err(t!("Mesure trop éloignée de la distance demandée : vérifier l'axe et l'unité.").to_owned());
        }
        Ok((avant, avant * k))
    }

    fn bilan_planeite(&self, marge: f64, z: &[Option<f64>; 5]) -> Option<Planeite> {
        let pts: Vec<[f64; 3]> = points(self.travel(), marge).iter().zip(z).filter_map(|(p, z)| z.map(|z| [p[0], p[1], z])).collect();
        if pts.len() < 5 {
            return None;
        }
        let (pente, reste) = correct::plan(&pts)?;
        let (bas, haut) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[2]), b.max(p[2])));
        Some(Planeite { ecart: haut - bas, pente, reste })
    }

    /// Note l'endroit où le Z pièce vient d'être pris : la correction de pente part de là.
    pub(super) fn z_pris_ici(&mut self) {
        let m = self.status.mpos;
        self.z_pris = Some([m.x, m.y]);
        if let Some(p) = &mut self.pause_m0 {
            (p.bouge, p.z_refait) = (true, true);
        }
        // le décalage pièce qui va avec doit arriver avant l'envoi d'un programme
        if let Some(c) = &self.ctrl {
            c.read_position();
        }
    }
}

impl Assistant for Vue<'_> {
    fn titre(&self) -> String {
        match &*self.proc {
            Proc::RefaireZ { .. } => t!("Refaire le Z").to_owned(),
            Proc::Piece(_) => t!("Zéro pièce à la sonde").to_owned(),
            p => p.procedure().map_or_else(String::new, |p| p.label().to_owned()),
        }
    }

    fn etapes(&self) -> Vec<Etape> {
        let e = Etape::new;
        match &*self.proc {
            Proc::ZeroTable => vec![e("xy", t!("X et Y"), true), e("z", t!("Z à la cale"), true), e("coins", t!("Vérification"), true)],
            Proc::Entrees { .. } => vec![e("entrees", t!("Contacts"), true)],
            Proc::Laser { .. } => vec![e("repere", t!("Repère à l'outil"), true), e("laser", t!("Laser sur le repère"), true)],
            Proc::Pas { .. } => vec![e("bouger", t!("Déplacement"), true), e("mesurer", t!("Mesure"), true)],
            Proc::Equerrage { .. } => vec![e("reperes", t!("Repères"), true), e("mesures", t!("Mesures"), true), e("bilan", t!("Bilan"), true)],
            Proc::Planeite { .. } => vec![e("reglages", t!("Réglages"), true), e("points", t!("Cinq points"), true), e("bilan", t!("Bilan"), true)],
            Proc::Broche { .. } => vec![e("broche", t!("Comparateur"), true)],
            Proc::Sonde { .. } => vec![e("table", t!("Table à la cale"), true), e("palper", t!("Sonde"), true)],
            Proc::Jeu(_) => vec![e("jeu", t!("Comparateur"), true)],
            Proc::RefaireZ { sonde, .. } => vec![e("methode", t!("Méthode"), true), e("cale", t!("Cale"), !sonde), e("sonde", t!("Palpage"), *sonde)],
            Proc::Piece(_) => vec![e("cible", t!("Que chercher"), true), e("sonde", t!("Outil et sonde"), true), e("palper", t!("Palpage"), true)],
        }
    }

    fn consigne(&self, etape: &str) -> String {
        let laser = self.m.equipment.laser_cross;
        match (&*self.proc, etape) {
            (Proc::ZeroTable, "xy") if laser => t!("Amener le laser croix sur la croix gravée du coin avant gauche. Son décalage, réglé dans la fiche, est déduit."),
            (Proc::ZeroTable, "xy") => t!("Amener la pointe de l'outil juste au-dessus du coin avant gauche du martyr."),
            (Proc::ZeroTable, "z") => t!("Glisser la cale sous l'outil, descendre par pas de 0,1 puis 0,01 mm, et s'arrêter quand elle frotte légèrement."),
            (Proc::ZeroTable, _) => t!("Facultatif : l'outil remonte de 5 mm et va voir les autres coins. Un coin décalé signale un martyr de travers ou un défaut d'équerrage."),
            (Proc::Entrees { .. }, _) => t!("Actionner chaque contact, un par un, et regarder son voyant."),
            (Proc::Laser { .. }, "repere") => t!("La broche marque ou pointe un repère fin."),
            (Proc::Laser { .. }, _) => t!("Allumer le laser et amener sa croix sur ce même repère."),
            (Proc::Pas { .. }, "bouger") => t!("Faire parcourir à l'axe une distance connue."),
            (Proc::Pas { .. }, _) => t!("Donner la distance réellement parcourue."),
            (Proc::Equerrage { .. }, "reperes") => t!("La machine perce un rectangle dans le martyr."),
            (Proc::Equerrage { .. }, "mesures") => t!("Mesurer les quatre côtés et les deux diagonales."),
            (Proc::Equerrage { .. }, _) | (Proc::Planeite { .. }, "bilan") => t!("Ce que MakerCraft va retenir."),
            (Proc::Planeite { .. }, "reglages") => t!("Cinq hauteurs, aux quatre coins et au centre."),
            (Proc::Planeite { .. }, _) => t!("Aller à chaque point, poser la sonde ou la cale, et mesurer."),
            (Proc::Broche { .. }, _) => t!("Comparateur fixé à la broche arrêtée, touche sur la table. Tourner la broche à la main et noter l'écart d'un côté à l'autre."),
            (Proc::Sonde { .. }, "table") => t!("Poser l'outil sur la table avec une cale : c'est la hauteur de référence."),
            (Proc::Sonde { .. }, _) => t!("Poser la sonde au même endroit et la palper."),
            (Proc::Jeu(_), _) => t!("Comparateur sur la table, touche contre le porte-outil."),
            (Proc::RefaireZ { .. }, "methode") => t!("Outil changé : retrouver le dessus de la pièce."),
            (Proc::RefaireZ { .. }, "cale") => t!("Glisser la cale sous l'outil, descendre jusqu'à ce qu'elle frotte légèrement, puis terminer."),
            (Proc::RefaireZ { .. }, _) => t!("Poser la sonde sur la pièce, sous l'outil."),
            (Proc::Piece(_), "cible") => t!("Choisir ce que l'outil va toucher."),
            (Proc::Piece(_), "sonde") => t!("Les cotes de l'outil et de la sonde se déduisent du contact."),
            (Proc::Piece(_), _) => t!("Placer l'outil, puis palper."),
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        if !self.m.connected() && !matches!(self.proc, Proc::Broche { .. }) {
            champs::alerte(ui, st, t!("Se connecter à la machine, ou à l'émulateur pour s'entraîner."));
            ui.add_space(6.0);
        }
        if self.confirmer(ui, st) {
            return;
        }
        if let Some(s) = self.m.souci.clone() {
            champs::alerte(ui, st, &s);
            ui.horizontal(|ui| {
                if self.m.status.state == MachineState::Alarm
                    && self.m.rights().unlock
                    && champs::bouton(ui, st, t!("Déverrouiller"), false, true).clicked()
                {
                    self.m.command("machine.deverrouiller", self.req);
                }
            });
            ui.add_space(4.0);
        }
        if self.m.attente.is_some() {
            ui.horizontal(|ui| {
                ui.colored_label(st.accent, t!("Palpage en cours..."));
                if champs::bouton(ui, st, t!("Arrêter"), false, true).clicked() {
                    self.m.command("machine.arret", self.req);
                }
            });
        }
        match &mut *self.proc {
            Proc::ZeroTable => self.zero_table(ui, etape, st),
            Proc::Entrees { .. } => self.entrees(ui, st),
            Proc::Laser { .. } => self.laser(ui, etape, st),
            Proc::Pas { .. } => self.pas(ui, etape, st),
            Proc::Equerrage { .. } => self.equerrage(ui, etape, st),
            Proc::Planeite { .. } => self.planeite(ui, etape, st),
            Proc::Broche { diametre, ecarts } => {
                champs::ligne(ui, st, t!("Diamètre balayé"), |ui| champs::nombre(ui, diametre, 20.0, 400.0, "mm"));
                champs::ligne(ui, st, t!("Droite moins gauche"), |ui| champs::nombre(ui, &mut ecarts[0], -5.0, 5.0, "mm"));
                champs::ligne(ui, st, t!("Arrière moins avant"), |ui| champs::nombre(ui, &mut ecarts[1], -5.0, 5.0, "mm"));
                champs::note(
                    ui,
                    st,
                    &tf!(
                        "Soit {} mm en X et {} mm en Y pour 100 mm. Au-delà de 0,1 mm, un surfaçage laisse des marches : caler la broche avec du clinquant. Cette mesure est notée, elle ne se corrige pas par le calcul.",
                        mm(ecarts[0] / *diametre * 100.0),
                        mm(ecarts[1] / *diametre * 100.0)
                    ),
                );
            }
            Proc::Sonde { plateau, contact } => {
                let (p, c) = (*plateau, *contact);
                if etape == "table" {
                    self.m.shim_row(ui);
                    self.pas_a_pas(ui, st, &[1.0, 0.1, 0.01], true);
                    if self.agir(ui, st, t!("La cale frotte : retenir"), true) {
                        *self.proc = Proc::Sonde { plateau: Some(self.m.status.mpos.z - self.m.shim_mm), contact: None };
                    }
                    if let Some(p) = p {
                        champs::note(ui, st, &tf!("Table à Z {} (machine)", unites::nombre(p)));
                    }
                } else {
                    let pret = self.sonde_prete(ui, st);
                    self.pas_a_pas(ui, st, &[1.0, 5.0], false);
                    if self.agir(ui, st, t!("Palper"), pret && p.is_some()) {
                        self.m.palper(&deux_touches(2, -1.0, 20.0, 5.0));
                    }
                    if let (Some(p), Some(c)) = (p, c) {
                        champs::note(
                            ui,
                            st,
                            &tf!("Hauteur mesurée : {} mm ; la fiche disait {} mm.", mm(c - p), mm(self.m.equipment.probe_height_mm)),
                        );
                    }
                }
            }
            Proc::Jeu(jeu) => {
                for (a, v) in AXES.iter().zip(jeu.iter_mut()) {
                    champs::ligne(ui, st, &tf!("Jeu en {a}"), |ui| champs::nombre(ui, v, 0.0, 2.0, "mm"));
                }
                champs::groupe(ui, st, t!("Aller et retour"), |ui| {
                    for (i, a) in AXES.iter().enumerate() {
                        ui.horizontal(|ui| {
                            for (texte, v) in
                                [(tf!("{a} : avancer de 5"), 5.0), (t!("avancer de 1").to_owned(), 1.0), (t!("revenir de 1").to_owned(), -1.0)]
                            {
                                if self.agir(ui, st, &texte, true) {
                                    let mut d = [0.0; 3];
                                    d[i] = v;
                                    self.m.jog(d, false);
                                }
                            }
                        });
                    }
                });
                champs::note(
                    ui,
                    st,
                    t!("Avancer de 5 mm, mettre le comparateur à zéro, avancer de 1 mm, puis revenir de 1 mm. L'écart lu est le jeu. Grbl ne le compense pas ; la fenêtre d'écriture du .nc propose d'aborder les trous et les plongées toujours du même côté."),
                );
            }
            Proc::RefaireZ { .. } => self.refaire_z(ui, etape, st),
            Proc::Piece(_) => self.piece(ui, etape, st),
        }
    }

    fn a_illustration(&self, etape: &str) -> bool {
        matches!((&*self.proc, etape), (Proc::Planeite { .. }, "points" | "bilan") | (Proc::Equerrage { .. }, _))
    }

    /// Le rectangle de mesure vu de dessus : points et hauteurs, ou côtés et diagonales.
    fn illustration(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let (marge, z) = match &*self.proc {
            Proc::Planeite { marge, z, .. } => (*marge, Some(*z)),
            Proc::Equerrage { marge, .. } => (*marge, None),
            _ => return,
        };
        let pts = points(self.m.travel(), marge);
        let zone = equip::table_zone(self.m.travel());
        let r = ui.available_rect_before_wrap().shrink(10.0);
        let k = (f64::from(r.width()) / zone[0].max(1.0)).min(f64::from(r.height()) / zone[1].max(1.0));
        let table = egui::Rect::from_center_size(r.center(), vec2((zone[0] * k) as f32, (zone[1] * k) as f32));
        let en = |p: [f64; 2]| pos2(table.left() + (p[0] * k) as f32, table.bottom() - (p[1] * k) as f32);
        let p = ui.painter();
        p.rect_stroke(table, egui::CornerRadius::same(4), Stroke::new(1.0, st.discret), egui::StrokeKind::Inside);
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0), (0, 2), (1, 3)] {
            p.line_segment([en(pts[a]), en(pts[b])], Stroke::new(1.0, st.filet));
        }
        for (i, q) in pts.iter().enumerate() {
            let fait = z.is_none_or(|z| z[i].is_some());
            p.circle_filled(en(*q), 5.0, if fait { st.accent } else { st.discret });
            if let Some(v) = z.and_then(|z| z[i]) {
                let sous = if i < 2 { vec2(0.0, -14.0) } else { vec2(0.0, 14.0) };
                p.text(en(*q) + sous, Align2::CENTER_CENTER, unites::nombre(v - self.m.table_origin[2]), FontId::proportional(11.5), st.texte);
            }
        }
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        if self.m.attente.is_some() {
            return Some(t!("Palpage en cours").to_owned());
        }
        let t = match (&*self.proc, etape) {
            (Proc::ZeroTable, "xy") if matches!(self.m.zero_step, Some(ZeroStep::Xy) | None) => t!("Retenir d'abord X et Y"),
            (Proc::ZeroTable, "z") if self.m.zero_step != Some(ZeroStep::Corners) => t!("Prendre d'abord le zéro table"),
            (Proc::Laser { broche: None }, "repere") => t!("Marquer ou pointer d'abord le repère"),
            (Proc::Pas { distance, mesure, axe }, "mesurer") if self.m.pas_corriges(*axe, *distance, *mesure).is_err() => t!("Mesure inutilisable"),
            (Proc::Planeite { .. }, "reglages") if self.m.reference != Reference::TableZero => t!("Faire d'abord le zéro table"),
            (Proc::Planeite { z, .. }, "points") if z.iter().any(Option::is_none) => t!("Il manque des points"),
            (Proc::Sonde { plateau: None, .. }, "table") => t!("Retenir d'abord la hauteur de la table"),
            (Proc::Sonde { contact: None, .. }, "palper") => t!("Palper d'abord la sonde"),
            (Proc::RefaireZ { contact: None, .. }, "sonde") => t!("Palper d'abord"),
            (Proc::RefaireZ { .. }, "cale") if !self.m.libre() => t!("Machine occupée ou déconnectée"),
            (Proc::Piece(p), "palper") if !p.fini() => t!("Palper d'abord"),
            _ => return None,
        };
        Some(t.to_owned())
    }

    fn aide(&self, _etape: &str) -> Aide {
        let texte = match &*self.proc {
            Proc::ZeroTable => {
                t!("Le zéro table dit à MakerCraft où se trouve la broche par rapport au martyr. Il vaut pour la séance et se perd après une alarme, un arrêt ou une coupure.")
            }
            Proc::Entrees { .. } => {
                t!("Un contact qui ne s'allume jamais est mal relié ou mal déclaré. Un contact toujours allumé est inversé : voir $5 (fins de course) et $6 (sonde).")
            }
            Proc::Laser { .. } => t!("Le laser croix sert à viser. Il est fixé à côté de la broche ; cette procédure mesure l'écart entre les deux."),
            Proc::Pas { .. } => {
                t!("Une vis qui avance de 8 mm par tour, un moteur de 200 pas et des micropas donnent un nombre de pas par mm. S'il est faux, toutes les cotes le sont dans la même proportion.")
            }
            Proc::Equerrage { .. } => t!("Les deux diagonales d'un vrai rectangle sont égales. Leur différence donne l'angle entre X et Y."),
            Proc::Planeite { .. } => t!("Sur un martyr en pente, une gravure de 0,2 mm disparaît d'un côté et devient trop profonde de l'autre."),
            Proc::Broche { .. } => t!("Une broche penchée laisse des marches quand on surface, et des trous légèrement de travers."),
            Proc::Sonde { .. } => t!("Une erreur sur la hauteur de la sonde se retrouve telle quelle dans la profondeur de toutes les pièces."),
            Proc::Jeu(_) => t!("Quand un axe change de sens, la vis tourne un peu avant d'entraîner la table : c'est le jeu."),
            Proc::RefaireZ { .. } => t!("À faire à chaque changement d'outil. Si le dessus de la pièce a été usiné, prendre le Z sur une zone intacte."),
            Proc::Piece(_) => {
                t!("Au contact, l'outil ferme un circuit électrique et la carte arrête l'axe. MakerCraft déduit le rayon de l'outil et l'épaisseur de la sonde.")
            }
        };
        Aide { texte: texte.to_owned(), page: Some(crate::aide::url("machines.calibrage")) }
    }

    fn libelle_fin(&self) -> String {
        match &*self.proc {
            Proc::RefaireZ { .. } => t!("Valider le Z"),
            Proc::Piece(_) => t!("Poser le zéro"),
            Proc::ZeroTable => t!("Terminer"),
            Proc::Pas { .. } => t!("Écrire dans la carte"),
            _ => t!("Enregistrer"),
        }
        .to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        let droit = self.m.rights().edit_fiche;
        if !droit && self.proc.procedure().is_some() {
            return Err(t!("Réservé au professeur").to_owned());
        }
        let m = self.m.status.mpos;
        match self.proc.clone() {
            Proc::ZeroTable => {}
            Proc::Entrees { vues, collees } => {
                let noms = ["sonde", t!("fin de course X"), t!("fin de course Y"), t!("fin de course Z"), t!("arrêt d'urgence")];
                let vus: Vec<&str> = noms.iter().zip(vues).filter_map(|(n, v)| v.then_some(*n)).collect();
                let mut t = if vus.is_empty() { t!("aucun contact vu").to_owned() } else { tf!("vus : {}", vus.join(", ")) };
                if let Some(c) = collees.filter(|c| !c.is_empty()) {
                    t.push_str(&tf!(" ; toujours actifs : {c}"));
                }
                self.m.noter_mesure(Procedure::Inputs, t, None, self.req);
            }
            Proc::Laser { broche } => {
                let b = broche.ok_or(t!("Repère manquant"))?;
                let d = [b[0] - m.x, b[1] - m.y];
                self.m.equipment.laser_offset_mm = d;
                self.m.equipment.laser_cross = true;
                self.m.noter_mesure(Procedure::LaserOffset, unites::texte(format!("X {} mm, Y {} mm", mm(d[0]), mm(d[1]))), None, self.req);
            }
            Proc::Pas { axe, distance, mesure } => {
                let (avant, apres) = self.m.pas_corriges(axe, distance, mesure)?;
                if !self.m.libre() {
                    return Err(t!("Machine occupée ou déconnectée").to_owned());
                }
                self.m.reglage_ecrire(100 + axe as u16, &format!("{apres:.3}"));
                self.m.lose_reference(t!("pas par mm changés"));
                let t = tf!("{} : {} mm mesurés pour {}", AXES[axe], mm(mesure), unites::nombre(distance));
                self.m.noter_mesure(Procedure::StepsPerMm, t, Some(tf!("${} de {} à {}", 100 + axe, mm(avant), mm(apres))), self.req);
            }
            Proc::Equerrage { marge, mesures, ecrire, .. } => {
                let [l, h] = rectangle(self.m.travel(), marge);
                let (k, sx, sy) = bilan_equerrage(&mesures, l, h);
                let faisable = k.abs() <= correct::LIMITE;
                self.m.equipment.skew = if faisable { k } else { 0.0 };
                let mut fixe = Vec::new();
                if faisable && k != 0.0 {
                    fixe.push(tf!("{} mm sur 100 mm à l'envoi", mm(k * 100.0)));
                }
                if ecrire && self.m.libre() {
                    for (i, s) in [sx, sy].into_iter().enumerate() {
                        if let Some(v) = self.m.valeur_reglage(100 + i as u16).filter(|_| (0.8..1.25).contains(&s) && (s - 1.0).abs() > 1e-4) {
                            self.m.reglage_ecrire(100 + i as u16, &format!("{:.3}", v * s));
                            fixe.push(format!("${} à {}", 100 + i, mm(v * s)));
                            self.m.lose_reference(t!("pas par mm changés"));
                        }
                    }
                }
                let t = tf!("Y dévie de {} mm sur 100 mm, diagonales {} et {} mm", mm(k * 100.0), mm(mesures[4]), mm(mesures[5]));
                self.m.noter_mesure(Procedure::Squareness, t, (!fixe.is_empty()).then(|| fixe.join(", ")), self.req);
            }
            Proc::Planeite { marge, z, .. } => {
                let b = self.m.bilan_planeite(marge, &z).ok_or(t!("Il manque des points"))?;
                let utile = b.ecart > 0.05 && b.pente.iter().all(|p| p.abs() <= correct::LIMITE);
                self.m.equipment.slope = if utile { b.pente } else { [0.0; 2] };
                let t = tf!("{} mm du plus bas au plus haut, {} mm hors pente", mm(b.ecart), mm(b.reste));
                let c =
                    utile.then(|| tf!("pente de {} mm en X et {} mm en Y sur 100 mm à l'envoi", mm(b.pente[0] * 100.0), mm(b.pente[1] * 100.0)));
                self.m.noter_mesure(Procedure::Flatness, t, c, self.req);
            }
            Proc::Broche { diametre, ecarts } => {
                let t = tf!("X {} mm, Y {} mm sur un cercle de {} mm", mm(ecarts[0]), mm(ecarts[1]), mm(diametre));
                self.m.noter_mesure(Procedure::SpindleSquare, t, None, self.req);
            }
            Proc::Sonde { plateau, contact } => {
                let (p, c) = plateau.zip(contact).ok_or(t!("Mesure incomplète"))?;
                let h = c - p;
                if !(0.2..=80.0).contains(&h) {
                    return Err(tf!("Hauteur invraisemblable : {} mm", mm(h)));
                }
                self.m.equipment.probe_height_mm = (h * 1000.0).round() / 1000.0;
                self.m.noter_mesure(Procedure::ProbeHeight, unites::texte(format!("{} mm", mm(h))), None, self.req);
            }
            Proc::Jeu(j) => {
                let t = tf!("X {} mm, Y {} mm, Z {} mm au comparateur", mm(j[0]), mm(j[1]), mm(j[2]));
                self.m.noter_mesure(Procedure::Backlash, t, None, self.req);
            }
            Proc::RefaireZ { sonde, contact } => {
                let c = self.m.ctrl.as_ref().ok_or(t!("Machine déconnectée"))?;
                let comment = if sonde {
                    let z = contact.ok_or(t!("Palper d'abord"))? - self.m.equipment.probe_height_mm;
                    c.set_work_origin(None, None, Some(z));
                    tf!("sonde de {} mm déduite", mm(self.m.equipment.probe_height_mm))
                } else {
                    c.set_work_z(self.m.shim_mm);
                    tf!("cale de {} mm déduite", mm(self.m.shim_mm))
                };
                self.m.z_pris_ici();
                self.m.log(tf!("Z refait : dessus de la pièce = Z0 ({comment}), X et Y gardés"));
            }
            Proc::Piece(p) => {
                let c = self.m.ctrl.as_ref().ok_or(t!("Machine déconnectée"))?;
                let [x, y, z] = p.zero;
                c.set_work_origin(x, y, z);
                if z.is_some() {
                    self.m.z_pris = Some([p.depart[0], p.depart[1]]);
                }
                let t: Vec<String> = AXES.iter().zip(p.zero).filter_map(|(a, v)| v.map(|v| format!("{a} {}", unites::nombre(v)))).collect();
                self.m.log(tf!("Zéro pièce posé à la sonde : {} (machine)", t.join(", ")));
            }
        }
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(if self.etapes().len() == 1 { 640.0 } else { 900.0 }, 600.0)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::Run;
    use super::*;

    fn attendre(m: &mut Machines, quoi: impl Fn(&Machines) -> bool) {
        let ctx = egui::Context::default();
        for _ in 0..400 {
            m.poll(&ctx);
            if quoi(m) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("rien vu : {:?} {:?}", m.status, m.log.back());
    }

    fn connectee() -> Machines {
        let mut m = Machines::default();
        assert!(m.connect().is_ok());
        attendre(&mut m, Machines::libre);
        m
    }

    /// Termine la procédure ouverte comme le ferait le bouton du pied.
    fn terminer(m: &mut Machines, etape: &str) {
        let Some(mut o) = m.proc.take() else { panic!("fermée") };
        let pal = crate::theme::DARK;
        let mut req = Vec::new();
        let mut v = Vue { m, proc: &mut o.proc, pal: &pal, req: &mut req };
        assert_eq!(v.bloque(etape), None);
        assert_eq!(v.terminer(), Ok(()));
    }

    fn aller(m: &mut Machines, x: f64, y: f64, z: f64) {
        m.palper(&[Geste::Machine { x: Some(x), y: Some(y), z: Some(z), feed: TRAJET }]);
        attendre(m, |m| (m.status.mpos.x - x).abs() + (m.status.mpos.y - y).abs() + (m.status.mpos.z - z).abs() < 1e-3 && m.libre());
    }

    #[test]
    fn redoing_z_with_the_probe_keeps_x_and_y() {
        let mut m = connectee();
        m.equipment.probe = true;
        m.equipment.probe_height_mm = 19.5;
        aller(&mut m, 10.0, 0.0, -15.0);
        m.command("machine.zero", &mut Vec::new());
        m.ouvrir_refaire_z();
        m.palper(&deux_touches(2, -1.0, 20.0, 5.0));
        attendre(&mut m, |m| m.attente.is_none());
        terminer(&mut m, "sonde");
        // table à -29,99 sous X 10 ; la sonde fait 19,5 mm
        attendre(&mut m, |m| (m.status.wco.z + 49.49).abs() < 0.011);
        assert!((m.status.wco.x - 10.0).abs() < 1e-9 && m.status.wco.y.abs() < 1e-9);
        m.disconnect();
    }

    #[test]
    fn the_corner_of_the_block_is_found() {
        let mut m = connectee();
        m.equipment.probe_height_mm = 0.0;
        aller(&mut m, 45.0, 46.0, -10.0);
        m.ouvrir_piece();
        let Some(Ouverte { proc: Proc::Piece(p), .. }) = &mut m.proc else { panic!("pièce") };
        // l'émulateur touche avec un outil sans épaisseur
        (p.cible, p.outil_mm) = (Cible::Coin, 0.0);
        let g = p.debut([45.0, 46.0, -10.0], 20.0);
        m.palper(&g);
        attendre(&mut m, |m| matches!(&m.proc, Some(Ouverte { proc: Proc::Piece(p), .. }) if p.fini()));
        terminer(&mut m, "palper");
        attendre(&mut m, |m| {
            let w = &m.status.wco;
            (w.x - 40.0).abs() < 0.011 && (w.y - 40.0).abs() < 0.011 && (w.z + 20.0).abs() < 0.011
        });
        m.disconnect();
    }

    #[test]
    fn the_centre_of_a_hole_is_found_from_anywhere_inside() {
        let mut m = connectee();
        aller(&mut m, 62.0, 67.0, -25.0);
        m.ouvrir_piece();
        let Some(Ouverte { proc: Proc::Piece(p), .. }) = &mut m.proc else { panic!("pièce") };
        p.cible = Cible::Trou;
        let g = p.debut([62.0, 67.0, -25.0], 20.0);
        m.palper(&g);
        attendre(&mut m, |m| matches!(&m.proc, Some(Ouverte { proc: Proc::Piece(p), .. }) if p.fini()));
        let Some(Ouverte { proc: Proc::Piece(p), .. }) = &m.proc else { panic!("pièce") };
        assert!(p.zero[0].is_some_and(|x| (x - 65.0).abs() < 0.02) && p.zero[1].is_some_and(|y| (y - 65.0).abs() < 0.02), "{:?}", p.zero);
        assert_eq!(p.zero[2], None);
        m.disconnect();
    }

    #[test]
    fn a_probe_that_touches_nothing_gives_up() {
        let mut m = connectee();
        m.reference = Reference::TableZero;
        m.ouvrir_refaire_z();
        m.palper(&deux_touches(2, -1.0, 5.0, 5.0));
        attendre(&mut m, |m| m.attente.is_none() && m.status.state == MachineState::Alarm);
        assert!(m.souci.as_ref().is_some_and(|s| s.contains("abandonné")));
        assert_eq!(m.reference, Reference::TableZero, "la carte sait toujours où elle est");
        m.command("machine.deverrouiller", &mut Vec::new());
        attendre(&mut m, Machines::libre);
        m.disconnect();
    }

    #[test]
    fn five_points_give_the_slope_and_the_program_follows_it() {
        let mut m = connectee();
        m.equipment.probe = true;
        m.table_origin = [0.0, 0.0, -30.0];
        m.reference = Reference::TableZero;
        m.ouvrir_procedure(Procedure::Flatness);
        for p in points(m.travel(), 20.0) {
            aller(&mut m, p[0], p[1], -15.0);
            m.palper(&deux_touches(2, -1.0, 20.0, 10.0));
            attendre(&mut m, |m| m.attente.is_none());
        }
        terminer(&mut m, "bilan");
        let s = m.equipment.slope;
        assert!((s[0] - 0.001).abs() < 1e-4 && (s[1] + 0.0005).abs() < 1e-4, "{s:?}");
        assert!(m.equipment.corrections_available());
        let f = std::env::temp_dir().join("makercraft-test-pente.nc");
        let _ = std::fs::write(&f, "G21 G90\nG0 X0 Y0 Z5\nG1 Z0 F300\nG1 X100 F600\nM2\n");
        assert!(m.load_program(&f).is_ok());
        attendre(&mut m, Machines::libre);
        m.command("machine.zero", &mut Vec::new());
        attendre(&mut m, |m| m.status.wpos.z.abs() < 1e-9 && m.status.wpos.x.abs() < 1e-9);
        m.start();
        attendre(&mut m, |m| m.run == Run::Finished && m.status.wpos.x > 99.0);
        assert_eq!((m.progress.acked, m.progress.total), (5, 5));
        assert!((m.status.wpos.z - 0.1).abs() < 0.011, "{:?}", m.status.wpos);
        m.disconnect();
    }

    #[test]
    fn measured_steps_and_squareness() {
        let mut m = connectee();
        m.reglages_lire();
        attendre(&mut m, |m| m.reglages.valeurs.contains_key(&132));
        assert_eq!(m.pas_corriges(0, 100.0, 98.0).map(|v| (v.1 * 1000.0).round()), Ok(255_102.0));
        assert!(m.pas_corriges(0, 100.0, 1.0).is_err());
        m.ouvrir_procedure(Procedure::StepsPerMm);
        if let Some(o) = &mut m.proc {
            o.proc = Proc::Pas { axe: 1, distance: 100.0, mesure: 98.0 };
        }
        terminer(&mut m, "mesurer");
        assert_eq!(m.reglages.valeurs.get(&101).map(String::as_str), Some("255.102"));
        assert_eq!(rectangle([300.0, 180.0, 45.0], 20.0), [260.0, 140.0]);
        assert_eq!(rectangle([300.0, 180.0, 45.0], 25.0), [250.0, 130.0]);
        let droit = 260.0_f64.hypot(140.0);
        let (k, sx, sy) = bilan_equerrage(&[260.0, 260.0, 140.0, 140.0, droit, droit], 260.0, 140.0);
        assert_eq!((k, sx, sy), (0.0, 1.0, 1.0));
        assert!(bilan_equerrage(&[260.0, 260.0, 140.0, 140.0, droit + 0.5, droit - 0.5], 260.0, 140.0).0 > 0.003);
        m.disconnect();
    }

    #[test]
    fn every_window_draws_all_its_steps() {
        let ctx = egui::Context::default();
        crate::theme::setup_fonts(&ctx);
        let pal = crate::theme::DARK;
        let mut m = Machines::default();
        let mut tout: Vec<Proc> = Procedure::ALL.iter().map(|p| Proc::calibrage(*p, &m)).collect();
        m.ouvrir_piece();
        tout.extend(m.proc.take().map(|o| o.proc));
        tout.push(Proc::RefaireZ { sonde: true, contact: Some(-3.0) });
        for mut proc in tout {
            let mut req = Vec::new();
            let mut v = Vue { m: &mut m, proc: &mut proc, pal: &pal, req: &mut req };
            for e in v.etapes().iter().filter(|e| e.active) {
                assert!(!v.consigne(e.id).is_empty() && !v.titre().is_empty() && !v.aide(e.id).texte.is_empty());
                let mut sortie = ctx.run_ui(egui::RawInput::default(), |ui| {
                    v.contenu(ui, e.id, &Style::SOMBRE);
                    if v.a_illustration(e.id) {
                        v.illustration(ui, e.id, &Style::SOMBRE);
                    }
                });
                sortie.textures_delta.clear();
            }
        }
    }
}
