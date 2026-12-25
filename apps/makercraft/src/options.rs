//! Fenêtre « Options », sur le principe de GravéoCraft : catégories regroupées à gauche, onglets
//! en haut quand une catégorie a plusieurs pages, une ligne par réglage (libellé et explication
//! à gauche, réglage à droite), boutons Réinitialiser / Annuler / Appliquer.
//!
//! Chaque extension chargée a sa page : elle décrit ses commandes, MakerCraft les affiche.
//! L'« À propos » fait partie des options (groupe Aide).

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, RichText, ScrollArea, Sense, Stroke, TextureHandle, Ui, UiBuilder, pos2, vec2};
use makercraft_langue::monnaie::{self, Monnaie};
use makercraft_langue::{n, t, tc, tf};
use makercraft_ext_api::{CommandSpec, Host};

use crate::about;
use crate::classe::Protection;
use crate::icons::{self, Icon};
use crate::interface_charly::{Demande, InterfaceCharly};
use crate::prefs::{Mode, Prefs, ThemeChoice, Units};
use crate::souris::{Geste, Profil};
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

const W: f32 = 900.0;
const H: f32 = 600.0;
const NAV_W: f32 = 236.0;
const HEAD_H: f32 = 44.0;
const FOOT_H: f32 = 58.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Files,
    /// Assistants, IA et fiches PDF.
    Assistants,
    /// Modules de machines installés à part (Interface Charly).
    Machines,
    /// Mode maker, prof ou élève, mot de passe du prof.
    Classe,
    /// Page d'une extension (rang dans `Host::extensions`).
    Extension(usize),
    About,
}

impl Page {
    fn tabs(self) -> &'static [&'static str] {
        match self {
            Self::General => &[n!("Interface"), n!("Souris"), n!("Dessin"), n!("Démarrage")],
            Self::Files => &[n!("Dossiers"), n!("Récents")],
            Self::Assistants => &[n!("Assistants"), n!("IA"), n!("Fiches et documents")],
            Self::Machines => &[n!("Modules")],
            Self::Classe => &[n!("Mode d'utilisation")],
            Self::Extension(_) => &[n!("Commandes")],
            Self::About => &[n!("Le logiciel"), n!("L'Auteur"), n!("Droits d'auteur"), n!("RGPD"), n!("Sources"), n!("Mises à jour"), n!("Contact")],
        }
    }
}

/// Ce que l'application doit faire après l'affichage.
pub enum Outcome {
    None,
    /// Enregistrer et appliquer ces préférences.
    Apply(Box<Prefs>),
    /// Ouvrir la fenêtre d'exécution d'une commande d'extension.
    Run(CommandSpec),
    /// Vérifier les mises à jour maintenant (À propos > Mises à jour).
    CheckUpdates,
    /// Ouvrir la fenêtre de la classe, ou demander le mot de passe du prof.
    Classe,
    /// Revenir au mode maker (mot de passe demandé si le poste est protégé).
    ModeMaker,
    /// Installer, ouvrir ou retirer l'Interface Charly.
    Charly(Demande),
}

pub struct Options {
    pub open: bool,
    page: Page,
    tab: usize,
    /// Préférences en cours de modification (appliquées seulement par « Appliquer »).
    pub draft: Prefs,
    /// Photo de l'auteur (fichier commun FeBe), chargée à la première ouverture de l'onglet.
    author_tex: Option<TextureHandle>,
    /// Préférences à l'ouverture, pour savoir si « Fermer » doit enregistrer quelque chose.
    orig: Prefs,
    /// Clé de l'IA en cours de saisie (jamais gardée dans les préférences).
    cle: String,
    /// Résultat du dernier rangement de la clé.
    cle_msg: String,
    /// Résultat de la copie ou du rétablissement des modèles de fiches.
    modeles_msg: String,
    /// Langues trouvées, relues à chaque ouverture.
    langues: Option<Vec<makercraft_langue::Langue>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            open: false,
            page: Page::General,
            tab: 0,
            draft: Prefs::default(),
            author_tex: None,
            orig: Prefs::default(),
            cle: String::new(),
            cle_msg: String::new(),
            modeles_msg: String::new(),
            langues: None,
        }
    }
}

fn open_folder(dir: &Path) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dir).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

impl Options {
    /// Ouvre la fenêtre sur une page, avec une copie des préférences actuelles.
    pub fn show_page(&mut self, prefs: &Prefs, page: Page) {
        self.draft = prefs.clone();
        self.orig = prefs.clone();
        self.page = page;
        self.tab = 0;
        self.open = true;
        self.langues = None;
    }

