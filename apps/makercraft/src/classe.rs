//! Usage en classe : passage en mode prof par mot de passe (t101), fenêtre du prof (élèves, file
//! d'attente, journal, réglages : t104, t167), remise du travail par l'élève (t013, t167) et
//! validation du prof avant d'usiner (t103).
//!
//! Dès qu'un mot de passe est posé sur le poste, MakerCraft s'ouvre en mode élève, quel que soit
//! le mode écrit dans les préférences. Le prof peut suspendre cette protection avec son mot de
//! passe, pour revenir au mode maker sans rien effacer.

use std::path::PathBuf;

use eframe::egui::{self, Key, RichText, ScrollArea, Ui, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Fenetre, Issue, Style, champs};
use makercraft_classe::acces::{self, Acces, Cle, Essais};
use makercraft_classe::depot::{Depot, FICHE};
use makercraft_classe::eleves::{Liste, texte_csv};
use makercraft_classe::journal::{self, Action, Journal, Ligne};
use makercraft_classe::passage::{Etat, File};
use makercraft_classe::stockage::{A_REPRENDRE, DEPOTS, Remise, VALIDES};
use makercraft_classe::{date_fr, maintenant};

use crate::espace::{Connexion, ReglagesEspace, Tache, dire, recevoir};
use crate::prefs::{Mode, Prefs};
use crate::theme::{self, Palette};

/// Session Windows en cours.
pub fn session() -> String {
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default().to_lowercase()
}

fn poste() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "poste".into())
}

/// Dossier du prof : liste des élèves et file d'attente, chiffrées.
fn dossier() -> PathBuf {
    Prefs::dir().join("classe")
}

/// Dossier commun du poste. Les tests n'y touchent pas.
fn dossier_commun() -> PathBuf {
    if cfg!(test) { Prefs::dir().join("commun") } else { acces::dossier_du_poste() }
}

/// Ce que l'application donne d'un projet à remettre.
#[derive(Debug, Clone, Default)]
pub struct Travail {
    pub contenu: Vec<u8>,
    pub depot: Depot,
}

/// Ce que l'application doit faire après l'affichage.
#[derive(Debug, Default)]
pub struct Retour {
    pub ouvrir: Option<PathBuf>,
    /// Le prof a validé : lancer le programme chargé.
    pub lancer: bool,
    pub dire: Option<String>,
    /// Préférences changées (espace, durée du journal).
    pub enregistrer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pour {
    Creer,
    Prof,
    Lancer,
    /// Suspendre la protection du poste et revenir au mode maker.
    Maker,
}

/// Protection du poste par le mot de passe du prof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protection {
    Aucune,
    Posee,
    /// Posée, puis suspendue par le prof pour revenir au mode maker.
    Suspendue,
}

/// Saisie du mot de passe.
struct Demande {
    pour: Pour,
    mot: String,
    encore: String,
    message: String,
    tache: Tache<Result<(Option<Acces>, Cle), String>>,
    focus: bool,
}

pub struct Classe {
    fichier: PathBuf,
    acces: Option<Acces>,
    /// Le fichier existe mais ne se lit pas : le poste reste en mode élève.
    souci: Option<String>,
    essais: Essais,
    cle: Option<Cle>,
    /// Dernier geste vu (temps d'egui).
    geste: f64,
    demande: Option<Demande>,
    prof: Option<(Prof, Fenetre)>,
    remise: Option<(Envoi, Fenetre)>,
}

impl Default for Classe {
    fn default() -> Self {
        Self::du_dossier(dossier_commun())
    }
}

fn fichier_essais() -> PathBuf {
    dossier().join("essais.json")
}

fn style(pal: &Palette) -> &'static Style {
    if pal.dark { &Style::SOMBRE } else { &Style::CLAIR }
}

