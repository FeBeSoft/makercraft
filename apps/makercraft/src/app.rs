//! Fenêtre principale : barre du haut (sélecteur d'ateliers à gauche, menus, état de la
//! machine, options), contenu de l'atelier actif, barre d'état ; fenêtres « Options » (qui
//! contient l'À propos) et exécution d'une commande d'extension.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, Key, KeyboardShortcut, Modifiers, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions,
    Ui, UiBuilder, pos2, vec2,
};
use makercraft_langue::{t, tc, tf};
use makercraft_ext_api::{CommandSpec, Host};

use crate::ateliers::{self, Atelier, Family, cnc, machines, outils};
use crate::classe::Protection;
use crate::hote::{self, CommandDialog};
use crate::icons::{self, Icon};
use crate::options::{self, Options, Page};
use crate::prefs::{Mode, Prefs, ThemeChoice};
use crate::ribbon::{self, Ribbon, Tab};
use crate::switcher::Switcher;
use crate::theme::{self, Palette};
use crate::widgets;

pub const ICON_PNG: &[u8] = include_bytes!("../../../assets/branding/makercraft-256.png");

/// Barre d'accès rapide (logo, menus, document, état de la machine, options).
const QUICK_H: f32 = 40.0;
const STATUS_H: f32 = 30.0;
/// Largeur du sélecteur d'ateliers, à gauche du ruban.
const SWITCH_W: f32 = 104.0;

pub struct App {
    prefs: Prefs,
    applied_theme: Option<ThemeChoice>,
    host: Host,
    host_error: Option<String>,
    menus: BTreeMap<String, Vec<CommandSpec>>,
    atelier: Atelier,
    switcher: Switcher,
    ribbon: Ribbon,
    logo: Option<TextureHandle>,
    cnc: cnc::Cnc,
    machines: machines::Machines,
    outils: outils::Outils,
    options: Options,
    /// Écran d'ouverture.
    accueil: crate::accueil::Accueil,
    /// Fichiers récents disparus du disque.
    veille: crate::recents::Veille,
    /// Fenêtre « Mettre à jour ».
    updater: crate::update::Updater,
    /// Interface Charly : installation et fenêtre (programme séparé).
    charly: crate::interface_charly::InterfaceCharly,
    /// Mode prof ou élève, mot de passe, file d'attente et remise des travaux.
    classe: crate::classe::Classe,
    /// Fenêtre « Mon espace de rangement ».
    rangement: Option<(crate::espace::Rangement, makercraft_assistant_ui::Fenetre)>,
    /// Projet modifié : action en attente de la réponse « Enregistrer ? ».
    confirm: Option<Pending>,
    /// Copie automatique laissée par un plantage, à proposer (t006).
    recovery: Option<crate::reprise::Recovery>,
    /// Fermeture accordée (après enregistrement ou « Ne pas enregistrer »).
    closing_ok: bool,
    /// Fermeture demandée pendant un usinage : choix attendu.
    quitter_usinage: bool,
    /// Titre de la fenêtre Windows déjà envoyé.
    title: String,
    command: Option<CommandDialog>,
    textures_tried: bool,
    status: String,
    /// Images déjà affichées (les premières sont redemandées : la fenêtre apparaît après elles).
    frames: u32,
}

/// Ce qui attend la réponse à « Enregistrer les modifications ? ».
enum Pending {
    Quit,
    New,
    Open(PathBuf),
    OpenDialog,
}