    pub fn ui(&mut self, ctx: &egui::Context, pal: &Palette, host: &Host, logo: Option<&TextureHandle>, charly: &mut InterfaceCharly, protection: Protection) -> Outcome {
        let mut out = Outcome::None;
        let mut close = false;
        egui::Window::new(t!("Options"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size(vec2(W, H))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let full = Rect::from_min_size(ui.max_rect().min, vec2(W, H));
                ui.allocate_rect(full, Sense::hover());
                let head = Rect::from_min_size(full.min, vec2(W, HEAD_H));
                let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOT_H), full.max);
                let nav = Rect::from_min_max(pos2(full.left(), head.bottom()), pos2(full.left() + NAV_W, foot.top()));
                let body = Rect::from_min_max(pos2(nav.right(), head.bottom()), pos2(full.right(), foot.top()));
                // bandeau du haut
                let p = ui.painter().clone();
                p.rect_filled(head, CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, pal.bar);
                p.hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, pal.card_line));
                icons::paint(&p, Rect::from_min_size(pos2(head.left() + 16.0, head.center().y - 8.0), vec2(16.0, 16.0)), Icon::Machines, pal.weak);
                p.text(pos2(head.left() + 42.0, head.center().y), Align2::LEFT_CENTER, t!("Options"), theme::bold(14.5), pal.text);
                let xr = Rect::from_center_size(pos2(head.right() - 24.0, head.center().y), vec2(30.0, 26.0));
                let x = ui.interact(xr, ui.scope_id().with("fermer"), Sense::click());
                x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("Fermer")));
                if x.hovered() {
                    p.rect_filled(xr, CornerRadius::same(6), Color32::from_rgb(0xC4, 0x2B, 0x1C));
                }
                let c = xr.center();
                let xs = Stroke::new(1.4, if x.hovered() { Color32::WHITE } else { pal.weak });
                p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], xs);
                p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], xs);
                if x.clicked() {
                    close = true;
                }
                // navigation
                p.rect_filled(nav, CornerRadius::ZERO, pal.panel);
                p.vline(nav.right() - 0.5, nav.y_range(), Stroke::new(1.0, pal.card_line));
                let mut nui = ui.new_child(UiBuilder::new().max_rect(nav.shrink2(vec2(8.0, 10.0))));
                ScrollArea::vertical().id_salt("options-nav").auto_shrink([false, false]).show(&mut nui, |ui| self.nav(ui, pal, host));
                // contenu
                let mut bui = ui.new_child(UiBuilder::new().max_rect(body.shrink2(vec2(24.0, 14.0))));
                if let Some(o) = self.body(&mut bui, pal, host, logo, charly, protection) {
                    out = o;
                }
                // pied
                p.hline(foot.x_range(), foot.top() + 0.5, Stroke::new(1.0, pal.card_line));
                let mut fui =
                    ui.new_child(UiBuilder::new().max_rect(foot.shrink2(vec2(18.0, 11.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                if self.page == Page::About {
                    // pages en lecture seule : un seul bouton ; les réglages modifiés ailleurs
                    // avant d'arriver ici sont enregistrés
                    fui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::button(ui, pal, None, t!("Fermer"), Kind::Primary, true).clicked() {
                            if self.draft != self.orig {
                                out = Outcome::Apply(Box::new(self.draft.clone()));
                            }
                            close = true;
                        }
                        if widgets::button(ui, pal, None, t!("Copier les informations de version"), Kind::Plain, true).clicked() {
                            ui.ctx().copy_text(about::version_info());
                        }
                    });
                } else {
                    if widgets::button(&mut fui, pal, None, t!("Réinitialiser"), Kind::Plain, self.page == Page::General)
                        .on_hover_text(t!("Remet les réglages de cette page à leur valeur d'origine"))
                        .clicked()
                    {
                        let d = Prefs::default();
                        self.draft.theme = d.theme;
                        self.draft.langue = d.langue;
                        self.draft.units = d.units;
                        self.draft.monnaie = d.monnaie;
                        self.draft.souris = d.souris;
                        self.draft.extensions_menu = d.extensions_menu;
                        self.draft.accueil = d.accueil;
                        self.draft.remember_atelier = d.remember_atelier;
                        self.draft.aide_contextuelle = d.aide_contextuelle;
                        self.draft.check_updates = d.check_updates;
                        self.draft.cadcraft_commands = d.cadcraft_commands;
                        self.draft.origin_2d = d.origin_2d;
                        self.draft.origin_3d = d.origin_3d;
                        self.draft.keep_gcode = d.keep_gcode;
                    }
                    fui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::button(ui, pal, None, t!("Appliquer"), Kind::Primary, true).clicked() {
                            out = Outcome::Apply(Box::new(self.draft.clone()));
                            close = true;
                        }
                        if widgets::button(ui, pal, None, t!("Annuler"), Kind::Plain, true).clicked() {
                            close = true;
                        }
                    });
                }
            });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.open = false;
        }
        out
    }

    fn nav(&mut self, ui: &mut Ui, pal: &Palette, host: &Host) {
        ui.spacing_mut().item_spacing.y = 2.0;
        let group = |ui: &mut Ui, t: &str| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(t).font(theme::bold(10.5)).color(pal.dim).extra_letter_spacing(0.9));
            });
            ui.add_space(2.0);
        };
        let mut pick = None;
        group(ui, t!("APPLICATION"));
        for (page, icon, label) in [
            (Page::General, Icon::Machines, t!("Général")),
            (Page::Files, Icon::Open, t!("Fichiers et dossiers")),
            (Page::Assistants, Icon::File, t!("Assistants et documents")),
            (Page::Machines, Icon::Gantry, t!("Machines")),
            (Page::Classe, Icon::Lock, t!("Mode d'utilisation")),
        ] {
            if nav_item(ui, pal, icon, label, None, self.page == page) {
                pick = Some(page);
            }
        }
        group(ui, t!("EXTENSIONS"));
        for (i, (id, label)) in host.extensions().iter().enumerate() {
            let short = label.split(" (").next().unwrap_or(label);
            if nav_item(ui, pal, Icon::Plug, short, Some(id), self.page == Page::Extension(i)) {
                pick = Some(Page::Extension(i));
            }
        }
        group(ui, t!("AIDE"));
        if nav_item(ui, pal, Icon::Info, t!("À propos"), None, self.page == Page::About) {
            pick = Some(Page::About);
        }
        if let Some(p) = pick {
            self.page = p;
            self.tab = 0;
        }
    }

    fn body(&mut self, ui: &mut Ui, pal: &Palette, host: &Host, logo: Option<&TextureHandle>, charly: &mut InterfaceCharly, protection: Protection) -> Option<Outcome> {
        let (title, desc) = match self.page {
            Page::General => (t!("Général"), t!("Apparence et démarrage de MakerCraft.")),
            Page::Files => (t!("Fichiers et dossiers"), t!("Emplacements utilisés par MakerCraft et fichiers récents.")),
            Page::Assistants => (
                t!("Assistants et documents"),
                t!("Fenêtres d'assistant, IA de préremplissage et fiches PDF. Les fournisseurs se gèrent dans les achats de l'atelier Outils."),
            ),
            Page::Machines => (
                t!("Machines"),
                t!("Modules facultatifs pour des machines que MakerCraft ne pilote pas lui-même. Rien n'est installé ni téléchargé sans un clic."),
            ),
            Page::Classe => (t!("Mode d'utilisation"), t!("Maker, prof ou élève. En classe, les données restent sur ce poste et dans votre espace de rangement.")),
            Page::Extension(i) => (
                host.extensions().get(i).map_or(t!("Extension"), |e| e.1),
                t!("Commandes de l'extension, utilisables aussi en ligne de commande et par script."),
            ),
            Page::About => (t!("À propos"), ""),
        };
        ui.label(RichText::new(title).font(theme::bold(19.0)).color(pal.text));
        if !desc.is_empty() {
            ui.label(RichText::new(desc).size(13.0).color(pal.weak));
        }
        if let Page::Extension(i) = self.page
            && let Some((id, _)) = host.extensions().get(i)
        {
            banner(ui, pal, &tf!("Page fournie par l'extension « {id} » : elle décrit ses commandes, MakerCraft les affiche."));
        }
        // onglets
        let tabs = self.page.tabs();
        if tabs.len() > 1 {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (k, t) in tabs.iter().enumerate() {
                    if tab(ui, pal, t!(t), self.tab == k) {
                        self.tab = k;
                    }
                }
            });
            let r = ui.available_rect_before_wrap();
            ui.painter().hline(r.x_range(), r.top() - 1.0, Stroke::new(1.0, pal.card_line));
        }
        ui.add_space(6.0);
        if self.page == Page::About
            && self.tab == 1
            && self.author_tex.is_none()
            && let Ok(img) = image::load_from_memory(about::AUTHOR_JPG)
        {
            let img = img.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            self.author_tex =
                Some(ui.ctx().load_texture("auteur", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR));
        }
        let author = self.author_tex.clone();
        if self.page == Page::About && matches!(self.tab, 1..=3) {
            // en-tête fixe, seul le texte défile
            match self.tab {
                1 => about_author(ui, pal, author.as_ref()),
                2 => about_rights(ui, pal),
                _ => about_rgpd(ui, pal),
            }
            return None;
        }
        let mut out = None;
        ScrollArea::vertical().id_salt(("options", self.page_key(), self.tab)).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            match (self.page, self.tab) {
                (Page::General, 0) => self.general_interface(ui, pal),
                (Page::General, 1) => self.souris(ui, pal),
                (Page::General, 2) => {
                    let d = &mut self.draft;
                    widgets::option_row(ui, pal, t!("Commandes de CadCraft"), t!("Taper les commandes (ligne, cercle, décaler...) dans la ligne de commande du dessin. Sinon elle ne sert qu'aux valeurs demandées par les commandes du ruban."), |ui| {
                        widgets::switch(ui, pal, &mut d.cadcraft_commands, t!("Commandes de CadCraft"));
                    });
                    widgets::option_row(ui, pal, t!("Origine dans la vue 2D"), t!("Axes X (rouge) et Y (vert) au zéro pièce."), |ui| {
                        widgets::switch(ui, pal, &mut d.origin_2d, t!("Origine dans la vue 2D"));
                    });
                    widgets::option_row(ui, pal, t!("Origine dans la vue 3D"), t!("Axes X, Y et Z au zéro pièce."), |ui| {
                        widgets::switch(ui, pal, &mut d.origin_3d, t!("Origine dans la vue 3D"));
                    });
                    widgets::option_row(ui, pal, t!("Garder le G-code dans le projet"), t!("Le G-code est refait et rangé dans le .mkc à chaque enregistrement (fiche de gamme, dépôt d'un élève). S'il ne correspond plus aux parcours, il est signalé « périmé » à l'ouverture."), |ui| {
                        widgets::switch(ui, pal, &mut d.keep_gcode, t!("Garder le G-code dans le projet"));
                    });
                }
                (Page::General, _) => {
                    let d = &mut self.draft;
                    widgets::option_row(ui, pal, t!("Écran d'ouverture"), t!("Au démarrage : nouveau projet, ouvrir, fichiers récents. Il revient aussi par le menu Fichier."), |ui| {
                        widgets::switch(ui, pal, &mut d.accueil, t!("Écran d'ouverture"));
                    });
                    widgets::option_row(ui, pal, t!("Rouvrir le dernier atelier"), t!("Sinon MakerCraft démarre dans l'atelier CNC - DAO / CAO."), |ui| {
                        widgets::switch(ui, pal, &mut d.remember_atelier, t!("Rouvrir le dernier atelier"));
                    });
                    widgets::option_row(ui, pal, t!("Aide contextuelle"), t!("Le début de l'aide de l'écran s'affiche sous son titre ; un clic ou Maj+F1 ouvre la page entière. L'ampoule après le titre la masque écran par écran (« Je maîtrise ») ou la fait revenir."), |ui| {
                        widgets::switch(ui, pal, &mut d.aide_contextuelle, t!("Aide contextuelle"));
                    });
                    let n = d.aide_maitrisee.len();
                    let resume = if n == 0 { t!("Aucune aide masquée.").to_owned() } else { tf!("{n} écran(s) où l'aide est masquée. « Retirer » la fait revenir sur cet écran.") };
                    widgets::option_row(ui, pal, t!("Aides masquées (Je maîtrise)"), &resume, |ui| {
                        if ui.add_enabled(n > 0, egui::Button::new(t!("Tout réafficher"))).on_hover_text(t!("Remise à zéro : l'aide revient sur tous les écrans")).clicked() {
                            d.aide_maitrisee.clear();
                        }
                    });
                    let mut retirer = None;
                    for topic in &d.aide_maitrisee {
                        ui.horizontal(|ui| {
                            ui.add_space(24.0);
                            ui.label(crate::aide_contexte::titre(topic));
                            if ui.small_button(t!("Retirer")).clicked() {
                                retirer = Some(topic.clone());
                            }
                        });
                    }
                    if let Some(t) = retirer {
                        d.aide_maitrisee.remove(&t);
                    }
                    widgets::option_row(ui, pal, t!("Vérifier les mises à jour au démarrage"), t!("Demande à GitHub la dernière version publiée ; le bouton « Mettre à jour » passe en orange s'il y en a une. Seule l'adresse IP de l'ordinateur est transmise à GitHub. Non coché : aucune connexion, sauf clic sur « Mettre à jour »."), |ui| {
                        widgets::switch(ui, pal, &mut d.check_updates, t!("Vérifier les mises à jour au démarrage"));
                    });
                }
                (Page::Files, 0) => self.files(ui, pal),
                (Page::Files, _) => self.recents(ui, pal),
                (Page::Assistants, 0) => self.assistants(ui, pal),
                (Page::Assistants, 1) => self.ia(ui, pal),
                (Page::Assistants, _) => self.fiches(ui, pal),
                (Page::Machines, _) => out = self.machines(ui, pal, charly),
                (Page::Classe, _) => out = self.classe(ui, pal, protection),
                (Page::Extension(i), _) => out = extension(ui, pal, host, i),
                (Page::About, 0) => about_software(ui, pal, host, logo),
                (Page::About, 4) => about_sources(ui, pal),
                (Page::About, 5) => {
                    if about_updates(ui, pal, &self.orig) {
                        out = Some(Outcome::CheckUpdates);
                    }
                }
                (Page::About, _) => about_contact(ui, pal),
            }
        });
        out
    }

    fn page_key(&self) -> usize {
        match self.page {
            Page::General => 0,
            Page::Files => 1,
            Page::About => 2,
            Page::Assistants => 3,
            Page::Machines => 4,
            Page::Classe => 5,
            Page::Extension(i) => 10 + i,
        }
    }

    fn general_interface(&mut self, ui: &mut Ui, pal: &Palette) {
        let d = &mut self.draft;
        widgets::option_row(
            ui,
            pal,
            t!("Menu « Extensions »"),
            t!("Dans la barre de titre : les commandes internes des extensions (machine, .c2d, FAO, dessin, 3D, projet), avec leurs paramètres en JSON. Pour les essais et les scripts ; inutile au quotidien."),
            |ui| {
                widgets::switch(ui, pal, &mut d.extensions_menu, t!("Menu « Extensions »"));
            },
        );
        widgets::option_row(ui, pal, t!("Thème"), t!("Sombre par défaut. Appliqué avec « Appliquer »."), |ui| {
            egui::ComboBox::from_id_salt("theme").width(180.0).selected_text(if d.theme == ThemeChoice::Dark { t!("Sombre") } else { t!("Clair") }).show_ui(
                ui,
                |ui| {
                    ui.selectable_value(&mut d.theme, ThemeChoice::Dark, t!("Sombre"));
                    ui.selectable_value(&mut d.theme, ThemeChoice::Light, t!("Clair"));
                },
            );
        });
        self.langue(ui, pal);
        let d = &mut self.draft;
        widgets::option_row(ui, pal, t!("Unités d'affichage"), t!("Saisie et affichage : cotes, outils, avances, positions. Une valeur peut porter son unité (3mm, 0.5in) ou être une fraction (1/8). Les fichiers restent en mm ; le G-code en pouces (G20) se choisit à part, au moment d'écrire le programme."), |ui| {
            egui::ComboBox::from_id_salt("unites").width(180.0).selected_text(if d.units == Units::Mm { t!("Millimètres") } else { t!("Pouces") }).show_ui(
                ui,
                |ui| {
                    ui.selectable_value(&mut d.units, Units::Mm, t!("Millimètres"));
                    ui.selectable_value(&mut d.units, Units::Inch, t!("Pouces"));
                },
            );
        });
        self.monnaie(ui, pal);
    }

    /// Gestes des vues 3D : un logiciel connu ou les siens, sens et vitesse de la molette.
    fn souris(&mut self, ui: &mut Ui, pal: &Palette) {
        let s = &mut self.draft.souris;
        widgets::option_row(ui, pal, t!("Gestes en 3D"), t!("« Personnel » laisse régler chaque geste ; il part de ceux de CATIA. Les autres reprennent un logiciel connu."), |ui| {
            egui::ComboBox::from_id_salt("souris").width(180.0).selected_text(s.profil.label()).show_ui(ui, |ui| {
                for p in Profil::ALL {
                    ui.selectable_value(&mut s.profil, p, p.label());
                }
            });
        });
        let perso = s.profil == Profil::Perso;
        let mut g = s.gestes();
        let aides = [
            (t!("Tourner"), if s.gauche_libre() { t!("Le bouton gauche tourne aussi, pour les pavés tactiles.") } else { "" }),
            (t!("Déplacer"), if s.gauche_libre() { t!("Maj + bouton gauche déplace aussi.") } else { "" }),
            (t!("Zoomer en glissant"), t!("En plus de la molette. Vers le haut, on s'approche.")),
        ];
        for (k, (nom, aide)) in aides.into_iter().enumerate() {
            widgets::option_row(ui, pal, nom, aide, |ui| {
                if !perso {
                    ui.label(RichText::new(g[k].label()).size(13.5).color(pal.text));
                    return;
                }
                egui::ComboBox::from_id_salt(("geste", k)).width(230.0).selected_text(g[k].label()).show_ui(ui, |ui| {
                    for x in Geste::ALL {
                        if ui.selectable_label(g[k] == x, x.label()).clicked() {
                            // un geste ne sert qu'une fois : les deux s'échangent
                            if x != Geste::Aucun
                                && let Some(j) = g.iter().position(|y| *y == x)
                            {
                                g[j] = g[k];
                            }
                            g[k] = x;
                        }
                    }
                });
            });
        }
        if perso {
            s.perso = g;
        }
        widgets::option_row(ui, pal, t!("Inverser la molette"), t!("Change le sens du zoom, en 3D et dans le dessin."), |ui| {
            widgets::switch(ui, pal, &mut s.inverser, t!("Inverser la molette"));
        });
        widgets::option_row(ui, pal, t!("Vitesse du zoom"), t!("1 : vitesse d'origine."), |ui| {
            ui.add(egui::Slider::new(&mut s.vitesse, 0.25..=3.0).step_by(0.25).max_decimals(2));
        });
    }

    /// Monnaie des prix : liste ou symbole saisi, place du symbole, décimales, avec un exemple.
    fn monnaie(&mut self, ui: &mut Ui, pal: &Palette) {
        let r = &mut self.draft.monnaie;
        let aide = t!("Symbole affiché avec les prix : outils, accessoires, achats, budget, coût. Les prix déjà saisis gardent leur valeur, sans conversion.");
        widgets::option_row(ui, pal, t!("Monnaie"), aide, |ui| {
            let avant = r.choix.clone();
            let texte = match r.choix.as_str() {
                monnaie::AUTO => tf!("Celle de Windows ({})", Monnaie::du_systeme().symbole),
                monnaie::AUTRE => t!("Autre symbole").to_owned(),
                code => Monnaie::de_code(code).map_or_else(|| code.to_owned(), |m| format!("{code} ({})", m.symbole)),
            };
            egui::ComboBox::from_id_salt("monnaie").width(180.0).selected_text(texte).show_ui(ui, |ui| {
                ui.selectable_value(&mut r.choix, monnaie::AUTO.to_owned(), t!("Celle de Windows"));
                for (code, symbole, ..) in monnaie::LISTE {
                    ui.selectable_value(&mut r.choix, (*code).to_owned(), format!("{code} ({symbole})"));
                }
                ui.selectable_value(&mut r.choix, monnaie::AUTRE.to_owned(), t!("Autre symbole"));
            });
            if r.choix != avant {
                // une autre monnaie reprend ses propres usages
                (r.avant, r.decimales) = (None, None);
            }
            if r.choix == monnaie::AUTRE {
                ui.add(egui::TextEdit::singleline(&mut r.symbole).hint_text(t!("symbole")).char_limit(8).desired_width(70.0));
            }
        });
        let m = r.monnaie();
        widgets::option_row(ui, pal, t!("Écriture des prix"), &tf!("Exemple : {}", m.ecrire(1234.5)), |ui| {
            let place = |a: bool| if a { t!("Symbole devant") } else { t!("Symbole derrière") };
            let mut a = m.avant;
            egui::ComboBox::from_id_salt("monnaie_place").width(140.0).selected_text(place(a)).show_ui(ui, |ui| {
                for v in [true, false] {
                    ui.selectable_value(&mut a, v, place(v));
                }
            });
            if a != m.avant {
                r.avant = Some(a);
            }
            let mut d = m.decimales;
            if ui.add(egui::DragValue::new(&mut d).range(0..=monnaie::DECIMALES_MAX).speed(0.05).suffix(t!(" décimales"))).changed() {
                r.decimales = Some(d);
            }
        });
    }

    fn langue(&mut self, ui: &mut Ui, pal: &Palette) {
        let langues = self.langues.get_or_insert_with(|| makercraft_langue::langues(&makercraft_langue::dossiers(&Prefs::dir())));
        let code = &mut self.draft.langue;
        let auto = t!("Celle de Windows");
        let choisie = langues.iter().find(|l| l.code == *code);
        let aide = t!("Une langue est un fichier du dossier « langues », placé à côté de l'exe ou dans les données de MakerCraft. Appliqué avec « Appliquer ».");
        widgets::option_row(ui, pal, t!("Langue"), aide, |ui| {
            // un code sans fichier (langue retirée) reste affiché tel quel
            let texte = choisie.map_or(if code == makercraft_langue::AUTO { auto } else { code.as_str() }, |l| l.nom.as_str()).to_owned();
            egui::ComboBox::from_id_salt("langue").width(180.0).selected_text(texte).show_ui(ui, |ui| {
                ui.selectable_value(code, makercraft_langue::AUTO.to_owned(), auto);
                for l in langues.iter() {
                    ui.selectable_value(code, l.code.clone(), &l.nom);
                }
            });
        });
        let Some(l) = choisie else { return };
        if !l.auteur.is_empty() {
            ui.label(RichText::new(tf!("Traduction de la communauté : {}", l.auteur)).size(12.5).color(pal.weak));
        }
        if let Some((ligne, raison)) = l.refus.first() {
            let n = l.refus.len();
            ui.label(RichText::new(tf!("{n} ligne(s) du fichier laissée(s) de côté, dont la ligne {ligne} : {raison}")).size(12.5).color(pal.warn));
        }
    }

    fn classe(&mut self, ui: &mut Ui, pal: &Palette, protection: Protection) -> Option<Outcome> {
        let mut out = None;
        let d = &mut self.draft;
        if protection == Protection::Posee {
            widgets::option_row(ui, pal, t!("Mode protégé"), t!("Un mot de passe est posé sur ce poste : MakerCraft s'ouvre en mode élève. Le mode prof se demande ici ou dans la barre du haut."), |ui| {
                if widgets::button(ui, pal, None, if d.mode == Mode::Prof { t!("Ma classe...") } else { t!("Passer en mode prof...") }, Kind::Component, true).clicked() {
                    out = Some(Outcome::Classe);
                }
            });
            widgets::option_row(ui, pal, t!("Mode maker"), t!("Suspend la protection de ce poste, avec le mot de passe du prof. La liste des élèves et le journal sont gardés."), |ui| {
                if widgets::button(ui, pal, None, t!("Revenir en mode maker..."), Kind::Component, true).clicked() {
                    out = Some(Outcome::ModeMaker);
                }
            });
            return out;
        }
        widgets::option_row(ui, pal, t!("Maker seulement"), t!("Retire de l'interface tout ce qui concerne le prof et les élèves."), |ui| {
            widgets::switch(ui, pal, &mut d.maker_seul, t!("Maker seulement"));
        });
        if d.maker_seul {
            // rien du prof, pas même un mot de passe suspendu : décocher pour le retrouver
            d.mode = Mode::Maker;
            return None;
        }
        widgets::option_row(
            ui,
            pal,
            t!("Mode choisi"),
            t!("Maker et prof : tout est permis. Élève : outils ouverts aux élèves, vitesses de la banque, fiche machine en lecture seule, lancement réservé au prof. Sans mot de passe, chacun peut changer ce choix."),
            |ui| {
                let label = |m: Mode| match m {
                    Mode::Maker => t!("Maker"),
                    Mode::Prof => t!("Prof"),
                    Mode::Eleve => t!("Élève"),
                };
                egui::ComboBox::from_id_salt("mode").width(180.0).selected_text(label(d.mode)).show_ui(ui, |ui| {
                    for m in [Mode::Maker, Mode::Prof, Mode::Eleve] {
                        ui.selectable_value(&mut d.mode, m, label(m));
                    }
                });
            },
        );
        widgets::option_row(ui, pal, t!("Mot de passe du professeur"), t!("Réserve le mode prof, et donne accès à la liste des élèves, à la file d'attente et au journal."), |ui| {
            if widgets::button(ui, pal, None, if protection == Protection::Suspendue { t!("Remettre la protection...") } else { t!("Poser un mot de passe...") }, Kind::Component, true).clicked() {
                out = Some(Outcome::Classe);
            }
        });
        out
    }

    fn machines(&mut self, ui: &mut Ui, pal: &Palette, charly: &mut InterfaceCharly) -> Option<Outcome> {
        let mut d = None;
        let i = charly.installee(&self.draft.dossier_modules).cloned();
        let etat = match &i {
            None => t!("Non installée.").to_owned(),
            Some(i) => tf!(
                "Version {} installée{}.",
                if i.version.is_empty() { t!("inconnue") } else { &i.version },
                if i.commun { t!(" dans le dossier commun") } else { "" }
            ),
        };
        let aide = t!(
            "Programme séparé et gratuit, pour les Charly Robot à carte CNR1 ou CNR2. Mode expérimental : fichiers .cao, .fao et .pcb, écoute de la liaison avec GPilote, journal et essai sans machine. Il n'envoie pas encore de programme."
        );
        let (texte, actif) = charly.bouton(&self.draft.dossier_modules);
        widgets::option_row_bulle(ui, pal, t!("Interface Charly"), &etat, aide, |ui| {
            if i.is_some() && widgets::button(ui, pal, None, t!("Ouvrir"), Kind::Component, true).clicked() {
                d = Some(Demande::Ouvrir);
            }
            if widgets::button(ui, pal, None, texte, Kind::Plain, actif)
                .on_hover_text(t!("Demande la dernière version à GitHub, vérifie son empreinte et affiche sa licence"))
                .clicked()
            {
                d = Some(Demande::Installer);
            }
        });
        widgets::option_row(
            ui,
            pal,
            t!("Installer depuis un fichier"),
            t!("Pour un poste sans accès à GitHub : l'archive .zip téléchargée ailleurs, avec son fichier version.json à côté."),
            |ui| {
                if ui.button(t!("Choisir l'archive...")).clicked() {
                    d = Some(Demande::Fichier);
                }
            },
        );
        widgets::option_row(
            ui,
            pal,
            t!("Dossier commun"),
            t!("Dossier de l'établissement qui contient « charly-interface » : une seule installation pour tous les postes. Vide : ce poste seulement."),
            |ui| {
                if ui.button("...").on_hover_text(t!("Choisir le dossier")).clicked()
                    && let Some(f) = rfd::FileDialog::new().pick_folder()
                {
                    self.draft.dossier_modules = f.display().to_string();
                }
                ui.add(egui::TextEdit::singleline(&mut self.draft.dossier_modules).desired_width(200.0));
            },
        );
        if i.as_ref().is_some_and(|i| !i.commun) {
            widgets::option_row(ui, pal, t!("Désinstaller"), t!("Retire l'Interface Charly de ce poste."), |ui| {
                if ui.button(t!("Désinstaller...")).clicked() {
                    d = Some(Demande::Desinstaller);
                }
            });
        }
        ui.hyperlink_to(t!("Page de l'Interface Charly"), crate::interface_charly::PAGE);
        d.map(Outcome::Charly)
    }

    fn files(&mut self, ui: &mut Ui, pal: &Palette) {
        let dir = Prefs::dir();
        let path_help = |p: &Path| p.display().to_string();
        widgets::option_row(ui, pal, t!("Réglages de MakerCraft"), &path_help(&dir.join("preferences.json")), |ui| {
            if widgets::button(ui, pal, Some(Icon::Open), t!("Ouvrir le dossier"), Kind::Plain, true).clicked() {
                let _ = std::fs::create_dir_all(&dir);
                open_folder(&dir);
            }
        });
        let dirs: Vec<PathBuf> = self.draft.recent_dirs.clone();
        if dirs.is_empty() {
            widgets::option_row(ui, pal, t!("Dossiers récents"), t!("Aucun pour l'instant : ils s'ajoutent à l'ouverture et à l'export."), |_| {});
        }
        for (k, d) in dirs.iter().enumerate() {
            let label = if k == 0 { t!("Dossier récent (proposé à l'ouverture)") } else { t!("Dossier récent") };
            widgets::option_row(ui, pal, label, &path_help(d), |ui| {
                if widgets::button(ui, pal, Some(Icon::Open), t!("Ouvrir"), Kind::Plain, d.is_dir()).clicked() {
                    open_folder(d);
                }
            });
        }
    }

    fn assistants(&mut self, ui: &mut Ui, pal: &Palette) {
        use makercraft_assistant_ui::ModeFond;
        let a = &mut self.draft.assistants;
        widgets::option_row(
            ui,
            pal,
            t!("Fond pendant un assistant"),
            t!("Flouté : l'image de MakerCraft est floutée sous la fenêtre. Voilé : simple assombrissement. Net : l'appli reste visible telle quelle."),
            |ui| {
                egui::ComboBox::from_id_salt("as-fond").width(180.0).selected_text(a.fond.libelle()).show_ui(ui, |ui| {
                    for m in ModeFond::TOUS {
                        ui.selectable_value(&mut a.fond, m, m.libelle());
                    }
                });
            },
        );
        widgets::option_row(ui, pal, t!("Ampoule d'aide"), t!("Bulle d'aide de l'étape, avec un lien vers la page d'aide."), |ui| {
            widgets::switch(ui, pal, &mut a.aide, t!("Ampoule d'aide"));
        });
        widgets::option_row(
            ui,
            pal,
            t!("Retenir les dernières valeurs"),
            t!("Nature, forme, fournisseur et seuil repris à la réception suivante."),
            |ui| {
                widgets::switch(ui, pal, &mut a.memoire, t!("Retenir les dernières valeurs"));
            },
        );
        widgets::option_row(ui, pal, t!("Prix hors taxes"), t!("Saisir les prix HT au lieu de TTC (par défaut)."), |ui| {
            widgets::switch(ui, pal, &mut a.prix_ht, t!("Prix hors taxes"));
        });
        widgets::option_row(ui, pal, t!("Taux de TVA"), t!("Sert à passer du HT au TTC."), |ui| {
            ui.add(
                egui::DragValue::new(&mut a.tva_pct)
                    .custom_parser(makercraft_assistant_ui::champs::lire_nombre)
                    .range(0.0..=50.0)
                    .speed(0.1)
                    .suffix(" %"),
            );
        });
        widgets::option_row(
            ui,
            pal,
            t!("Accessoire absent"),
            t!("Proposer d'ajouter à la liste d'achat la pince préconisée quand elle manque au magasin."),
            |ui| {
                widgets::switch(ui, pal, &mut a.accessoire_absent, t!("Accessoire absent"));
            },
        );
        widgets::option_row(ui, pal, t!("Seuil de réapprovisionnement"), t!("Valeur proposée pour un nouvel outil."), |ui| {
            ui.add(egui::DragValue::new(&mut a.seuil).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0..=99));
        });
    }

    fn ia(&mut self, ui: &mut Ui, pal: &Palette) {
        use makercraft_assistant_reception::ia::{self, ModeIa};
        let d = &mut self.draft.ia;
        widgets::option_row(
            ui,
            pal,
            t!("Mode"),
            t!("Copier-coller : la consigne est copiée, vous la collez dans le chat de l'IA, puis vous recollez sa réponse. Requête directe : MakerCraft interroge le service lui-même (clé nécessaire)."),
            |ui| {
                egui::ComboBox::from_id_salt("ia-mode").width(180.0).selected_text(d.mode.libelle()).show_ui(ui, |ui| {
                    for m in ModeIa::TOUS {
                        ui.selectable_value(&mut d.mode, m, m.libelle());
                    }
                });
            },
        );
        let directe = d.mode == ModeIa::Directe;
        widgets::option_row(ui, pal, t!("Adresse du service"), t!("Service compatible « chat/completions » (Mistral, OpenAI, Ollama local...)."), |ui| {
            ui.add_enabled(directe, egui::TextEdit::singleline(&mut d.adresse).desired_width(260.0));
        });
        widgets::option_row(ui, pal, t!("Modèle"), t!("Nom du modèle demandé au service."), |ui| {
            ui.add_enabled(directe, egui::TextEdit::singleline(&mut d.modele).desired_width(260.0));
        });
        let deja = ia::cle().is_some();
        let help = if deja {
            t!("Une clé est rangée dans le coffre de Windows. En saisir une autre la remplace ; champ vide puis Ranger l'efface.")
        } else {
            t!("Rangée dans le coffre de Windows, jamais dans les préférences.")
        };
        let (cle, cle_msg) = (&mut self.cle, &mut self.cle_msg);
        widgets::option_row(ui, pal, t!("Clé du service"), help, |ui| {
            ui.add_enabled(
                directe,
                egui::TextEdit::singleline(cle).password(true).desired_width(180.0).hint_text(if deja { "••••••••" } else { "" }),
            );
            if widgets::button(ui, pal, None, t!("Ranger"), Kind::Plain, directe).clicked() {
                *cle_msg = match ia::ranger_cle(cle.trim()) {
                    Ok(()) if cle.trim().is_empty() => t!("Clé effacée.").to_owned(),
                    Ok(()) => t!("Clé rangée.").to_owned(),
                    Err(e) => e,
                };
                cle.clear();
            }
        });
        if !self.cle_msg.is_empty() {
            ui.label(RichText::new(&self.cle_msg).size(12.0).color(pal.weak));
        }
        widgets::option_row(ui, pal, t!("Lien du chat (copier-coller)"), t!("Page ouverte par le bouton « Ouvrir l'IA » de l'assistant."), |ui| {
            ui.add(egui::TextEdit::singleline(&mut d.lien_web).desired_width(260.0));
        });
        widgets::option_row(ui, pal, t!("Lire la page du fournisseur"), t!("Le texte de la page (lien glissé ou collé) est joint à la consigne."), |ui| {
            widgets::switch(ui, pal, &mut d.lire_page, t!("Lire la page du fournisseur"));
        });
        widgets::option_row(
            ui,
            pal,
            t!("Photo proposée par l'IA"),
            t!("L'IA peut indiquer le lien d'une photo de l'outil, téléchargée après accord."),
            |ui| {
                widgets::switch(ui, pal, &mut d.photo, t!("Photo proposée par l'IA"));
            },
        );
        ui.add_space(6.0);
        ui.label(RichText::new(t!("Consigne ajoutée à celle de MakerCraft (facultative)")).size(12.5).color(pal.weak));
        ui.add(egui::TextEdit::multiline(&mut d.consigne).desired_rows(5).desired_width(f32::INFINITY));
    }

    fn fiches(&mut self, ui: &mut Ui, pal: &Palette) {
        use makercraft_fiches::Papier;
        let f = &mut self.draft.fiches;
        let chemin = |p: &Path, defaut: &str| if p.as_os_str().is_empty() { defaut.to_owned() } else { p.display().to_string() };
        widgets::option_row(
            ui,
            pal,
            t!("Dossier des modèles"),
            &chemin(
                &f.dossier_modeles,
                t!("Modèles livrés avec MakerCraft. Un fichier du même nom (fiche-outil.typ, etiquette.typ, fiche-accessoire.typ) dans le dossier choisi le remplace."),
            ),
            |ui| {
                if widgets::button(ui, pal, Some(Icon::Open), t!("Choisir..."), Kind::Plain, true).clicked()
                    && let Some(d) = rfd::FileDialog::new().pick_folder()
                {
                    f.dossier_modeles = d;
                }
                if widgets::button(ui, pal, None, t!("Par défaut"), Kind::Plain, !f.dossier_modeles.as_os_str().is_empty()).clicked() {
                    f.dossier_modeles = PathBuf::new();
                }
            },
        );
        let perso = !f.dossier_modeles.as_os_str().is_empty();
        let aide = if perso {
            t!("Pose les modèles livrés dans le dossier ; ceux qui y sont déjà ne sont pas touchés.")
        } else {
            t!("Choisissez d'abord un dossier des modèles.")
        };
        let mut msg = None;
        widgets::option_row(ui, pal, t!("Adapter les modèles"), aide, |ui| {
            if widgets::button(ui, pal, None, t!("Copier les modèles livrés"), Kind::Plain, perso).clicked() {
                msg = Some(match makercraft_fiches::copier_modeles(&f.dossier_modeles) {
                    Ok(v) if v.is_empty() => t!("Les modèles étaient déjà dans le dossier.").to_owned(),
                    Ok(v) => tf!("Copié : {}.", v.join(", ")),
                    Err(e) => tf!("Modèles non copiés : {e}"),
                });
            }
        });
        for nom in makercraft_fiches::modeles_modifies(&f.dossier_modeles) {
            widgets::option_row(ui, pal, nom, t!("Modifié par rapport au modèle livré."), |ui| {
                if widgets::button(ui, pal, None, t!("Revenir au modèle d'origine"), Kind::Plain, true)
                    .on_hover_text(t!("Votre version est gardée à côté, avec l'extension .ancien"))
                    .clicked()
                {
                    msg = Some(match makercraft_fiches::retablir_modele(&f.dossier_modeles, nom) {
                        Ok(p) => tf!("{nom} rétabli ; votre version est dans {}.", p.display()),
                        Err(e) => tf!("{nom} non rétabli : {e}"),
                    });
                }
            });
        }
        if let Some(m) = msg {
            self.modeles_msg = m;
        }
        if !self.modeles_msg.is_empty() {
            ui.label(RichText::new(&self.modeles_msg).size(12.0).color(pal.weak));
        }
        widgets::option_row(ui, pal, t!("Papier"), t!("Format des fiches outil et accessoire ; l'étiquette garde sa taille de 50 x 25 mm."), |ui| {
            egui::ComboBox::from_id_salt("fi-papier").width(120.0).selected_text(f.papier.libelle()).show_ui(ui, |ui| {
                for p in Papier::TOUS {
                    ui.selectable_value(&mut f.papier, p, p.libelle());
                }
            });
            widgets::switch(ui, pal, &mut f.paysage, t!("Paysage"));
        });
        widgets::option_row(
            ui,
            pal,
            t!("Enregistrer le PDF à la réception"),
            t!("La fiche est rangée dans le dossier ci-dessous quand l'assistant se termine."),
            |ui| {
                widgets::switch(ui, pal, &mut f.pdf_auto, t!("Enregistrer le PDF à la réception"));
            },
        );
        let defaut = f.dossier_fiches().display().to_string();
        widgets::option_row(ui, pal, t!("Dossier des fiches"), &chemin(&f.dossier_pdf, &defaut), |ui| {
            if widgets::button(ui, pal, Some(Icon::Open), t!("Choisir..."), Kind::Plain, true).clicked()
                && let Some(d) = rfd::FileDialog::new().pick_folder()
            {
                f.dossier_pdf = d;
            }
        });
        widgets::option_row(ui, pal, t!("Nom du fichier"), t!("{T} : numéro de l'outil, {perso} : numéro personnel, {nom} : désignation."), |ui| {
            ui.add(egui::TextEdit::singleline(&mut f.motif).desired_width(200.0));
        });
        widgets::option_row(
            ui,
            pal,
            t!("Effacer l'aperçu"),
            t!("Le PDF temporaire de « Prévisualiser » est effacé s'il n'est ni enregistré ni imprimé."),
            |ui| {
                widgets::switch(ui, pal, &mut f.effacer_apercu, t!("Effacer l'aperçu"));
            },
        );
        widgets::option_row(ui, pal, t!("QR code"), t!("Imprimé sur la fiche : numéro, désignation et cotes."), |ui| {
            widgets::switch(ui, pal, &mut f.qr, t!("QR code"));
        });
    }

    fn recents(&mut self, ui: &mut Ui, pal: &Palette) {
        let n = self.draft.recents.len();
        let d = &mut self.draft;
        widgets::option_row(ui, pal, t!("Fichiers récents"), &tf!("{n} fichier(s) dans Fichier > Fichiers récents."), |ui| {
            if widgets::button(ui, pal, None, t!("Vider les listes"), Kind::Plain, n > 0 || !d.recent_dirs.is_empty()).clicked() {
                d.recents.clear();
                d.recent_dirs.clear();
            }
        });
        let mut retire = None;
        for f in &self.draft.recents {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            widgets::option_row(ui, pal, &name, &f.display().to_string(), |ui| {
                if widgets::corbeille(ui, pal, t!("Retirer de la liste (le fichier reste sur le disque)")).clicked() {
                    retire = Some(f.clone());
                }
            });
        }
        if let Some(f) = retire {
            self.draft.oublier(&f);
        }
    }
}