impl Classe {
    fn du_dossier(d: PathBuf) -> Self {
        let fichier = d.join(acces::FICHIER);
        let (acces, souci) = match Acces::lire(&fichier) {
            Ok(a) => (a, None),
            Err(e) => (None, Some(e)),
        };
        let essais = std::fs::read_to_string(fichier_essais()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { fichier, acces, souci, essais, cle: None, geste: 0.0, demande: None, prof: None, remise: None }
    }

    /// Un mot de passe protège ce poste.
    pub fn verrou(&self) -> bool {
        self.protection() == Protection::Posee
    }

    pub fn protection(&self) -> Protection {
        match &self.acces {
            Some(a) if a.suspendu => Protection::Suspendue,
            None if self.souci.is_none() => Protection::Aucune,
            _ => Protection::Posee,
        }
    }

    /// Mode à appliquer, d'après le mot de passe et les préférences.
    pub fn mode(&self, p: &Prefs) -> Mode {
        if self.verrou() {
            if self.cle.is_some() { Mode::Prof } else { Mode::Eleve }
        } else if p.maker_seul {
            Mode::Maker
        } else {
            p.mode
        }
    }

    /// L'élève peut remettre son travail depuis ce poste.
    pub fn remise_possible(&self) -> bool {
        self.acces.as_ref().is_some_and(|a| a.remise().is_some())
    }

    /// Dossier commun des modèles préparés par le prof.
    pub fn modeles(&self) -> Option<PathBuf> {
        self.acces.as_ref().map(|a| a.dossier_modeles.trim()).filter(|d| !d.is_empty()).map(PathBuf::from)
    }

    pub fn demander(&mut self, pour: Pour) {
        // une protection suspendue se remet avec son mot de passe : en créer un autre perdrait la clé
        let pour = if self.protection() != Protection::Aucune || pour == Pour::Lancer { pour } else { Pour::Creer };
        self.demande =
            Some(Demande { pour, mot: String::new(), encore: String::new(), message: String::new(), tache: Tache::default(), focus: true });
    }

    pub fn verrouiller(&mut self) {
        (self.cle, self.prof) = (None, None);
    }

    pub fn ouvrir_prof(&mut self, prefs: &Prefs) {
        if let (Some(a), Some(c)) = (&self.acces, &self.cle) {
            self.prof = Some((Prof::new(self.fichier.clone(), a.clone(), c.clone(), prefs), Fenetre::new("classe-prof")));
        }
    }

    pub fn ouvrir_remise(&mut self, t: Travail) {
        if let Some((a, r)) = self.acces.as_ref().and_then(|a| Some((a, a.remise()?))) {
            self.remise = Some((Envoi::new(t, a, r), Fenetre::new("classe-remise")));
        }
    }

    /// Retour au mode élève après un temps sans geste. Un usinage en cours compte comme un geste.
    fn surveiller(&mut self, ctx: &egui::Context, usine: bool) -> bool {
        let (t, bouge) = ctx.input(|i| (i.time, !i.raw.events.is_empty()));
        if bouge || usine || self.cle.is_none() {
            self.geste = t;
        }
        let Some(d) = self.acces.as_ref().and_then(Acces::inactivite).filter(|_| self.cle.is_some()) else { return false };
        let reste = d.as_secs_f64() - (t - self.geste);
        if reste <= 0.0 {
            self.verrouiller();
            return true;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(reste.min(60.0)));
        false
    }

    pub fn ui(&mut self, ctx: &egui::Context, pal: &Palette, prefs: &mut Prefs, usine: bool, programme: &str) -> Retour {
        let mut r = Retour::default();
        if self.surveiller(ctx, usine) {
            r.dire = Some(t!("Retour au mode élève, après un temps sans activité").into());
        }
        self.demande_ui(ctx, pal, programme, prefs, &mut r);
        let st = style(pal);
        if let Some((p, f)) = &mut self.prof {
            let issue = f.show(ctx, p, st, &prefs.assistants);
            r.ouvrir = p.ouvrir.take();
            if p.connexion.r != prefs.espace || p.annees != prefs.journal_ans {
                prefs.espace.clone_from(&p.connexion.r);
                prefs.journal_ans = p.annees;
                r.enregistrer = true;
            }
            if let Some(d) = p.dire.take() {
                r.dire = Some(d);
            }
            self.acces = Some(p.acces.clone());
            if issue != Issue::EnCours || r.ouvrir.is_some() {
                self.prof = None;
            }
        }
        if let Some((e, f)) = &mut self.remise
            && f.show(ctx, e, st, &prefs.assistants) != Issue::EnCours
        {
            self.remise = None;
        }
        r
    }

    fn demande_ui(&mut self, ctx: &egui::Context, pal: &Palette, programme: &str, prefs: &mut Prefs, r: &mut Retour) {
        let suspendue = self.protection() == Protection::Suspendue;
        let Some(d) = &mut self.demande else { return };
        let mut fini = false;
        if let Some(x) = d.tache.finie() {
            match x {
                Ok((neuf, cle)) => {
                    self.essais.reussite();
                    let _ = std::fs::remove_file(fichier_essais());
                    fini = true;
                    if let Some(a) = neuf {
                        match a.ecrire(&self.fichier) {
                            Ok(()) => self.acces = Some(a),
                            Err(e) => {
                                d.message = tf!("Mot de passe non enregistré : {e}");
                                fini = false;
                            }
                        }
                    }
                    // mot de passe reconnu : suspendre la protection, ou la remettre
                    let suspendre = d.pour == Pour::Maker;
                    if (suspendre || (d.pour == Pour::Prof && suspendue))
                        && let Some(a) = &self.acces
                    {
                        let mut a = a.clone();
                        a.suspendu = suspendre;
                        match a.ecrire(&self.fichier) {
                            Ok(()) => self.acces = Some(a),
                            Err(e) => {
                                d.message = tf!("Changement de mode non enregistré : {e}");
                                fini = false;
                            }
                        }
                    }
                    if fini && suspendre {
                        (self.cle, self.prof) = (None, None);
                        prefs.mode = Mode::Maker;
                        r.enregistrer = true;
                        r.dire = Some(t!("Mode maker").into());
                    } else if fini && d.pour == Pour::Lancer {
                        let s = session();
                        let l = Ligne {
                            quand: maintenant(),
                            action: Action::Usine,
                            sessions: vec![s.clone()],
                            noms: s.clone(),
                            classe: String::new(),
                            projet: programme.to_owned(),
                            machine: String::new(),
                        };
                        // la session d'un élève n'écrit que dans son propre fichier, chiffré
                        if let Err(e) = Journal::new(vec![dossier_commun().join("journal")], &format!("{}-{s}", poste()), cle).noter(&l) {
                            r.dire = Some(tf!("Journal de la classe non écrit : {e}"));
                        }
                        r.lancer = true;
                    } else if fini {
                        self.cle = Some(cle);
                        r.dire = Some(t!("Mode prof").into());
                    }
                }
                Err(e) => {
                    if d.pour != Pour::Creer {
                        self.essais.echec(maintenant());
                        let _ = std::fs::create_dir_all(dossier());
                        let _ = std::fs::write(fichier_essais(), serde_json::to_string(&self.essais).unwrap_or_default());
                    }
                    d.message = e;
                    d.mot.clear();
                    d.encore.clear();
                    d.focus = true;
                }
            }
        }
        let attente = self.essais.reste(maintenant());
        if attente > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        let mut reprendre = None;
        egui::Modal::new(egui::Id::unique("classe-mot-de-passe")).show(ctx, |ui| {
            ui.set_width(430.0);
            let (titre, texte) = match d.pour {
                Pour::Creer => (t!("Mot de passe du professeur"), t!("Une fois posé, MakerCraft s'ouvre en mode élève sur ce poste, pour toutes les sessions Windows. Gardez-le bien : seul un administrateur du poste peut le réinitialiser, et le journal de la classe serait alors perdu.")),
                Pour::Prof if suspendue => (t!("Remettre la protection"), t!("Le mot de passe déjà posé sur ce poste sert à nouveau : MakerCraft s'ouvrira en mode élève, avec la liste et le journal gardés.")),
                Pour::Maker => (t!("Revenir en mode maker"), t!("La protection est suspendue sur ce poste, pour toutes les sessions Windows, jusqu'à ce que vous la remettiez dans Options > Mode d'utilisation. La liste des élèves et le journal sont gardés.")),
                Pour::Prof => (t!("Passer en mode prof"), t!("Le mode élève revient tout seul après un temps sans activité.")),
                Pour::Lancer => (t!("Validation du professeur"), t!("Le mot de passe autorise ce lancement, une seule fois. Le poste reste en mode élève.")),
            };
            ui.label(RichText::new(titre).font(theme::bold(15.0)));
            ui.add_space(4.0);
            ui.label(RichText::new(texte).color(pal.weak));
            if d.pour == Pour::Lancer {
                ui.label(RichText::new(programme).strong());
            }
            if let Some(s) = &self.souci {
                ui.colored_label(pal.orange, s);
            }
            ui.add_space(8.0);
            let calcul = d.tache.en_cours();
            let mut entree = false;
            ui.add_enabled_ui(!calcul && attente == 0, |ui| {
                let c = ui.add(egui::TextEdit::singleline(&mut d.mot).password(true).hint_text(t!("mot de passe")).desired_width(260.0));
                if std::mem::take(&mut d.focus) {
                    c.request_focus();
                }
                entree = c.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if d.pour == Pour::Creer {
                    let c = ui.add(egui::TextEdit::singleline(&mut d.encore).password(true).hint_text(t!("le même, une seconde fois")).desired_width(260.0));
                    entree = c.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                }
            });
            if attente > 0 {
                ui.colored_label(pal.orange, tf!("Trop d'essais : nouvel essai dans {attente} s."));
            } else if !d.message.is_empty() {
                ui.colored_label(pal.orange, &d.message);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let pret = !calcul && attente == 0 && !d.mot.is_empty();
                let clic = ui.add_enabled(pret, egui::Button::new(if calcul { t!("Vérification...") } else { t!("Valider") })).clicked();
                if ui.button(t!("Annuler")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    fini = true;
                }
                if d.pour == Pour::Creer
                    && ui.button(t!("Reprendre d'un autre poste...")).on_hover_text(t!("Fichier classe.json enregistré depuis la fenêtre Ma classe : même mot de passe, mêmes réglages")).clicked()
                {
                    reprendre = rfd::FileDialog::new().add_filter(t!("Réglages de la classe"), &["json"]).pick_file();
                }
                if pret && (clic || entree) {
                    d.message.clear();
                    let mot = std::mem::take(&mut d.mot);
                    match (d.pour, &self.acces) {
                        (Pour::Creer, _) if mot != d.encore => {
                            d.message = t!("les deux saisies sont différentes").into();
                            d.encore.clear();
                        }
                        (Pour::Creer, _) => match acces::verifier_mot(&mot) {
                            Ok(()) => d.tache.lancer(ctx, move || Acces::creer(&mot).map(|(a, c)| (Some(a), c))),
                            Err(e) => d.message = e,
                        },
                        (_, Some(a)) => {
                            let a = a.clone();
                            d.tache.lancer(ctx, move || a.ouvrir(&mot).map(|c| (None, c)).ok_or_else(|| t!("mot de passe refusé").to_owned()));
                        }
                        (_, None) => d.message = t!("le fichier de la classe est illisible : voir l'administrateur du poste").into(),
                    }
                }
            });
        });
        if let Some(f) = reprendre {
            match Acces::lire(&f).and_then(|a| a.ok_or_else(|| t!("fichier introuvable").to_owned())).and_then(|mut a| {
                a.suspendu = false;
                a.ecrire(&self.fichier).map(|()| a)
            }) {
                Ok(a) => {
                    self.acces = Some(a);
                    r.dire = Some(t!("Réglages de la classe repris : le poste est en mode élève").into());
                    fini = true;
                }
                Err(e) => d.message = e,
            }
        }
        if fini {
            let creer = d.pour == Pour::Creer && self.cle.is_some();
            self.demande = None;
            if creer {
                self.ouvrir_prof(prefs);
            }
        }
    }
}