enum Action {
    /// Écran d'ouverture, et ce qu'on y choisit.
    Accueil,
    Recuperer,
    /// Nouveau projet CNC.
    New,
    OpenDialog,
    Open(PathBuf),
    /// Langue choisie sur l'écran d'ouverture.
    Langue(String),
    /// Retirer un fichier de la liste des récents.
    Oublier(PathBuf),
    Atelier(Atelier),
    Options(Page),
    Command(CommandSpec),
    /// Commande du ruban de l'atelier actif.
    Ribbon(&'static str),
    /// Outil de dessin double-cliqué : répété jusqu'à Échap.
    Verrouiller(&'static str),
    /// Choix dans une liste déroulante du ruban : identifiant et rang choisi.
    RibbonChoice(&'static str, usize),
    /// Saisie dans un champ du ruban : (identifiant, texte).
    RibbonText(&'static str, String),
    /// Classe : mode prof, fenêtre du prof, retour au mode élève, remise d'un travail.
    ModeProf,
    Classe,
    ModeEleve,
    ModeMaker,
    Remettre,
    /// Mon espace de rangement.
    Rangement,
    /// Aide sur la rubrique en cours (F1, menu Aide).
    Help,
    Quit,
}

impl App {
    pub fn new(files: Vec<PathBuf>) -> Self {
        let prefs = Prefs::load();
        if !cfg!(test) {
            prefs.activer_langue();
            prefs.activer_monnaie();
            prefs.activer_souris();
            prefs.activer_unites();
        }
        let (host, host_error) = hote::load();
        let menus = hote::menu_tree(&host);
        let mut machines = machines::Machines::from_prefs(&prefs);
        machines.refresh_ports();
        let outils = outils::Outils::from_prefs(&prefs);
        let atelier = if prefs.remember_atelier { Atelier::from_id(&prefs.last_atelier).filter(|a| a.available()) } else { None };
        let mut app = Self {
            prefs,
            applied_theme: None,
            host,
            host_error,
            menus,
            atelier: atelier.unwrap_or(Atelier::Cnc),
            switcher: Switcher::default(),
            ribbon: Ribbon::default(),
            logo: None,
            cnc: cnc::Cnc::default(),
            machines,
            outils,
            options: Options::default(),
            accueil: crate::accueil::Accueil::default(),
            veille: crate::recents::Veille::default(),
            updater: crate::update::Updater::default(),
            charly: crate::interface_charly::InterfaceCharly::default(),
            classe: crate::classe::Classe::default(),
            rangement: None,
            confirm: None,
            recovery: crate::reprise::pending(),
            closing_ok: false,
            quitter_usinage: false,
            title: String::new(),
            command: None,
            textures_tried: false,
            status: t!("Prêt").to_owned(),
            frames: 0,
        };
        app.ribbon.chosen = app.prefs.ribbon_variants.clone();
        if app.prefs.check_updates {
            let v = app.interfaces();
            app.updater.check_quietly(v);
        }
        if let Some(e) = &app.host_error {
            app.status = tf!("Extensions : {e}");
        }
        app.accueil.ouvert = app.prefs.accueil;
        for f in files.into_iter().take(1) {
            app.open(&f);
        }
        app
    }

    fn pal(&self) -> &'static Palette {
        match self.prefs.theme {
            ThemeChoice::Light => &theme::LIGHT,
            ThemeChoice::Dark => &theme::DARK,
        }
    }

    fn save_prefs(&mut self) {
        if let Err(e) = self.prefs.save() {
            self.status = tf!("Préférences non enregistrées : {e}");
        }
    }

    fn set_atelier(&mut self, at: Atelier) {
        self.accueil.ouvert = false;
        if at != self.atelier {
            self.ribbon.tab = 0;
        }
        self.atelier = at;
        if at == Atelier::Cnc {
            self.cnc.refresh_tools();
        }
        if at == Atelier::Machines && self.machines.port.is_empty() {
            self.machines.refresh_ports();
        }
        if self.prefs.last_atelier != at.id() {
            self.prefs.last_atelier = at.id().to_owned();
            self.save_prefs();
        }
    }

    fn open(&mut self, path: &Path) {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let r = if matches!(ext.as_str(), "nc" | "gcode" | "ngc" | "tap") {
            self.atelier = Atelier::Machines;
            self.machines.load_program(path)
        } else {
            self.atelier = Atelier::Cnc;
            self.cnc.open(path)
        };
        match r {
            Ok(msg) => {
                self.accueil.ouvert = false;
                self.status = msg;
                self.prefs.add_recent(path);
                self.save_prefs();
                if self.atelier == Atelier::Cnc && self.recovery.is_none() {
                    self.recovery = crate::reprise::side_pending(path);
                }
            }
            Err(e) => self.status = tf!("Ouverture impossible : {e}"),
        }
    }

    /// Fenêtre « Reprendre le travail non enregistré ? » (t006).
    fn recovery_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(r) = self.recovery.clone() else { return };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("reprise-apres-plantage")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(t!("Reprendre le travail non enregistré ?")).font(theme::bold(15.0)));
            ui.add_space(4.0);
            ui.label(RichText::new(tf!("Une copie automatique de « {} » ({}) est plus récente que le dernier enregistrement : MakerCraft s'est sans doute arrêté avant d'enregistrer.", r.name(), r.age)).color(pal.weak));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(t!("Reprendre la copie")).clicked() {
                    choice = Some(true);
                }
                if ui.button(t!("Ignorer et effacer la copie")).clicked() {
                    choice = Some(false);
                }
            });
        });
        match choice {
            Some(true) => {
                self.recovery = None;
                self.set_atelier(Atelier::Cnc);
                self.status = self.cnc.recover(&r).unwrap_or_else(|e| tf!("Copie illisible : {e}"));
                crate::reprise::clear(r.original.as_deref());
            }
            Some(false) => {
                self.recovery = None;
                crate::reprise::clear(r.original.as_deref());
                if r.copy.file_name().is_some_and(|n| n.to_string_lossy().starts_with("~$")) {
                    let _ = std::fs::remove_file(&r.copy);
                }
            }
            None => {}
        }
    }

    fn open_dialog(&mut self) {
        let mut d = rfd::FileDialog::new().set_title(t!("Ouvrir"));
        for (name, exts) in cnc::open_filters() {
            d = d.add_filter(name, &exts);
        }
        d = d.add_filter(t!("Programme G-code"), &["nc", "gcode", "ngc", "tap"]);
        if let Some(dir) = self.prefs.start_dir() {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.pick_file() {
            self.open(&p);
        }
    }

    fn load_textures(&mut self, ctx: &egui::Context) {
        if self.textures_tried {
            return;
        }
        self.textures_tried = true;
        if let Ok(img) = image::load_from_memory(ICON_PNG) {
            let rgba = img.resize(128, 128, image::imageops::FilterType::Lanczos3).to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            self.logo = Some(ctx.load_texture("logo", ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), TextureOptions::LINEAR));
        }
    }

    /// Le projet CNC a des modifications non enregistrées que `p` ferait perdre.
    fn would_lose(&self, p: &Pending) -> bool {
        let cnc_file = |path: &Path| {
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            !matches!(ext.as_str(), "nc" | "gcode" | "ngc" | "tap")
        };
        self.cnc.dirty()
            && match p {
                Pending::Quit | Pending::New => true,
                Pending::Open(path) => cnc_file(path),
                Pending::OpenDialog => self.atelier.family() == Family::Cnc,
            }
    }

    /// Fait l'action, sans plus rien demander.
    fn proceed(&mut self, p: Pending, ctx: &egui::Context) {
        match p {
            Pending::Quit => {
                crate::reprise::clear(self.cnc.path.as_deref());
                self.closing_ok = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Pending::New => {
                crate::reprise::clear(self.cnc.path.as_deref());
                self.set_atelier(Atelier::Cnc);
                self.ribbon_command("cnc.nouveau");
            }
            Pending::Open(path) => self.open(&path),
            Pending::OpenDialog => self.open_dialog(),
        }
    }

    /// Demande d'abord s'il faut enregistrer, si l'action ferait perdre des modifications.
    fn guarded(&mut self, p: Pending, ctx: &egui::Context) {
        if matches!(p, Pending::Quit) && self.machines.usine() {
            self.quitter_usinage = true;
            return;
        }
        if self.would_lose(&p) {
            self.confirm = Some(p);
        } else {
            self.proceed(p, ctx);
        }
    }

    /// Fenêtre « Un usinage est en cours » : on ne quitte pas en laissant la machine tourner seule.
    fn usinage_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        if !self.quitter_usinage {
            return;
        }
        let (mut arret, mut reste) = (false, false);
        egui::Modal::new(egui::Id::unique("quitter-usinage")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(t!("Un usinage est en cours")).font(theme::bold(15.0)));
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(t!("Quitter arrête la machine et la broche : le programme ne pourra reprendre qu'à une ligne choisie.")).color(pal.weak)).wrap());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                reste = ui.button(t!("Laisser l'usinage continuer")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                arret = ui.button(RichText::new(t!("Arrêter la machine et quitter")).color(pal.bad)).clicked();
            });
        });
        if arret {
            self.machines.tout_arreter();
        }
        if arret || reste || !self.machines.usine() {
            self.quitter_usinage = false;
        }
        if arret {
            if self.would_lose(&Pending::Quit) { self.confirm = Some(Pending::Quit) } else { self.proceed(Pending::Quit, ctx) }
        }
    }

    /// Fenêtre « Enregistrer les modifications ? ».
    fn confirm_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        if self.confirm.is_none() {
            return;
        }
        let name =
            self.cnc.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| t!("Sans titre.mkc").to_owned(), |n| n.to_string_lossy().into_owned());
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("enregistrer-avant")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(t!("Enregistrer les modifications ?")).font(theme::bold(15.0)));
            ui.add_space(4.0);
            ui.label(RichText::new(tf!("Le projet « {name} » a été modifié depuis le dernier enregistrement.")).color(pal.weak));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(t!("Enregistrer")).clicked() {
                    choice = Some(0);
                }
                if ui.button(t!("Ne pas enregistrer")).clicked() {
                    choice = Some(1);
                }
                if ui.button(t!("Annuler")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    choice = Some(2);
                }
            });
        });
        match choice {
            Some(0) => {
                self.ribbon_command("cnc.enregistrer");
                if let Some(p) = self.confirm.take()
                    && !self.cnc.dirty()
                {
                    self.proceed(p, ctx);
                }
            }
            Some(1) => {
                if let Some(p) = self.confirm.take() {
                    self.proceed(p, ctx);
                }
            }
            Some(_) => self.confirm = None,
            None => {}
        }
    }

    fn run(&mut self, a: Action, ctx: &egui::Context) {
        match a {
            // les boutons du ruban posent la même question que le menu Fichier
            Action::New | Action::Ribbon("cnc.nouveau") => self.guarded(Pending::New, ctx),
            Action::OpenDialog | Action::Ribbon("cnc.ouvrir") => self.guarded(Pending::OpenDialog, ctx),
            Action::Open(p) => self.guarded(Pending::Open(p), ctx),
            Action::Accueil => self.accueil.ouvert = true,
            Action::Recuperer => self.recovery = crate::reprise::pending(),
            Action::Langue(l) => {
                self.prefs.langue = l;
                self.save_prefs();
                self.afficher_langue();
            }
            Action::Oublier(p) => {
                self.prefs.oublier(&p);
                self.save_prefs();
            }
            Action::Atelier(at) => self.set_atelier(at),
            Action::Options(page) => self.options.show_page(&self.prefs, page),
            Action::Command(spec) => self.command = Some(CommandDialog::new(&spec)),
            Action::Ribbon(id) => self.ribbon_command(id),
            Action::Verrouiller(id) => {
                let mut req = Vec::new();
                self.cnc.verrouiller(id, &mut req);
                self.cnc_requests(req);
            }
            Action::RibbonChoice(id, i) => {
                if id.starts_with("machine.") {
                    let mut req = Vec::new();
                    self.machines.choose(id, i, &self.prefs, &mut req);
                    self.machines_requests(req);
                } else if id.starts_with("outils.") {
                    self.outils.choose(id, i);
                }
            }
            Action::RibbonText(id, t) => {
                if id.starts_with("outils.") {
                    self.outils.text(id, &t);
                }
            }
            Action::ModeProf => self.classe.demander(crate::classe::Pour::Prof),
            Action::Classe => self.classe.ouvrir_prof(&self.prefs),
            Action::ModeEleve => self.classe.verrouiller(),
            Action::ModeMaker if self.classe.verrou() => self.classe.demander(crate::classe::Pour::Maker),
            Action::ModeMaker => {
                self.prefs.mode = Mode::Maker;
                self.save_prefs();
            }
            Action::Remettre => match self.cnc.travail() {
                Ok(t) => self.classe.ouvrir_remise(t),
                Err(e) => self.status = e,
            },
            Action::Rangement => {
                let projet = self.cnc.octets().ok().map(|b| (self.cnc.file_name().unwrap_or_else(|| "projet.mkc".to_owned()).trim_end_matches(['*', ' ']).to_owned(), b));
                self.rangement = Some((crate::espace::Rangement::new(&self.prefs.espace, projet), makercraft_assistant_ui::Fenetre::new("rangement")));
            }
            Action::Help => self.open_help(ctx),
            Action::Quit => self.guarded(Pending::Quit, ctx),
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, entree: &mut egui::RawInput) {
        crate::separateur::corriger(ctx, entree);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.applied_theme != Some(self.prefs.theme) {
            self.applied_theme = Some(self.prefs.theme);
            theme::apply(&ctx, self.pal());
        }
        self.load_textures(&ctx);
        if self.frames < 10 {
            self.frames += 1;
            ctx.request_repaint();
        }
        self.machines.poll(&ctx);
        // le mot de passe du prof l'emporte sur le mode écrit dans les préférences
        self.prefs.mode = self.classe.mode(&self.prefs);
        self.machines.validation = self.classe.verrou();
        // pas pendant les options : le dossier commun est peut-être en cours de saisie
        if !self.options.open {
            self.cnc.lecteur = self.charly.lecteur(&self.prefs.dossier_modules);
            self.machines.lecteur.clone_from(&self.cnc.lecteur);
        }
        let cuts = self.machines.take_cuts();
        if !cuts.is_empty() {
            self.status = self.outils.log_cuts(&cuts);
        }
        let pal = self.pal();
        let mut actions: Vec<Action> = Vec::new();
        let liste_visible = self.accueil.ouvert || self.options.open || egui::Popup::is_any_open(&ctx);
        let disparus = self.veille.disparus(&ctx, liste_visible, &self.prefs.recents);
        if !disparus.is_empty() {
            for p in &disparus {
                self.prefs.oublier(p);
                self.options.draft.oublier(p);
            }
            self.save_prefs();
        }
        // fichiers déposés dans la fenêtre
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        actions.extend(dropped.into_iter().take(1).map(Action::Open));
        if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::N))) {
            actions.push(Action::New);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::O))) {
            actions.push(Action::OpenDialog);
        }
        // aide contextuelle : état posé pour l'image ; Maj+F1 ouvre la page de l'écran en cours
        crate::aide_contexte::poser(&ctx, self.prefs.aide_contextuelle, &self.prefs.aide_maitrisee, pal.blue);
        if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F1)) {
            crate::aide_contexte::ouvrir(&ctx, &self.help_topic());
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            actions.push(Action::Help);
        }
        if self.atelier == Atelier::Cnc && ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::S))) {
            actions.push(Action::Ribbon("cnc.enregistrer"));
        }
        // Ctrl+Z / Ctrl+Y (ou Ctrl+Maj+Z) : annuler, rétablir, hors saisie de texte
        if self.atelier == Atelier::Cnc && !ctx.egui_wants_keyboard_input() {
            if ctx.input_mut(|i| {
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z))
                    || i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Y))
            }) {
                actions.push(Action::Ribbon("cnc.retablir"));
            }
            if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Z))) {
                actions.push(Action::Ribbon("cnc.annuler"));
            }
        }

        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.window)).show(ui, |ui| {
            let full = ui.max_rect();
            let quick = Rect::from_min_size(full.min, vec2(full.width(), QUICK_H));
            if self.accueil.ouvert {
                let status = Rect::from_min_max(pos2(full.left(), full.bottom() - STATUS_H), full.max);
                self.quick_bar(ui, quick, pal, &mut actions);
                if self.status_bar(ui, status, pal) {
                    actions.push(Action::Atelier(Atelier::Machines));
                }
                let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(quick.left_bottom(), status.right_top())));
                use crate::accueil::Choix;
                match self.accueil.ui(&mut c, pal, &self.prefs.recents, self.recovery.is_some() || crate::reprise::existe()) {
                    Some(Choix::Atelier) => actions.push(Action::Atelier(self.atelier)),
                    Some(Choix::Nouveau) => actions.push(Action::New),
                    Some(Choix::Modele) => {
                        actions.push(Action::Atelier(Atelier::Cnc));
                        actions.push(Action::Ribbon("cnc.projet.modele"));
                    }
                    Some(Choix::Ouvrir) => actions.push(Action::OpenDialog),
                    Some(Choix::Recuperer) => actions.push(Action::Recuperer),
                    Some(Choix::Fichier(p)) => actions.push(Action::Open(p)),
                    Some(Choix::Oublier(p)) => actions.push(Action::Oublier(p)),
                    Some(Choix::Machines) => actions.push(Action::Atelier(Atelier::Machines)),
                    Some(Choix::Outils) => actions.push(Action::Atelier(Atelier::Outils)),
                    Some(Choix::Langue(l)) => actions.push(Action::Langue(l)),
                    None => {}
                }
                return;
            }
            let rib_h = if self.ribbon.collapsed { ribbon::TAB_ROW_H } else { ribbon::TAB_ROW_H + ribbon::BODY_H };
            let rib = Rect::from_min_size(quick.left_bottom(), vec2(full.width(), rib_h));
            let status = Rect::from_min_max(pos2(full.left(), full.bottom() - STATUS_H), full.max);
            let body = Rect::from_min_max(pos2(full.left() + 18.0, rib.bottom() + 16.0), pos2(full.right() - 18.0, status.top() - 14.0));
            self.quick_bar(ui, quick, pal, &mut actions);
            self.ribbon_area(ui, rib, pal, &mut actions);
            if self.status_bar(ui, status, pal) {
                actions.push(Action::Atelier(Atelier::Machines));
            }
            let mut b = ui.new_child(UiBuilder::new().max_rect(body));
            self.body(&mut b, pal);
        });
        // fenêtre surgissante de l'aide, puis retour des gestes dans les préférences
        crate::aide_contexte::fenetre(&ctx);
        let aide = crate::aide_contexte::reprendre(&ctx);
        if aide.livre {
            actions.push(Action::Help);
        }
        if aide.maitrisees != self.prefs.aide_maitrisee {
            self.prefs.aide_maitrisee = aide.maitrisees;
            self.save_prefs();
        }

        // fermeture de la fenêtre (croix, Alt+F4) avec un projet modifié : demander d'abord
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing_ok {
            if self.machines.usine() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.quitter_usinage = true;
            } else if self.would_lose(&Pending::Quit) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm = Some(Pending::Quit);
            } else {
                // fermeture normale : plus besoin des copies automatiques
                crate::reprise::clear(self.cnc.path.as_deref());
            }
        }
        self.usinage_window(&ctx, pal);
        self.confirm_window(&ctx, pal);
        self.recovery_window(&ctx, pal);
        // enregistrement automatique du projet modifié (t006)
        if self.recovery.is_none()
            && let Some(next) = self.cnc.autosave_tick()
        {
            ctx.request_repaint_after(next);
        }
        // barre de titre de Windows (et barre des tâches) : fichier, puis logiciel et version
        let title = match self.cnc.file_name().filter(|_| self.atelier.family() == Family::Cnc) {
            Some(f) => format!("{f} - MakerCraft {}", crate::about::version_label()),
            None => tf!("MakerCraft {}", crate::about::version_label()),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if self.updater.ui(&ctx, pal, &mut self.prefs) {
            self.save_prefs();
        }
        if let Some(v) = self.updater.publiee(t!("Interface Charly")) {
            self.charly.annoncer(v);
        }
        if self.options.open {
            match self.options.ui(&ctx, pal, &self.host, self.logo.as_ref(), &mut self.charly, self.classe.protection()) {
                options::Outcome::Apply(p) => {
                    let langue = self.prefs.langue != p.langue;
                    self.prefs = *p;
                    self.save_prefs();
                    self.prefs.activer_monnaie();
                    self.prefs.activer_souris();
                    self.prefs.activer_unites();
                    if langue {
                        self.afficher_langue();
                    }
                    self.status = t!("Options enregistrées").to_owned();
                }
                options::Outcome::Classe => {
                    self.options.open = false;
                    actions.push(if self.prefs.mode == Mode::Prof && self.classe.verrou() { Action::Classe } else { Action::ModeProf });
                }
                options::Outcome::ModeMaker => {
                    self.options.open = false;
                    actions.push(Action::ModeMaker);
                }
                options::Outcome::Run(spec) => actions.push(Action::Command(spec)),
                options::Outcome::CheckUpdates => {
                    let v = self.interfaces();
                    self.updater.start(v);
                }
                options::Outcome::Charly(d) => {
                    // la fenêtre de l'Interface remplace celle des options
                    self.options.open = false;
                    let dossier = self.options.draft.dossier_modules.clone();
                    if dossier != self.prefs.dossier_modules {
                        self.prefs.dossier_modules = dossier.clone();
                        self.save_prefs();
                    }
                    self.charly.demande(d, &dossier);
                }
                options::Outcome::None => {}
            }
        }
        if std::mem::take(&mut self.updater.installer_charly) {
            let dossier = self.prefs.dossier_modules.clone();
            self.charly.demande(crate::interface_charly::Demande::Installer, &dossier);
        }
        self.charly.ui(&ctx, pal);
        if let Some(r) = self.machines.isel_ui(&ctx, pal, &self.prefs.isel) {
            self.prefs.isel = r;
            self.save_prefs();
        }
        self.classe_ui(&ctx, pal);
        if let Some(d) = &mut self.command
            && !d.show(&ctx, &self.host, pal)
        {
            self.command = None;
        }
        if !actions.is_empty() && !ctx.will_discard() {
            for a in actions {
                self.run(a, &ctx);
            }
            ctx.request_repaint();
        }
        crate::separateur::retenir(&ctx);
    }
}