fn nav_item(ui: &mut Ui, pal: &Palette, icon: Icon, label: &str, tag: Option<&str>, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, label));
    let p = ui.painter();
    if on {
        p.rect_filled(r, CornerRadius::same(7), pal.blue_soft);
    } else if resp.hovered() {
        p.rect_filled(r, CornerRadius::same(7), pal.hover);
    }
    let fg = if on { pal.blue } else { pal.text };
    icons::paint(p, Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 8.0), vec2(16.0, 16.0)), icon, if on { pal.blue } else { pal.weak });
    let max = r.width() - 44.0 - if tag.is_some() { 60.0 } else { 0.0 };
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), if on { theme::bold(13.5) } else { theme::regular(13.5) }, fg);
    job.wrap.max_width = max;
    job.wrap.max_rows = 1;
    p.galley(pos2(r.left() + 36.0, r.center().y - 9.0), p.layout_job(job), fg);
    if let Some(t) = tag {
        let g = p.layout_no_wrap(t.to_owned(), theme::mono(10.5), pal.weak);
        let tr = Rect::from_min_size(pos2(r.right() - 8.0 - g.size().x - 10.0, r.center().y - g.size().y / 2.0 - 1.0), g.size() + vec2(10.0, 2.0));
        p.rect_filled(tr, CornerRadius::same(4), pal.hover);
        p.galley(tr.min + vec2(5.0, 1.0), g, pal.weak);
    }
    resp.clicked()
}