/// Ce qu'un relevé des dépôts rapporte.
type Releve = Result<(Vec<Depot>, Vec<String>), String>;

/// Lit les fiches de l'espace que la file ne connaît pas encore.
fn relever(r: &ReglagesEspace, connus: &[String]) -> Releve {
    let e = r.ouvrir()?;
    let l = e.liste(DEPOTS)?;
    let (mut v, mut soucis) = (Vec::new(), Vec::new());
    for n in l.iter().filter(|n| n.ends_with(".mkc") && !connus.contains(n)) {
        let fiche = format!("{}{FICHE}", n.trim_end_matches(".mkc"));
        if l.contains(&fiche) {
            match e.lire(&format!("{DEPOTS}/{fiche}")).and_then(|b| Depot::lire(&b, &fiche)) {
                Ok(d) => v.push(d),
                Err(x) => soucis.push(format!("{n} : {x}")),
            }
        } else {
            // déposé à la main, sans fiche : il entre dans la file, sans nom ni durée
            v.push(Depot {
                fichier: n.clone(),
                projet: n.trim_end_matches(".mkc").to_owned(),
                nom: t!("sans nom").into(),
                quand: maintenant(),
                ..Depot::default()
            });
        }
    }
    Ok((v, soucis))
}

enum Fait {
    Releve(Releve),
    Ouvert(Result<PathBuf, String>),
    /// Passage rangé dans un autre dossier : fichier, action à noter.
    Range(Result<(String, Action), String>),
}

/// Fenêtre « Ma classe ».
struct Prof {
    fichier: PathBuf,
    acces: Acces,
    cle: Cle,
    connexion: Connexion,
    liste: Liste,
    file: File,
    journal: Journal,
    lignes: Vec<Ligne>,
    perdues: usize,
    annees: u32,
    tache: Tache<Fait>,
    changement: Tache<Result<Acces, String>>,
    message: Option<Result<String, String>>,
    /// Classe choisie dans l'effacement (vide : toutes).
    efface: String,
    sur: bool,
    mots: [String; 2],
    ouvrir: Option<PathBuf>,
    dire: Option<String>,
}

impl Prof {
    fn new(fichier: PathBuf, acces: Acces, cle: Cle, prefs: &Prefs) -> Self {
        let mut message = None;
        let mut lire = |r: Result<(), String>| {
            if let Err(e) = r {
                message = Some(Err(e));
            }
        };
        let liste = cle.lire(&dossier().join("eleves.mcc")).unwrap_or_else(|e| {
            lire(Err(e));
            None
        });
        let file = cle.lire(&dossier().join("file.mcc")).unwrap_or_else(|e| {
            lire(Err(e));
            None
        });
        let journal = Journal::new(vec![dossier(), dossier_commun().join("journal")], &format!("{}-{}", poste(), session()), cle.clone());
        // un fichier d'une autre session refuse la purge : ses vieilles lignes sont écartées à la lecture
        let _ = journal.purger(maintenant(), prefs.journal_ans);
        let mut p = Self {
            fichier,
            acces,
            cle,
            connexion: Connexion::new(prefs.espace.clone()),
            liste: liste.unwrap_or_default(),
            file: file.unwrap_or_default(),
            journal,
            lignes: Vec::new(),
            perdues: 0,
            annees: prefs.journal_ans.clamp(1, 4),
            tache: Tache::default(),
            changement: Tache::default(),
            message,
            efface: String::new(),
            sur: false,
            mots: Default::default(),
            ouvrir: None,
            dire: None,
        };
        p.relire_journal();
        p
    }

    fn relire_journal(&mut self) {
        let limite = maintenant().saturating_sub(u64::from(self.annees) * 366 * 86_400);
        let (l, n) = self.journal.lire();
        self.lignes = l.into_iter().filter(|l| l.quand >= limite).collect();
        self.perdues = n;
        // une session d'élève n'est connue que par son nom de session : la liste donne le reste
        for l in &mut self.lignes {
            if let Some(e) = l.sessions.first().and_then(|s| self.liste.de_la_session(s)).filter(|_| l.classe.is_empty()) {
                (l.noms, l.classe) = (e.complet(), e.classe.clone());
            }
        }
    }

    fn garder(&mut self) {
        let r = self.cle.ecrire(&dossier().join("eleves.mcc"), &self.liste).and_then(|()| self.cle.ecrire(&dossier().join("file.mcc"), &self.file));
        if let Err(e) = r {
            self.message = Some(Err(e));
        }
    }

