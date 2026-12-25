//! Fenêtre d'avant l'écriture du programme (t299) : ce qui va être écrit, les contrôles rangés par
//! gravité, puis la liste à cocher. La même fenêtre sert avant l'envoi à l'atelier Machines.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui::{self, RichText, Sense, Ui, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_c2d::Contour;
use makercraft_cam::gcode::{Dialect, Extension, Iso, num};
use makercraft_cam::job::{Job, Trial};
use makercraft_cam::{Park, gcode, sim};
use makercraft_mkc::Project;

use super::panels::duration;
use super::securite::{self, Controle, Niveau, References};
use super::{Cnc, Request};
use crate::aide;
use crate::fichiers_charly::Lecteur;
use crate::icons::{self, Icon};

/// Comment le programme est joué.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Piece,
    Vide,
    Mousse,
}

/// Position de fin de programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fin {
    Derriere,
    Zero,
}

/// Matière que doivent laisser autour d'elles les passes accélérées (mm), et leur avance (mm/min ;
/// la carte la ramène à ce que la machine sait faire).
const MARGE_VIDE: f64 = 0.4;
const AVANCE_VIDE: f64 = 2000.0;

pub(super) struct Ecriture {
    project: Project,
    job: Job,
    calques: Vec<(String, Vec<Contour>)>,
    refs: References,
    /// Parcours du travail : rang dans le projet, nom, outil, coché.
    parcours: Vec<(usize, String, String, bool)>,
    pub envoi: bool,
    dialecte: Dialect,
    eleve: bool,
    /// Sortie `.pcb` confiée à l'Interface Charly, avec ou sans le brut dans l'en-tête.
    pcb: bool,
    entete: bool,
    lecteur: Option<Lecteur>,
    un_par_outil: bool,
    /// Envoi d'un seul outil à la fois : lequel.
    outil: usize,
    mode: Mode,
    /// Relevé du passage à vide, épaisseur de la mousse (mm).
    releve: f64,
    mousse: f64,
    fin: Fin,
    pub nom: String,
    sortie: f64,
    controles: Vec<Controle>,
    /// Déplacements rapides dans la matière : le rejeu se fait à part, il peut être long.
    rejeu: Option<Receiver<Vec<Controle>>>,
    rapides: Vec<Controle>,
    /// Le rejeu n'a pas pu aller au bout.
    rejeu_perdu: bool,
    lu: bool,
    /// Accélérer les passes qui ne coupent rien (t277).
    vide: bool,
    a_cocher: Vec<(String, bool)>,
}

/// Finesses proposées pour les petits segments : écart ajouté au tracé, écart affiché (mm).
const FINESSES: [(f64, f64); 4] = [(0.0, 0.01), (0.02, 0.02), (0.05, 0.05), (0.1, 0.1)];

impl Ecriture {
    pub fn new(project: Project, job: Job, calques: Vec<(String, Vec<Contour>)>, refs: References, nom: String) -> Self {
        let mut parcours: Vec<(usize, String, String, bool)> = Vec::new();
        for g in &job.groups {
            for o in &g.ops {
                if !parcours.iter().any(|p| p.0 == o.path) {
                    parcours.push((o.path, o.name.clone(), tf!("T{}  Ø {} mm", g.tool.number, num(g.tool.diameter)), true));
                }
            }
        }
        let (tx, rx) = channel();
        let copie = job.clone();
        let lance = std::thread::Builder::new().name("controle-matiere".into()).spawn(move || {
            let mut s = sim::Simulation::new(&copie);
            s.avancer(usize::MAX, usize::MAX);
            let _ = tx.send(securite::rapides(&s, &copie));
        });
        let fond = profondeur(&job);
        let mut e = Self {
            un_par_outil: job.groups.len() > 1,
            project,
            job,
            calques,
            refs,
            parcours,
            envoi: false,
            dialecte: Dialect::Grbl,
            eleve: false,
            pcb: false,
            entete: false,
            lecteur: None,
            outil: 0,
            mode: Mode::Piece,
            releve: 10.0,
            mousse: (fond + 5.0).ceil().max(20.0),
            fin: Fin::Derriere,
            nom,
            sortie: securite::SORTIE,
            controles: Vec::new(),
            rejeu: lance.is_ok().then_some(rx),
            rejeu_perdu: false,
            rapides: Vec::new(),
            lu: false,
            vide: true,
            a_cocher: Vec::new(),
        };
        e.controler();
        e
    }