fn tab(ui: &mut Ui, pal: &Palette, t: &str, on: bool) -> bool {
    let font = if on { theme::bold(13.5) } else { theme::regular(13.5) };
    let g = ui.painter().layout_no_wrap(t.to_owned(), font, if on { pal.text } else { pal.weak });
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 34.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, t));
    let p = ui.painter();
    if resp.hovered() && !on {
        p.rect_filled(r.shrink2(vec2(0.0, 3.0)), CornerRadius::same(6), pal.hover);
    }
    p.galley(pos2(r.left() + 13.0, r.center().y - g.size().y / 2.0), g, pal.text);
    if on {
        p.rect_filled(Rect::from_min_max(pos2(r.left() + 4.0, r.bottom() - 2.0), pos2(r.right() - 4.0, r.bottom())), CornerRadius::same(1), pal.blue);
    }
    resp.clicked()
}

fn banner(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add_space(6.0);
    egui::Frame::new().fill(pal.blue_soft).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            icons::paint(ui.painter(), r, Icon::Plug, pal.blue);
            ui.add(egui::Label::new(RichText::new(text).size(12.5).color(pal.text)).wrap());
        });
    });
}

fn extension(ui: &mut Ui, pal: &Palette, host: &Host, i: usize) -> Option<Outcome> {
    let id = host.extensions().get(i)?.0;
    let prefix = format!("{id}.");
    let mut out = None;
    for c in host.commands().iter().filter(|c| c.id.starts_with(&prefix)) {
        let help = tf!("{}   ·   menu {}", c.id, c.menu.replace('/', " > "));
        widgets::option_row(ui, pal, c.label, &help, |ui| {
            if widgets::button(ui, pal, Some(Icon::Play), t!("Exécuter..."), Kind::Plain, true).clicked() {
                out = Some(Outcome::Run(c.clone()));
            }
        });
    }
    ui.add_space(8.0);
    if ui.link(t!("À quoi servent les extensions, et comment remplir les paramètres")).clicked() {
        crate::aide_contexte::ouvrir(ui.ctx(), "options.extensions");
    }
    out
}

