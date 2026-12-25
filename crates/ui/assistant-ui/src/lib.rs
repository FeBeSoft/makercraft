//! Fenêtre standard des assistants de MakerCraft (maquette validée le 06/12/2026).
//!
//! Tous les assistants (réception d'un outil, zéro table, Refaire le Z, assistants de calibrage
//! à venir) partagent la même fenêtre : barre de titre avec icône, colonne des étapes à
//! pastilles reliées (étape en cours en orange, étapes désactivées masquées), titre et consigne,
//! contenu, illustration facultative à droite, ampoule d'aide en bulle avec lien vers la page
//! d'aide, et pied Retour / Annuler / Suivant. La fenêtre s'ouvre centrée et se déplace par
//! glisser (`pivot` et non `anchor`, qui rend une fenêtre egui immobile). Pendant l'assistant,
//! le fond de l'application est flouté (voir [`ModeFond`]).
//!
//! Chaque assistant vit dans sa propre crate et ne fournit que son contenu, en implémentant
//! [`Assistant`]. Les petites briques de saisie communes sont dans [`champs`].

pub mod champs;
pub mod dessins;
mod fond;
mod style;

use eframe::egui::{self, Align2, Color32, CornerRadius, Frame, Id, Margin, Order, Rect, Sense, Shadow, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use makercraft_langue::{t, tf};
use serde::{Deserialize, Serialize};

pub use fond::ModeFond;
pub use style::Style;

use fond::Fond;

/// Une étape de l'assistant.
#[derive(Debug, Clone, PartialEq)]
pub struct Etape {
    /// Identifiant stable (sert à retrouver l'étape quand d'autres apparaissent ou disparaissent).
    pub id: &'static str,
    pub nom: String,
    /// Une étape inactive n'est ni affichée ni parcourue.
    pub active: bool,
}

impl Etape {
    pub fn new(id: &'static str, nom: &str, active: bool) -> Self {
        Self { id, nom: nom.to_owned(), active }
    }
}

/// Aide contextuelle d'une étape : texte de la bulle et page d'aide (adresse complète).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Aide {
    pub texte: String,
    pub page: Option<String>,
}

/// État de l'assistant après une image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    EnCours,
    Annule,
    Termine,
}

/// Contenu d'un assistant : la fenêtre standard se charge du reste.
pub trait Assistant {
    fn titre(&self) -> String;

    /// Icône de la barre de titre, dessinée au pinceau (pas d'emoji).
    fn icone(&self, p: &egui::Painter, r: Rect, c: Color32) {
        // baguette par défaut
        p.line_segment([r.left_bottom() + vec2(2.0, -2.0), r.right_top() + vec2(-5.0, 5.0)], Stroke::new(2.0, c));
        p.circle_filled(r.right_top() + vec2(-4.0, 4.0), 2.5, c);
    }

    /// Toutes les étapes, actives ou non, dans l'ordre.
    fn etapes(&self) -> Vec<Etape>;

    /// Consigne affichée sous le titre de l'étape.
    fn consigne(&self, etape: &str) -> String;

    /// Contenu de l'étape.
    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style);

    /// L'étape a-t-elle une illustration à droite ?
    fn a_illustration(&self, _etape: &str) -> bool {
        false
    }

    fn illustration(&mut self, _ui: &mut Ui, _etape: &str, _st: &Style) {}

    /// Largeur de la colonne d'illustration (pixels), sur toute la hauteur du contenu.
    fn largeur_illustration(&self, _etape: &str) -> f32 {
        ILLU
    }

    /// Raison pour laquelle on ne peut pas encore passer à la suite (Suivant grisé).
    fn bloque(&self, _etape: &str) -> Option<String> {
        None
    }

    fn aide(&self, etape: &str) -> Aide;

    /// Libellé du bouton de la dernière étape.
    fn libelle_fin(&self) -> String {
        t!("Terminer").to_owned()
    }

    /// Dernière étape validée : enregistrer. Une erreur s'affiche dans le pied.
    fn terminer(&mut self) -> Result<(), String>;

    /// Toutes les étapes s'ouvrent d'un clic, et l'assistant se termine depuis n'importe
    /// laquelle : un réglage déjà fait que l'on rouvre (t295).
    fn etapes_libres(&self) -> bool {
        false
    }

    /// Fenêtres internes de l'assistant (saisie modale, aperçu plein écran), peintes au-dessus.
    fn par_dessus(&mut self, _ctx: &egui::Context, _st: &Style) {}

    /// Taille de la fenêtre. Un assistant à une seule étape peut la prendre plus petite.
    fn taille(&self) -> Vec2 {
        vec2(L, H)
    }
}