    /// Unité retenue pour cette machine : G20 (pouces) ou G21 (mm). La carte IMC4 d'Isel reste en mm.
    pub fn en_pouces(mut self, pouces: bool) -> Self {
        self.job.pouces = pouces && self.choix_pouces();
        self
    }

    /// Courbes retenues pour cette machine : `None` pour les arcs, sinon la finesse des segments (mm).
    pub fn en_segments(mut self, finesse: Option<f64>) -> Self {
        self.job.arcs = finesse.is_none();
        self.job.finesse = finesse.unwrap_or_default();
        self
    }

    /// Arcs ou petits segments : cette sortie en tient-elle compte ?
    fn choix_courbes(&self) -> bool {
        self.dialecte != Dialect::Ncp && !self.pcb
    }

    /// L'unité du programme se choisit-elle pour cette sortie ?
    fn choix_pouces(&self) -> bool {
        let imc = self.project.machine.controller.to_lowercase().contains("imc");
        !imc && matches!(self.dialecte, Dialect::Grbl | Dialect::Iso(_))
    }

    pub fn vers(mut self, envoi: bool, dialecte: Dialect, eleve: bool) -> Self {
        (self.envoi, self.dialecte, self.eleve) = (envoi, dialecte, eleve);
        // GPilote change d'outil lui-même : un seul fichier
        self.un_par_outil &= !dialecte.charly();
        self
    }

    fn controler(&mut self) {
        self.controles = securite::controler(&self.project, &self.job, &self.calques, &self.refs, self.sortie);
        let ponts = self.project.toolpaths.iter().any(|t| t.enabled && t.kind.is_cutout() && t.tabs.enabled);
        let avant = std::mem::take(&mut self.a_cocher);
        self.a_cocher = securite::liste_a_cocher(&self.project, self.sortie, ponts)
            .into_iter()
            .map(|t| (t.clone(), avant.iter().any(|(a, on)| *a == t && *on)))
            .collect();
        self.lu = false;
    }

    fn relever(&mut self) {
        let Some(rx) = &self.rejeu else { return };
        match rx.try_recv() {
            Ok(v) => (self.rapides, self.rejeu) = (v, None),
            Err(TryRecvError::Disconnected) => (self.rejeu, self.rejeu_perdu) = (None, true),
            Err(TryRecvError::Empty) => {}
        }
    }

    fn coche(&self, rang: usize) -> bool {
        self.parcours.iter().any(|p| p.0 == rang && p.3)
    }

    /// Contrôles qui concernent ce qui va être écrit.
    fn retenus(&self) -> Vec<&Controle> {
        let mut v: Vec<&Controle> = self.rapides.iter().chain(&self.controles).filter(|c| c.parcours.is_none_or(|i| self.coche(i))).collect();
        v.sort_by_key(|c| c.niveau);
        v
    }

    /// Le travail tel qu'il sera écrit.
    fn travail(&self) -> Job {
        let mut j = self.job.only(|i| self.coche(i));
        j.trial = match self.mode {
            Mode::Piece => Trial::None,
            Mode::Vide => Trial::Dry(self.releve),
            Mode::Mousse => Trial::Foam(self.mousse),
        };
        if self.fin == Fin::Zero {
            j.park = Park::Work { x: 0.0, y: 0.0 };
        }
        j
    }

    /// Passes dans le vide accélérées, sur la vraie pièce seulement : un essai garde ses avances.
    fn accelere(&self, j: Job) -> Job {
        if self.vide && self.mode == Mode::Piece { makercraft_cam::sim::accelerer(&j, MARGE_VIDE, AVANCE_VIDE).0 } else { j }
    }