impl App {
    /// Barre d'accès rapide : logo et nom, menu Fichier, Ouvrir / Enregistrer / Annuler /
    /// Rétablir, onglet du document ; à droite les menus Extensions et Aide, l'état de la
    /// machine et les options.
    fn quick_bar(&mut self, ui: &mut Ui, r: Rect, pal: &Palette, actions: &mut Vec<Action>) {
        let p = ui.painter().clone();
        p.rect_filled(r, CornerRadius::ZERO, pal.bar);
        p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, pal.bar_line));
        // nom, version et fichier sont dans la barre de titre de Windows : ici, les menus seulement
        // à gauche
        let left = Rect::from_min_max(pos2(r.left() + 10.0, r.top() + 5.0), pos2(r.center().x + 120.0, r.bottom() - 5.0));
        let mut m = ui.new_child(UiBuilder::new().max_rect(left).layout(egui::Layout::left_to_right(egui::Align::Center)));
        menu_style(&mut m, pal);
        self.file_menu(&mut m, pal, actions);
        m.add_space(6.0);
        if quick_button(&mut m, pal, Icon::New, t!("Nouveau projet (Ctrl+N)"), true) {
            actions.push(Action::New);
        }
        if quick_button(&mut m, pal, Icon::Open, t!("Ouvrir (Ctrl+O)"), true) {
            actions.push(Action::OpenDialog);
        }
        let cnc = self.atelier == Atelier::Cnc;
        for (icon, tip, id) in [
            (Icon::Save, t!("Enregistrer (Ctrl+S)"), "cnc.enregistrer"),
            (Icon::Undo, tc!("historique", "Annuler"), "cnc.annuler"),
            (Icon::Redo, t!("Rétablir"), "cnc.retablir"),
        ] {
            if quick_button(&mut m, pal, icon, if cnc { tip } else { t!("Dans l'atelier CNC") }, cnc) {
                actions.push(Action::Ribbon(id));
            }
        }
        if self.atelier.family() == Family::Cnc
            && let Some(n) = self.cnc.file_name()
        {
            m.add_space(12.0);
            doc_tab(&mut m, pal, &n, self.atelier.family().accent(pal));
        }
        // à droite (de droite à gauche) : options, état de la machine, menus
        let right = Rect::from_min_max(pos2(r.center().x + 130.0, r.top() + 5.0), pos2(r.right() - 12.0, r.bottom() - 5.0));
        let mut rr = ui.new_child(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)));
        menu_style(&mut rr, pal);
        // tout à droite : Aide, puis Options à sa gauche
        self.help_menu(&mut rr, actions);
        self.mode_menu(&mut rr, actions);
        rr.add_space(6.0);
        let largeur = p.layout_no_wrap(t!("Options").to_owned(), theme::regular(13.5), pal.text).size().x + 46.0;
        let (gear, g) = rr.allocate_exact_size(vec2(largeur.max(100.0), 30.0), Sense::click());
        g.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("Options")));
        p.rect_filled(gear, CornerRadius::same(8), if g.hovered() { pal.hover } else { pal.bar });
        p.rect_stroke(gear, CornerRadius::same(8), Stroke::new(1.0, pal.line2), egui::StrokeKind::Inside);
        icons::paint(&p, Rect::from_min_size(pos2(gear.left() + 11.0, gear.center().y - 8.0), vec2(16.0, 16.0)), Icon::Machines, pal.weak);
        p.text(pos2(gear.left() + 34.0, gear.center().y), Align2::LEFT_CENTER, t!("Options"), theme::regular(13.5), pal.text);
        if g.clicked() {
            actions.push(Action::Options(Page::General));
        }
        // à gauche d'Options : vérification des mises à jour, à la demande
        rr.add_space(8.0);
        let newer = self.updater.newer(&self.prefs).map(|r| if r.name.is_empty() { r.tag.clone() } else { r.name.clone() }).or_else(|| self.updater.interface_newer());
        let ulabel = t!("Mettre à jour");
        let uw = p.layout_no_wrap(ulabel.to_owned(), theme::regular(13.0), pal.text).size().x;
        let (ub, ur) = rr.allocate_exact_size(vec2(uw + 38.0, 28.0), Sense::click());
        ur.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, ulabel));
        p.rect_filled(ub, CornerRadius::same(8), if ur.hovered() { pal.hover } else { pal.bar });
        p.rect_stroke(ub, CornerRadius::same(8), Stroke::new(1.0, if newer.is_some() { pal.orange } else { pal.line2 }), egui::StrokeKind::Inside);
        icons::paint(
            &p,
            Rect::from_min_size(pos2(ub.left() + 10.0, ub.center().y - 8.0), vec2(16.0, 16.0)),
            Icon::Down,
            if newer.is_some() { pal.orange } else { pal.weak },
        );
        p.text(pos2(ub.left() + 30.0, ub.center().y), Align2::LEFT_CENTER, ulabel, theme::regular(13.0), pal.text);
        let tip = match &newer {
            Some(n) => tf!("Nouvelle version disponible : {n}. Cliquer pour voir les détails."),
            None => t!("Vérifier sur GitHub s'il existe une nouvelle version (connexion seulement à la demande)").to_owned(),
        };
        if ur.on_hover_text(tip).clicked() {
            let v = self.interfaces();
            self.updater.start(v);
        }
        if self.prefs.extensions_menu {
            rr.add_space(10.0);
            self.extensions_menu(&mut rr, actions);
        }
    }

    /// Passe à la langue des préférences.
    fn afficher_langue(&mut self) {
        self.prefs.activer_langue();
        self.prefs.activer_monnaie();
        self.prefs.activer_souris();
        // les libellés des commandes sont lus au chargement des extensions
        let (host, erreur) = hote::load();
        self.menus = hote::menu_tree(&host);
        self.host = host;
        self.host_error = erreur;
    }

    /// Ruban : grand sélecteur d'ateliers à gauche, onglets et groupes de l'atelier actif.
    fn ribbon_area(&mut self, ui: &mut Ui, r: Rect, pal: &Palette, actions: &mut Vec<Action>) {
        let p = ui.painter().clone();
        p.rect_filled(r, CornerRadius::ZERO, pal.bar);
        p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, pal.bar_line));
        let sw = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 4.0), vec2(SWITCH_W - 12.0, r.height() - 8.0));
        let (mode, seul) = (self.classe.mode(&self.prefs), self.prefs.maker_seul && !self.classe.verrou());
        if let Some(at) = self.switcher.ui(ui, sw, pal, self.atelier, |a| a.visible(mode, seul)) {
            actions.push(Action::Atelier(at));
        }
        p.vline(r.left() + SWITCH_W, (r.top() + 6.0)..=(r.bottom() - 6.0), Stroke::new(1.0, pal.bar_line));
        let tabs = self.ribbon_tabs();
        let collapsed = self.ribbon.collapsed;
        // atelier CNC : les onglets du ruban sont les étapes, de la machine à l'usinage
        if self.atelier == Atelier::Cnc {
            self.ribbon.tab = self.cnc.step.index();
        }
        // atelier Machines : les onglets du ruban sont les pages (Accueil = pilotage, Fiche...)
        if self.atelier == Atelier::Machines {
            self.ribbon.tab = self.machines.tab_index();
        }
        // atelier Outils : un onglet par page (Accueil, Outils, Accessoires...)
        if self.atelier == Atelier::Outils {
            self.ribbon.tab = self.outils.tab_index();
        }
        let tr = Rect::from_min_max(pos2(r.left() + SWITCH_W + 6.0, r.top()), pos2(r.right() - 6.0, r.top() + ribbon::TAB_ROW_H));
        // atelier CNC : pastille de l'état de la machine après « Machine » (vert : connectée,
        // rouge : déconnectée) ; un clic mène à l'atelier Machines
        let tip = tf!("Machine : {} ; cliquer pour ouvrir l'atelier Machines", self.machines.state_label());
        let dot = (self.atelier == Atelier::Cnc)
            .then(|| (cnc::Step::Machine.index(), if self.machines.connected() { pal.ok } else { pal.bad }, tip.as_str()));
        if self.ribbon.tabs_ui(ui, tr, pal, &tabs, self.atelier.family().accent(pal), dot) {
            actions.push(Action::Atelier(Atelier::Machines));
        }
        if self.atelier == Atelier::Cnc {
            self.cnc.step = cnc::Step::from_index(self.ribbon.tab);
        }
        if self.atelier == Atelier::Machines {
            self.machines.set_tab(self.ribbon.tab);
        }
        if self.atelier == Atelier::Outils {
            self.outils.set_tab(self.ribbon.tab);
        }
        if !collapsed {
            p.hline(tr.left()..=r.right(), tr.bottom() - 0.5, Stroke::new(1.0, pal.bar_line));
            let br = Rect::from_min_max(pos2(tr.left(), tr.bottom()), pos2(r.right() - 6.0, r.bottom()));
            if let Some(id) = self.ribbon.body_ui(ui, br, pal, &tabs) {
                actions.push(Action::Ribbon(id));
                if self.ribbon.double {
                    actions.push(Action::Verrouiller(id));
                }
            }
            if std::mem::take(&mut self.ribbon.chosen_changed) {
                self.prefs.ribbon_variants = self.ribbon.chosen.clone();
                self.save_prefs();
            }
            if let Some((id, i)) = self.ribbon.picked.take() {
                actions.push(Action::RibbonChoice(id, i));
            }
            if let Some((id, t)) = self.ribbon.edited.take() {
                actions.push(Action::RibbonText(id, t));
            }
        }
    }

    fn ribbon_tabs(&self) -> Vec<Tab> {
        match self.atelier {
            Atelier::Cnc => self.cnc.ribbon(),
            Atelier::Machines => self.machines.ribbon(),
            Atelier::Outils => self.outils.ribbon(),
            _ => vec![Tab {
                label: t!("Accueil"),
                groups: Vec::new(),
                empty_note: t!("Cet atelier arrive dans une prochaine version : son ruban est vide pour l'instant."),
            }],
        }
    }

    /// Interfaces installées à côté de MakerCraft, pour la recherche de mises à jour.
    fn interfaces(&mut self) -> Vec<crate::update::Interface> {
        let v = self.charly.installee(&self.prefs.dossier_modules).map(|i| i.version.clone());
        v.map(|v| crate::update::Interface::new(t!("Interface Charly"), &v, crate::interface_charly::derniere_version)).into_iter().collect()
    }

    fn ribbon_command(&mut self, id: &str) {
        if id.starts_with("cnc.") {
            let mut req = Vec::new();
            self.cnc.command(id, &mut req);
            self.cnc_requests(req);
        } else if id.starts_with("machine.") {
            let mut req = Vec::new();
            self.machines.command(id, &mut req);
            self.machines_requests(req);
        } else if id.starts_with("outils.") {
            let mut req = Vec::new();
            self.outils.command(id, &mut req);
            self.outils_requests(req);
        }
    }

    fn outils_requests(&mut self, req: Vec<outils::Request>) {
        for r in req {
            match r {
                outils::Request::Status(s) => self.status = s,
                outils::Request::FicheCompacte(c) => {
                    self.prefs.fiche_compacte = c;
                    self.save_prefs();
                }
                outils::Request::Memoire(m) => {
                    if self.prefs.memoire_reception != m {
                        self.prefs.memoire_reception = m;
                        self.save_prefs();
                    }
                }
            }
        }
    }

    fn cnc_requests(&mut self, req: Vec<cnc::Request>) {
        for r in req {
            match r {
                cnc::Request::OpenDialog => self.open_dialog(),
                cnc::Request::Status(s) => self.status = s,
                cnc::Request::Sorties(s) => {
                    self.prefs.sorties = s;
                    self.save_prefs();
                }
                cnc::Request::SortiesSegments(s) => {
                    self.prefs.sorties_segments = s;
                    self.save_prefs();
                }
                cnc::Request::SortiesPouces(s) => {
                    self.prefs.sorties_pouces = s;
                    self.save_prefs();
                }
                cnc::Request::Recent(p) => {
                    self.prefs.add_recent(&p);
                    self.save_prefs();
                }
                cnc::Request::SendProgram(p) => match self.machines.load_program(&p) {
                    Ok(msg) => {
                        self.set_atelier(Atelier::Machines);
                        self.status = tf!("Programme ouvert dans l'atelier Machines : {msg}");
                    }
                    Err(e) => self.status = tf!("Programme illisible : {e}"),
                },
            }
        }
    }

    fn machines_requests(&mut self, req: Vec<machines::Request>) {
        for r in req {
            match r {
                machines::Request::Status(s) => self.status = s,
                machines::Request::Port(port, baud) => {
                    self.prefs.port = port;
                    self.prefs.baud = baud;
                    self.save_prefs();
                }
                machines::Request::Equipment(id, e) => {
                    self.prefs.equipment.insert(id, *e);
                    self.save_prefs();
                }
                machines::Request::Validation => self.classe.demander(crate::classe::Pour::Lancer),
                machines::Request::OptionsMachines => self.options.show_page(&self.prefs, Page::Machines),
                machines::Request::Outils => {
                    self.outils.page = outils::Page::Outils;
                    self.set_atelier(Atelier::Outils);
                }
            }
        }
    }

    /// Fenêtres de la classe et de l'espace de rangement.
    fn classe_ui(&mut self, ctx: &egui::Context, pal: &Palette) {
        let programme = self.machines.nom_programme();
        let r = self.classe.ui(ctx, pal, &mut self.prefs, self.machines.usine(), &programme);
        if r.enregistrer {
            self.save_prefs();
        }
        if let Some(d) = r.dire {
            self.status = d;
        }
        if r.lancer {
            self.machines.lancer_valide();
        }
        let mut ouvrir = r.ouvrir;
        if let Some((e, f)) = &mut self.rangement {
            let st = if pal.dark { &makercraft_assistant_ui::Style::SOMBRE } else { &makercraft_assistant_ui::Style::CLAIR };
            let issue = f.show(ctx, e, st, &self.prefs.assistants);
            let change = e.connexion.r != self.prefs.espace;
            if change {
                self.prefs.espace.clone_from(&e.connexion.r);
            }
            ouvrir = ouvrir.or(e.ouvrir.take());
            if issue != makercraft_assistant_ui::Issue::EnCours || ouvrir.is_some() {
                self.rangement = None;
            }
            if change {
                self.save_prefs();
            }
        }
        if let Some(p) = ouvrir {
            self.guarded(Pending::Open(p), ctx);
        }
    }

    /// Mode prof ou élève, dans la barre du haut : absent en mode maker.
    fn mode_menu(&self, m: &mut Ui, actions: &mut Vec<Action>) {
        let (mode, verrou) = (self.prefs.mode, self.classe.verrou());
        if mode == Mode::Maker {
            return;
        }
        m.menu_button(if mode == Mode::Prof { t!("Mode prof") } else { t!("Mode élève") }, |ui| {
            let mut l = Vec::new();
            if mode == Mode::Eleve && self.classe.remise_possible() {
                l.push((t!("Remettre mon travail..."), Action::Remettre));
            }
            match (mode, verrou) {
                (Mode::Prof, true) => l.extend([(t!("Ma classe..."), Action::Classe), (t!("Revenir en mode élève"), Action::ModeEleve), (t!("Revenir en mode maker..."), Action::ModeMaker)]),
                (_, true) => l.push((t!("Passer en mode prof..."), Action::ModeProf)),
                (_, false) => l.extend([
                    (t!("Revenir en mode maker"), Action::ModeMaker),
                    (if self.classe.protection() == Protection::Suspendue { t!("Remettre la protection...") } else { t!("Poser un mot de passe prof...") }, Action::ModeProf),
                ]),
            }
            for (t, a) in l {
                if ui.button(t).clicked() {
                    actions.push(a);
                    ui.close();
                }
            }
        });
    }

    fn file_menu(&self, m: &mut Ui, pal: &Palette, actions: &mut Vec<Action>) {
        m.menu_button(t!("Fichier"), |ui| {
            if ui.add(egui::Button::new(t!("Nouveau projet")).shortcut_text("Ctrl+N")).clicked() {
                actions.push(Action::New);
                ui.close();
            }
            if ui.add(egui::Button::new(t!("Ouvrir...")).shortcut_text("Ctrl+O")).clicked() {
                actions.push(Action::OpenDialog);
                ui.close();
            }
            ui.menu_button(t!("Fichiers récents"), |ui| {
                if self.prefs.recents.is_empty() {
                    ui.label(RichText::new(t!("aucun")).color(pal.weak));
                }
                egui::Grid::new("menu-recents").num_columns(2).spacing([4.0, 2.0]).show(ui, |ui| {
                    for f in &self.prefs.recents {
                        if ui.button(f.display().to_string()).clicked() {
                            actions.push(Action::Open(f.clone()));
                            ui.close();
                        }
                        if widgets::corbeille(ui, pal, t!("Retirer de la liste (le fichier reste sur le disque)")).clicked() {
                            actions.push(Action::Oublier(f.clone()));
                        }
                        ui.end_row();
                    }
                });
            });
            if ui.button(t!("Écran d'ouverture")).clicked() {
                actions.push(Action::Accueil);
                ui.close();
            }
            if ui.button(t!("Projet depuis un modèle...")).clicked() {
                actions.push(Action::Atelier(Atelier::Cnc));
                actions.push(Action::Ribbon("cnc.projet.modele"));
                ui.close();
            }
            if ui.button(t!("Mon espace de rangement...")).on_hover_text(t!("Dossier synchronisé, Nuage apps.education, Nextcloud, kDrive, NAS")).clicked() {
                actions.push(Action::Rangement);
                ui.close();
            }
            if self.atelier.family() == Family::Cnc {
                ui.separator();
                for (label, id) in [
                    (t!("Enregistrer le projet"), "cnc.enregistrer"),
                    (t!("Enregistrer sous..."), "cnc.enregistrer_sous"),
                    (t!("Exporter le dessin (DXF, DWG, SVG)..."), "cnc.exporter_dxf"),
                    (t!("Exporter le dessin en PDF..."), "cnc.exporter_pdf"),
                ] {
                    if ui.button(label).clicked() {
                        actions.push(Action::Ribbon(id));
                        ui.close();
                    }
                }
            }
            ui.separator();
            if ui.button(t!("Options...")).clicked() {
                actions.push(Action::Options(Page::General));
                ui.close();
            }
            ui.separator();
            if ui.button(t!("Quitter")).clicked() {
                actions.push(Action::Quit);
                ui.close();
            }
        });
    }

    fn extensions_menu(&self, m: &mut Ui, actions: &mut Vec<Action>) {
        m.menu_button(t!("Extensions"), |ui| {
            let mut groups: BTreeMap<&str, Vec<(&str, &CommandSpec)>> = BTreeMap::new();
            for (path, cmds) in &self.menus {
                let (top, rest) = path.split_once('/').unwrap_or((path.as_str(), ""));
                for c in cmds {
                    groups.entry(top).or_default().push((rest, c));
                }
            }
            for (top, cmds) in groups {
                ui.menu_button(top, |ui| {
                    for (sub, c) in cmds {
                        let label = if sub.is_empty() { c.label.to_owned() } else { format!("{sub} : {}", c.label) };
                        if ui.button(label).on_hover_text(c.id).clicked() {
                            actions.push(Action::Command(c.clone()));
                            ui.close();
                        }
                    }
                });
            }
        });
    }

    /// Rubrique d'aide de l'écran en cours (voir `aide::TOPICS`).
    fn help_topic(&self) -> String {
        match self.atelier {
            Atelier::Cnc => self.cnc.help_topic(),
            Atelier::Machines => self.machines.help_topic().to_owned(),
            Atelier::Outils => format!("outils.{}", self.outils.page.label().to_lowercase()),
            _ => crate::aide::HOME.to_owned(),
        }
    }

    /// Ouvre l'aide sur la rubrique en cours (livre local, sinon le site).
    fn open_help(&mut self, ctx: &egui::Context) {
        let topic = self.help_topic();
        ctx.open_url(egui::OpenUrl::new_tab(crate::aide::url(&topic)));
        self.status = tf!("Aide ouverte (rubrique {topic})");
    }

    fn help_menu(&self, m: &mut Ui, actions: &mut Vec<Action>) {
        m.menu_button(t!("Aide"), |ui| {
            if ui.button(t!("Aide de MakerCraft (F1)")).clicked() {
                actions.push(Action::Help);
                ui.close();
            }
            if ui.button(t!("À propos de MakerCraft")).clicked() {
                actions.push(Action::Options(Page::About));
                ui.close();
            }
        });
    }

    /// Barre d'état ; renvoie vrai si on a cliqué sur l'état de la machine.
    fn status_bar(&self, ui: &mut Ui, r: Rect, pal: &Palette) -> bool {
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::ZERO, pal.bar);
        p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, pal.bar_line));
        let f = theme::regular(12.5);
        let accent = self.atelier.family().accent(pal);
        p.circle_filled(pos2(r.left() + 18.0, r.center().y), 4.0, accent);
        let a = p.text(pos2(r.left() + 30.0, r.center().y), Align2::LEFT_CENTER, self.atelier.title(), theme::bold(12.5), pal.text);
        let mut x = a.right() + 18.0;
        if self.atelier == Atelier::Machines {
            let t = p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, self.machines.status_summary(), f.clone(), pal.weak);
            x = t.right() + 18.0;
        }
        let right =
            p.text(pos2(r.right() - 16.0, r.center().y), Align2::RIGHT_CENTER, tf!("Unités : {}", self.prefs.units.label()), f.clone(), pal.weak);
        // état de la machine avant les unités (le fichier et la version sont dans le titre)
        let connected = self.machines.connected();
        let ver = p.text(
            pos2(right.left() - 22.0, r.center().y),
            Align2::RIGHT_CENTER,
            tf!("Machine : {}", self.machines.state_label()),
            f.clone(),
            if connected { pal.text } else { pal.weak },
        );
        p.circle_filled(pos2(ver.left() - 9.0, r.center().y), 4.0, if connected { pal.ok } else { pal.bad });
        let ver = ver.expand2(vec2(14.0, 0.0));
        let zone = Rect::from_min_max(pos2(ver.left() - 6.0, r.top()), pos2(ver.right() - 8.0, r.bottom()));
        let m = ui
            .interact(zone, ui.scope_id().with("etat-machine"), Sense::click())
            .on_hover_text(t!("Ouvrir l'atelier Machines"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        m.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("État de la machine")));
        let go = m.clicked();
        let max = ver.left() - 30.0 - x;
        if max > 40.0 {
            let mut job = egui::text::LayoutJob::simple_singleline(self.status.clone(), f, pal.text);
            job.wrap.max_width = max;
            job.wrap.max_rows = 1;
            let g = p.layout_job(job);
            p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, pal.text);
        }
        go
    }

    fn body(&mut self, ui: &mut Ui, pal: &Palette) {
        let units = self.prefs.units;
        match self.atelier {
            Atelier::Cnc => {
                let mut req = Vec::new();
                self.cnc.apply_prefs(&self.prefs);
                self.cnc.modeles_prof = self.classe.modeles();
                self.cnc.ui(ui, pal, units, &mut req);
                let (machine, usinage) = (self.cnc.step == cnc::Step::Machine, self.cnc.step == cnc::Step::Usinage);
                self.cnc_requests(req);
                if self.atelier == Atelier::Cnc {
                    self.machines.direct_ui(ui.ctx(), pal, self.prefs.mode, &self.prefs.assistants, (machine, usinage));
                }
            }
            Atelier::Machines => {
                let mut req = Vec::new();
                self.machines.ui(ui, pal, units, &self.prefs, &mut req);
                self.machines_requests(req);
            }
            Atelier::Outils => {
                let mut req = Vec::new();
                self.outils.ui(ui, pal, &self.prefs, &mut req);
                self.outils_requests(req);
            }
            at => ateliers::soon_screen(ui, pal, at),
        }
    }
}