/// Texte long dans un cadre en retrait, avec défilement si besoin.
fn text_box(ui: &mut Ui, pal: &Palette, text: &str) {
    egui::Frame::new()
        .fill(pal.panel)
        .stroke(Stroke::new(1.0, pal.card_line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).size(13.5).color(pal.text)).wrap());
        });
}

/// Comme `text_box`, avec liens intégrés `[libellé](adresse)` (bio commune).
fn text_box_lie(ui: &mut Ui, pal: &Palette, text: &str) {
    egui::Frame::new()
        .fill(pal.panel)
        .stroke(Stroke::new(1.0, pal.card_line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let style = crate::texte_lie::Style { taille: Some(13.5), couleur: Some(pal.text), couleur_lien: Some(pal.blue), interligne: None };
            crate::texte_lie::afficher(ui, text, style);
        });
}

/// Adresse sans « https:// » ni barre finale, pour l'affichage.
fn short(url: &str) -> &str {
    url.trim_start_matches("https://").trim_start_matches("www.").trim_end_matches('/')
}

/// Petit bouton à icône ouvrant une adresse (adresse en info-bulle).
fn link_icon(ui: &mut Ui, pal: &Palette, icon: Icon, what: &str, url: &str) {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, what));
    let c = if resp.hovered() { pal.blue } else { pal.weak };
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), pal.hover);
    }
    icons::paint(ui.painter(), r.shrink(6.0), icon, c);
    let shown = url.trim_start_matches("mailto:").split('?').next().unwrap_or(url).to_owned();
    if resp.on_hover_text(format!("{what} : {}", short(&shown))).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
}

