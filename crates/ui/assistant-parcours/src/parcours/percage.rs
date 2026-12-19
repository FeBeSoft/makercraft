//! Perçage pas à pas : le trou (contour et type), l'outil, la configuration du perçage, la
//! fraisure au second outil s'il en faut un, puis les valeurs de coupe. La vue en coupe du trou
//! obtenu reste à droite, sur toute la hauteur de l'assistant, à chaque étape.

use eframe::egui::{self, Align2, CornerRadius, FontFamily, FontId, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use makercraft_assistant_ui::{Etape, Style, champs};
use makercraft_mkc::{Countersink, PathKind, Toolpath};

use super::{Cone, Parcours, valeur};
use crate::coupe::{Trou, coupe_trou, niveaux};
use crate::outils::cote;

/// Type de trou, choisi par une vignette à la première étape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeTrou {
    /// Trou droit, au foret ou à la fraise droite.
    Simple,
    /// Trou avec fraisure pour une vis à tête conique.
    Fraise,
    /// Petite empreinte conique qui guide ensuite le foret.
    Pointage,
}

impl TypeTrou {
    const TOUS: [Self; 3] = [Self::Simple, Self::Fraise, Self::Pointage];

    /// Type d'un parcours déjà fait ; `lie` : une fraisure liée l'accompagne.
    pub(crate) fn de(tp: &Toolpath, lie: bool) -> Self {
        if lie || tp.drill.countersink.is_some() {
            Self::Fraise
        } else if matches!(tp.tool.kind.as_str(), "vbit" | "engraver") {
            Self::Pointage
        } else {
            Self::Simple
        }
    }

    fn titre(self) -> &'static str {
        match self {
            Self::Simple => "Trou simple",
            Self::Fraise => "Trou fraisé",
            Self::Pointage => "Pointage",
        }
    }

    fn detail(self) -> &'static str {
        match self {
            Self::Simple => "trou droit",
            Self::Fraise => "vis à tête conique",
            Self::Pointage => "guide du foret",
        }
    }
}

/// Profondeur d'un pointage (mm).
const POINTAGE: f64 = 0.5;

impl Parcours {
    /// La fraisure se fait-elle avec un second outil (fraise conique) ?
    pub(super) fn deux_outils(&self) -> bool {
        self.trou == TypeTrou::Fraise && !self.tp.interpolated()
    }

    /// Diamètre des cercles à percer, quand il est connu.
    fn diametre(&self) -> Option<f64> {
        let (_, dessine) = self.ctx.mesures(&self.tp.layers);
        self.tp.drill.only.or(dessine)
    }

    /// Met les réglages d'accord avec le type de trou et l'outil : fraisure à la même fraise
    /// droite (interpolation) ou fraise conique à part.
    pub(super) fn accorder(&mut self) {
        if self.tp.kind != PathKind::Percage {
            return;
        }
        let d = self.diametre().unwrap_or(self.tp.tool.diameter);
        match self.trou {
            TypeTrou::Fraise if self.tp.interpolated() => {
                self.cone = None;
                if self.tp.drill.countersink.is_none() {
                    self.tp.drill.countersink = Some(Countersink { diameter: (d * 20.0).round() / 10.0, angle: 90.0 });
                }
            }
            TypeTrou::Fraise => {
                self.tp.drill.countersink = None;
                if self.cone.is_none() {
                    let tp = Toolpath { kind: PathKind::Percage, ..Toolpath::default() };
                    self.cone = Some(Cone { surface: (d * 20.0).round() / 10.0, tp, outil: false });
                }
                self.suivre_cone();
            }
            TypeTrou::Simple | TypeTrou::Pointage => {
                self.tp.drill.countersink = None;
                self.cone = None;
            }
        }
    }

    pub(super) fn choisir_type(&mut self, t: TypeTrou) {
        if t == self.trou {
            return;
        }
        let avant = self.trou;
        self.trou = t;
        if t == TypeTrou::Pointage {
            self.tp.depth = POINTAGE.min(self.ctx.epaisseur.max(0.1));
            self.tp.start_depth = 0.0;
        } else if avant == TypeTrou::Pointage {
            self.tp.depth = self.ctx.epaisseur.max(0.1);
        }
        // un autre type de trou demande souvent un autre genre d'outil
        if self.rang.is_none() {
            self.outil_choisi = false;
            self.proposer_outil();
        }
        self.accorder();
    }