    /// Ce qui distingue le nom d'un fichier d'essai.
    fn essai(&self) -> &'static str {
        match self.mode {
            Mode::Piece => "",
            Mode::Vide => t!(" - a vide"),
            Mode::Mousse => t!(" - essai mousse"),
        }
    }

    /// Fichiers à écrire : nom et contenu.
    pub fn fichiers(&self) -> Vec<(String, Vec<u8>)> {
        let job = self.travail();
        let ext = self.dialecte.extension();
        let (nom, essai) = (gcode_nom(&self.nom), self.essai());
        if !self.un_par_outil || job.groups.len() < 2 {
            let t = gcode::write_bytes(&self.accelere(job), None, self.dialecte);
            return t.map(|t| (format!("{nom}{essai}.{ext}"), t)).into_iter().collect();
        }
        // chaque fichier peut être lancé seul : il ne compte que sur ce qu'il enlève lui-même
        let un = |i: usize| {
            let mut seul = job.clone();
            seul.groups = vec![job.groups[i].clone()];
            let mut tout = job.clone();
            if let Some(g) = self.accelere(seul).groups.pop() {
                tout.groups[i] = g;
            }
            gcode::write_bytes(&tout, Some(i), self.dialecte).map(|t| (format!("{nom} - {} - T{}{essai}.{ext}", i + 1, job.groups[i].tool.number), t))
        };
        if self.envoi { un(self.outil.min(job.groups.len() - 1)).into_iter().collect() } else { (0..job.groups.len()).filter_map(un).collect() }
    }

    /// Langue du fichier (t088, t163), retenue pour cette machine. L'envoi reste en Grbl, que
    /// l'atelier Machines traduit au besoin.
    fn format(&mut self, ui: &mut Ui, st: &Style) {
        if self.envoi {
            return;
        }
        if self.dialecte.charly() {
            self.format_charly(ui, st);
            return;
        }
        champs::ligne(ui, st, t!("Format"), |ui| {
            egui::ComboBox::from_id_salt("ecriture-format").width(280.0).selected_text(self.dialecte.label()).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.dialecte, Dialect::Grbl, Dialect::Grbl.label());
                ui.selectable_value(&mut self.dialecte, Dialect::Ncp, Dialect::Ncp.label());
                if ui.selectable_label(matches!(self.dialecte, Dialect::Iso(_)), Dialect::Iso(Iso::default()).label()).clicked() {
                    self.dialecte = Dialect::Iso(Iso::default());
                }
            });
        });
        match &mut self.dialecte {
            Dialect::Iso(i) => {
                champs::ligne(ui, st, t!("Extension"), |ui| {
                    egui::ComboBox::from_id_salt("ecriture-extension").width(90.0).selected_text(format!(".{}", i.extension.texte())).show_ui(ui, |ui| {
                        for e in Extension::TOUTES {
                            ui.selectable_value(&mut i.extension, e, format!(".{}", e.texte()));
                        }
                    });
                });
                champs::ligne(ui, st, t!("Changeur d'outils"), |ui| champs::coche(ui, st, &mut i.changeur, "T M6", t!("Pause M0")));
                champs::ligne(ui, st, t!("Attente G4 P"), |ui| champs::coche(ui, st, &mut i.attente_ms, t!("En millisecondes"), t!("En secondes")));
                champs::ligne(ui, st, t!("Fin"), |ui| champs::coche(ui, st, &mut i.m30, "M30", "M2"));
                champs::ligne(ui, st, t!("Lignes"), |ui| {
                    ui.checkbox(&mut i.numeros, t!("numérotées"));
                    ui.checkbox(&mut i.commentaires, t!("commentaires"));
                    ui.checkbox(&mut i.crlf, t!("fins de ligne Windows"));
                });
                i.arcs = self.job.arcs;
                champs::note(ui, st, t!("Ces réglages se trouvent dans la notice de la commande numérique. Ils sont retenus pour cette machine."));
            }
            Dialect::Ncp => champs::alerte(
                ui,
                st,
                t!("Pour les logiciels Isel, Remote et ProNC. Sortie écrite d'après le format, jamais essayée sur une machine : premier passage à vide."),
            ),
            _ => {}
        }
    }

    /// GPilote lit l'ISO et son propre format (t314), que l'Interface Charly écrit.
    fn format_charly(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Format"), |ui| {
            ui.selectable_value(&mut self.pcb, false, t!("ISO (.iso)"));
            ui.add_enabled_ui(self.lecteur.is_some(), |ui| ui.selectable_value(&mut self.pcb, true, t!("GPilote (.pcb)")))
                .response
                .on_disabled_hover_text(t!("Avec l'Interface Charly 0.2 ou plus récente, à installer dans Options > Machines"));
        });
        if self.pcb {
            champs::ligne(ui, st, t!("Brut et matière"), |ui| champs::coche(ui, st, &mut self.entete, t!("Écrits dans l'en-tête"), t!("À saisir dans GPilote")));
            champs::alerte(
                ui,
                st,
                t!("Format relevé sur deux fichiers d'exemple, jamais ouvert dans GPilote : commencer par son mode « Test sans robot ». Z0 est sur le dessus du brut."),
            );
        }
    }

    fn choix(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, t!("Parcours"), |ui| {
            for (_, nom, outil, on) in &mut self.parcours {
                ui.horizontal(|ui| {
                    ui.checkbox(on, nom.as_str());
                    ui.label(RichText::new(outil.as_str()).size(12.5).color(st.faible));
                });
            }
        });
        let job = self.travail();
        champs::groupe(ui, st, t!("Fichier"), |ui| {
            champs::ligne(ui, st, t!("Nom"), |ui| champs::texte(ui, &mut self.nom, t!("nom du programme"), 260.0));
            self.format(ui, st);
            if job.groups.len() > 1 && !self.dialecte.charly() {
                champs::ligne(ui, st, t!("Changement d'outil"), |ui| {
                    champs::coche(
                        ui,
                        st,
                        &mut self.un_par_outil,
                        t!("Un fichier par outil, zéro Z refait entre deux"),
                        if self.dialecte.changeur() { t!("Un seul fichier, T M6 aux changements") } else { t!("Un seul fichier, avec une pause") },
                    )
                });
                if !self.un_par_outil && self.dialecte == Dialect::Grbl {
                    champs::alerte(
                        ui,
                        st,
                        t!("Envoyé par MakerCraft, le programme laisse refaire le Z à chaque pause M0. Avec un autre logiciel d'envoi, toutes les fraises doivent sortir de la même longueur."),
                    );
                }
                if self.un_par_outil && self.envoi {
                    champs::ligne(ui, st, t!("Outil à envoyer"), |ui| {
                        self.outil = self.outil.min(job.groups.len() - 1);
                        let nom = |i: usize| {
                            job.groups
                                .get(i)
                                .map_or_else(String::new, |g| tf!("{} sur {} : T{} {}", i + 1, job.groups.len(), g.tool.number, makercraft_langue::banque(&g.tool.name)))
                        };
                        egui::ComboBox::from_id_salt("ecriture-outil").width(280.0).selected_text(nom(self.outil)).show_ui(ui, |ui| {
                            for i in 0..job.groups.len() {
                                ui.selectable_value(&mut self.outil, i, nom(i));
                            }
                        });
                    });
                }
            }
            if self.choix_pouces() {
                champs::ligne(ui, st, t!("Unité du programme"), |ui| {
                    ui.selectable_value(&mut self.job.pouces, false, t!("Millimètres (G21)"));
                    ui.selectable_value(&mut self.job.pouces, true, t!("Pouces (G20)"));
                });
                if self.job.pouces {
                    champs::note(ui, st, t!("Coordonnées et avances écrites en pouces. Le choix est retenu pour cette machine, il ne dépend pas de l'unité d'affichage."));
                }
            }
            if self.choix_courbes() {
                champs::ligne(ui, st, t!("Courbes"), |ui| champs::coche(ui, st, &mut self.job.arcs, t!("Arcs G2 / G3"), t!("Petits segments G1")));
                if !self.job.arcs {
                    champs::ligne(ui, st, t!("Finesse des segments"), |ui| {
                        for (v, mm) in FINESSES {
                            ui.selectable_value(&mut self.job.finesse, v, tf!("{} mm", num(mm)));
                        }
                    });
                    champs::note(ui, st, t!("Écart permis avec la courbe. Plus il est grand, plus le fichier est court ; 0,01 mm est le tracé le plus fidèle. Retenu pour cette machine."));
                }
            }
            champs::ligne(ui, st, t!("Jeu des vis"), |ui| {
                let mut on = self.job.approach > 0.0;
                if champs::coche(ui, st, &mut on, t!("Plongées abordées toujours du même côté"), t!("Déplacements au plus court")).changed() {
                    self.job.approach = if on { 1.0 } else { 0.0 };
                }
            });
            champs::ligne(ui, st, t!("Passes dans le vide"), |ui| {
                champs::coche(ui, st, &mut self.vide, t!("Accélérées là où tout est déjà enlevé"), t!("À l'avance de coupe"))
            });
            champs::ligne(ui, st, t!("Fin du programme"), |ui| {
                ui.selectable_value(&mut self.fin, Fin::Derriere, t!("Derrière le brut"));
                ui.selectable_value(&mut self.fin, Fin::Zero, t!("Au zéro pièce"));
            });
        });
        champs::groupe(ui, st, t!("Comment le jouer"), |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.mode, Mode::Piece, t!("Sur la pièce"));
                ui.selectable_value(&mut self.mode, Mode::Vide, t!("À vide, au-dessus"));
                ui.selectable_value(&mut self.mode, Mode::Mousse, t!("Dans une mousse"));
            });
            match self.mode {
                Mode::Piece => {
                    champs::note(
                        ui,
                        st,
                        t!("Nouvelle matière, nouvelle fraise ou avance jamais essayée : commencer par un passage à vide, ou par une mousse posée sur le brut."),
                    );
                }
                Mode::Vide => {
                    champs::ligne(ui, st, t!("Relevé de"), |ui| champs::nombre(ui, &mut self.releve, 1.0, 50.0, "mm"));
                    champs::note(
                        ui,
                        st,
                        t!("Broche arrêtée, le programme entier passe au-dessus. La fraise descend sous le dessus du brut si le relevé est plus petit que la profondeur."),
                    );
                }
                Mode::Mousse => {
                    champs::ligne(ui, st, t!("Épaisseur de la mousse"), |ui| champs::nombre(ui, &mut self.mousse, 1.0, 100.0, "mm"));
                    champs::note(
                        ui,
                        st,
                        t!("Mousse ou polystyrène extrudé posé et fixé sur le brut. Le zéro Z reste pris sur le brut, le programme est relevé de l'épaisseur de la mousse."),
                    );
                }
            }
        });
        let s: f64 = job.groups.iter().map(|g| g.stats(job.heights).seconds).sum();
        let taille = securite::etendue(&job)
            .map_or_else(String::new, |(a, b)| tf!(", déplacements sur {} x {} mm", num((b.x - a.x).round()), num((b.y - a.y).round())));
        champs::note(
            ui,
            st,
            &tf!("Durée estimée {}, {} outil(s), {} mm de profondeur au plus{taille}.", duration(s), job.groups.len(), num(profondeur(&job))),
        );
    }

    fn liste_controles(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Sortie de la fraise sous la pince"), |ui| {
            let r = champs::nombre(ui, &mut self.sortie, 3.0, 80.0, "mm");
            if r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus()) {
                self.controler();
            }
        });
        if self.rejeu.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                champs::note(ui, st, t!("Recherche des déplacements rapides dans la matière..."));
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.rejeu_perdu {
            champs::alerte(ui, st, t!("Les déplacements rapides n'ont pas pu être contrôlés : regarder la simulation avant de lancer."));
        }
        let v: Vec<Controle> = self.retenus().into_iter().cloned().collect();
        for (n, titre) in [(Niveau::Bloquant, t!("Pourrait abîmer la machine")), (Niveau::Corriger, t!("À corriger")), (Niveau::Lire, t!("À lire"))] {
            if !v.iter().any(|c| c.niveau == n) {
                continue;
            }
            champs::groupe(ui, st, titre, |ui| {
                for c in v.iter().filter(|c| c.niveau == n) {
                    controle(ui, st, c);
                }
            });
        }
        let pire = v.first().map(|c| c.niveau);
        match pire {
            None if self.rejeu.is_none() => {
                champs::note(ui, st, t!("Aucune remarque."));
            }
            Some(Niveau::Corriger) if !self.eleve => {
                ui.checkbox(&mut self.lu, t!("J'ai lu ces remarques et j'assume de lancer quand même"));
            }
            Some(Niveau::Lire) => {
                ui.checkbox(&mut self.lu, t!("J'ai lu ces remarques"));
            }
            _ => {}
        }
    }
}

