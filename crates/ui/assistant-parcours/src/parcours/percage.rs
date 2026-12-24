//! Perçage pas à pas : le trou (contour et type), l'outil, la configuration du perçage, la
//! fraisure au second outil s'il en faut un, puis les valeurs de coupe. La vue en coupe du trou
//! obtenu reste à droite, sur toute la hauteur de l'assistant, à chaque étape.

use eframe::egui::{self, Align2, CornerRadius, FontFamily, FontId, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use makercraft_langue::{t, tc, tf, unites};
use makercraft_assistant_ui::{Etape, Style, champs};
use makercraft_mkc::{Counterbore, Countersink, HoleKind, Keyhole, METRIC_THREADS, PathKind, ThreadMill, Toolpath};

use super::{Cone, Parcours, valeur};
use crate::coupe::{Trou, coupe_trou, niveaux};
use crate::outils::{cote, proposer, proposer_genres, proposer_pointage};

/// Type de trou, choisi par une vignette à la première étape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeTrou {
    /// Trou droit, au foret ou à la fraise droite.
    Simple,
    /// Trou avec fraisure pour une vis à tête conique.
    Fraise,
    /// Trou avec un chanfrein d'entrée.
    Chanfrein,
    /// Trou avec lamage pour une vis à tête cylindrique.
    Lame,
    /// Avant-trou de taraudage, ou filet à la fraise à fileter.
    Taraude,
    /// Trou existant agrandi à la cote.
    Alesage,
    /// Petite empreinte conique qui guide ensuite le foret.
    Pointage,
    /// Trou de serrure pour accrocher la pièce au mur sur une vis (t280) : fraise en T plongée,
    /// glissée, puis ramenée.
    Serrure,
    /// Plusieurs diamètres dans le même axe (t308).
    Etage,
}

impl TypeTrou {
    const TOUS: [Self; 9] =
        [Self::Simple, Self::Fraise, Self::Chanfrein, Self::Lame, Self::Etage, Self::Taraude, Self::Alesage, Self::Pointage, Self::Serrure];

    /// Type d'un parcours déjà fait ; `lie` : une fraisure liée l'accompagne.
    pub(crate) fn de(tp: &Toolpath, lie: bool) -> Self {
        match tp.drill.hole {
            HoleKind::Fraise => return Self::Fraise,
            HoleKind::Chanfrein => return Self::Chanfrein,
            HoleKind::Lame => return Self::Lame,
            HoleKind::Taraude => return Self::Taraude,
            HoleKind::Alesage => return Self::Alesage,
            HoleKind::Pointage => return Self::Pointage,
            HoleKind::Serrure => return Self::Serrure,
            HoleKind::Etage => return Self::Etage,
            HoleKind::Simple => {}
        }
        // projets d'avant le genre de trou enregistré
        if tp.drill.counterbore.is_some() {
            Self::Lame
        } else if lie || tp.drill.countersink.is_some() {
            Self::Fraise
        } else if matches!(tp.tool.kind.as_str(), "vbit" | "engraver") {
            Self::Pointage
        } else {
            Self::Simple
        }
    }

    pub(super) fn genre(self) -> HoleKind {
        match self {
            Self::Simple => HoleKind::Simple,
            Self::Fraise => HoleKind::Fraise,
            Self::Chanfrein => HoleKind::Chanfrein,
            Self::Lame => HoleKind::Lame,
            Self::Taraude => HoleKind::Taraude,
            Self::Alesage => HoleKind::Alesage,
            Self::Pointage => HoleKind::Pointage,
            Self::Serrure => HoleKind::Serrure,
            Self::Etage => HoleKind::Etage,
        }
    }

    pub(super) fn titre(self) -> &'static str {
        match self {
            Self::Simple => t!("Trou simple"),
            Self::Fraise => t!("Trou fraisé"),
            Self::Chanfrein => t!("Trou chanfreiné"),
            Self::Lame => t!("Trou lamé"),
            Self::Taraude => t!("Trou taraudé"),
            Self::Alesage => t!("Alésage"),
            Self::Pointage => t!("Pointage"),
            Self::Serrure => t!("Trou de serrure"),
            Self::Etage => t!("Trou étagé"),
        }
    }

    fn detail(self) -> &'static str {
        match self {
            Self::Simple => t!("trou droit"),
            Self::Fraise => t!("vis à tête conique"),
            Self::Chanfrein => t!("entrée cassée"),
            Self::Lame => t!("vis à tête cylindrique"),
            Self::Taraude => t!("avant-trou ou filet"),
            Self::Alesage => t!("agrandir à la cote"),
            Self::Pointage => t!("guide du foret"),
            Self::Serrure => t!("accroche murale"),
            Self::Etage => t!("plusieurs diamètres"),
        }
    }

    /// Trou dont le haut s'élargit : fraisure, chanfrein ou lamage, par un second outil ou par
    /// la même fraise droite.
    pub(crate) fn evase(self) -> bool {
        matches!(self, Self::Fraise | Self::Chanfrein | Self::Lame)
    }
}

/// Vis métriques courantes : diamètre, trou de passage, tête conique (ISO 10642) et lamage
/// pour tête cylindrique (ISO 4762) : diamètre et profondeur.
const VIS: [(f64, f64, f64, f64, f64); 6] = [(2.5, 2.9, 5.0, 5.5, 2.8), (3.0, 3.4, 6.7, 6.5, 3.4), (4.0, 4.5, 9.0, 8.0, 4.4), (5.0, 5.5, 11.2, 10.0, 5.4), (6.0, 6.6, 13.4, 11.0, 6.4), (8.0, 9.0, 17.9, 15.0, 8.6)];

/// Profondeur d'un pointage (mm).
pub(super) const POINTAGE: f64 = 0.5;

impl Parcours {
    /// Le haut du trou (fraisure, chanfrein, lamage) se fait-il avec un second outil ?
    pub(super) fn deux_outils(&self) -> bool {
        self.trou.evase() && !self.tp.interpolated()
    }

    /// Diamètre des cercles dessinés à percer, quand il est connu.
    pub(super) fn diametre(&self) -> Option<f64> {
        let (_, dessine) = self.ctx.mesures(&self.tp.layers);
        self.tp.drill.only.or(dessine)
    }

    /// Diamètre réellement usiné : l'avant-trou ou la cote d'alésage s'il y en a une.
    pub(super) fn diametre_usine(&self) -> Option<f64> {
        self.tp.drill.diameter.filter(|d| *d > 0.0).or_else(|| self.diametre())
    }

    /// Vis dont le trou de passage, ou le diamètre nominal, va à `d`.
    pub(super) fn vis(d: f64) -> Option<(f64, f64, f64, f64, f64)> {
        VIS.iter().copied().find(|v| (v.1 - d).abs() < 0.16 || (v.0 - d).abs() < 0.05)
    }

    /// Filetage métrique dont le diamètre nominal ou l'avant-trou vaut `d`.
    fn filetage(d: f64) -> Option<(f64, f64, f64)> {
        METRIC_THREADS.iter().copied().find(|t| (t.0 - d).abs() < 0.2 || (t.2 - d).abs() < 0.06)
    }

    /// Outil proposé selon le type de trou et la méthode.
    pub(super) fn proposer_trou(&self) -> Option<(usize, String)> {
        let (ctx, l, only) = (&self.ctx, &self.tp.layers, self.tp.drill.only);
        match self.trou {
            TypeTrou::Pointage => proposer_pointage(ctx, l),
            TypeTrou::Taraude if self.tp.drill.thread.is_some() => proposer_genres(&["thread"], ctx, l, None, false),
            TypeTrou::Taraude => proposer_genres(&["drill", "flat"], ctx, l, self.diametre_usine(), true),
            TypeTrou::Alesage => proposer_genres(&["flat"], ctx, l, self.diametre_usine(), true),
            TypeTrou::Serrure => proposer_genres(&["keyhole"], ctx, l, None, false),
            t if (t.evase() || t == TypeTrou::Etage) && self.une_fraise => proposer_genres(&["flat"], ctx, l, only.or_else(|| self.diametre()), true).or_else(|| proposer(PathKind::Percage, ctx, l, only)),
            _ => proposer(PathKind::Percage, ctx, l, only),
        }
    }