/// Onglet « Le logiciel » : icône | fiche (contacts et sites en petites icônes), puis la présentation.
fn about_software(ui: &mut Ui, pal: &Palette, host: &Host, logo: Option<&TextureHandle>) {
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(96.0, 96.0), Sense::hover());
        match logo {
            Some(t) => {
                ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => icons::paint(ui.painter(), r, Icon::Machines, pal.orange),
        }
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("MakerCraft").font(theme::bold(20.0)));
                widgets::pill(ui, &about::version_label(), pal.blue_soft, pal.blue);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    // ordre inversé (de droite à gauche) : contact, site, Facebook, Patreon, GitHub
                    let gh = if about::GITHUB_REPO.is_empty() { about::GITHUB_ACCOUNT } else { about::GITHUB_REPO };
                    link_icon(ui, pal, Icon::Code, "GitHub", gh);
                    if let Some(u) = about::lien("Patreon") {
                        link_icon(ui, pal, Icon::Heart, "Patreon", u);
                    }
                    if let Some(u) = about::lien("Facebook") {
                        link_icon(ui, pal, Icon::People, "Facebook", u);
                    }
                    link_icon(ui, pal, Icon::Globe, t!("Site"), about::SITE);
                    link_icon(ui, pal, Icon::Mail, t!("Contact"), &format!("mailto:{}?subject=MakerCraft", about::CONTACT));
                });
            });
            ui.add_space(4.0);
            let tip = tf!("Déclaration RGPD FeBe : version {}", about::rgpd_version());
            let lib = about::main_library();
            egui::Grid::new("fiche-logiciel").num_columns(2).min_row_height(0.0).spacing(vec2(16.0, 3.0)).show(ui, |ui| {
                for (k, v, t) in [
                    (t!("Auteur"), about::AUTHOR, None),
                    (tc!("licence", "Droits"), about::COPYRIGHT, None),
                    (t!("Licence"), t!(about::LICENSE), None),
                    (t!("RGPD"), about::rgpd_reference(), Some(tip.as_str())),
                    (t!("Bibliothèque"), lib.as_str(), None),
                ] {
                    ui.label(RichText::new(k).size(13.0).color(pal.weak));
                    let r = ui.label(RichText::new(v).size(13.5));
                    if let Some(t) = t {
                        r.on_hover_text(t);
                    }
                    ui.end_row();
                }
            });
        });
    });
    ui.add_space(10.0);
    ui.label(RichText::new(t!(about::TAGLINE)).strong());
    text_box(ui, pal, t!(about::PRESENTATION));
    let exts: Vec<&str> = host.extensions().iter().map(|e| e.0).collect();
    ui.label(RichText::new(tf!("Extensions chargées : {}", exts.join(", "))).size(12.5).color(pal.weak));
}