/// Réglages communs des assistants (Options > Assistants).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    pub fond: ModeFond,
    /// Ampoule d'aide affichée à chaque étape.
    pub aide: bool,
    /// Reprendre les dernières valeurs saisies (fournisseur, seuil, pince...).
    pub memoire: bool,
    /// Prix saisis hors taxes (sinon TTC, par défaut) ; le TTC est calculé avec le taux.
    pub prix_ht: bool,
    pub tva_pct: f64,
    /// Proposer d'ajouter à la liste d'achat un accessoire préconisé absent du stock.
    pub accessoire_absent: bool,
    /// Seuil de réappro proposé pour un nouvel outil.
    pub seuil: u32,
}

impl Default for Reglages {
    fn default() -> Self {
        Self { fond: ModeFond::Flou, aide: true, memoire: true, prix_ht: false, tva_pct: 20.0, accessoire_absent: true, seuil: 1 }
    }
}

const L: f32 = 940.0;
const H: f32 = 620.0;
const TETE: f32 = 46.0;
const PIED: f32 = 58.0;
const ETAPES: f32 = 214.0;
const ILLU: f32 = 270.0;

/// Fenêtre d'un assistant ouvert.
pub struct Fenetre {
    id: Id,
    courante: &'static str,
    fond: Fond,
    bulle: bool,
    erreur: Option<String>,
}

impl Fenetre {
    pub fn new(id: &str) -> Self {
        Self { id: Id::unique(("assistant", id)), courante: "", fond: Fond::default(), bulle: false, erreur: None }
    }

    /// Message d'erreur affiché dans le pied (par exemple quand l'enregistrement demandé par
    /// l'appli après [`Issue::Termine`] a échoué : la fenêtre reste alors ouverte).
    pub fn signaler(&mut self, e: impl Into<String>) {
        self.erreur = Some(e.into());
    }