    /// Met les réglages d'accord avec le type de trou et l'outil : haut du trou fait par la même
    /// fraise droite (interpolation) ou par un second outil.
    pub(super) fn accorder(&mut self) {
        if self.tp.kind != PathKind::Percage {
            return;
        }
        self.regler_profond();
        self.tp.drill.hole = self.trou.genre();
        let d = self.diametre().unwrap_or(self.tp.tool.diameter);
        let vis = Self::vis(d);
        let tete = vis.map_or((d * 20.0).round() / 10.0, |v| v.2);
        let (lame, lame_prof) = vis.map_or(((d * 19.0).round() / 10.0, d), |v| (v.3, v.4));
        let seule = self.tp.interpolated();
        let drill = &mut self.tp.drill;
        if !matches!(self.trou, TypeTrou::Taraude | TypeTrou::Alesage) {
            drill.diameter = None;
        }
        if self.trou != TypeTrou::Taraude {
            drill.thread = None;
        }
        if self.trou != TypeTrou::Serrure {
            drill.keyhole = None;
        }
        if !matches!(self.trou, TypeTrou::Fraise | TypeTrou::Chanfrein) || !seule {
            drill.countersink = None;
        }
        if self.trou != TypeTrou::Lame || !seule {
            drill.counterbore = None;
        }
        if self.trou != TypeTrou::Etage {
            drill.steps.clear();
        }
        match self.trou {
            TypeTrou::Fraise | TypeTrou::Chanfrein if seule => {
                self.cone = None;
                if drill.countersink.is_none() {
                    let surface = if self.trou == TypeTrou::Fraise { tete } else { ((d + 1.0) * 10.0).round() / 10.0 };
                    drill.countersink = Some(Countersink { diameter: surface, angle: 90.0 });
                }
            }
            TypeTrou::Lame if seule => {
                self.cone = None;
                if drill.counterbore.is_none() {
                    drill.counterbore = Some(Counterbore { diameter: lame, depth: lame_prof });
                }
            }
            TypeTrou::Fraise | TypeTrou::Chanfrein | TypeTrou::Lame => {
                let lamage = self.trou == TypeTrou::Lame;
                if self.cone.as_ref().is_none_or(|c| c.lamage != lamage) {
                    let surface = match self.trou {
                        TypeTrou::Fraise => tete,
                        TypeTrou::Chanfrein => ((d + 1.0) * 10.0).round() / 10.0,
                        _ => lame,
                    };
                    self.cone = Some(Cone::nouveau(surface, lamage, lame_prof));
                }
                self.suivre_cone();
            }
            TypeTrou::Taraude => {
                self.cone = None;
                if drill.thread.is_none() && drill.diameter.is_none() {
                    drill.diameter = Self::filetage(d).map(|t| t.2);
                }
                if let Some(th) = &mut drill.thread
                    && th.length <= 0.0
                {
                    th.length = (self.tp.depth - self.tp.start_depth).max(0.5);
                }
            }
            TypeTrou::Alesage => {
                self.cone = None;
                if drill.diameter.is_none() {
                    drill.diameter = Some(d);
                }
            }
            TypeTrou::Simple | TypeTrou::Pointage => self.cone = None,
            TypeTrou::Etage => {
                self.cone = None;
                if drill.steps.is_empty() {
                    let fond = self.tp.depth - self.tp.start_depth;
                    drill.steps.push(Counterbore { diameter: lame, depth: (fond * 5.0).round() / 10.0 });
                }
            }
            TypeTrou::Serrure => {
                self.cone = None;
                if drill.keyhole.is_none() {
                    drill.keyhole = Some(Keyhole::default());
                }
            }
        }
    }

    pub(super) fn choisir_type(&mut self, t: TypeTrou) {
        if t == self.trou {
            return;
        }
        let avant = self.trou;
        self.trou = t;
        // les réglages propres à l'ancien type ne valent plus
        self.tp.drill.diameter = None;
        self.tp.drill.thread = None;
        self.tp.drill.countersink = None;
        self.tp.drill.counterbore = None;
        self.tp.drill.keyhole = None;
        self.tp.drill.steps.clear();
        self.cone = None;
        if t == TypeTrou::Pointage {
            self.tp.depth = POINTAGE.min(self.ctx.epaisseur.max(0.1));
            self.tp.start_depth = 0.0;
        } else if avant == TypeTrou::Pointage {
            self.tp.depth = self.ctx.epaisseur.max(0.1);
        }
        // l'avant-trou ou la cote d'abord : l'outil proposé en dépend
        self.accorder();
        // un autre type de trou demande souvent un autre genre d'outil
        if self.rang.is_none() {
            self.outil_choisi = false;
            self.proposer_outil();
        }
        self.accorder();
    }

    /// Méthode d'un trou fraisé, chanfreiné ou lamé : outils dédiés ou une seule fraise.
    pub(super) fn choisir_methode(&mut self, une: bool) {
        if une == self.une_fraise {
            return;
        }
        self.une_fraise = une;
        self.outil_choisi = false;
        self.tp.drill.countersink = None;
        self.tp.drill.counterbore = None;
        self.cone = None;
        self.proposer_outil();
        self.accorder();
    }

    /// Taraudage : avant-trou seul (taraudé ensuite à la main) ou filet à la fraise à fileter.
    pub(super) fn choisir_filet(&mut self, fraise: bool) {
        if fraise == self.tp.drill.thread.is_some() {
            return;
        }
        let d = self.diametre().unwrap_or(6.0);
        let t = Self::filetage(d).unwrap_or((6.0, 1.0, 5.0));
        self.tp.drill.thread = fraise.then(|| ThreadMill { major: t.0, pitch: t.1, length: (self.tp.depth - self.tp.start_depth).max(0.5) });
        self.tp.drill.diameter = (!fraise).then_some(t.2);
        self.outil_choisi = false;
        self.proposer_outil();
        self.accorder();
    }