/// Un contrôle : icône de gravité, texte et remède.
fn controle(ui: &mut Ui, st: &Style, c: &Controle) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        let (i, coul) = match c.niveau {
            Niveau::Bloquant => (Icon::Stop, st.mauvais),
            Niveau::Corriger => (Icon::Error, st.mauvais),
            Niveau::Lire => (Icon::Warn, st.alerte),
        };
        icons::paint(ui.painter(), r, i, coul);
        ui.vertical(|ui| {
            ui.add(egui::Label::new(RichText::new(&c.texte).size(13.5).color(st.texte)).wrap());
            if !c.remede.is_empty() {
                champs::note(ui, st, &c.remede);
            }
        });
    });
}

fn profondeur(job: &Job) -> f64 {
    -securite::etendue(job).map_or(0.0, |(a, _)| a.z.min(0.0))
}

/// Nom de fichier proposé : sans accents, que la carte SD ou l'écran d'une machine lit parfois mal
/// (t377), et sans les signes refusés par Windows.
pub(super) fn gcode_nom(s: &str) -> String {
    let n: String = gcode::ascii(s.trim()).chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    if n.is_empty() { "projet".to_owned() } else { n }
}

impl Assistant for Ecriture {
    fn titre(&self) -> String {
        if self.envoi { t!("Avant d'envoyer à la machine") } else { t!("Avant d'écrire le programme") }.to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("programme", t!("Programme"), true), Etape::new("controles", t!("Contrôles"), true), Etape::new("liste", t!("Avant de lancer"), true)]
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "programme" => t!("Ce qui sera écrit : un parcours décoché reste dans le projet, il n'est pas usiné cette fois."),
            "controles" => t!("Une remarque rouge avec un panneau d'arrêt empêche d'écrire le programme."),
            _ => t!("À vérifier devant la machine, juste avant d'appuyer sur Démarrer."),
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        self.relever();
        match etape {
            "programme" => self.choix(ui, st),
            "controles" => self.liste_controles(ui, st),
            _ => {
                if let Some(p) = securite::poussieres(&self.project.stock.material) {
                    champs::alerte(ui, st, &tf!("{} Aspirateur de classe {} au moins.", p.danger, p.classe));
                    ui.add_space(6.0);
                }
                for (t, on) in &mut self.a_cocher {
                    ui.checkbox(on, t.as_str());
                }
            }
        }
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        match etape {
            "programme" => {
                if !self.parcours.iter().any(|p| p.3) {
                    return Some(t!("Aucun parcours coché").to_owned());
                }
                (self.mode == Mode::Mousse && self.mousse < profondeur(&self.travail()))
                    .then(|| t!("La mousse est plus mince que la profondeur usinée").to_owned())
            }
            "controles" => {
                if self.rejeu.is_some() {
                    return Some(t!("Contrôle de la matière en cours").to_owned());
                }
                match self.retenus().first().map(|c| c.niveau) {
                    Some(Niveau::Bloquant) => Some(t!("Une remarque bloque le programme").to_owned()),
                    Some(Niveau::Corriger) if self.eleve => Some(t!("À corriger avant de continuer, ou à voir avec le professeur").to_owned()),
                    Some(_) if !self.lu => Some(t!("Cocher la case après avoir lu les remarques").to_owned()),
                    _ => None,
                }
            }
            // un fichier peut s'écrire loin de la machine : la liste ne retient que l'envoi
            _ => (self.envoi && self.a_cocher.iter().any(|(_, on)| !on)).then(|| t!("Tout cocher avant l'envoi").to_owned()),
        }
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: t!("Les contrôles comparent le programme à la machine, au brut posé sur la table, aux brides et à la banque d'outils. Ils ne voient pas ce qui n'est pas déclaré dans le projet.").to_owned(),
            page: Some(aide::url("cnc.usinage")),
        }
    }

    fn libelle_fin(&self) -> String {
        if self.envoi { t!("Vers Machines") } else { t!("Écrire...") }.to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        // les étapes précédentes ont pu changer après coup
        ["programme", "controles"].into_iter().find_map(|e| self.bloque(e)).map_or(Ok(()), Err)
    }
}