    fn garder_acces(&mut self) {
        if let Err(e) = self.acces.ecrire(&self.fichier) {
            self.message = Some(Err(tf!("Réglages non enregistrés : {e}")));
        }
    }

    fn noter(&mut self, d: &Depot, action: Action) {
        let q = d.qui(&self.liste);
        let l = Ligne {
            quand: maintenant(),
            action,
            sessions: q.sessions,
            noms: q.noms,
            classe: q.classe,
            projet: d.projet.clone(),
            machine: d.machine.clone(),
        };
        match self.journal.noter(&l) {
            Ok(()) => self.lignes.insert(0, l),
            Err(e) => self.message = Some(Err(e)),
        }
    }

    fn suivre(&mut self) {
        match self.tache.finie() {
            Some(Fait::Releve(Ok((v, soucis)))) => {
                for d in &v {
                    self.noter(d, Action::Depot);
                }
                let n = self.file.ajouter(v);
                self.garder();
                if self.message.is_none() {
                    self.message = Some(if soucis.is_empty() {
                        Ok(if n == 0 { t!("Aucun nouveau dépôt.").into() } else { tf!("{n} nouveau(x) dépôt(s).") })
                    } else {
                        Err(tf!("{n} dépôt(s) reçu(s) ; écartés : {}.", soucis.join(" ; ")))
                    });
                }
            }
            Some(Fait::Ouvert(Ok(p))) => self.ouvrir = Some(p),
            Some(Fait::Range(Ok((f, action)))) => {
                if let Some(i) = self.file.passages.iter().position(|p| p.depot.fichier == f) {
                    let d = self.file.passages[i].depot.clone();
                    if action == Action::Valide {
                        self.file.passages[i].etat = Etat::Valide;
                    } else {
                        self.file.passages.remove(i);
                    }
                    self.noter(&d, action);
                    self.garder();
                }
            }
            Some(Fait::Releve(Err(e)) | Fait::Ouvert(Err(e)) | Fait::Range(Err(e))) => self.message = Some(Err(format!("{e}."))),
            None => {}
        }
    }