    /// Nom de la partie faite par le second outil.
    fn nom_second(&self) -> &'static str {
        match self.trou {
            TypeTrou::Lame => t!("Lamage"),
            TypeTrou::Chanfrein => t!("Chanfrein"),
            _ => t!("Fraisure"),
        }
    }

    pub(super) fn etapes_percage(&self) -> Vec<Etape> {
        let deux = self.deux_outils();
        let second = match self.trou {
            TypeTrou::Lame => t!("Lamage, outil 2"),
            TypeTrou::Chanfrein => t!("Chanfrein, outil 2"),
            _ => t!("Fraisure, outil 2"),
        };
        vec![
            Etape::new("trou", t!("Trou à percer"), true),
            Etape::new("profil", t!("Profil"), !self.profils_compatibles().is_empty()),
            Etape::new("outil", if deux { t!("Outil 1, le perçage") } else { t!("Outil") }, true),
            Etape::new("percage", if deux { t!("Perçage, outil 1") } else { t!("Perçage") }, true),
            Etape::new("fraisure", second, deux),
            Etape::new("coupe", t!("Valeurs de coupe"), true),
        ]
    }

    pub(super) fn consigne_percage(&self, etape: &str) -> String {
        match etape {
            "trou" => t!("Choisis le contour qui porte les cercles, puis le type de trou."),
            "profil" => t!("Des réglages déjà enregistrés conviennent à ce trou."),
            "outil" => t!("L'outil proposé peut être remplacé par un autre de la liste."),
            "percage" => t!("Profondeur du trou, depuis le dessus du brut, et façon de le faire."),
            "fraisure" if self.trou == TypeTrou::Lame => t!("La fraise à lamer creuse la place de la tête de vis, avant le perçage."),
            "fraisure" if self.trou == TypeTrou::Chanfrein => t!("La fraise conique casse l'arête du trou, avant le perçage."),
            "fraisure" => t!("La fraise conique fait le cône de la tête de vis, avant le perçage."),
            _ => t!("Les valeurs viennent de la banque d'outils ; tu peux les changer, l'origine reste affichée."),
        }
        .to_owned()
    }

    pub(super) fn contenu_percage(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        self.accorder();
        match etape {
            "trou" => self.page_trou(ui, st),
            "profil" => self.page_profils(ui, st),
            "outil" => {
                self.groupe_methode(ui, st);
                self.page_outil(ui, st);
            }
            "percage" => self.page_config(ui, st),
            "fraisure" => self.page_fraisure(ui, st),
            _ => {
                self.page_valeurs(ui, st);
                self.groupe_garder(ui, st);
            }
        }
    }

    pub(super) fn bloque_percage(&self, etape: &str) -> Option<String> {
        match etape {
            "trou" if self.tp.layers.is_empty() => Some(t!("Choisir le contour à percer").to_owned()),
            "outil" if self.tp.tool.diameter <= 0.0 || (!self.outil_choisi && self.conseil.is_none()) => Some(t!("Choisir un outil").to_owned()),
            "percage" if self.tp.start_depth >= self.tp.depth - 1e-6 => Some(t!("La profondeur totale doit dépasser celle de départ").to_owned()),
            "percage" if self.trou == TypeTrou::Etage && self.tp.drill.steps.is_empty() => Some(t!("Ajouter au moins un étage").to_owned()),
            "percage" if self.rang.is_none() && self.etages().iter().any(|e| e.1.is_none()) => Some(t!("Un étage n'a pas d'outil à son diamètre").to_owned()),
            "fraisure" if self.deux_outils() && self.cone.as_ref().is_none_or(|c| !c.outil) => Some(if self.trou == TypeTrou::Lame { t!("Pas de fraise à lamer à ce diamètre").to_owned() } else { t!("Pas de fraise conique pour cette fraisure").to_owned() }),
            "outil" if self.tp.drill.thread.is_some() && !self.tp.threaded() => Some(t!("Choisir une fraise à fileter").to_owned()),
            _ => None,
        }
    }

    /// Étape 1 : nom, contour, cercles et type de trou.
    fn page_trou(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Nom du parcours"), |ui| champs::texte(ui, &mut self.tp.name, t!("nom"), 260.0));
        ui.add_space(4.0);
        if self.ctx.calques.is_empty() {
            champs::alerte(ui, st, t!("Le dessin est vide : trace d'abord les cercles à l'étape Dessin."));
        }
        // les calques qui portent des cercles d'abord ; sans cercle connu, tous
        let avec_trous: Vec<usize> = (0..self.ctx.calques.len()).filter(|i| !self.ctx.calques[*i].trous.is_empty() || self.ctx.calques[*i].cercle.is_some()).collect();
        let liste: Vec<usize> = if avec_trous.is_empty() { (0..self.ctx.calques.len()).collect() } else { avec_trous };
        let texte = |c: &crate::outils::Calque| {
            let n: usize = c.trous.iter().map(|t| t.1).sum();
            match (n, c.cercle) {
                (0, _) => c.nom.clone(),
                (n, Some(d)) => tf!("{} : {n} trou(s) de Ø {} mm", c.nom, cote(d)),
                (n, None) => tf!("{} : {n} cercle(s)", c.nom),
            }
        };
        let choisi = match self.tp.layers.as_slice() {
            [] => t!("Choisir...").to_owned(),
            [un] => self.ctx.calques.iter().find(|c| c.nom == *un).map_or_else(|| un.clone(), texte),
            v => v.join(", "),
        };
        let mut pris = None;
        champs::ligne(ui, st, t!("Contour"), |ui| {
            egui::ComboBox::from_id_salt("percage-contour").width(320.0).selected_text(choisi).show_ui(ui, |ui| {
                for i in &liste {
                    let c = &self.ctx.calques[*i];
                    let seul = self.tp.layers.len() == 1 && self.tp.layers[0] == c.nom;
                    if ui.selectable_label(seul, texte(c)).clicked() {
                        pris = Some(c.nom.clone());
                    }
                }
            });
        });
        let mut change = false;
        if let Some(nom) = pris {
            self.tp.layers = vec![nom];
            self.tp.drill.only = None;
            change = true;
        }
        if !self.ctx.eleve {
            change |= self.choix_trous(ui, st);
        }
        if change && self.rang.is_none() {
            self.proposer_outil();
        }
        ui.add_space(8.0);
        champs::groupe(ui, st, t!("Type de trou"), |ui| {
            let mut pris = None;
            ui.horizontal_wrapped(|ui| {
                for t in TypeTrou::TOUS {
                    if vignette(ui, st, t, self.trou == t).clicked() {
                        pris = Some(t);
                    }
                }
            });
            if let Some(t) = pris {
                self.choisir_type(t);
            }
            ui.add_space(4.0);
            champs::note(
                ui,
                st,
                match self.trou {
                    TypeTrou::Simple => t!("Un trou droit. Au foret à son diamètre, ou à la fraise droite plus petite qui tourne dans le trou."),
                    TypeTrou::Fraise => t!("Un trou droit évasé en haut pour noyer la tête d'une vis. Avec un foret, une fraise conique fait la fraisure avant : deux parcours liés. Avec une fraise droite plus petite que le trou, tout se fait en un seul parcours."),
                    TypeTrou::Chanfrein => t!("Un trou droit dont l'arête du haut est cassée en cône : plus propre, et la vis entre mieux. Fraise conique à part, ou la même fraise droite."),
                    TypeTrou::Lame => t!("Un trou droit avec un logement cylindrique en haut, pour une vis à tête cylindrique (CHC). Fraise à lamer au diamètre du lamage, ou une seule fraise droite qui tourne."),
                    TypeTrou::Taraude => t!("Pour une vis qui se visse dans la pièce. L'avant-trou au bon diamètre, taraudé ensuite à la main, ou le filet usiné avec une fraise à fileter."),
                    TypeTrou::Alesage => t!("Un trou déjà fait, agrandi et fini à une cote précise par une fraise droite qui tourne dedans."),
                    TypeTrou::Pointage => t!("Une petite empreinte de 0,5 mm à la pointe à graver : le foret qui passe ensuite ne dévie pas."),
                    TypeTrou::Etage => t!("Plusieurs diamètres dans le même axe, du plus large en haut au plus étroit au fond. Une seule fraise droite qui tourne, ou un outil par étage."),
                    TypeTrou::Serrure => t!("Une fente au dos de la pièce, plus large au fond, pour l'accrocher au mur sur une tête de vis. La fraise en T plonge au centre du cercle, glisse, puis revient avant de remonter."),
                },
            );
        });
    }

    /// Étape Outil d'un trou évasé ou taraudé : la méthode, avant la liste des outils.
    fn groupe_methode(&mut self, ui: &mut Ui, st: &Style) {
        if self.trou.evase() || (self.trou == TypeTrou::Etage && self.rang.is_none()) {
            let mut une = self.une_fraise;
            let dedie = match self.trou {
                TypeTrou::Lame => t!("Foret, puis fraise à lamer"),
                TypeTrou::Etage => t!("Un outil par étage"),
                _ => t!("Foret, puis fraise conique"),
            };
            champs::groupe(ui, st, t!("Méthode"), |ui| {
                champs::ligne(ui, st, t!("Outils"), |ui| champs::coche(ui, st, &mut une, t!("Une seule fraise droite"), dedie));
                champs::note(
                    ui,
                    st,
                    if une {
                        t!("Une fraise droite plus petite que le trou, la Ø 3,175 par exemple, fait le trou puis le haut du trou en tournant : un seul parcours, pas de changement d'outil, mais plus long.")
                    } else if self.trou == TypeTrou::Etage {
                        t!("Une fraise au diamètre de chaque étage, qui plonge droit : plus rapide, un parcours et un changement d'outil par étage.")
                    } else {
                        t!("Chaque outil fait sa part, plus vite : deux parcours liés, réglés ensemble, avec un changement d'outil.")
                    },
                );
            });
            self.choisir_methode(une);
        } else if self.trou == TypeTrou::Taraude {
            let mut fraise = self.tp.drill.thread.is_some();
            champs::groupe(ui, st, t!("Méthode"), |ui| {
                champs::ligne(ui, st, t!("Filet"), |ui| champs::coche(ui, st, &mut fraise, t!("Usiné à la fraise à fileter"), t!("Avant-trou, taraudé à la main")));
                champs::note(
                    ui,
                    st,
                    if fraise {
                        t!("Le trou doit déjà être percé à l'avant-trou (un autre perçage). La fraise à fileter descend au fond puis remonte en hélice d'un pas par tour.")
                    } else {
                        t!("MakerCraft perce l'avant-trou au bon diamètre ; le taraud passe ensuite à la main, bien d'équerre.")
                    },
                );
            });
            self.choisir_filet(fraise);
        }
    }

    /// Réglages propres au type de trou : vis, filetage, cote d'alésage.
    fn groupe_type(&mut self, ui: &mut Ui, st: &Style) {
        let dessine = self.diametre();
        let seule = self.tp.interpolated();
        match self.trou {
            TypeTrou::Taraude => {
                let actuel = self.tp.drill.thread.map(|t| t.major).or_else(|| self.tp.drill.diameter.and_then(Self::filetage).map(|t| t.0));
                let mut pris = None;
                champs::groupe(ui, st, t!("Filetage"), |ui| {
                    let nom = actuel.map_or_else(|| t!("Choisir...").to_owned(), |m| format!("M{}", cote(m)));
                    champs::ligne(ui, st, t!("Vis"), |ui| {
                        egui::ComboBox::from_id_salt("percage-filet").width(160.0).selected_text(nom).show_ui(ui, |ui| {
                            for t in METRIC_THREADS {
                                let texte = tf!("M{} (pas {}, avant-trou Ø {})", cote(t.0), cote(t.1), unites::nombre(t.2));
                                if ui.selectable_label(actuel.is_some_and(|m| (m - t.0).abs() < 1e-6), texte).clicked() {
                                    pris = Some(t);
                                }
                            }
                        });
                    });
                    if let Some(th) = &mut self.tp.drill.thread {
                        champs::ligne(ui, st, t!("Pas"), |ui| champs::nombre(ui, &mut th.pitch, 0.2, 3.0, "mm"));
                        champs::ligne(ui, st, t!("Longueur filetée"), |ui| champs::nombre(ui, &mut th.length, 0.5, 100.0, "mm"));
                        champs::note(ui, st, t!("Filet à droite, usiné en avalant du fond vers le haut. Le pas se règle si la vis n'est pas au pas gros."));
                    } else if let Some(d) = &mut self.tp.drill.diameter {
                        champs::ligne(ui, st, t!("Avant-trou"), |ui| champs::nombre(ui, d, 0.5, 30.0, "mm"));
                        champs::note(ui, st, t!("Avant-trou = diamètre nominal moins le pas. Dans le bois tendre, on peut le prendre un peu plus petit."));
                    }
                });
                if let Some(t) = pris {
                    if let Some(th) = &mut self.tp.drill.thread {
                        th.major = t.0;
                        th.pitch = t.1;
                    } else {
                        self.tp.drill.diameter = Some(t.2);
                    }
                    if self.rang.is_none() {
                        self.outil_choisi = false;
                        self.proposer_outil();
                    }
                }
            }
            TypeTrou::Alesage => {
                champs::groupe(ui, st, t!("Cote"), |ui| {
                    if let Some(d) = dessine {
                        champs::ligne(ui, st, t!("Trou dessiné"), |ui| ui.label(RichText::new(tf!("Ø {} mm", cote(d))).color(st.texte)));
                    }
                    if let Some(d) = &mut self.tp.drill.diameter {
                        champs::ligne(ui, st, t!("Diamètre final"), |ui| champs::nombre(ui, d, 0.5, 200.0, "mm"));
                    }
                    champs::note(ui, st, t!("La fraise tourne dans le trou existant jusqu'à la cote : ébauche par niveaux puis hélice de finition. Mesure le premier trou, puis corrige la cote si besoin."));
                });
            }
            TypeTrou::Serrure => {
                if let Some(k) = &mut self.tp.drill.keyhole {
                    champs::groupe(ui, st, t!("Fente"), |ui| {
                        champs::ligne(ui, st, t!("Longueur"), |ui| champs::nombre(ui, &mut k.length, 1.0, 100.0, "mm"));
                        champs::ligne(ui, st, t!("Direction"), |ui| {
                            champs::nombre(ui, &mut k.angle, -360.0, 360.0, "°");
                            for (a, n) in [(90.0, t!("Haut")), (-90.0, t!("Bas")), (0.0, t!("Droite")), (180.0, t!("Gauche"))] {
                                if champs::bouton(ui, st, n, false, (k.angle - a).abs() > 1e-6).clicked() {
                                    k.angle = a;
                                }
                            }
                        });
                        champs::note(ui, st, t!("La fente part du centre du cercle dessiné. Pièce accrochée, la vis entre par le cercle puis glisse vers le haut : la fente monte (90°). La profondeur est celle de la gorge, sous le dos de la pièce."));
                    });
                }
            }
            TypeTrou::Etage => self.page_etages(ui, st),
            TypeTrou::Lame if seule => {
                let trou = dessine.unwrap_or(self.tp.tool.diameter);
                let vis = Self::vis(trou);
                if let Some(c) = &mut self.tp.drill.counterbore {
                    champs::groupe(ui, st, t!("Lamage"), |ui| {
                        if let Some(v) = vis {
                            champs::note(ui, st, &tf!("Trou de Ø {} mm : vis M{}, lamage conseillé Ø {} sur {} mm.", cote(trou), cote(v.0), cote(v.3), cote(v.4)));
                        }
                        champs::ligne(ui, st, t!("Ø du lamage"), |ui| champs::nombre(ui, &mut c.diameter, trou, 60.0, "mm"));
                        champs::ligne(ui, st, t!("Profondeur du lamage"), |ui| champs::nombre(ui, &mut c.depth, 0.1, 50.0, "mm"));
                    });
                }
            }
            _ => {}
        }
    }

    /// Étape 3 : profondeurs, hauteur du brut, et façon de faire le trou avec l'outil 1.
    fn page_config(&mut self, ui: &mut Ui, st: &Style) {
        self.groupe_type(ui, st);
        let epaisseur = self.ctx.epaisseur;
        let trou = self.diametre_usine();
        let outil = self.tp.tool.diameter;
        champs::groupe(ui, st, t!("Brut et profondeurs"), |ui| {
            champs::ligne(ui, st, t!("Épaisseur du brut"), |ui| ui.label(RichText::new(tf!("{} mm (étape Brut)", cote(epaisseur))).color(st.texte)));
            champs::ligne(ui, st, t!("Profondeur totale"), |ui| {
                champs::nombre(ui, &mut self.tp.depth, 0.05, 200.0, "mm");
                if champs::bouton(ui, st, t!("Tout le brut"), false, (self.tp.depth - epaisseur).abs() > 1e-6).clicked() {
                    self.tp.depth = epaisseur;
                }
            });
            champs::ligne(ui, st, t!("Départ, sous le dessus"), |ui| champs::nombre(ui, &mut self.tp.start_depth, 0.0, 200.0, "mm"));
            if self.tp.start_depth > 0.0 {
                champs::note(ui, st, &tf!("Le perçage commence {} mm sous le dessus du brut : un autre parcours doit avoir déjà creusé jusque-là.", cote(self.tp.start_depth)));
            }
            if self.tp.depth > epaisseur + 1e-6 {
                champs::alerte(ui, st, &tf!("{} mm de plus que l'épaisseur du brut : l'outil entre dans le martyr.", cote(self.tp.depth - epaisseur)));
            } else if self.trou != TypeTrou::Pointage && self.tp.depth > epaisseur - 1e-6 && self.tp.tip() <= 0.0 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t!("Le trou s'arrête au ras du dessous du brut.")).size(12.5).color(st.texte));
                    if champs::bouton(ui, st, t!("Déboucher : 0,2 mm de plus"), false, true).clicked() {
                        self.tp.depth = epaisseur + 0.2;
                    }
                });
            }
        });
        if self.tp.interpolated() {
            champs::groupe(ui, st, t!("Interpolation"), |ui| {
                match trou {
                    Some(d) if d < outil - 1e-6 => champs::alerte(ui, st, &tf!("Les trous de Ø {} mm sont plus petits que la fraise de Ø {} mm.", cote(d), cote(outil))),
                    Some(d) if d < outil + 0.02 && self.tp.drill.countersink.is_none() => champs::note(ui, st, t!("Les trous ont le diamètre de la fraise : elle y plonge, comme un foret.")),
                    _ => champs::note(ui, st, &tf!("La fraise de Ø {} mm tourne dans chaque trou : une ébauche par niveaux, puis une hélice de finition le long de la paroi (étape suivante). Un seul parcours, un seul outil.", cote(outil))),
                }
                if let Some(c) = self.tp.drill.counterbore
                    && let Some(d) = trou
                {
                    champs::note(ui, st, &tf!("Le lamage de Ø {} mm sur {} mm, puis le trou de Ø {} mm : la même fraise fait les deux, le fond du lamage reste plat.", cote(c.diameter), cote(c.depth), cote(d)));
                }
                if let Some(c) = &mut self.tp.drill.countersink {
                    let min = trou.unwrap_or(outil).max(outil);
                    let chanfrein = self.trou == TypeTrou::Chanfrein;
                    champs::ligne(ui, st, if chanfrein { t!("Ø du chanfrein en surface") } else { t!("Ø de la fraisure en surface") }, |ui| champs::nombre(ui, &mut c.diameter, min, 60.0, "mm"));
                    champs::ligne(ui, st, if chanfrein { t!("Angle du cône") } else { t!("Angle de la tête de vis") }, |ui| {
                        const USUELS: [f64; 3] = [60.0, 90.0, 120.0];
                        let libre = self.angle_libre || !USUELS.iter().any(|a| (c.angle - a).abs() < 1e-6);
                        let texte = if libre { t!("Autre angle").to_owned() } else { format!("{:.0}°", c.angle) };
                        egui::ComboBox::from_id_salt("percage-angle").width(110.0).selected_text(texte).show_ui(ui, |ui| {
                            for a in USUELS {
                                if ui.selectable_label(!libre && (c.angle - a).abs() < 1e-6, format!("{a:.0}°")).clicked() {
                                    (c.angle, self.angle_libre) = (a, false);
                                }
                            }
                            if ui.selectable_label(libre, t!("Autre angle")).clicked() {
                                self.angle_libre = true;
                            }
                        });
                        if libre {
                            champs::nombre(ui, &mut c.angle, 30.0, 140.0, "°");
                        }
                    });
                    if chanfrein {
                        champs::note(ui, st, t!("Un cône de 90° casse l'arête à 45°, le plus courant."));
                    }
                    if let Some(d) = trou {
                        champs::note(ui, st, &tf!("Le cône descend à {} mm sous le départ, où il rejoint le trou de Ø {} mm. La même fraise le fait, à petit pas.", cote(c.depth(d)), cote(d)));
                    }
                }
            });
        } else if self.tp.threaded() {
            if let Some(t) = self.tp.drill.thread {
                let rho = t.major / 2.0 - outil / 2.0;
                champs::groupe(ui, st, t!("Fraise à fileter"), |ui| {
                    if rho < 0.05 {
                        champs::alerte(ui, st, &tf!("La fraise de Ø {} mm est trop grosse pour un filet de Ø {} mm.", cote(outil), cote(t.major)));
                    } else {
                        champs::note(ui, st, &tf!("Le centre de la fraise décrit une hélice de Ø {} mm, montant de {} mm par tour, sur {} mm.", cote(2.0 * rho), cote(t.pitch), cote(t.length)));
                    }
                    if t.length > self.tp.depth - self.tp.start_depth + 1e-6 {
                        champs::alerte(ui, st, t!("La longueur filetée dépasse la profondeur du trou : elle est raccourcie à la profondeur."));
                    }
                });
            }
        } else if self.trou == TypeTrou::Pointage {
            champs::groupe(ui, st, t!("Pointage"), |ui| {
                champs::note(ui, st, t!("Une seule plongée par trou, peu profonde. Le perçage au foret se crée ensuite comme un autre parcours, sur le même contour."));
            });
        } else if !self.ctx.eleve {
            self.groupe_plongees(ui, st);
        }
        self.dire_profond(ui, st);
        self.groupe_complements(ui, st);
        if !self.ctx.eleve {
            self.groupe_hauteurs(ui, st);
        }
    }

    /// Foret ou fraise qui plonge : remontées entre les plongées.
    fn groupe_plongees(&mut self, ui: &mut Ui, st: &Style) {
        let foret = self.tp.tool.kind == "drill";
        let pointe = {
            let mut t = self.tp.clone();
            t.drill.tip_through = true;
            t.tip()
        };
        let passe = self.tp.stepdown;
        let d = &mut self.tp.drill;
        champs::groupe(ui, st, t!("Plongées"), |ui| {
            champs::ligne(ui, st, t!("Entre deux plongées"), |ui| champs::coche(ui, st, &mut d.chip_break, t!("Reculer un peu (brise-copeaux)"), t!("Sortir du trou (débourrage)")));
            champs::ligne(ui, st, if d.chip_break { t!("Recul") } else { t!("Redescendre vite à") }, |ui| champs::nombre(ui, &mut d.back, 0.05, 5.0, if d.chip_break { "mm" } else { t!("mm du fond") }));
            champs::ligne(ui, st, t!("Raccourcir chaque plongée de"), |ui| champs::nombre(ui, &mut d.decrease, 0.0, 10.0, "mm"));
            if d.decrease > 0.0 {
                champs::ligne(ui, st, t!("Sans descendre sous"), |ui| champs::nombre(ui, &mut d.min_peck, 0.05, passe.max(0.05), "mm"));
            }
            if foret {
                champs::ligne(ui, st, t!("Pointe débouchante"), |ui| champs::coche(ui, st, &mut d.tip_through, t!("Oui"), t!("Non")));
                if d.tip_through {
                    champs::note(ui, st, &tf!("Le foret descend {} mm de plus, la hauteur de sa pointe. Sous un trou traversant, il entre dans le martyr.", cote(pointe)));
                }
            }
        });
    }

    /// Étape 4, deux outils seulement : la fraisure à la fraise conique.
    fn page_fraisure(&mut self, ui: &mut Ui, st: &Style) {
        let min = self.tp.tool.diameter;
        let libelle = match self.trou {
            TypeTrou::Lame => t!("Ø du lamage"),
            TypeTrou::Chanfrein => t!("Ø du chanfrein en surface"),
            _ => t!("Ø de la fraisure en surface"),
        };
        if let Some(c) = &mut self.cone {
            champs::ligne(ui, st, libelle, |ui| champs::nombre(ui, &mut c.surface, min, 60.0, "mm"));
            if c.lamage {
                champs::ligne(ui, st, t!("Profondeur du lamage"), |ui| champs::nombre(ui, &mut c.prof, 0.1, 50.0, "mm"));
            }
        }
        self.suivre_cone();
        let Some(c) = &self.cone else { return };
        if !c.outil {
            if c.lamage {
                champs::alerte(ui, st, &tf!("Aucune fraise à lamer ni fraise droite de Ø {} mm dans la banque d'outils.", cote(c.surface)));
            } else {
                champs::alerte(ui, st, &tf!("Aucune fraise conique de 60° à 120° n'atteint Ø {} mm dans la banque d'outils.", cote(c.surface)));
            }
            champs::note(ui, st, t!("Avec une seule fraise droite plus petite que le trou (étape Outil, méthode), tout se fait en un seul parcours, par interpolation."));
            return;
        }
        let nom = |o: &makercraft_mkc::PathTool| format!("{}{}", o.number.map(|n| format!("T{n} ")).unwrap_or_default(), makercraft_langue::banque(&o.name));
        let mut pris = None;
        champs::ligne(ui, st, if c.lamage { t!("Fraise à lamer") } else { t!("Fraise conique") }, |ui| {
            egui::ComboBox::from_id_salt("percage-cone").width(300.0).selected_text(nom(&c.tp.tool)).show_ui(ui, |ui| {
                for i in self.seconds_outils(c) {
                    let o = &self.ctx.outils[i].outil;
                    if ui.selectable_label(o.same(&c.tp.tool), nom(o)).clicked() {
                        pris = Some(i);
                    }
                }
            });
        });
        if c.lamage {
            champs::note(ui, st, &tf!("La fraise plonge au centre de chaque trou jusqu'à {} mm. Deux parcours liés sont créés, le lamage puis le perçage ; ils se règlent ensemble ici.", cote(c.tp.depth)));
        } else {
            champs::note(ui, st, &tf!("Le cône descend à {} mm, calculé pour une pointe vive : un méplat au bout élargit le trou d'autant. Deux parcours liés sont créés, la fraisure puis le perçage ; ils se règlent ensemble ici.", cote(c.tp.depth)));
        }
        if self.ctx.outils.iter().any(|o| o.gros && o.outil.same(&c.tp.tool)) {
            champs::alerte(ui, st, &tf!("Ø {} mm dépasse le diamètre conseillé pour cette machine. Descends doucement et essaie d'abord sur une chute.", cote(c.tp.tool.diameter)));
        }
        if c.tp.depth > self.ctx.epaisseur + 1e-6 {
            champs::note(ui, st, &tf!("Sa pointe entre de {} mm dans le martyr.", cote(c.tp.depth - self.ctx.epaisseur)));
        }
        if let Some(i) = pris
            && let Some(mut c) = self.cone.take()
        {
            self.monter_cone(&mut c, i);
            self.cone = Some(c);
            self.suivre_cone();
        }
    }

    /// Dernière étape : ébauche et finition de l'outil 1, puis l'outil 2.
    fn page_valeurs(&mut self, ui: &mut Ui, st: &Style) {
        let second = self.nom_second();
        let origine = self.origine();
        match &origine {
            Some(o) => champs::note(ui, st, &tf!("Valeurs d'origine : {}.", o.source)),
            None if self.ctx.matiere.is_empty() => champs::alerte(ui, st, t!("Matière du brut pas choisie (étape Brut) : aucune valeur proposée, celles-ci sont à vérifier.")),
            None => champs::alerte(ui, st, &tf!("Pas de référence pour cet outil dans « {} » : ces valeurs sont à vérifier.", self.ctx.matiere)),
        }
        let o = origine.as_ref();
        let interpole = self.tp.interpolated();
        let titre = tf!("Ébauche, {}", nom_outil(&self.tp));
        champs::groupe(ui, st, &titre, |ui| {
            valeur(ui, st, if interpole { t!("Profondeur par niveau") } else { t!("Profondeur de plongée") }, &mut self.tp.stepdown, 0.05, 50.0, "mm", o.map(|o| o.stepdown));
            if interpole {
                valeur(ui, st, t!("Avance en tournant"), &mut self.tp.feed, 10.0, 20_000.0, "mm/min", o.map(|o| o.feed));
                valeur(ui, st, t!("Écart entre deux tours"), &mut self.tp.stepover, 0.05, 50.0, "mm", o.and_then(|o| o.stepover));
            }
            valeur(ui, st, t!("Plongée"), &mut self.tp.plunge, 10.0, 10_000.0, "mm/min", o.map(|o| o.plunge));
            valeur(ui, st, tc!("broche", "Rotation"), &mut self.tp.rpm, 0.0, 60_000.0, t!("tr/min"), o.map(|o| o.rpm));
            let n = if interpole { niveaux_ebauche(&self.tp) } else { niveaux(&self.tp).len() };
            champs::note(ui, st, &if interpole { tf!("{n} niveau(x) d'ébauche par trou.") } else { tf!("{n} plongée(s) par trou.") });
        });
        if interpole {
            let d = &mut self.tp.drill;
            let fraisure = d.countersink.is_some();
            champs::groupe(ui, st, t!("Finition, même outil"), |ui| {
                champs::ligne(ui, st, t!("Surépaisseur laissée"), |ui| champs::nombre(ui, &mut d.finish_stock, 0.0, 1.0, "mm"));
                if d.finish_stock <= 0.0 {
                    champs::note(ui, st, t!("Sans surépaisseur, l'ébauche va directement au diamètre : pas de passe de finition."));
                } else {
                    champs::note(ui, st, t!("L'ébauche laisse cette épaisseur sur la paroi ; une hélice la reprend ensuite jusqu'au fond, à la même avance."));
                }
                if fraisure {
                    champs::ligne(ui, st, t!("Passes dans la fraisure"), |ui| champs::nombre(ui, &mut d.cone_pass_pct, 1.0, 50.0, t!("% de sa profondeur")));
                    champs::note(ui, st, t!("La fraise droite descend dans le cône par passes et y laisse de petites marches. Chaque passe vaut ce pourcentage de la profondeur de la fraisure : 10 % par défaut, à affiner par des essais."));
                }
            });
        }
        if let Some(c) = self.cone.as_mut().filter(|c| c.outil) {
            let o = self.ctx.outils.iter().find(|o| o.outil.same(&c.tp.tool)).and_then(|o| o.coupe.clone());
            let o = o.as_ref();
            let titre = format!("{}, {}", second, nom_outil(&c.tp));
            champs::groupe(ui, st, &titre, |ui| {
                valeur(ui, st, t!("Profondeur de plongée"), &mut c.tp.stepdown, 0.05, 50.0, "mm", o.map(|o| o.stepdown));
                valeur(ui, st, t!("Plongée"), &mut c.tp.plunge, 10.0, 10_000.0, "mm/min", o.map(|o| o.plunge));
                valeur(ui, st, tc!("broche", "Rotation"), &mut c.tp.rpm, 0.0, 60_000.0, t!("tr/min"), o.map(|o| o.rpm));
                if o.is_none() {
                    champs::note(ui, st, t!("Pas de valeurs connues pour cette fraise : celles du perçage sont reprises."));
                }
            });
        }
    }

    /// Vue en coupe du trou, sur toute la hauteur, et ce que fait chaque outil.
    pub(super) fn apercu_percage(&mut self, ui: &mut Ui, st: &Style) {
        self.accorder();
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("Aperçu")).font(FontId::new(14.0, FontFamily::Name("bold".into()))).color(st.texte));
            ui.selectable_value(&mut self.relief, false, t!("Coupe cotée"));
            ui.selectable_value(&mut self.relief, true, t!("En relief"));
        });
        ui.add_space(4.0);
        let fraisure = self.cone.as_ref().filter(|c| c.outil).map(|c| &c.tp);
        let t = Trou { tp: &self.tp, fraisure, diametre: self.diametre_usine(), epaisseur: self.ctx.epaisseur };
        let bas = 118.0;
        let h = (ui.available_height() - bas).max(160.0);
        if self.relief {
            t.relief(ui, st, h);
        } else {
            coupe_trou(ui, st, &t, h);
        }
        ui.add_space(6.0);
        let deux = fraisure.is_some();
        let ligne = |ui: &mut Ui, quoi: &str, detail: String| {
            ui.add(egui::Label::new(RichText::new(quoi).size(12.5).color(st.accent).strong()).wrap());
            ui.add(egui::Label::new(RichText::new(detail).size(12.5).color(st.faible)).wrap());
        };
        if let Some(f) = fraisure {
            let quoi = if self.trou == TypeTrou::Lame { tf!("{}, plongée jusqu'à {} mm", nom_outil(f), cote(f.depth)) } else { tf!("{}, cône jusqu'à {} mm", nom_outil(f), cote(f.depth)) };
            ligne(ui, &format!("1. {}", self.nom_second()), quoi);
        }
        let quoi = if deux { t!("2. Perçage") } else { t!("Perçage") };
        let detail = if self.tp.interpolated() {
            let fin = if self.tp.drill.finish_stock > 0.0 { t!(" puis hélice de finition") } else { "" };
            let cone = if self.tp.drill.countersink.is_some() { t!(", fraisure comprise") } else { "" };
            tf!("{}, tourne dans le trou : {} niveau(x){fin}{cone}", nom_outil(&self.tp), niveaux_ebauche(&self.tp))
        } else {
            tf!("{}, {} plongée(s) par trou", nom_outil(&self.tp), niveaux(&self.tp).len())
        };
        ligne(ui, quoi, detail);
    }
}