impl Cnc {
    /// Contrôles du projet affiché, pour l'étape Simulation ; refaits quand quelque chose change.
    pub(super) fn controles(&mut self) -> Vec<Controle> {
        let cle = self.cle();
        let a_jour = self.parcours_a_jour();
        if let Some((k, fini, v)) = &self.controles_faits
            && *k == cle
            && (*fini || !a_jour)
        {
            return v.clone();
        }
        let job = self.apercu().job.clone();
        let (project, calques) = self.projet_deplie();
        let refs = self.tooldb().map(|db| References::lire(db, &project)).unwrap_or_default();
        let v = securite::controler(&project, &job, &calques, &refs, securite::SORTIE);
        self.controles_faits = Some((cle, a_jour, v.clone()));
        v
    }

    /// Zones plus étroites que la fraise, pour la vue 2D ; refaites avec les contrôles.
    pub(super) fn zones_etroites(&mut self) -> Vec<securite::Etroit> {
        let cle = self.cle();
        if let Some((k, v)) = &self.etroits_faits
            && *k == cle
        {
            return v.clone();
        }
        let a_jour = self.parcours_a_jour();
        let (project, calques) = self.projet_deplie();
        let v = securite::zones_etroites(&project, &calques);
        // les pièces des autres fichiers n'arrivent qu'avec le calcul
        if a_jour || self.project.grid.externes.is_empty() {
            self.etroits_faits = Some((cle, v.clone()));
        }
        v
    }