    fn page_file(&mut self, ui: &mut Ui, st: &Style) {
        let ctx = ui.ctx().clone();
        let regle = self.connexion.r.regle();
        let libre = regle && !self.tache.en_cours();
        ui.horizontal(|ui| {
            if champs::bouton(ui, st, if self.tache.en_cours() { t!("Échange...") } else { t!("Relever les dépôts") }, true, libre).clicked() {
                self.message = None;
                let (r, connus) = (self.connexion.r.clone(), self.file.passages.iter().map(|p| p.depot.fichier.clone()).collect::<Vec<_>>());
                self.tache.lancer(&ctx, move || Fait::Releve(relever(&r, &connus)));
            }
            let avant = (self.file.seance_min, self.file.changement_min);
            ui.label(t!("Séance"));
            champs::nombre(ui, &mut self.file.seance_min, 5.0, 480.0, "min");
            ui.label(t!("Entre deux pièces"));
            champs::nombre(ui, &mut self.file.changement_min, 0.0, 60.0, "min");
            if avant != (self.file.seance_min, self.file.changement_min) {
                self.garder();
            }
        });
        if !regle {
            champs::alerte(ui, st, t!("Réglez d'abord l'espace de rangement, à l'étape Dépôts."));
        }
        if self.file.passages.is_empty() {
            champs::note(ui, st, t!("La file est vide."));
            return;
        }
        let (total, tiennent) = self.file.bilan();
        let restants = self.file.passages.iter().filter(|p| p.etat != Etat::Usine).count();
        let bilan = tf!("{total:.0} min pour {restants} passage(s), dont {tiennent} dans la séance de {:.0} min.", self.file.seance_min);
        if tiennent < restants {
            champs::alerte(ui, st, &bilan)
        } else {
            champs::note(ui, st, &bilan)
        }
        let fins = self.file.fins();
        let mut deplacer = None;
        let mut action = None;
        ScrollArea::vertical().max_height(330.0).auto_shrink([false, true]).show(ui, |ui| {
            for (i, (p, fin)) in self.file.passages.iter().zip(&fins).enumerate() {
                let q = p.depot.qui(&self.liste);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        if ui.small_button(t!("Monter")).clicked() {
                            deplacer = Some((i, true));
                        }
                        if ui.small_button(t!("Descendre")).clicked() {
                            deplacer = Some((i, false));
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 330.0).max(180.0));
                        ui.label(RichText::new(format!("{}. {}", i + 1, q.noms)).strong());
                        let quand = fin.map_or_else(String::new, |f| tf!(", fin vers {f:.0} min"));
                        let duree =
                            if p.depot.duree_s > 0.0 { format!("{:.0} min", (p.depot.duree_s / 60.0).ceil()) } else { t!("durée inconnue").into() };
                        ui.label(
                            RichText::new(format!("{}  -  {}  -  {duree}{quand}  -  {}", q.classe, p.depot.projet, p.etat.label()))
                                .size(12.5)
                                .color(st.faible),
                        )
                        .on_hover_text(format!("{}\n{}\n{}", p.depot.machine, p.depot.matiere, p.depot.outils.join("\n")));
                    });
                    if champs::bouton(ui, st, t!("Ouvrir"), false, libre).clicked() {
                        action = Some((i, None));
                    }
                    match p.etat {
                        Etat::Attente => {
                            if champs::bouton(ui, st, t!("Valider"), false, libre).clicked() {
                                action = Some((i, Some(Action::Valide)));
                            }
                            if champs::bouton(ui, st, t!("À reprendre"), false, libre)
                                .on_hover_text(t!("Le projet quitte la file ; il est gardé dans Classe/A_reprendre"))
                                .clicked()
                            {
                                action = Some((i, Some(Action::Refuse)));
                            }
                        }
                        Etat::Valide => {
                            if champs::bouton(ui, st, t!("Usiné"), false, true).clicked() {
                                action = Some((i, Some(Action::Usine)));
                            }
                        }
                        Etat::Usine => {
                            if champs::bouton(ui, st, t!("Retirer"), false, true).clicked() {
                                action = Some((i, Some(Action::Depot)));
                            }
                        }
                    }
                });
                ui.separator();
            }
        });
        if let Some((i, haut)) = deplacer {
            self.file.deplacer(i, haut);
            self.garder();
        }
        let Some((i, quoi)) = action else { return };
        self.message = None;
        let (d, etat) = (self.file.passages[i].depot.clone(), self.file.passages[i].etat);
        let r = self.connexion.r.clone();
        match quoi {
            None => {
                let ou = if etat == Etat::Attente { DEPOTS } else { VALIDES };
                self.tache.lancer(&ctx, move || Fait::Ouvert(r.ouvrir().and_then(|e| recevoir(&e, ou, &d.fichier))));
            }
            Some(a @ (Action::Valide | Action::Refuse)) => {
                let vers = if a == Action::Valide { VALIDES } else { A_REPRENDRE };
                self.tache.lancer(&ctx, move || {
                    Fait::Range(r.ouvrir().and_then(|e| {
                        e.ranger(&d.fichier, DEPOTS, vers)?;
                        // un projet déposé à la main n'a pas de fiche
                        let _ = e.ranger(&d.nom_fiche(), DEPOTS, vers);
                        Ok((d.fichier, a))
                    }))
                });
            }
            Some(Action::Usine) => {
                self.file.passages[i].etat = Etat::Usine;
                self.noter(&d, Action::Usine);
                self.garder();
            }
            Some(Action::Depot) => {
                self.file.passages.remove(i);
                self.garder();
            }
        }
    }

    fn page_eleves(&mut self, ui: &mut Ui, st: &Style) {
        champs::note(
            ui,
            st,
            t!("Un fichier CSV avec les colonnes session, nom, prénom et classe. Le nom de session Windows suffit ensuite à reconnaître l'élève."),
        );
        ui.horizontal(|ui| {
            if champs::bouton(ui, st, t!("Importer une liste..."), true, true).clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter(t!("Liste d'élèves"), &["csv", "txt"]).pick_file()
            {
                self.importer(&f);
            }
            if champs::bouton(ui, st, t!("Effacer la liste"), false, !self.liste.0.is_empty() && self.sur).clicked() {
                self.liste.0.clear();
                self.acces.liste.0.clear();
                self.sur = false;
                self.garder();
                self.garder_acces();
            }
            if !self.liste.0.is_empty() {
                champs::coche(ui, st, &mut self.sur, t!("Oui, effacer la liste"), t!("Garder la liste"));
            }
        });
        ScrollArea::vertical().max_height(250.0).auto_shrink([false, true]).show(ui, |ui| {
            for c in self.liste.classes() {
                ui.collapsing(tf!("{c}  -  {} élève(s)", self.liste.de_la_classe(&c).count()), |ui| {
                    for e in self.liste.de_la_classe(&c) {
                        ui.label(format!("{}  ({})", e.complet(), e.session));
                    }
                });
            }
        });
        let mut montrer = !self.acces.liste.0.is_empty();
        champs::groupe(ui, st, t!("Sur les postes des élèves"), |ui| {
            champs::ligne(ui, st, t!("Session Windows"), |ui| {
                if champs::coche(ui, st, &mut self.acces.session_commune, t!("Commune à la classe"), t!("Une par élève")).changed() {
                    self.garder_acces();
                }
            });
            champs::ligne(ui, st, t!("Choix des coéquipiers"), |ui| {
                if champs::coche(ui, st, &mut montrer, t!("Dans la liste de la classe"), t!("Saisi au clavier")).changed() {
                    self.acces.liste = if montrer { self.liste.clone() } else { Liste::default() };
                    self.garder_acces();
                }
            });
            champs::note(
                ui,
                st,
                t!("Dans la liste : les noms et les classes sont alors lisibles par toutes les sessions de ce poste, en dehors de votre mot de passe."),
            );
        });
    }

    fn importer(&mut self, f: &std::path::Path) {
        self.message = Some(std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| Liste::lire(&texte_csv(&b))).map(|(l, ecartes)| {
            let n = l.0.len();
            self.liste.fusionner(l);
            if ecartes == 0 {
                tf!("{n} élève(s) importé(s).")
            } else {
                tf!("{n} élève(s) importé(s), {ecartes} ligne(s) incomplète(s) écartée(s).")
            }
        }));
        if !self.acces.liste.0.is_empty() {
            self.acces.liste = self.liste.clone();
            self.garder_acces();
        }
        self.garder();
        self.relire_journal();
    }

    fn page_depots(&mut self, ui: &mut Ui, st: &Style) {
        self.connexion.ui(ui, st);
        let avant = self.acces.clone();
        champs::groupe(ui, st, t!("Ce que voient les élèves"), |ui| {
            champs::ligne(ui, st, t!("Lien de dépôt"), |ui| {
                champs::texte(ui, &mut self.acces.lien_depot, "https://nuageXX.apps.education.fr/s/...", 420.0)
            });
            champs::note(
                ui,
                st,
                t!("Dans le Nuage, partagez le dossier Classe/Depots par un lien « dépôt de fichiers » : les élèves y déposent sans compte et ne voient pas ce qui s'y trouve."),
            );
            for (l, v) in [(t!("ou dossier commun"), &mut self.acces.dossier_depot), (t!("Dossier des modèles"), &mut self.acces.dossier_modeles)] {
                champs::ligne(ui, st, l, |ui| {
                    champs::texte(ui, v, t!("aucun"), 340.0);
                    if champs::bouton(ui, st, t!("Choisir..."), false, true).clicked()
                        && let Some(d) = rfd::FileDialog::new().pick_folder()
                    {
                        *v = d.display().to_string();
                    }
                });
            }
        });
        if !self.acces.lien_depot.trim().is_empty()
            && let Err(e) = Remise::Lien(self.acces.lien_depot.clone()).verifier()
        {
            champs::alerte(ui, st, &tf!("Lien de dépôt : {e}."));
        }
        if avant != self.acces {
            self.garder_acces();
        }
    }

    fn page_journal(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Conservation"), |ui| {
            if champs::entier(ui, &mut self.annees, 1, 4, t!("an(s), glissants")).changed() {
                self.relire_journal();
            }
        });
        if self.perdues > 0 {
            champs::alerte(
                ui,
                st,
                &tf!("{} ligne(s) écrite(s) avec un ancien mot de passe réinitialisé : elles ne se lisent plus.", self.perdues),
            );
        }
        let vieux = self.lignes.iter().filter(|l| l.quand + 30 * 86_400 < maintenant()).count();
        if vieux > 0 && vieux == self.lignes.len() {
            champs::alerte(ui, st, t!("Rien de nouveau depuis plus de 30 jours : si la séquence est finie, pensez à effacer les données de la classe."));
        }
        ScrollArea::vertical().max_height(230.0).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("classe-journal").num_columns(5).striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
                for l in self.lignes.iter().take(300) {
                    for t in [date_fr(l.quand), l.classe.clone(), l.noms.clone(), l.projet.clone(), l.action.label().to_owned()] {
                        ui.label(t);
                    }
                    ui.end_row();
                }
            });
        });
        if champs::bouton(ui, st, t!("Exporter en CSV..."), false, !self.lignes.is_empty()).clicked()
            && let Some(f) = rfd::FileDialog::new().set_file_name("journal-classe.csv").add_filter(t!("Tableur"), &["csv"]).save_file()
        {
            self.message = Some(
                std::fs::write(&f, journal::csv(&self.lignes)).map(|()| tf!("Journal exporté : {}", f.display())).map_err(|e| e.to_string()),
            );
        }
        champs::groupe(ui, st, t!("Fin de séquence"), |ui| {
            champs::ligne(ui, st, t!("Effacer les données"), |ui| {
                let nom = |c: &str| if c.is_empty() { t!("de toutes les classes").to_owned() } else { tf!("de la classe {c}") };
                egui::ComboBox::from_id_salt("classe-effacer").width(200.0).selected_text(nom(&self.efface)).show_ui(ui, |ui| {
                    let mut l = self.liste.classes();
                    l.extend(self.lignes.iter().map(|l| l.classe.clone()).filter(|c| !c.is_empty()));
                    l.sort();
                    l.dedup();
                    l.insert(0, String::new());
                    for c in l {
                        ui.selectable_value(&mut self.efface, c.clone(), nom(&c));
                    }
                });
                champs::coche(ui, st, &mut self.sur, t!("Oui, effacer"), t!("Garder"));
                if champs::bouton(ui, st, t!("Effacer"), false, self.sur).clicked() {
                    self.effacer();
                }
            });
            champs::note(
                ui,
                st,
                t!("Efface le journal, la file d'attente et la liste des élèves sur ce poste. Les projets de l'espace de rangement restent en place : supprimez-les dans le Nuage."),
            );
        });
    }

    fn effacer(&mut self) {
        self.sur = false;
        let c = (!self.efface.is_empty()).then(|| self.efface.clone());
        // les lignes notées par la session d'un élève n'ont que son nom de session : effacées avec toutes
        let r = self.journal.effacer(c.as_deref());
        match &c {
            None => {
                self.liste.0.clear();
                self.file.passages.clear();
            }
            Some(c) => {
                let l = self.liste.clone();
                self.file.passages.retain(|p| p.depot.qui(&l).classe != *c);
                self.liste.0.retain(|e| e.classe != *c);
            }
        }
        if !self.acces.liste.0.is_empty() {
            self.acces.liste = self.liste.clone();
            self.garder_acces();
        }
        self.garder();
        self.message = Some(match r {
            Ok(n) => Ok(tf!("Données effacées, dont {n} ligne(s) du journal.")),
            Err(e) => Err(tf!(
                "Une partie du journal appartient à d'autres sessions du poste et n'a pas pu être effacée ({e}) : demandez à l'administrateur."
            )),
        });
        self.relire_journal();
    }

    fn page_acces(&mut self, ui: &mut Ui, st: &Style) {
        if let Some(r) = self.changement.finie() {
            self.message = Some(r.and_then(|a| {
                // seuls le sel et la clé changent : le reste a pu bouger pendant le calcul
                a.ecrire(&self.fichier).map(|()| {
                    self.acces = a;
                    t!("Mot de passe changé ; le journal et la liste sont gardés.").to_owned()
                })
            }));
        }
        champs::groupe(ui, st, t!("Retour au mode élève"), |ui| {
            champs::ligne(ui, st, t!("Sans activité pendant"), |ui| {
                if champs::entier(ui, &mut self.acces.inactivite_min, 0, 120, "min").changed() {
                    self.garder_acces();
                }
            });
            champs::note(ui, st, t!("0 : jamais. Un usinage en cours suspend ce retour."));
        });
        champs::groupe(ui, st, t!("Changer le mot de passe"), |ui| {
            for (l, m) in [t!("Nouveau"), t!("Une seconde fois")].into_iter().zip(&mut self.mots) {
                champs::ligne(ui, st, l, |ui| ui.add(egui::TextEdit::singleline(m).password(true).desired_width(220.0)));
            }
            let libre = !self.mots[0].is_empty() && !self.changement.en_cours();
            if champs::bouton(ui, st, if self.changement.en_cours() { t!("Calcul...") } else { t!("Changer") }, false, libre).clicked() {
                let [mot, encore] = std::mem::take(&mut self.mots);
                let ok = if mot == encore { acces::verifier_mot(&mot) } else { Err(t!("les deux saisies sont différentes").into()) };
                match ok {
                    Ok(()) => {
                        let (mut a, c) = (self.acces.clone(), self.cle.clone());
                        self.changement.lancer(ui.ctx(), move || a.changer_mot(&mot, &c).map(|()| a));
                    }
                    Err(e) => self.message = Some(Err(e)),
                }
            }
        });
        champs::groupe(ui, st, t!("Autres postes de la salle"), |ui| {
            if champs::bouton(ui, st, t!("Enregistrer pour un autre poste..."), false, true).clicked()
                && let Some(f) = rfd::FileDialog::new().set_file_name(acces::FICHIER).add_filter(t!("Réglages de la classe"), &["json"]).save_file()
            {
                self.message = Some(self.acces.ecrire(&f).map(|()| tf!("Enregistré : {}", f.display())));
            }
            champs::note(
                ui,
                st,
                &tf!(
                    "À copier dans {}, ou à reprendre depuis Options > Mode d'utilisation sur l'autre poste. Le fichier ne contient pas le mot de passe, mais gardez-le hors de portée des élèves.",
                    self.fichier.parent().map(|d| d.display().to_string()).unwrap_or_default()
                ),
            );
        });
    }
}