/// Menus de la barre d'accès rapide : sans cadre, fond de la barre.
fn menu_style(m: &mut Ui, pal: &Palette) {
    m.spacing_mut().button_padding = vec2(10.0, 5.0);
    m.spacing_mut().item_spacing.x = 4.0;
    m.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
    m.visuals_mut().widgets.inactive.weak_bg_fill = pal.bar;
}

/// Petit bouton à icône de la barre d'accès rapide ; renvoie vrai s'il a été cliqué.
fn quick_button(ui: &mut Ui, pal: &Palette, icon: Icon, tip: &str, enabled: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect_filled(r, CornerRadius::same(6), pal.hover);
    }
    icons::paint(p, Rect::from_center_size(r.center(), vec2(16.0, 16.0)), icon, if enabled { pal.text } else { theme::alpha(pal.dim, 0.7) });
    let resp = resp.on_hover_text(tip);
    enabled && resp.clicked()
}

/// Onglet du document ouvert.
fn doc_tab(ui: &mut Ui, pal: &Palette, name: &str, accent: Color32) {
    let shown: String = if name.chars().count() > 36 { format!("{}...", name.chars().take(34).collect::<String>()) } else { name.to_owned() };
    let font = theme::regular(13.0);
    let tw = ui.painter().layout_no_wrap(shown.clone(), font.clone(), pal.text).size().x;
    let (r, resp) = ui.allocate_exact_size(vec2(tw + 40.0, 28.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(7), pal.card);
    p.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.0, pal.card_line), egui::StrokeKind::Inside);
    p.rect_filled(Rect::from_min_max(pos2(r.left() + 8.0, r.top()), pos2(r.right() - 8.0, r.top() + 2.0)), CornerRadius::same(1), accent);
    icons::paint(p, Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 7.0), vec2(14.0, 14.0)), Icon::File, accent);
    p.text(pos2(r.left() + 30.0, r.center().y), Align2::LEFT_CENTER, shown, font, pal.text);
    if name.chars().count() > 36 {
        resp.on_hover_text(name);
    }
}