/// Onglet « L'Auteur » : la photo reste en place, la bio défile à côté.
fn about_author(ui: &mut Ui, pal: &Palette, photo: Option<&TextureHandle>) {
    ui.horizontal_top(|ui| {
        if let Some(t) = photo {
            let s = t.size_vec2();
            let w = 150.0;
            let (r, _) = ui.allocate_exact_size(vec2(w, w * s.y / s.x.max(1.0)), Sense::hover());
            ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            ui.add_space(12.0);
        }
        ui.vertical(|ui| {
            ui.label(RichText::new(about::AUTHOR).font(theme::bold(19.0)));
            ScrollArea::vertical().id_salt("a-propos-bio").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                text_box_lie(ui, pal, &format!("{}\n\n{}", about::BIO.trim(), t!(about::ORIGIN)));
            });
        });
    });
}

/// Onglet « RGPD » : règlement et version de la déclaration sur une ligne fixe, le texte défile.
fn about_rgpd(ui: &mut Ui, pal: &Palette) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t!("Règlement")).size(13.0).color(pal.weak));
        ui.label(RichText::new(about::rgpd_reference()).size(13.5));
        ui.add_space(14.0);
        ui.label(RichText::new(t!("Déclaration FeBe")).size(13.0).color(pal.weak));
        ui.label(RichText::new(about::rgpd_version()).size(13.5));
    });
    ui.add_space(6.0);
    ScrollArea::vertical().id_salt("a-propos-rgpd").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width() - 6.0);
        text_box(ui, pal, &about::rgpd());
    });
}