impl Assistant for Prof {
    fn titre(&self) -> String {
        t!("Ma classe").into()
    }

    fn etapes(&self) -> Vec<Etape> {
        [("file", t!("File d'attente")), ("eleves", t!("Élèves")), ("depots", t!("Dépôts")), ("journal", t!("Journal")), ("acces", t!("Mot de passe"))]
            .into_iter()
            .map(|(i, n)| Etape::new(i, n, true))
            .collect()
    }

    fn etapes_libres(&self) -> bool {
        true
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "file" => t!("Les travaux remis, dans l'ordre de passage à la machine."),
            "eleves" => t!("La liste reste sur ce poste, chiffrée avec votre mot de passe."),
            "depots" => t!("L'endroit où les élèves remettent leur travail, et où vous le relevez."),
            "journal" => t!("Qui a remis, fait valider ou usiné quoi. MakerCraft n'envoie rien à son auteur."),
            _ => t!("Le mot de passe protège le mode prof et les données de la classe."),
        }
        .into()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        self.suivre();
        match etape {
            "file" => self.page_file(ui, st),
            "eleves" => self.page_eleves(ui, st),
            "depots" => self.page_depots(ui, st),
            "journal" => self.page_journal(ui, st),
            _ => self.page_acces(ui, st),
        }
        dire(ui, st, self.message.as_ref());
    }

    fn aide(&self, etape: &str) -> Aide {
        Aide {
            texte: match etape {
                "file" => t!("Relevez les dépôts, ouvrez un projet pour le vérifier, validez-le puis usinez dans l'ordre. Le total est comparé à la durée de la séance."),
                "depots" => t!("Un lien « dépôt de fichiers » suffit aux élèves : pas de compte, et personne ne voit le travail des autres."),
                _ => t!("Tout reste chez vous : sur ce poste et dans votre espace de rangement."),
            }
            .into(),
            page: Some(crate::aide::url("classe")),
        }
    }

    fn libelle_fin(&self) -> String {
        t!("Fermer").into()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> egui::Vec2 {
        vec2(1060.0, 680.0)
    }
}