    pub(super) fn etapes_percage(&self) -> Vec<Etape> {
        let deux = self.deux_outils();
        vec![
            Etape::new("trou", "Trou à percer", true),
            Etape::new("outil", if deux { "Outil 1, le perçage" } else { "Outil" }, true),
            Etape::new("percage", if deux { "Perçage, outil 1" } else { "Perçage" }, true),
            Etape::new("fraisure", "Fraisure, outil 2", deux),
            Etape::new("coupe", "Valeurs de coupe", true),
        ]
    }

    pub(super) fn consigne_percage(&self, etape: &str) -> String {
        match etape {
            "trou" => "Choisis le contour qui porte les cercles, puis le type de trou.",
            "outil" => "L'outil proposé peut être remplacé par un autre de la liste.",
            "percage" => "Profondeur du trou, depuis le dessus du brut, et façon de le faire.",
            "fraisure" => "La fraise conique fait le cône de la tête de vis, avant le perçage.",
            _ => "Les valeurs viennent de la banque d'outils ; tu peux les changer, l'origine reste affichée.",
        }
        .to_owned()
    }

    pub(super) fn contenu_percage(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        self.accorder();
        match etape {
            "trou" => self.page_trou(ui, st),
            "outil" => self.page_outil(ui, st),
            "percage" => self.page_config(ui, st),
            "fraisure" => self.page_fraisure(ui, st),
            _ => self.page_valeurs(ui, st),
        }
    }

    pub(super) fn bloque_percage(&self, etape: &str) -> Option<String> {
        match etape {
            "trou" if self.tp.layers.is_empty() => Some("Choisir le contour à percer".to_owned()),
            "outil" if self.tp.tool.diameter <= 0.0 || (!self.outil_choisi && self.conseil.is_none()) => Some("Choisir un outil".to_owned()),
            "percage" if self.tp.start_depth >= self.tp.depth - 1e-6 => Some("La profondeur totale doit dépasser celle de départ".to_owned()),
            "fraisure" if self.deux_outils() && self.cone.as_ref().is_none_or(|c| !c.outil) => Some("Pas de fraise conique pour cette fraisure".to_owned()),
            _ => None,
        }
    }