fn about_sources(ui: &mut Ui, pal: &Palette) {
    for (name, lib, what, url) in about::SOURCES {
        let title = if lib.is_empty() { (*name).to_owned() } else { format!("{name} {}", about::version_of(lib)) };
        widgets::option_row(ui, pal, &title, t!(what), |ui| {
            ui.hyperlink_to(RichText::new(short(url)).font(theme::mono(12.0)).color(pal.blue), *url);
        });
    }
    ui.add_space(8.0);
    ui.label(RichText::new(t!("Remerciements")).font(theme::bold(15.0)));
    text_box(ui, pal, t!(about::THANKS));
}

/// Onglet « Droits d'auteur » : nom et droits fixes en haut, le texte défile.
fn about_rights(ui: &mut Ui, pal: &Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("MakerCraft").font(theme::bold(16.0)));
        ui.label(RichText::new(about::COPYRIGHT).size(14.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.hyperlink_to(RichText::new("gnu.org/licenses/gpl-3.0").size(12.5).color(pal.blue), "https://www.gnu.org/licenses/gpl-3.0.html");
            ui.label(RichText::new(t!("Texte intégral : fichier LICENSE ·")).size(12.5).color(pal.weak));
        });
    });
    ui.add_space(6.0);
    ScrollArea::vertical().id_salt("a-propos-droits").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width() - 6.0);
        text_box(ui, pal, about::rights_body());
    });
}

/// Badge à deux tons, à la manière des badges des dépôts GitHub : nom | version.
fn version_badge(ui: &mut Ui, pal: &Palette, name: &str, version: &str) {
    let font = theme::bold(11.5);
    let gn = ui.painter().layout_no_wrap(name.to_owned(), font.clone(), Color32::WHITE);
    let gv = ui.painter().layout_no_wrap(version.to_owned(), font, Color32::WHITE);
    let (wn, wv) = (gn.size().x + 14.0, gv.size().x + 14.0);
    let h = 20.0;
    let (r, _) = ui.allocate_exact_size(vec2(wn + wv, h), Sense::hover());
    let left = Rect::from_min_size(r.min, vec2(wn, h));
    let right = Rect::from_min_max(pos2(left.right(), r.top()), r.max);
    let p = ui.painter();
    p.rect_filled(left, CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, Color32::from_gray(85));
    p.rect_filled(right, CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, pal.blue);
    p.galley(pos2(left.left() + 7.0, r.center().y - gn.size().y / 2.0), gn, Color32::WHITE);
    p.galley(pos2(right.left() + 7.0, r.center().y - gv.size().y / 2.0), gv, Color32::WHITE);
}

/// Onglet Mises à jour de l'À propos ; renvoie vrai si on demande une vérification.
fn about_updates(ui: &mut Ui, pal: &Palette, prefs: &Prefs) -> bool {
    let mut check = false;
    widgets::option_row(ui, pal, "MakerCraft", &about::version_label(), |_| {});
    let demarrage = if prefs.check_updates { t!("activée") } else { t!("désactivée (par défaut)") };
    let help = tf!(
        "MakerCraft demande à GitHub (FeBeSoft/makercraft) la dernière version publiée, préversions comprises : quand on clique sur « Mettre à jour » dans la barre du haut, ou sur « Vérifier maintenant ». Au démarrage : {demarrage}, à régler dans Options > Général > Démarrage. Seule l'adresse IP de l'ordinateur est transmise à GitHub ; aucune autre donnée."
    );
    widgets::option_row(ui, pal, t!("Vérification des mises à jour"), &help, |ui| {
        if widgets::button(ui, pal, None, t!("Vérifier maintenant"), Kind::Plain, true).clicked() {
            check = true;
        }
    });
    if !prefs.skipped_version.is_empty() {
        widgets::option_row(
            ui,
            pal,
            t!("Version passée"),
            &tf!("{} : vous avez choisi de ne plus la proposer. Une version plus récente sera proposée normalement.", prefs.skipped_version),
            |_| {},
        );
    }
    ui.add_space(8.0);
    ui.label(RichText::new(t!("Versions des sources utilisées")).font(theme::bold(14.0)));
    ui.label(RichText::new(t!("Lues dans Cargo.lock à la compilation.")).size(12.0).color(pal.weak));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (name, v) in about::versions() {
            version_badge(ui, pal, name, v);
        }
    });
    check
}

fn about_contact(ui: &mut Ui, pal: &Palette) {
    ui.add_space(4.0);
    text_box(
        ui,
        pal,
        t!("Pour une idée, un atelier à ajouter ou un problème, écris à l'adresse de MakerCraft en joignant les informations de version. Les autres contacts FeBe sont sur le site de MakerCraft."),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if widgets::button(ui, pal, None, about::CONTACT, Kind::Primary, true).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("mailto:{}?subject=MakerCraft", about::CONTACT)));
        }
        if widgets::button(ui, pal, None, t!("Copier les informations de version"), Kind::Plain, true).clicked() {
            ui.ctx().copy_text(about::version_info());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_tabs() {
        for p in [Page::General, Page::Files, Page::Extension(0), Page::About] {
            assert!(!p.tabs().is_empty());
        }
    }

    #[test]
    fn opening_copies_the_preferences() {
        let mut o = Options::default();
        let p = Prefs { units: Units::Inch, ..Prefs::default() };
        o.show_page(&p, Page::About);
        assert!(o.open);
        assert_eq!(o.draft, p);
        assert_eq!(o.page, Page::About);
    }
}