    /// Étape en cours (identifiant), pour l'assistant qui en a besoin.
    pub fn etape(&self) -> &'static str {
        self.courante
    }

    /// Affiche l'assistant. À appeler à chaque image tant qu'il renvoie [`Issue::EnCours`].
    pub fn show(&mut self, ctx: &egui::Context, a: &mut dyn Assistant, st: &Style, reglages: &Reglages) -> Issue {
        if !self.fond.show(ctx, reglages.fond, st) {
            return Issue::EnCours;
        }
        let toutes = a.etapes();
        let visibles: Vec<&Etape> = toutes.iter().filter(|e| e.active).collect();
        if visibles.is_empty() {
            return Issue::Annule;
        }
        // étape devenue inactive : on se replie sur la précédente visible
        if !visibles.iter().any(|e| e.id == self.courante) {
            let rang = toutes.iter().position(|e| e.id == self.courante).unwrap_or(0);
            self.courante = toutes[..=rang.min(toutes.len() - 1)].iter().rev().find(|e| e.active).map_or(visibles[0].id, |e| e.id);
        }
        let k = visibles.iter().position(|e| e.id == self.courante).unwrap_or(0);
        // une seule étape : assistant à une page, sans colonne d'étapes ni bouton Retour
        let une_page = visibles.len() == 1;
        let taille = a.taille();
        // une fenêtre haute reste dans l'écran : son contenu défile
        let (l, h) = (taille.x, taille.y.min((ctx.content_rect().height() - 40.0).max(400.0)));
        let derniere = k + 1 == visibles.len();
        let libres = a.etapes_libres();
        // étape qui empêche de terminer, quand on peut terminer d'ailleurs que la dernière
        let arret = if libres { visibles.iter().find_map(|e| a.bloque(e.id)) } else { None };
        let etape = self.courante;
        let mut issue = Issue::EnCours;
        let mut aller: Option<usize> = None;

        let centre = ctx.content_rect().center();
        egui::Window::new(a.titre())
            .id(self.id)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .order(Order::Foreground)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(centre)
            .fixed_size(vec2(l, h))
            .frame(Frame::new().fill(st.fond).stroke(Stroke::new(1.0, st.filet)).corner_radius(CornerRadius::same(12)).shadow(Shadow {
                offset: [0, 16],
                blur: 44,
                spread: 0,
                color: Color32::from_black_alpha(if st.sombre { 160 } else { 60 }),
            }))
            .show(ctx, |ui| {
                let tout = Rect::from_min_size(ui.max_rect().min, vec2(l, h));
                ui.allocate_rect(tout, Sense::hover());
                let p = ui.painter().clone();
                // barre de titre
                let tete = Rect::from_min_size(tout.min, vec2(l, TETE));
                p.rect_filled(tete, CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, st.panneau);
                p.hline(tete.x_range(), tete.bottom() - 0.5, Stroke::new(1.0, st.filet));
                let ir = Rect::from_center_size(pos2(tete.left() + 26.0, tete.center().y), vec2(18.0, 18.0));
                a.icone(&p, ir, st.accent);
                p.text(pos2(tete.left() + 46.0, tete.center().y), Align2::LEFT_CENTER, a.titre(), egui::FontId::new(15.0, egui::FontFamily::Name("bold".into())), st.texte);
                if croix(ui, st, Rect::from_center_size(pos2(tete.right() - 24.0, tete.center().y), vec2(30.0, 26.0))) {
                    issue = Issue::Annule;
                }
                // pied
                let pied = Rect::from_min_max(pos2(tout.left(), tout.bottom() - PIED), tout.max);
                p.hline(pied.x_range(), pied.top() + 0.5, Stroke::new(1.0, st.filet));
                // colonne des étapes
                let col = Rect::from_min_max(pos2(tout.left(), tete.bottom()), pos2(tout.left() + if une_page { 0.0 } else { ETAPES }, pied.top()));
                if !une_page {
                    p.rect_filled(col, CornerRadius::ZERO, st.panneau);
                    p.vline(col.right() - 0.5, col.y_range(), Stroke::new(1.0, st.filet));
                    if let Some(i) = colonne(ui, st, col, &visibles, k, libres) {
                        aller = Some(i);
                    }
                }
                // contenu et illustration
                let illu = a.a_illustration(etape);
                let droite = if illu { tout.right() - a.largeur_illustration(etape) } else { tout.right() };
                let zone = Rect::from_min_max(pos2(col.right(), tete.bottom()), pos2(droite, pied.top())).shrink2(vec2(24.0, 16.0));
                let mut cui = ui.new_child(UiBuilder::new().max_rect(zone).id_salt(("contenu", etape)));
                let aide_r = en_tete(&mut cui, st, &visibles[k].nom, &a.consigne(etape), reglages.aide);
                if let Some(r) = aide_r
                    && r.clicked()
                {
                    self.bulle = !self.bulle;
                }
                egui::ScrollArea::vertical().id_salt(("assistant-defil", etape)).auto_shrink([false, false]).show(&mut cui, |ui| {
                    ui.set_width(ui.available_width() - 8.0);
                    a.contenu(ui, etape, st);
                });
                if illu {
                    let ri = Rect::from_min_max(pos2(droite, tete.bottom()), pos2(tout.right(), pied.top())).shrink(14.0);
                    p.rect_filled(ri, CornerRadius::same(10), st.carte);
                    p.rect_stroke(ri, CornerRadius::same(10), Stroke::new(1.0, st.filet), StrokeKind::Inside);
                    let mut iui = ui.new_child(UiBuilder::new().max_rect(ri.shrink(12.0)).id_salt(("illustration", etape)));
                    a.illustration(&mut iui, etape, st);
                }
                // boutons du pied
                let mut pui = ui.new_child(UiBuilder::new().max_rect(pied.shrink2(vec2(18.0, 12.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
                let bloque = a.bloque(etape);
                let fin = if derniere { a.libelle_fin() } else { t!("Suivant").to_owned() };
                let suivant = champs::bouton(&mut pui, st, &fin, true, bloque.is_none());
                let suivant = match &bloque {
                    Some(b) => suivant.on_disabled_hover_text(b),
                    None => suivant,
                };
                if suivant.clicked() {
                    if derniere {
                        match a.terminer() {
                            Ok(()) => issue = Issue::Termine,
                            Err(e) => self.erreur = Some(e),
                        }
                    } else {
                        aller = Some(k + 1);
                    }
                }
                if libres && !derniere {
                    let fin = champs::bouton(&mut pui, st, &a.libelle_fin(), false, arret.is_none());
                    let fin = match &arret {
                        Some(b) => fin.on_disabled_hover_text(b),
                        None => fin,
                    };
                    if fin.clicked() {
                        match a.terminer() {
                            Ok(()) => issue = Issue::Termine,
                            Err(e) => self.erreur = Some(e),
                        }
                    }
                }
                if champs::bouton(&mut pui, st, t!("Annuler"), false, true).clicked() {
                    issue = Issue::Annule;
                }
                if !une_page && champs::bouton(&mut pui, st, t!("Retour"), false, k > 0).clicked() {
                    aller = Some(k.saturating_sub(1));
                }
                pui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if !une_page {
                        ui.label(egui::RichText::new(tf!("Étape {} sur {}", k + 1, visibles.len())).size(12.5).color(st.faible));
                    }
                    if let Some(e) = &self.erreur {
                        ui.label(egui::RichText::new(e).size(12.5).color(st.mauvais));
                    } else if let Some(b) = &bloque {
                        ui.label(egui::RichText::new(b).size(12.5).color(st.discret));
                    }
                });
            });

        if self.bulle {
            let aide = a.aide(etape);
            let fermer = bulle(ctx, self.id, st, &aide);
            if fermer {
                self.bulle = false;
            }
        }
        a.par_dessus(ctx, st);
        if let Some(i) = aller
            && let Some(e) = visibles.get(i)
        {
            self.courante = e.id;
            self.erreur = None;
            self.bulle = false;
        }
        if issue != Issue::EnCours {
            self.bulle = false;
        }
        issue
    }
}

/// Bouton de fermeture de la barre de titre.
fn croix(ui: &mut Ui, st: &Style, r: Rect) -> bool {
    let x = ui.interact(r, ui.scope_id().with("assistant-fermer"), Sense::click());
    x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("Fermer l'assistant")));
    let p = ui.painter();
    if x.hovered() {
        p.rect_filled(r, CornerRadius::same(6), Color32::from_rgb(0xC4, 0x2B, 0x1C));
    }
    let c = r.center();
    let s = Stroke::new(1.4, if x.hovered() { Color32::WHITE } else { st.faible });
    p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s);
    p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], s);
    x.clicked()
}