    /// Étape 1 : nom, contour, cercles et type de trou.
    fn page_trou(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, "Nom du parcours", |ui| champs::texte(ui, &mut self.tp.name, "nom", 260.0));
        ui.add_space(4.0);
        if self.ctx.calques.is_empty() {
            champs::alerte(ui, st, "Le dessin est vide : trace d'abord les cercles à l'étape Dessin.");
        }
        // les calques qui portent des cercles d'abord ; sans cercle connu, tous
        let avec_trous: Vec<usize> = (0..self.ctx.calques.len()).filter(|i| !self.ctx.calques[*i].trous.is_empty() || self.ctx.calques[*i].cercle.is_some()).collect();
        let liste: Vec<usize> = if avec_trous.is_empty() { (0..self.ctx.calques.len()).collect() } else { avec_trous };
        let texte = |c: &crate::outils::Calque| {
            let n: usize = c.trous.iter().map(|t| t.1).sum();
            match (n, c.cercle) {
                (0, _) => c.nom.clone(),
                (n, Some(d)) => format!("{} : {n} trou(s) de Ø {} mm", c.nom, cote(d)),
                (n, None) => format!("{} : {n} cercle(s)", c.nom),
            }
        };
        let choisi = match self.tp.layers.as_slice() {
            [] => "Choisir...".to_owned(),
            [un] => self.ctx.calques.iter().find(|c| c.nom == *un).map_or_else(|| un.clone(), texte),
            v => v.join(", "),
        };
        let mut pris = None;
        champs::ligne(ui, st, "Contour", |ui| {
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
        champs::groupe(ui, st, "Type de trou", |ui| {
            let mut pris = None;
            ui.horizontal(|ui| {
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
                    TypeTrou::Simple => "Un trou droit. Au foret à son diamètre, ou à la fraise droite plus petite qui tourne dans le trou.",
                    TypeTrou::Fraise => "Un trou droit évasé en haut pour noyer la tête d'une vis. Avec un foret, une fraise conique fait la fraisure avant : deux parcours liés. Avec une fraise droite plus petite que le trou, tout se fait en un seul parcours.",
                    TypeTrou::Pointage => "Une petite empreinte de 0,5 mm à la pointe à graver : le foret qui passe ensuite ne dévie pas.",
                },
            );
        });
    }

    /// Étape 3 : profondeurs, hauteur du brut, et façon de faire le trou avec l'outil 1.
    fn page_config(&mut self, ui: &mut Ui, st: &Style) {
        let epaisseur = self.ctx.epaisseur;
        let trou = self.diametre();
        let outil = self.tp.tool.diameter;
        champs::groupe(ui, st, "Brut et profondeurs", |ui| {
            champs::ligne(ui, st, "Épaisseur du brut", |ui| ui.label(RichText::new(format!("{} mm (étape Brut)", cote(epaisseur))).color(st.texte)));
            champs::ligne(ui, st, "Profondeur totale", |ui| {
                champs::nombre(ui, &mut self.tp.depth, 0.05, 200.0, "mm");
                if champs::bouton(ui, st, "Tout le brut", false, (self.tp.depth - epaisseur).abs() > 1e-6).clicked() {
                    self.tp.depth = epaisseur;
                }
            });
            champs::ligne(ui, st, "Départ, sous le dessus", |ui| champs::nombre(ui, &mut self.tp.start_depth, 0.0, 200.0, "mm"));
            if self.tp.start_depth > 0.0 {
                champs::note(ui, st, &format!("Le perçage commence {} mm sous le dessus du brut : un autre parcours doit avoir déjà creusé jusque-là.", cote(self.tp.start_depth)));
            }
            if self.tp.depth > epaisseur + 1e-6 {
                champs::alerte(ui, st, &format!("{} mm de plus que l'épaisseur du brut : l'outil entre dans le martyr.", cote(self.tp.depth - epaisseur)));
            } else if self.trou != TypeTrou::Pointage && self.tp.depth > epaisseur - 1e-6 && self.tp.tip() <= 0.0 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Le trou s'arrête au ras du dessous du brut.").size(12.5).color(st.texte));
                    if champs::bouton(ui, st, "Déboucher : 0,2 mm de plus", false, true).clicked() {
                        self.tp.depth = epaisseur + 0.2;
                    }
                });
            }
        });
        if self.tp.interpolated() {
            champs::groupe(ui, st, "Interpolation", |ui| {
                match trou {
                    Some(d) if d < outil - 1e-6 => champs::alerte(ui, st, &format!("Les trous de Ø {} mm sont plus petits que la fraise de Ø {} mm.", cote(d), cote(outil))),
                    Some(d) if d < outil + 0.02 && self.tp.drill.countersink.is_none() => champs::note(ui, st, "Les trous ont le diamètre de la fraise : elle y plonge, comme un foret."),
                    _ => champs::note(ui, st, &format!("La fraise de Ø {} mm tourne dans chaque trou : une ébauche par niveaux, puis une hélice de finition le long de la paroi (étape suivante). Un seul parcours, un seul outil.", cote(outil))),
                }
                if let Some(c) = &mut self.tp.drill.countersink {
                    let min = trou.unwrap_or(outil).max(outil);
                    champs::ligne(ui, st, "Ø de la fraisure en surface", |ui| champs::nombre(ui, &mut c.diameter, min, 60.0, "mm"));
                    champs::ligne(ui, st, "Angle de la tête de vis", |ui| champs::nombre(ui, &mut c.angle, 60.0, 120.0, "°"));
                    if let Some(d) = trou {
                        champs::note(ui, st, &format!("Le cône descend à {} mm sous le départ, où il rejoint le trou de Ø {} mm. La même fraise le fait, à petit pas.", cote(c.depth(d)), cote(d)));
                    }
                }
            });
        } else if self.trou == TypeTrou::Pointage {
            champs::groupe(ui, st, "Pointage", |ui| {
                champs::note(ui, st, "Une seule plongée par trou, peu profonde. Le perçage au foret se crée ensuite comme un autre parcours, sur le même contour.");
            });
        } else if !self.ctx.eleve {
            self.groupe_plongees(ui, st);
        }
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
        champs::groupe(ui, st, "Plongées", |ui| {
            champs::ligne(ui, st, "Entre deux plongées", |ui| champs::coche(ui, st, &mut d.chip_break, "Reculer un peu (brise-copeaux)", "Sortir du trou (débourrage)"));
            champs::ligne(ui, st, if d.chip_break { "Recul" } else { "Redescendre vite à" }, |ui| champs::nombre(ui, &mut d.back, 0.05, 5.0, if d.chip_break { "mm" } else { "mm du fond" }));
            champs::ligne(ui, st, "Raccourcir chaque plongée de", |ui| champs::nombre(ui, &mut d.decrease, 0.0, 10.0, "mm"));
            if d.decrease > 0.0 {
                champs::ligne(ui, st, "Sans descendre sous", |ui| champs::nombre(ui, &mut d.min_peck, 0.05, passe.max(0.05), "mm"));
            }
            if foret {
                champs::ligne(ui, st, "Pointe débouchante", |ui| champs::coche(ui, st, &mut d.tip_through, "Oui", "Non"));
                if d.tip_through {
                    champs::note(ui, st, &format!("Le foret descend {} mm de plus, la hauteur de sa pointe. Sous un trou traversant, il entre dans le martyr.", cote(pointe)));
                }
                champs::note(ui, st, "Pour que le foret ne dévie pas, pointe d'abord les trous : un autre perçage, de type Pointage.");
            }
        });
    }

    /// Étape 4, deux outils seulement : la fraisure à la fraise conique.
    fn page_fraisure(&mut self, ui: &mut Ui, st: &Style) {
        let min = self.tp.tool.diameter;
        if let Some(c) = &mut self.cone {
            champs::ligne(ui, st, "Ø de la fraisure en surface", |ui| champs::nombre(ui, &mut c.surface, min, 60.0, "mm"));
        }
        self.suivre_cone();
        let Some(c) = &self.cone else { return };
        if !c.outil {
            champs::alerte(ui, st, &format!("Aucune fraise conique de 60° à 120° n'atteint Ø {} mm dans la banque d'outils.", cote(c.surface)));
            champs::note(ui, st, "Avec une fraise droite plus petite que le trou (étape Outil), le trou et sa fraisure se font en un seul parcours, par interpolation.");
            return;
        }
        let nom = |o: &makercraft_mkc::PathTool| format!("{}{}", o.number.map(|n| format!("T{n} ")).unwrap_or_default(), o.name);
        let mut pris = None;
        champs::ligne(ui, st, "Fraise conique", |ui| {
            egui::ComboBox::from_id_salt("percage-cone").width(300.0).selected_text(nom(&c.tp.tool)).show_ui(ui, |ui| {
                for i in self.fraises_coniques(c.surface) {
                    let o = &self.ctx.outils[i].outil;
                    if ui.selectable_label(o.same(&c.tp.tool), nom(o)).clicked() {
                        pris = Some(i);
                    }
                }
            });
        });
        champs::note(ui, st, &format!("Le cône descend à {} mm, calculé pour une pointe vive : un méplat au bout élargit le trou d'autant. Deux parcours liés sont créés, la fraisure puis le perçage ; ils se règlent ensemble ici.", cote(c.tp.depth)));
        if self.ctx.outils.iter().any(|o| o.gros && o.outil.same(&c.tp.tool)) {
            champs::alerte(ui, st, &format!("Ø {} mm dépasse le diamètre conseillé pour cette machine. Descends doucement et essaie d'abord sur une chute.", cote(c.tp.tool.diameter)));
        }
        if c.tp.depth > self.ctx.epaisseur + 1e-6 {
            champs::note(ui, st, &format!("Sa pointe entre de {} mm dans le martyr.", cote(c.tp.depth - self.ctx.epaisseur)));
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
        let origine = self.origine();
        match &origine {
            Some(o) => champs::note(ui, st, &format!("Valeurs d'origine : {}.", o.source)),
            None if self.ctx.matiere.is_empty() => champs::alerte(ui, st, "Matière du brut pas choisie (étape Brut) : aucune valeur proposée, celles-ci sont à vérifier."),
            None => champs::alerte(ui, st, &format!("Pas de référence pour cet outil dans « {} » : ces valeurs sont à vérifier.", self.ctx.matiere)),
        }
        let o = origine.as_ref();
        let interpole = self.tp.interpolated();
        let titre = format!("Ébauche, {}", nom_outil(&self.tp));
        champs::groupe(ui, st, &titre, |ui| {
            valeur(ui, st, if interpole { "Profondeur par niveau" } else { "Profondeur de plongée" }, &mut self.tp.stepdown, 0.05, 50.0, "mm", o.map(|o| o.stepdown));
            if interpole {
                valeur(ui, st, "Avance en tournant", &mut self.tp.feed, 10.0, 20_000.0, "mm/min", o.map(|o| o.feed));
                valeur(ui, st, "Écart entre deux tours", &mut self.tp.stepover, 0.05, 50.0, "mm", o.and_then(|o| o.stepover));
            }
            valeur(ui, st, "Plongée", &mut self.tp.plunge, 10.0, 10_000.0, "mm/min", o.map(|o| o.plunge));
            valeur(ui, st, "Rotation", &mut self.tp.rpm, 0.0, 60_000.0, "tr/min", o.map(|o| o.rpm));
            let n = if interpole { niveaux_ebauche(&self.tp) } else { niveaux(&self.tp).len() };
            champs::note(ui, st, &if interpole { format!("{n} niveau(x) d'ébauche par trou.") } else { format!("{n} plongée(s) par trou.") });
        });
        if interpole {
            let d = &mut self.tp.drill;
            let fraisure = d.countersink.is_some();
            champs::groupe(ui, st, "Finition, même outil", |ui| {
                champs::ligne(ui, st, "Surépaisseur laissée", |ui| champs::nombre(ui, &mut d.finish_stock, 0.0, 1.0, "mm"));
                if d.finish_stock <= 0.0 {
                    champs::note(ui, st, "Sans surépaisseur, l'ébauche va directement au diamètre : pas de passe de finition.");
                } else {
                    champs::note(ui, st, "L'ébauche laisse cette épaisseur sur la paroi ; une hélice la reprend ensuite jusqu'au fond, à la même avance.");
                }
                if fraisure {
                    champs::ligne(ui, st, "Pas dans le cône", |ui| champs::nombre(ui, &mut d.cone_pitch, 0.02, 1.0, "mm par tour"));
                    champs::note(ui, st, "La fraise droite laisse de petites marches dans le cône : leur hauteur est ce pas.");
                }
            });
        }
        if let Some(c) = self.cone.as_mut().filter(|c| c.outil) {
            let o = self.ctx.outils.iter().find(|o| o.outil.same(&c.tp.tool)).and_then(|o| o.coupe.clone());
            let o = o.as_ref();
            let titre = format!("Fraisure, {}", nom_outil(&c.tp));
            champs::groupe(ui, st, &titre, |ui| {
                valeur(ui, st, "Profondeur de plongée", &mut c.tp.stepdown, 0.05, 50.0, "mm", o.map(|o| o.stepdown));
                valeur(ui, st, "Plongée", &mut c.tp.plunge, 10.0, 10_000.0, "mm/min", o.map(|o| o.plunge));
                valeur(ui, st, "Rotation", &mut c.tp.rpm, 0.0, 60_000.0, "tr/min", o.map(|o| o.rpm));
                if o.is_none() {
                    champs::note(ui, st, "Pas de valeurs connues pour cette fraise : celles du perçage sont reprises.");
                }
            });
        }
    }

    /// Vue en coupe du trou, sur toute la hauteur, et ce que fait chaque outil.
    pub(super) fn apercu_percage(&mut self, ui: &mut Ui, st: &Style) {
        self.accorder();
        ui.label(RichText::new("Aperçu en coupe").font(FontId::new(14.0, FontFamily::Name("bold".into()))).color(st.texte));
        ui.add_space(4.0);
        let fraisure = self.cone.as_ref().filter(|c| c.outil).map(|c| &c.tp);
        let t = Trou { tp: &self.tp, fraisure, diametre: self.diametre(), epaisseur: self.ctx.epaisseur };
        let bas = 118.0;
        let h = (ui.available_height() - bas).max(160.0);
        coupe_trou(ui, st, &t, h);
        ui.add_space(6.0);
        let deux = fraisure.is_some();
        let ligne = |ui: &mut Ui, quoi: &str, detail: String| {
            ui.add(egui::Label::new(RichText::new(quoi).size(12.5).color(st.accent).strong()).wrap());
            ui.add(egui::Label::new(RichText::new(detail).size(12.5).color(st.faible)).wrap());
        };
        if let Some(f) = fraisure {
            ligne(ui, "1. Fraisure", format!("{}, cône jusqu'à {} mm", nom_outil(f), cote(f.depth)));
        }
        let quoi = if deux { "2. Perçage" } else { "Perçage" };
        let detail = if self.tp.interpolated() {
            let fin = if self.tp.drill.finish_stock > 0.0 { " puis hélice de finition" } else { "" };
            let cone = if self.tp.drill.countersink.is_some() { ", fraisure comprise" } else { "" };
            format!("{}, tourne dans le trou : {} niveau(x){fin}{cone}", nom_outil(&self.tp), niveaux_ebauche(&self.tp))
        } else {
            format!("{}, {} plongée(s) par trou", nom_outil(&self.tp), niveaux(&self.tp).len())
        };
        ligne(ui, quoi, detail);
    }
}