/// Texte d'aide de chaque étape.
pub(super) fn aide(etape: &str) -> &'static str {
    match etape {
        "trou" => t!("Un contour = un calque du dessin. Seuls ses cercles sont percés ; « Cercles à percer » en garde un seul diamètre quand il y en a plusieurs."),
        "outil" => t!("Un foret au diamètre des trous va le plus vite. Une fraise droite plus petite tourne dans le trou : elle fait n'importe quel diamètre, et même la fraisure."),
        "profil" => t!("Un profil garde l'outil, les profondeurs et les vitesses d'un perçage déjà réglé. Il n'apparaît que pour le même type de trou, au même diamètre."),
        "percage" => t!("La profondeur se compte depuis le dessus du brut. « Tout le brut » perce juste l'épaisseur ; 0,2 mm de plus garantit que le trou débouche."),
        "fraisure" => t!("Une vis à tête conique métrique demande 90°, son diamètre en surface est celui de la tête. Un lamage pour vis CHC fait la tête plus un jeu, et sa profondeur la hauteur de la tête plus 0,4 mm."),
        _ => t!("La profondeur par niveau et la rotation viennent de la banque d'outils. Une finition légère (0,1 mm) donne une paroi nette et un diamètre juste."),
    }
}

/// Niveaux d'ébauche d'un perçage par interpolation.
pub(super) fn niveaux_ebauche(tp: &Toolpath) -> usize {
    let span = tp.depth - tp.start_depth;
    if span <= 1e-6 { 0 } else { (span / tp.stepdown.max(0.05) - 1e-6).ceil().max(1.0) as usize }
}