/// Colonne des étapes : pastilles reliées, faites (coche), en cours (orange), à venir.
/// Renvoie l'étape cliquée, seulement parmi celles déjà faites, ou parmi toutes si `libres`.
fn colonne(ui: &mut Ui, st: &Style, col: Rect, etapes: &[&Etape], k: usize, libres: bool) -> Option<usize> {
    let p = ui.painter().clone();
    let mut out = None;
    let x = col.left() + 30.0;
    let pas = 52.0;
    let y0 = col.top() + 34.0;
    p.text(pos2(col.left() + 18.0, col.top() + 12.0), Align2::LEFT_TOP, t!("ÉTAPES"), egui::FontId::new(11.0, egui::FontFamily::Name("bold".into())), st.discret);
    for (i, e) in etapes.iter().enumerate() {
        let y = y0 + 18.0 + i as f32 * pas;
        if i + 1 < etapes.len() {
            let c = if i < k { st.accent } else { st.filet };
            p.line_segment([pos2(x, y + 12.0), pos2(x, y + pas - 12.0)], Stroke::new(2.0, c));
        }
        let ligne = Rect::from_min_max(pos2(col.left() + 8.0, y - 20.0), pos2(col.right() - 8.0, y + 20.0));
        let ouverte = i < k || (libres && i != k);
        let resp = ui.interact(ligne, ui.scope_id().with(("assistant-etape", i)), if ouverte { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, i <= k, i == k, &e.nom));
        if i == k {
            p.rect_filled(ligne, CornerRadius::same(8), st.accent_doux);
        } else if ouverte && resp.hovered() {
            p.rect_filled(ligne, CornerRadius::same(8), st.survol);
        }
        let c = pos2(x, y);
        if i < k {
            p.circle_filled(c, 11.0, st.accent);
            p.line_segment([c + vec2(-4.5, 0.5), c + vec2(-1.0, 4.0)], Stroke::new(2.0, st.sur_accent));
            p.line_segment([c + vec2(-1.0, 4.0), c + vec2(5.0, -3.5)], Stroke::new(2.0, st.sur_accent));
        } else if i == k {
            p.circle_filled(c, 11.0, st.accent);
            p.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())), st.sur_accent);
        } else {
            p.circle_filled(c, 11.0, st.fond);
            p.circle_stroke(c, 11.0, Stroke::new(1.5, st.filet));
            p.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), egui::FontId::new(12.0, egui::FontFamily::Proportional), st.faible);
        }
        let couleur = if i == k { st.accent } else if i < k { st.texte } else { st.faible };
        let police = if i == k { egui::FontId::new(13.5, egui::FontFamily::Name("bold".into())) } else { egui::FontId::new(13.5, egui::FontFamily::Proportional) };
        p.text(pos2(x + 22.0, y), Align2::LEFT_CENTER, &e.nom, police, couleur);
        if resp.clicked() {
            out = Some(i);
        }
    }
    out
}