/// Texte d'aide de chaque étape.
pub(super) fn aide(etape: &str) -> &'static str {
    match etape {
        "trou" => "Un contour = un calque du dessin. Seuls ses cercles sont percés ; « Cercles à percer » en garde un seul diamètre quand il y en a plusieurs.",
        "outil" => "Un foret au diamètre des trous va le plus vite. Une fraise droite plus petite tourne dans le trou : elle fait n'importe quel diamètre, et même la fraisure.",
        "percage" => "La profondeur se compte depuis le dessus du brut. « Tout le brut » perce juste l'épaisseur ; 0,2 mm de plus garantit que le trou débouche.",
        "fraisure" => "Une vis à tête conique métrique demande 90°. Le diamètre en surface est celui de la tête, un peu plus pour qu'elle affleure.",
        _ => "La profondeur par niveau et la rotation viennent de la banque d'outils. Une finition légère (0,1 mm) donne une paroi nette et un diamètre juste.",
    }
}

/// Niveaux d'ébauche d'un perçage par interpolation.
pub(super) fn niveaux_ebauche(tp: &Toolpath) -> usize {
    let span = tp.depth - tp.start_depth;
    if span <= 1e-6 { 0 } else { (span / tp.stepdown.max(0.05) - 1e-6).ceil().max(1.0) as usize }
}