/// Fenêtre « Remettre mon travail » de l'élève.
struct Envoi {
    travail: Travail,
    remise: Remise,
    commune: bool,
    liste: Liste,
    autres: String,
    tache: Tache<Result<(), String>>,
    message: Option<Result<String, String>>,
    fait: bool,
}

impl Envoi {
    fn new(mut travail: Travail, a: &Acces, remise: Remise) -> Self {
        travail.depot.session = if a.session_commune { String::new() } else { session() };
        if let Some(e) = a.liste.de_la_session(&travail.depot.session) {
            travail.depot.classe.clone_from(&e.classe);
        }
        Self {
            travail,
            remise,
            commune: a.session_commune,
            liste: a.liste.clone(),
            autres: String::new(),
            tache: Tache::default(),
            message: None,
            fait: false,
        }
    }

    fn envoyer(&mut self, ctx: &egui::Context) {
        let d = &mut self.travail.depot;
        d.equipe.extend(self.autres.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned));
        self.autres.clear();
        d.quand = maintenant();
        d.nommer();
        let (d, b, r) = (d.clone(), self.travail.contenu.clone(), self.remise.clone());
        self.message = None;
        self.tache.lancer(ctx, move || {
            r.envoyer(&d.fichier, &b)?;
            r.envoyer(&d.nom_fiche(), &d.json()?)
        });
    }
}

impl Assistant for Envoi {
    fn titre(&self) -> String {
        t!("Remettre mon travail").into()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("remise", t!("Remise"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Le professeur reçoit le projet, le vérifie et le met dans la file de la machine.").into()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        if let Some(r) = self.tache.finie() {
            self.fait = r.is_ok();
            self.message =
                Some(r.map(|()| t!("Travail remis. Tu peux fermer cette fenêtre.").to_owned()).map_err(|e| tf!("Travail non remis : {e}.")));
        }
        let d = &mut self.travail.depot;
        champs::ligne(ui, st, t!("Projet"), |ui| champs::texte(ui, &mut d.projet, t!("nom du projet"), 260.0));
        champs::ligne(ui, st, t!("Temps d'usinage"), |ui| {
            ui.label(if d.duree_s > 0.0 { tf!("{:.0} min environ", (d.duree_s / 60.0).ceil()) } else { t!("aucun parcours").into() })
        });
        if self.commune {
            champs::ligne(ui, st, t!("Ma classe"), |ui| champs::texte(ui, &mut d.classe, "5A", 100.0));
            champs::ligne(ui, st, t!("Mon nom"), |ui| {
                if self.liste.0.is_empty() {
                    champs::texte(ui, &mut d.nom, t!("nom et prénom"), 260.0);
                } else {
                    let montre = self.liste.de_la_session(&d.session).map_or_else(|| t!("choisir").to_owned(), |e| e.complet());
                    egui::ComboBox::from_id_salt("remise-nom").width(240.0).selected_text(montre).show_ui(ui, |ui| {
                        let classe = d.classe.trim().to_owned();
                        for e in self.liste.0.iter().filter(|e| classe.is_empty() || e.classe.eq_ignore_ascii_case(&classe)) {
                            if ui.selectable_label(d.session == e.session, format!("{} ({})", e.complet(), e.classe)).clicked() {
                                d.session.clone_from(&e.session);
                                d.nom = e.complet();
                                d.classe.clone_from(&e.classe);
                            }
                        }
                    });
                }
            });
        } else {
            champs::ligne(ui, st, t!("Ma session"), |ui| ui.label(&d.session));
        }
        champs::groupe(ui, st, t!("Travail en équipe"), |ui| {
            if self.liste.0.is_empty() {
                champs::ligne(ui, st, t!("Avec"), |ui| champs::texte(ui, &mut self.autres, t!("noms séparés par une virgule"), 340.0));
                if !d.equipe.is_empty() {
                    champs::note(ui, st, &d.equipe.join(", "));
                }
            } else {
                ScrollArea::vertical().max_height(170.0).show(ui, |ui| {
                    for e in self.liste.0.iter().filter(|e| e.classe == d.classe && e.session != d.session) {
                        let mut on = d.equipe.contains(&e.session);
                        if ui.checkbox(&mut on, e.complet()).changed() {
                            if on {
                                d.equipe.push(e.session.clone());
                            } else {
                                d.equipe.retain(|s| *s != e.session);
                            }
                        }
                    }
                });
            }
        });
        let nomme = !(d.session.is_empty() && d.nom.trim().is_empty());
        let pret = nomme && !d.projet.trim().is_empty() && !self.fait && !self.tache.en_cours();
        if champs::bouton(ui, st, if self.tache.en_cours() { t!("Envoi...") } else { t!("Remettre") }, true, pret).clicked() {
            self.envoyer(&ui.ctx().clone());
        }
        dire(ui, st, self.message.as_ref());
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: t!("Seul le professeur voit les travaux remis. Pour corriger, remets une nouvelle version : l'ancienne reste.").into(),
            page: Some(crate::aide::url("classe")),
        }
    }

    fn libelle_fin(&self) -> String {
        t!("Fermer").into()
    }

    fn terminer(&mut self) -> Result<(), String> {
        if self.tache.en_cours() { Err(t!("l'envoi n'est pas fini").into()) } else { Ok(()) }
    }