/// Titre de l'étape, consigne et ampoule ; renvoie la réponse de l'ampoule.
fn en_tete(ui: &mut Ui, st: &Style, titre: &str, consigne: &str, aide: bool) -> Option<egui::Response> {
    let mut amp = None;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(titre).font(egui::FontId::new(19.0, egui::FontFamily::Name("bold".into()))).color(st.texte));
        if aide {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                amp = Some(ampoule(ui, st));
            });
        }
    });
    if !consigne.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(consigne).size(13.0).color(st.faible)).wrap());
    }
    ui.add_space(6.0);
    amp
}

/// Ampoule d'aide dessinée au pinceau.
fn ampoule(ui: &mut Ui, st: &Style) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("Aide de l'étape")));
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, CornerRadius::same(8), st.survol);
    }
    let c = r.center() + vec2(0.0, -2.5);
    let coul = st.alerte;
    p.circle_stroke(c, 6.5, Stroke::new(1.6, coul));
    p.line_segment([c + vec2(-3.0, 8.5), c + vec2(3.0, 8.5)], Stroke::new(1.6, coul));
    p.line_segment([c + vec2(-2.0, 11.0), c + vec2(2.0, 11.0)], Stroke::new(1.6, coul));
    p.line_segment([c + vec2(0.0, -2.0), c + vec2(0.0, 2.0)], Stroke::new(1.4, coul));
    resp.on_hover_text(t!("Aide de l'étape"))
}

/// Bulle d'aide sous l'ampoule ; renvoie `true` pour la fermer.
fn bulle(ctx: &egui::Context, id: Id, st: &Style, aide: &Aide) -> bool {
    let mut fermer = false;
    let Some(fen) = ctx.memory(|m| m.area_rect(id)) else { return false };
    let pos = pos2((fen.right() - ILLU - 330.0).max(fen.left() + 20.0), fen.top() + TETE + 52.0);
    egui::Area::new(id.with("bulle")).order(Order::Tooltip).fixed_pos(pos).show(ctx, |ui| {
        Frame::new().fill(st.carte).stroke(Stroke::new(1.0, st.alerte)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.set_max_width(340.0);
            ui.add(egui::Label::new(egui::RichText::new(&aide.texte).size(13.0).color(st.texte)).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if let Some(page) = &aide.page
                    && ui.link(t!("Ouvrir la page d'aide")).clicked()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(page));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(t!("Fermer")).clicked() {
                        fermer = true;
                    }
                });
            });
        });
    });
    fermer
}