    pub(super) fn ouvrir_ecriture(&mut self, envoi: bool, dialecte: Dialect, req: &mut Vec<Request>) {
        let job = self.job().clone();
        if job.groups.is_empty() {
            req.push(Request::Status(t!("Aucun parcours actif : rien à écrire").into()));
            return;
        }
        let (project, calques) = self.projet_deplie();
        let refs = self.tooldb().map(|db| References::lire(db, &project)).unwrap_or_default();
        let nom = self.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "projet".to_owned(), |s| s.to_string_lossy().into_owned());
        let nom = if project.setup_count() > 1 { tf!("{nom} - montage {}", project.setup + 1) } else { nom };
        let retenu = self.sorties.get(&project.machine.name).copied();
        let dialecte = if envoi || dialecte != Dialect::Grbl { dialecte } else { retenu.unwrap_or_default() };
        let machine = project.machine.name.clone();
        let en_pouces = self.sorties_pouces.contains(&machine);
        let mut e = Ecriture::new(project, job, calques, refs, nom).vers(envoi, dialecte, self.eleve).en_pouces(en_pouces).en_segments(self.sorties_segments.get(&machine).copied());
        e.lecteur.clone_from(&self.lecteur);
        self.ouvrir(super::fenetres::Ouverte::Ecriture(Box::new(e)), "cnc-ecriture");
    }

    /// Écrit ce que la fenêtre a préparé.
    pub(super) fn ecrire(&mut self, e: &Ecriture, req: &mut Vec<Request>) {
        if e.pcb {
            self.ecrire_pcb(e, req);
            return;
        }
        let fichiers = e.fichiers();
        let Some(premier) = fichiers.first() else { return };
        let dossier = self.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
        let charly = e.dialecte.charly();
        let machine = self.project.machine.name.clone();
        if !e.envoi && !charly && self.sorties.get(&machine).copied().unwrap_or_default() != e.dialecte {
            self.sorties.insert(machine, e.dialecte);
            req.push(Request::Sorties(self.sorties.clone()));
        }
        let machine = &self.project.machine.name;
        if e.choix_pouces() && self.sorties_pouces.contains(machine) != e.job.pouces {
            if e.job.pouces {
                self.sorties_pouces.insert(machine.clone());
            } else {
                self.sorties_pouces.remove(machine);
            }
            req.push(Request::SortiesPouces(self.sorties_pouces.clone()));
        }
        let segments = (!e.job.arcs).then_some(e.job.finesse);
        if e.choix_courbes() && self.sorties_segments.get(machine).copied() != segments {
            match segments {
                Some(f) => self.sorties_segments.insert(machine.clone(), f),
                None => self.sorties_segments.remove(machine),
            };
            req.push(Request::SortiesSegments(self.sorties_segments.clone()));
        }
        let ou: Vec<PathBuf> = if e.envoi {
            vec![std::env::temp_dir().join(format!("{}.{}", makercraft_cam::ext::file_stem_safe(&gcode_nom(&e.nom)), e.dialecte.extension()))]
        } else if fichiers.len() == 1 {
            let (titre, filtre) = if charly { (t!("Écrire l'ISO pour GPilote (Charly)"), "ISO GPilote") } else if e.dialecte == Dialect::Ncp { (t!("Écrire le NCP pour Isel"), t!("Isel NCP")) } else { (t!("Écrire le G-code"), t!("G-code")) };
            let mut d = rfd::FileDialog::new().set_title(titre).add_filter(filtre, &[e.dialecte.extension()]).set_file_name(&premier.0);
            if let Some(dir) = &dossier {
                d = d.set_directory(dir);
            }
            d.save_file().into_iter().collect()
        } else {
            let mut d = rfd::FileDialog::new().set_title(tf!("Dossier des {} fichiers", fichiers.len()));
            if let Some(dir) = &dossier {
                d = d.set_directory(dir);
            }
            let v: Vec<PathBuf> = d.pick_folder().map(|dir| fichiers.iter().map(|f| dir.join(&f.0)).collect()).unwrap_or_default();
            let deja = v.iter().filter(|p| p.exists()).count();
            if deja > 0 && !remplacer(deja) {
                return;
            }
            v
        };
        let Some(chemin) = ou.first().cloned() else { return };
        let r = ou
            .iter()
            .zip(&fichiers)
            .try_for_each(|(p, (_, texte))| std::fs::write(p, texte).map_err(|x| format!("{} : {x}", p.display())))
            .map(|()| chemin);
        match &r {
            Ok(p) if e.envoi => req.push(Request::SendProgram(p.clone())),
            Ok(p) if ou.len() > 1 => req.push(Request::Status(tf!("{} fichiers écrits, à lancer dans l'ordre : {}", ou.len(), p.display()))),
            Ok(p) => req.push(Request::Status(tf!("Programme écrit : {}", p.display()))),
            Err(x) => req.push(Request::Status(tf!("Échec : {x}"))),
        }
        self.written = Some(r);
    }

    /// Le `.pcb` de GPilote, écrit par l'Interface Charly.
    fn ecrire_pcb(&mut self, e: &Ecriture, req: &mut Vec<Request>) {
        let Some(l) = &e.lecteur else { return };
        let mut d = rfd::FileDialog::new()
            .set_title(t!("Écrire le .pcb pour GPilote (Charly)"))
            .add_filter("GPilote", &["pcb"])
            .set_file_name(format!("{}{}.pcb", gcode_nom(&e.nom), e.essai()));
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return };
        let r = l.ecrire(&p, &e.accelere(e.travail()), e.entete).map(|()| p);
        req.push(Request::Status(match &r {
            Ok(p) => tf!("Programme écrit : {}", p.display()),
            Err(x) => tf!("Échec : {x}"),
        }));
        self.written = Some(r);
    }
}

fn remplacer(n: usize) -> bool {
    let r = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(t!("Remplacer les fichiers"))
        .set_description(tf!("{n} fichier(s) du même nom existe(nt) déjà dans ce dossier. Les remplacer ?"))
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    r == rfd::MessageDialogResult::Yes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_name_has_no_accents() {
        assert_eq!(gcode_nom(" Porte-clés Zoé n°3 "), "Porte-cles Zoe n deg3");
        assert_eq!(gcode_nom("Pièce « test » : 1/2 ?"), "Piece _ test _ _ 1_2 _");
        assert_eq!(gcode_nom(""), "projet");
    }
}