    fn taille(&self) -> egui::Vec2 {
        vec2(720.0, 520.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn image(ctx: &egui::Context, t: f64, f: impl FnMut(&mut Ui)) {
        let e = egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))),
            ..Default::default()
        };
        let mut o = ctx.run_ui(e, f);
        o.textures_delta.clear();
    }

    fn acces_ecrit(d: &std::path::Path) -> (Acces, Cle) {
        let (mut a, c) = Acces::creer("copeaux-2026").unwrap_or_else(|e| panic!("{e}"));
        a.inactivite_min = 1;
        a.dossier_depot = d.join(DEPOTS).display().to_string();
        a.ecrire(&d.join(acces::FICHIER)).unwrap_or_else(|e| panic!("{e}"));
        (a, c)
    }

    #[test]
    fn a_password_forces_the_pupil_mode_until_it_is_given() {
        let d = std::env::temp_dir().join(format!("mc-app-classe-{}", std::process::id()));
        let maker = Prefs { maker_seul: true, ..Prefs::default() };
        let mut c = Classe::du_dossier(d.clone());
        assert_eq!((c.verrou(), c.mode(&maker)), (false, Mode::Maker));
        assert_eq!(c.mode(&Prefs { mode: Mode::Eleve, maker_seul: false, ..Prefs::default() }), Mode::Eleve);
        let (_, cle) = acces_ecrit(&d);
        c = Classe::du_dossier(d.clone());
        assert_eq!(c.mode(&maker), Mode::Eleve, "maker seulement ne contourne pas le mot de passe");
        c.cle = Some(cle);
        assert_eq!(c.mode(&maker), Mode::Prof);
        let ctx = egui::Context::default();
        theme::setup_fonts(&ctx);
        let mut p = Prefs::default();
        for (t, usine, mode) in
            [(1.0, false, Mode::Prof), (50.0, false, Mode::Prof), (70.0, true, Mode::Prof), (120.0, false, Mode::Prof), (131.0, false, Mode::Eleve)]
        {
            image(&ctx, t, |ui| {
                c.ui(ui.ctx(), &theme::DARK, &mut p, usine, "essai.nc");
            });
            assert_eq!(c.mode(&p), mode, "à {t} s");
        }
        // un fichier abîmé ne libère pas le poste
        std::fs::write(d.join(acces::FICHIER), "{").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Classe::du_dossier(d.clone()).mode(&maker), Mode::Eleve);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_teacher_goes_back_to_maker_mode_and_keeps_the_class() {
        let d = std::env::temp_dir().join(format!("mc-app-maker-{}", std::process::id()));
        let (_, cle) = acces_ecrit(&d);
        let ctx = egui::Context::default();
        theme::setup_fonts(&ctx);
        let mut c = Classe::du_dossier(d.clone());
        let mut p = Prefs { mode: Mode::Prof, ..Prefs::default() };
        // réponse à la demande du mot de passe, comme si le calcul venait de finir
        let repondre = |c: &mut Classe, p: &mut Prefs, pour: Pour, x: Result<Cle, String>| {
            c.demander(pour);
            let Some(q) = &mut c.demande else { panic!("pas de demande") };
            assert_eq!(q.pour, pour);
            q.tache.lancer(&ctx, move || x.map(|k| (None, k)));
            let (mut garde, fin) = (false, Instant::now() + Duration::from_secs(5));
            while c.demande.as_ref().is_some_and(|q| q.message.is_empty()) && Instant::now() < fin {
                image(&ctx, 0.0, |ui| garde |= c.ui(ui.ctx(), &theme::DARK, p, false, "").enregistrer);
                std::thread::sleep(Duration::from_millis(5));
            }
            garde
        };
        // un mot de passe refusé ne libère pas le poste
        assert!(!repondre(&mut c, &mut p, Pour::Maker, Err("refusé".into())));
        assert_eq!((c.verrou(), c.mode(&p)), (true, Mode::Eleve));
        // le bon rend le poste au mode maker, encore après un redémarrage
        assert!(repondre(&mut c, &mut p, Pour::Maker, Ok(cle.clone())), "préférences à enregistrer");
        assert_eq!((c.protection(), c.mode(&p)), (Protection::Suspendue, Mode::Maker));
        c = Classe::du_dossier(d.clone());
        assert_eq!((c.protection(), c.mode(&p)), (Protection::Suspendue, Mode::Maker));
        // la protection se remet avec le même mot de passe, sans créer d'autre clé
        repondre(&mut c, &mut p, Pour::Prof, Ok(cle.clone()));
        assert_eq!((c.protection(), c.mode(&p)), (Protection::Posee, Mode::Prof));
        c = Classe::du_dossier(d.clone());
        assert_eq!(c.mode(&p), Mode::Eleve);
        assert_eq!(c.acces.as_ref().and_then(|a| a.ouvrir("copeaux-2026")), Some(cle), "même clé, donc liste et journal lisibles");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_work_is_handed_in_then_goes_through_the_queue() {
        let d = std::env::temp_dir().join(format!("mc-app-remise-{}", std::process::id()));
        let r = ReglagesEspace { dossier: d.display().to_string(), ..ReglagesEspace::default() };
        r.ouvrir().and_then(|e| e.preparer()).unwrap_or_else(|e| panic!("{e}"));
        let (mut a, cle) = acces_ecrit(&d);
        a.liste = Liste::lire("zdurand;DURAND;Zoé;5A\nlmartin;MARTIN;Léo;5A").unwrap_or_else(|e| panic!("{e}")).0;
        a.session_commune = true;
        let ctx = egui::Context::default();
        theme::setup_fonts(&ctx);
        let remise = a.remise().unwrap_or_else(|| panic!("pas de remise"));
        let mut e = Envoi::new(
            Travail { contenu: b"projet".to_vec(), depot: Depot { projet: "Badge".into(), duree_s: 600.0, ..Depot::default() } },
            &a,
            remise,
        );
        (e.travail.depot.session, e.travail.depot.classe) = ("zdurand".into(), "5A".into());
        e.travail.depot.equipe.push("lmartin".into());
        e.envoyer(&ctx);
        let fin = Instant::now() + Duration::from_secs(5);
        while !e.fait && Instant::now() < fin {
            image(&ctx, 0.0, |ui| e.contenu(ui, "remise", &Style::SOMBRE));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(e.fait, "{:?}", e.message);

        let prefs = Prefs { espace: r.clone(), ..Prefs::default() };
        let mut p = Prof::new(d.join(acces::FICHIER), a.clone(), cle, &prefs);
        p.liste = a.liste.clone();
        p.file = File::default();
        p.tache.lancer(&ctx, move || Fait::Releve(relever(&r, &[])));
        let attendre = |p: &mut Prof| {
            let fin = Instant::now() + Duration::from_secs(5);
            while p.tache.en_cours() && Instant::now() < fin {
                for e in p.etapes() {
                    image(&ctx, 0.0, |ui| p.contenu(ui, e.id, &Style::SOMBRE));
                }
            }
        };
        attendre(&mut p);
        assert_eq!(p.file.passages.len(), 1, "{:?}", p.message);
        let dep = p.file.passages[0].depot.clone();
        assert_eq!((p.lignes[0].noms.as_str(), p.lignes[0].action), ("DURAND Zoé, MARTIN Léo", Action::Depot));
        let (r2, f) = (prefs.espace.clone(), dep.fichier.clone());
        p.tache.lancer(&egui::Context::default(), move || {
            Fait::Range(r2.ouvrir().and_then(|e| e.ranger(&f, DEPOTS, VALIDES).map(|()| (f, Action::Valide))))
        });
        attendre(&mut p);
        assert_eq!(p.file.passages[0].etat, Etat::Valide);
        assert!(d.join(VALIDES).join(&dep.fichier).is_file() && !d.join(DEPOTS).join(&dep.fichier).exists());
        p.efface = "5A".into();
        p.effacer();
        assert!(p.file.passages.is_empty() && p.liste.0.is_empty() && p.lignes.iter().all(|l| l.classe != "5A"));
        let _ = std::fs::remove_dir_all(d);
    }
}