/// Numéro et nom de l'outil d'un parcours.
fn nom_outil(tp: &Toolpath) -> String {
    format!("{}{}", tp.tool.number.map(|n| format!("T{n} ")).unwrap_or_default(), tp.tool.name)
}

/// Vignette d'un type de trou : un petit dessin en coupe et son nom.
fn vignette(ui: &mut Ui, st: &Style, t: TypeTrou, choisi: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(150.0, 122.0), Sense::click());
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
    let forme: Vec<egui::Pos2> = match t {
        TypeTrou::Simple => vec![pos2(c - 7.0, h), pos2(c - 7.0, b), pos2(c + 7.0, b), pos2(c + 7.0, h)],
        TypeTrou::Fraise => vec![pos2(c - 18.0, h), pos2(c - 7.0, h + 11.0), pos2(c - 7.0, b), pos2(c + 7.0, b), pos2(c + 7.0, h + 11.0), pos2(c + 18.0, h)],
        TypeTrou::Pointage => vec![pos2(c - 8.0, h), pos2(c, h + 8.0), pos2(c + 8.0, h)],
    };
    p.add(Shape::convex_polygon(forme, st.carte, trait_trou));
    // l'outil au-dessus
    let outil = Stroke::new(1.2, st.bleu);
    match t {
        TypeTrou::Pointage => {
            p.line_segment([pos2(c - 5.0, zone.top()), pos2(c - 5.0, h - 6.0)], outil);
            p.line_segment([pos2(c + 5.0, zone.top()), pos2(c + 5.0, h - 6.0)], outil);
            p.line_segment([pos2(c - 5.0, h - 6.0), pos2(c, h - 1.0)], outil);
            p.line_segment([pos2(c + 5.0, h - 6.0), pos2(c, h - 1.0)], outil);
        }
        _ => {
            p.line_segment([pos2(c - 5.0, zone.top()), pos2(c - 5.0, h - 3.0)], outil);
            p.line_segment([pos2(c + 5.0, zone.top()), pos2(c + 5.0, h - 3.0)], outil);
        }
    }
    let gras = FontId::new(13.5, FontFamily::Name("bold".into()));
    p.text(pos2(r.center().x, r.bottom() - 34.0), Align2::CENTER_CENTER, t.titre(), gras, if choisi { st.accent } else { st.texte });
    p.text(pos2(r.center().x, r.bottom() - 16.0), Align2::CENTER_CENTER, t.detail(), FontId::new(12.0, FontFamily::Proportional), st.faible);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