/// Numéro et nom de l'outil d'un parcours.
fn nom_outil(tp: &Toolpath) -> String {
    format!("{}{}", tp.tool.number.map(|n| format!("T{n} ")).unwrap_or_default(), makercraft_langue::banque(&tp.tool.name))
}

/// Vignette d'un type de trou : un petit dessin en coupe et son nom.
fn vignette(ui: &mut Ui, st: &Style, t: TypeTrou, choisi: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(132.0, 118.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, choisi, t.titre()));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    let fond = if choisi { st.accent_doux } else if resp.hovered() { st.survol } else { st.carte };
    p.rect_filled(r, CornerRadius::same(10), fond);
    p.rect_stroke(r, CornerRadius::same(10), Stroke::new(if choisi { 1.6 } else { 1.0 }, if choisi { st.accent } else { st.filet }), StrokeKind::Inside);
    // le brut en coupe
    let zone = Rect::from_min_size(r.min + vec2(20.0, 14.0), vec2(r.width() - 40.0, 58.0));
    let brut = Rect::from_min_max(pos2(zone.left(), zone.top() + 14.0), zone.max);
    p.rect_filled(brut, CornerRadius::same(2), Style::melange(st.carte, st.texte, 0.25));
    let c = brut.center().x;
    let (h, b) = (brut.top(), brut.bottom());
    let trait_trou = Stroke::new(1.6, if choisi { st.accent } else { st.texte });
    // le trou : morceaux convexes remplis, puis le profil en un seul trait
    let mut morceaux = vec![];
    let profil: Vec<egui::Pos2> = match t {
        TypeTrou::Simple => {
            morceaux.push(vec![pos2(c - 7.0, h), pos2(c + 7.0, h), pos2(c + 7.0, b), pos2(c - 7.0, b)]);
            vec![pos2(c - 7.0, h), pos2(c - 7.0, b), pos2(c + 7.0, b), pos2(c + 7.0, h)]
        }
        TypeTrou::Fraise => {
            let f = h + 12.0;
            morceaux.push(vec![pos2(c - 19.0, h), pos2(c + 19.0, h), pos2(c + 7.0, f), pos2(c - 7.0, f)]);
            morceaux.push(vec![pos2(c - 7.0, f), pos2(c + 7.0, f), pos2(c + 7.0, b), pos2(c - 7.0, b)]);
            vec![pos2(c - 19.0, h), pos2(c - 7.0, f), pos2(c - 7.0, b), pos2(c + 7.0, b), pos2(c + 7.0, f), pos2(c + 19.0, h)]
        }
        TypeTrou::Chanfrein => {
            let f = h + 5.0;
            morceaux.push(vec![pos2(c - 12.0, h), pos2(c + 12.0, h), pos2(c + 7.0, f), pos2(c - 7.0, f)]);
            morceaux.push(vec![pos2(c - 7.0, f), pos2(c + 7.0, f), pos2(c + 7.0, b), pos2(c - 7.0, b)]);
            vec![pos2(c - 12.0, h), pos2(c - 7.0, f), pos2(c - 7.0, b), pos2(c + 7.0, b), pos2(c + 7.0, f), pos2(c + 12.0, h)]
        }
        TypeTrou::Lame => {
            let f = h + 14.0;
            morceaux.push(vec![pos2(c - 17.0, h), pos2(c + 17.0, h), pos2(c + 17.0, f), pos2(c - 17.0, f)]);
            morceaux.push(vec![pos2(c - 7.0, f), pos2(c + 7.0, f), pos2(c + 7.0, b), pos2(c - 7.0, b)]);
            vec![pos2(c - 17.0, h), pos2(c - 17.0, f), pos2(c - 7.0, f), pos2(c - 7.0, b), pos2(c + 7.0, b), pos2(c + 7.0, f), pos2(c + 17.0, f), pos2(c + 17.0, h)]
        }
        TypeTrou::Taraude | TypeTrou::Alesage => {
            let l = if t == TypeTrou::Alesage { 10.0 } else { 6.0 };
            morceaux.push(vec![pos2(c - l, h), pos2(c + l, h), pos2(c + l, b), pos2(c - l, b)]);
            vec![pos2(c - l, h), pos2(c - l, b), pos2(c + l, b), pos2(c + l, h)]
        }
        TypeTrou::Etage => {
            let (f, g) = (h + 12.0, h + 26.0);
            for (l, a, z) in [(19.0, h, f), (12.0, f, g), (6.0, g, b)] {
                morceaux.push(vec![pos2(c - l, a), pos2(c + l, a), pos2(c + l, z), pos2(c - l, z)]);
            }
            let gauche = [(19.0, h), (19.0, f), (12.0, f), (12.0, g), (6.0, g), (6.0, b)];
            gauche.iter().map(|q| pos2(c - q.0, q.1)).chain(gauche.iter().rev().map(|q| pos2(c + q.0, q.1))).collect()
        }
        TypeTrou::Pointage => {
            morceaux.push(vec![pos2(c - 8.0, h), pos2(c + 8.0, h), pos2(c, h + 8.0)]);
            vec![pos2(c - 8.0, h), pos2(c, h + 8.0), pos2(c + 8.0, h)]
        }
        TypeTrou::Serrure => {
            // col étroit, puis la gorge élargie au fond
            let g = b - 14.0;
            morceaux.push(vec![pos2(c - 5.0, h), pos2(c + 5.0, h), pos2(c + 5.0, g), pos2(c - 5.0, g)]);
            morceaux.push(vec![pos2(c - 13.0, g), pos2(c + 13.0, g), pos2(c + 13.0, b - 4.0), pos2(c - 13.0, b - 4.0)]);
            vec![pos2(c - 5.0, h), pos2(c - 5.0, g), pos2(c - 13.0, g), pos2(c - 13.0, b - 4.0), pos2(c + 13.0, b - 4.0), pos2(c + 13.0, g), pos2(c + 5.0, g), pos2(c + 5.0, h)]
        }
    };
    for m in morceaux {
        p.add(Shape::convex_polygon(m, st.carte, Stroke::NONE));
    }
    p.add(Shape::line(profil, trait_trou));
    let outil = Stroke::new(1.2, st.bleu);
    match t {
        TypeTrou::Fraise => {
            // la vis en place : tête conique au ras du brut, fente, tige filetée
            let corps = Style::melange(st.carte, st.bleu, 0.45);
            let f = h + 11.0;
            p.add(Shape::convex_polygon(vec![pos2(c - 17.0, h), pos2(c + 17.0, h), pos2(c + 5.0, f), pos2(c - 5.0, f)], corps, outil));
            p.add(Shape::convex_polygon(vec![pos2(c - 5.0, f), pos2(c + 5.0, f), pos2(c + 5.0, b - 6.0), pos2(c, b - 2.0), pos2(c - 5.0, b - 6.0)], corps, outil));
            let mut y = f + 4.0;
            while y < b - 7.0 {
                p.line_segment([pos2(c - 5.0, y + 2.0), pos2(c + 5.0, y - 1.0)], outil);
                y += 4.0;
            }
            p.rect_filled(Rect::from_center_size(pos2(c, h + 2.0), vec2(2.5, 5.0)), CornerRadius::ZERO, st.carte);
        }
        TypeTrou::Pointage => {
            // l'outil au-dessus
            p.line_segment([pos2(c - 5.0, zone.top()), pos2(c - 5.0, h - 6.0)], outil);
            p.line_segment([pos2(c + 5.0, zone.top()), pos2(c + 5.0, h - 6.0)], outil);
            p.line_segment([pos2(c - 5.0, h - 6.0), pos2(c, h - 1.0)], outil);
            p.line_segment([pos2(c + 5.0, h - 6.0), pos2(c, h - 1.0)], outil);
        }
        TypeTrou::Lame => {
            // la vis à tête cylindrique en place, tête noyée
            let corps = Style::melange(st.carte, st.bleu, 0.45);
            let f = h + 13.0;
            p.rect_filled(Rect::from_min_max(pos2(c - 15.0, h + 1.0), pos2(c + 15.0, f)), CornerRadius::same(1), corps);
            p.rect_stroke(Rect::from_min_max(pos2(c - 15.0, h + 1.0), pos2(c + 15.0, f)), CornerRadius::same(1), outil, StrokeKind::Inside);
            p.add(Shape::convex_polygon(vec![pos2(c - 5.0, f), pos2(c + 5.0, f), pos2(c + 5.0, b - 6.0), pos2(c, b - 2.0), pos2(c - 5.0, b - 6.0)], corps, outil));
        }
        TypeTrou::Taraude => {
            // le filet en dents de scie sur les deux parois
            let mut y = h + 2.0;
            while y < b - 3.0 {
                for s in [-1.0, 1.0] {
                    p.line_segment([pos2(c + s * 6.0, y), pos2(c + s * 9.0, y + 1.5)], outil);
                    p.line_segment([pos2(c + s * 9.0, y + 1.5), pos2(c + s * 6.0, y + 3.0)], outil);
                }
                y += 3.0;
            }
        }
        TypeTrou::Alesage => {
            // l'ancien trou en pointillé, la cote finale autour
            p.add(Shape::dashed_line(&[pos2(c - 6.0, h), pos2(c - 6.0, b)], Stroke::new(1.0, st.faible), 2.0, 2.0));
            p.add(Shape::dashed_line(&[pos2(c + 6.0, h), pos2(c + 6.0, b)], Stroke::new(1.0, st.faible), 2.0, 2.0));
            p.line_segment([pos2(c - 3.0, zone.top()), pos2(c - 3.0, h + 10.0)], outil);
            p.line_segment([pos2(c + 3.0, zone.top()), pos2(c + 3.0, h + 10.0)], outil);
        }
        TypeTrou::Serrure => {
            // la tête de vis dans la gorge
            let corps = Style::melange(st.carte, st.bleu, 0.45);
            p.rect_filled(Rect::from_min_max(pos2(c - 10.0, b - 12.0), pos2(c + 10.0, b - 7.0)), CornerRadius::same(1), corps);
            p.line_segment([pos2(c - 3.0, b - 7.0), pos2(c - 3.0, b + 4.0)], outil);
            p.line_segment([pos2(c + 3.0, b - 7.0), pos2(c + 3.0, b + 4.0)], outil);
        }
        TypeTrou::Simple | TypeTrou::Chanfrein | TypeTrou::Etage => {
            p.line_segment([pos2(c - 5.0, zone.top()), pos2(c - 5.0, h - 3.0)], outil);
            p.line_segment([pos2(c + 5.0, zone.top()), pos2(c + 5.0, h - 3.0)], outil);
        }
    }
    let gras = FontId::new(13.5, FontFamily::Name("bold".into()));
    p.text(pos2(r.center().x, r.bottom() - 34.0), Align2::CENTER_CENTER, t.titre(), gras, if choisi { st.accent } else { st.texte });
    p.text(pos2(r.center().x, r.bottom() - 16.0), Align2::CENTER_CENTER, t.detail(), FontId::new(12.0, FontFamily::Proportional), st.faible);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
