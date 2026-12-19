//! Création d'un parcours pas à pas (contours, outil, coupe, ponts), et réglages d'un parcours
//! existant sur une seule page.

use eframe::egui::{self, Color32, Painter, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_mkc::{Countersink, EdgeSide, EntryKind, OVERHANG, PathKind, ReliefKind, Toolpath};

use crate::bibliotheque::correspond;
use crate::coupe::{apercu, niveaux};
use crate::outils::{Contexte, Coupe, cote, ligne_outil, proposer};

pub struct Parcours {
    pub tp: Toolpath,
    /// Parcours modifié (rang dans le projet) ; `None` : nouveau parcours.
    pub rang: Option<usize>,
    ctx: Contexte,
    /// Pourquoi cet outil est proposé (tant que l'utilisateur n'en a pas choisi un autre).
    conseil: Option<String>,
    /// Outil choisi par l'utilisateur : plus de proposition automatique.
    outil_choisi: bool,
    tout: bool,
    cherche: String,
    /// Trou fraisé : le cône à faire avant le perçage.
    cone: Option<Cone>,
}

/// Fraisure d'un trou : diamètre voulu en surface, et le parcours qui la fait.
struct Cone {
    surface: f64,
    tp: Toolpath,
    /// Une fraise conique assez grosse a été trouvée.
    outil: bool,
}

impl Parcours {
    /// Nouveau parcours : `tp` porte le type, le nom, le calque courant et les ponts de la machine.
    pub fn nouveau(tp: Toolpath, ctx: Contexte) -> Self {
        let mut a = Self { tp, rang: None, ctx, conseil: None, outil_choisi: false, tout: false, cherche: String::new(), cone: None };
        // un seul calque à usiner : il est choisi d'office
        a.tp.layers.retain(|l| a.ctx.calques.iter().any(|c| c.nom == *l));
        if a.tp.layers.is_empty()
            && let [seul] = a.ctx.calques.as_slice()
        {
            a.tp.layers.push(seul.nom.clone());
        }
        a.proposer_outil();
        a
    }

    /// Réglages du parcours de rang `rang`.
    pub fn reglages(tp: Toolpath, rang: usize, ctx: Contexte) -> Self {
        Self { tp, rang: Some(rang), ctx, conseil: None, outil_choisi: true, tout: false, cherche: String::new(), cone: None }
    }

    /// Outil proposé d'après le type et les calques, tant que l'utilisateur n'a pas choisi.
    fn proposer_outil(&mut self) {
        if self.outil_choisi {
            return;
        }
        match proposer(self.tp.kind, &self.ctx, &self.tp.layers, self.tp.drill.only) {
            Some((i, pourquoi)) => {
                self.prendre(i);
                self.conseil = Some(pourquoi);
            }
            None => self.conseil = None,
        }
    }

    /// Prend l'outil `i` de la liste, avec ses valeurs de coupe d'origine.
    fn prendre(&mut self, i: usize) {
        let Some(o) = self.ctx.outils.get(i) else { return };
        self.tp.tool = o.outil.clone();
        // la fraisure par interpolation demande une fraise droite
        if !self.tp.interpolated() {
            self.tp.drill.countersink = None;
        }
        if let Some(c) = o.coupe.clone() {
            self.appliquer(&c);
        }
    }

    fn appliquer(&mut self, c: &Coupe) {
        self.tp.stepdown = c.stepdown;
        self.tp.feed = c.feed;
        self.tp.plunge = c.plunge;
        self.tp.rpm = c.rpm;
        if let Some(s) = c.stepover {
            // le fond d'une gravure en V se fait à la pointe : des passages serrés, sinon des crêtes
            self.tp.stepover = if self.tp.kind == PathKind::GravureV { s.min(0.5) } else { s };
        }
    }

    fn origine(&self) -> Option<Coupe> {
        self.ctx.outils.iter().find(|o| o.outil.same(&self.tp.tool)).and_then(|o| o.coupe.clone())
    }

    /// Fraises coniques capables d'ouvrir `surface` : celles à 90° de l'atelier d'abord. Une fraise
    /// de l'atelier plus grosse que le conseil de la machine reste permise : elle n'engage que le
    /// diamètre en surface, et la page le dit.
    fn fraises_coniques(&self, surface: f64) -> Vec<usize> {
        let convient = |o: &crate::outils::OutilDispo| {
            let t = &o.outil;
            matches!(t.kind.as_str(), "vbit" | "engraver") && (60.0..=120.0).contains(&t.angle) && t.diameter >= surface - 1e-6 && (o.souci.is_none() || (o.gros && (o.atelier || o.retenu)))
        };
        let mut v: Vec<usize> = (0..self.ctx.outils.len()).filter(|i| convient(&self.ctx.outils[*i])).collect();
        v.sort_by(|a, b| {
            let (a, b) = (&self.ctx.outils[*a], &self.ctx.outils[*b]);
            let ecart = |t: &makercraft_mkc::PathTool| (t.angle - 90.0).abs();
            ecart(&a.outil).total_cmp(&ecart(&b.outil)).then((!a.retenu, !a.atelier, !a.utilise).cmp(&(!b.retenu, !b.atelier, !b.utilise))).then(a.outil.diameter.total_cmp(&b.outil.diameter))
        });
        v
    }

    /// Met la fraisure d'accord avec le trou : mêmes contours, profondeur tirée du diamètre.
    fn suivre_cone(&mut self) {
        let Some(mut c) = self.cone.take() else { return };
        if self.tp.kind != PathKind::Percage {
            return;
        }
        let possibles = self.fraises_coniques(c.surface);
        let gardee = c.outil && possibles.iter().any(|i| self.ctx.outils[*i].outil.same(&c.tp.tool));
        if !gardee {
            c.outil = false;
            if let Some(i) = possibles.first() {
                self.monter_cone(&mut c, *i);
            }
        }
        c.tp.layers.clone_from(&self.tp.layers);
        c.tp.drill.only = self.tp.drill.only;
        c.tp.start_depth = self.tp.start_depth;
        c.tp.name = format!("{} - fraisure", self.tp.name.trim());
        if let Some(t) = c.tp.half_angle_tan() {
            c.tp.depth = c.tp.start_depth + c.surface / 2.0 / t;
        }
        self.cone = Some(c);
    }

    fn monter_cone(&self, c: &mut Cone, i: usize) {
        let Some(o) = self.ctx.outils.get(i) else { return };
        c.tp.tool = o.outil.clone();
        c.outil = true;
        // sans valeurs connues pour cette fraise : celles du perçage
        let v = o.coupe.as_ref().map_or((self.tp.stepdown, self.tp.feed, self.tp.plunge, self.tp.rpm), |v| (v.stepdown, v.feed, v.plunge, v.rpm));
        (c.tp.stepdown, c.tp.feed, c.tp.plunge, c.tp.rpm) = v;
    }

    /// Fraisure à ajouter au projet avec le perçage.
    pub fn fraisure(&self) -> Option<Toolpath> {
        self.cone.as_ref().filter(|c| c.outil && self.tp.kind == PathKind::Percage).map(|c| c.tp.clone())
    }

    /// Type de trou, proposé à la création.
    fn groupe_trou(&mut self, ui: &mut Ui, st: &Style) {
        if self.tp.interpolated() {
            self.cone = None;
            self.groupe_trou_interpole(ui, st);
            return;
        }
        champs::groupe(ui, st, "Type de trou", |ui| {
            let mut fraise = self.cone.is_some();
            champs::ligne(ui, st, "Trou", |ui| {
                ui.selectable_value(&mut fraise, false, "Simple");
                ui.selectable_value(&mut fraise, true, "Fraisé, pour une vis à tête conique");
            });
            if !fraise {
                self.cone = None;
                return;
            }
            if self.cone.is_none() {
                let (_, dessine) = self.ctx.mesures(&self.tp.layers);
                let d = self.tp.drill.only.or(dessine).unwrap_or(self.tp.tool.diameter);
                let tp = Toolpath { kind: PathKind::Percage, ..Toolpath::default() };
                self.cone = Some(Cone { surface: (d * 20.0).round() / 10.0, tp, outil: false });
            }
            let min = self.tp.tool.diameter;
            if let Some(c) = &mut self.cone {
                champs::ligne(ui, st, "Ø en surface", |ui| champs::nombre(ui, &mut c.surface, min, 60.0, "mm"));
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
                egui::ComboBox::from_id_salt("parcours-cone").width(300.0).selected_text(nom(&c.tp.tool)).show_ui(ui, |ui| {
                    for i in self.fraises_coniques(c.surface) {
                        let o = &self.ctx.outils[i].outil;
                        if ui.selectable_label(o.same(&c.tp.tool), nom(o)).clicked() {
                            pris = Some(i);
                        }
                    }
                });
            });
            champs::note(ui, st, &format!("Le cône descend à {} mm, calculé pour une pointe vive : un méplat au bout élargit le trou d'autant. Deux parcours seront créés, la fraisure puis le perçage.", cote(c.tp.depth)));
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
        });
    }

    /// Fraise droite : trou et fraisure tournés par interpolation, en un seul parcours.
    fn groupe_trou_interpole(&mut self, ui: &mut Ui, st: &Style) {
        let (_, dessine) = self.ctx.mesures(&self.tp.layers);
        let trou = self.tp.drill.only.or(dessine);
        let outil = self.tp.tool.diameter;
        champs::groupe(ui, st, "Type de trou", |ui| {
            let mut fraise = self.tp.drill.countersink.is_some();
            champs::ligne(ui, st, "Trou", |ui| {
                ui.selectable_value(&mut fraise, false, "Simple");
                ui.selectable_value(&mut fraise, true, "Fraisé, pour une vis à tête conique");
            });
            if !fraise {
                self.tp.drill.countersink = None;
            } else if self.tp.drill.countersink.is_none() {
                let d = trou.unwrap_or(outil);
                self.tp.drill.countersink = Some(Countersink { diameter: (d * 20.0).round() / 10.0, angle: 90.0 });
            }
            let min = trou.unwrap_or(outil).max(outil);
            if let Some(c) = &mut self.tp.drill.countersink {
                champs::ligne(ui, st, "Ø en surface", |ui| champs::nombre(ui, &mut c.diameter, min, 60.0, "mm"));
                champs::ligne(ui, st, "Angle de la tête", |ui| champs::nombre(ui, &mut c.angle, 60.0, 120.0, "°"));
                if let Some(d) = trou {
                    champs::note(ui, st, &format!("Le cône descend à {} mm sous le départ, où il rejoint le trou de Ø {} mm.", cote(c.depth(d)), cote(d)));
                }
            }
            match trou {
                Some(d) if d < outil - 1e-6 => champs::alerte(ui, st, &format!("Les trous de Ø {} mm sont plus petits que la fraise de Ø {} mm.", cote(d), cote(outil))),
                Some(d) if d < outil + 0.02 && self.tp.drill.countersink.is_none() => champs::note(ui, st, "Les trous ont le diamètre de la fraise : elle y plonge, comme un foret."),
                _ => champs::note(
                    ui,
                    st,
                    &format!(
                        "La fraise de Ø {} mm tourne dans chaque trou : une ébauche par niveaux qui laisse un peu de matière, puis une hélice de finition le long de la paroi{}. Un seul parcours, un seul outil.",
                        cote(outil),
                        if self.tp.drill.countersink.is_some() { ", fraisure comprise" } else { "" }
                    ),
                ),
            }
        });
    }

    /// Fraisure déjà créée : son diamètre en surface, lié à la profondeur.
    fn ligne_surface(&mut self, ui: &mut Ui, st: &Style) {
        if self.tp.kind != PathKind::Percage || !matches!(self.tp.tool.kind.as_str(), "vbit" | "engraver") {
            return;
        }
        let Some(t) = self.tp.half_angle_tan() else { return };
        let mut d = 2.0 * (self.tp.depth - self.tp.start_depth) * t;
        champs::ligne(ui, st, "Ø en surface", |ui| {
            if champs::nombre(ui, &mut d, 0.1, 60.0, "mm").changed() {
                self.tp.depth = self.tp.start_depth + d / 2.0 / t;
            }
        });
        if d > self.tp.tool.diameter + 1e-6 {
            champs::alerte(ui, st, &format!("Cette fraise ne dépasse pas Ø {} mm.", cote(self.tp.tool.diameter)));
        }
    }

    fn decoupe(&self) -> bool {
        self.tp.kind.is_cutout()
    }

    fn page_contours(&mut self, ui: &mut Ui, st: &Style) {
        if self.ctx.calques.is_empty() {
            champs::alerte(ui, st, "Le dessin est vide : trace d'abord un contour à l'étape Dessin.");
        }
        let mut change = false;
        for c in &self.ctx.calques {
            let mut on = self.tp.layers.contains(&c.nom);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut on, RichText::new(&c.nom).size(14.0).color(st.texte)).changed() {
                    change = true;
                    if on {
                        self.tp.layers.push(c.nom.clone());
                    } else {
                        self.tp.layers.retain(|l| *l != c.nom);
                    }
                }
                let mut d = format!("{} fermé(s)", c.fermes);
                if c.ouverts > 0 {
                    d.push_str(&format!(", {} ouvert(s)", c.ouverts));
                }
                match (c.cercle, c.largeur_min) {
                    (Some(x), _) => d.push_str(&format!(", trous de Ø {} mm", cote(x))),
                    (None, Some(l)) => d.push_str(&format!(", le plus étroit fait {l:.1} mm")),
                    _ => {}
                }
                ui.label(RichText::new(d).size(12.5).color(st.faible));
            });
        }
        if self.tp.kind == PathKind::Percage && !self.ctx.eleve {
            change |= self.choix_trous(ui, st);
        }
        if change {
            self.proposer_outil();
        }
        let choisis = || self.ctx.calques.iter().filter(|c| self.tp.layers.contains(&c.nom));
        let (fermes, ouverts): (usize, usize) = choisis().fold((0, 0), |a, c| (a.0 + c.fermes, a.1 + c.ouverts));
        if ouverts > 0 && self.tp.kind == PathKind::GravureV {
            champs::note(ui, st, "Les tracés ouverts sont suivis à la profondeur choisie. Dans les formes fermées, la profondeur suit la largeur.");
        } else if ouverts > 0 && !matches!(self.tp.kind, PathKind::SurLeTrait | PathKind::Gravure) {
            champs::alerte(ui, st, "Les tracés ouverts seront ignorés : ce type de parcours demande des contours fermés.");
        } else if fermes == 0 && ouverts == 0 && !self.tp.layers.is_empty() {
            champs::alerte(ui, st, "Les calques choisis sont vides.");
        }
    }

    /// Perçage : tous les trous des calques choisis, ou ceux d'un seul diamètre.
    fn choix_trous(&mut self, ui: &mut Ui, st: &Style) -> bool {
        let mut trous: Vec<(f64, usize)> = Vec::new();
        for (d, n) in self.ctx.calques.iter().filter(|c| self.tp.layers.contains(&c.nom)).flat_map(|c| &c.trous) {
            match trous.iter_mut().find(|t| (t.0 - d).abs() < 0.03) {
                Some(t) => t.1 += n,
                None => trous.push((*d, *n)),
            }
        }
        trous.sort_by(|a, b| a.0.total_cmp(&b.0));
        if trous.len() < 2 && self.tp.drill.only.is_none() {
            return false;
        }
        let nom = |v: Option<f64>| match v {
            None => "tous".to_owned(),
            Some(d) => format!("Ø {} mm ({})", cote(d), trous.iter().find(|t| (t.0 - d).abs() < 0.03).map_or(0, |t| t.1)),
        };
        let avant = self.tp.drill.only;
        ui.add_space(6.0);
        champs::ligne(ui, st, "Cercles à percer", |ui| {
            egui::ComboBox::from_id_salt("parcours-trous").width(200.0).selected_text(nom(avant)).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.tp.drill.only, None, nom(None));
                for t in &trous {
                    ui.selectable_value(&mut self.tp.drill.only, Some(t.0), nom(Some(t.0)));
                }
            });
        });
        self.tp.drill.only != avant
    }

    /// Perçage : plongées et remontées.
    fn groupe_percage(&mut self, ui: &mut Ui, st: &Style) {
        if self.tp.interpolated() {
            let d = &mut self.tp.drill;
            let fraisure = d.countersink.is_some();
            champs::groupe(ui, st, "Interpolation", |ui| {
                champs::ligne(ui, st, "Surépaisseur de finition", |ui| champs::nombre(ui, &mut d.finish_stock, 0.0, 1.0, "mm"));
                if d.finish_stock <= 0.0 {
                    champs::note(ui, st, "Sans surépaisseur, l'ébauche va directement au diamètre : pas de passe de finition.");
                }
                if fraisure {
                    champs::ligne(ui, st, "Pas de la finition dans le cône", |ui| champs::nombre(ui, &mut d.cone_pitch, 0.02, 1.0, "mm par tour"));
                    champs::note(ui, st, "La fraise droite laisse de petites marches dans le cône : leur hauteur est ce pas.");
                }
            });
            return;
        }
        let foret = self.tp.tool.kind == "drill";
        let pointe = {
            let mut t = self.tp.clone();
            t.drill.tip_through = true;
            t.tip()
        };
        let passe = self.tp.stepdown;
        let d = &mut self.tp.drill;
        champs::groupe(ui, st, "Perçage", |ui| {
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
            }
            champs::note(ui, st, "Pour que le foret ne dévie pas, pointe d'abord les trous : un autre perçage, à 0,5 mm de profondeur, avec une pointe à graver.");
        });
    }

    /// Entrée dans la matière, sortie et recouvrement.
    fn groupe_entree(&mut self, ui: &mut Ui, st: &Style) {
        let kind = self.tp.kind;
        let outil = self.tp.tool.diameter / 2.0;
        let l = &mut self.tp.lead;
        let possibles = EntryKind::of(kind);
        if !possibles.contains(&l.entry) {
            l.entry = EntryKind::Plongee;
        }
        champs::groupe(ui, st, "Entrée et sortie", |ui| {
            champs::ligne(ui, st, "Entrée", |ui| {
                egui::ComboBox::from_id_salt("parcours-entree").width(200.0).selected_text(l.entry.label()).show_ui(ui, |ui| {
                    for e in possibles {
                        ui.selectable_value(&mut l.entry, *e, e.label());
                    }
                });
            });
            champs::note(
                ui,
                st,
                match l.entry {
                    EntryKind::Plongee => "La fraise descend tout droit. Une fraise plate bon marché coupe mal au centre : préfère l'hélice ou la rampe.",
                    EntryKind::Arc => "La fraise plonge dans la chute, à côté de la pièce, puis rejoint le contour en quart de cercle.",
                    EntryKind::Helice => "La fraise descend en tournant, dans la chute ou au milieu de la poche.",
                    EntryKind::Rampe => "La fraise descend en avançant le long du trajet. Aucune place n'est nécessaire à côté.",
                },
            );
            if matches!(l.entry, EntryKind::Helice | EntryKind::Rampe) {
                champs::ligne(ui, st, "Pente", |ui| champs::nombre(ui, &mut l.angle, 0.5, 45.0, "°"));
            }
            if !matches!(kind, PathKind::SurLeTrait) {
                champs::ligne(ui, st, if kind == PathKind::Poche { "Sortie des flancs" } else { "Sortie" }, |ui| champs::coche(ui, st, &mut l.exit, "En arc tangent", "Sur place"));
            }
            if l.exit || matches!(l.entry, EntryKind::Arc | EntryKind::Helice) {
                let mut r = l.radius.unwrap_or(outil);
                champs::ligne(ui, st, "Rayon de l'arc", |ui| {
                    if champs::nombre(ui, &mut r, 0.2, 50.0, "mm").changed() {
                        l.radius = Some(r);
                    }
                });
                champs::note(ui, st, "L'arc est réduit ou déplacé s'il touchait une pièce voisine. Sans place du tout, la fraise descend en rampe.");
            }
            champs::ligne(ui, st, "Recouvrement", |ui| champs::nombre(ui, &mut l.overlap, 0.0, 50.0, "mm"));
            if kind != PathKind::Poche {
                champs::note(ui, st, "« Points de départ », dans le ruban, montre où la fraise entre et permet de déplacer ces points.");
            }
        });
    }

    /// Dégagements d'angle, les mêmes partout ; le dessin permet de les régler coin par coin.
    fn groupe_coins(&mut self, ui: &mut Ui, st: &Style) {
        let r = &mut self.tp.relief;
        champs::groupe(ui, st, "Coins rentrants", |ui| {
            champs::ligne(ui, st, "Dégagement", |ui| {
                egui::ComboBox::from_id_salt("parcours-coins").width(200.0).selected_text(r.kind.label()).show_ui(ui, |ui| {
                    for k in ReliefKind::ALL {
                        ui.selectable_value(&mut r.kind, k, k.label());
                    }
                });
            });
            champs::note(
                ui,
                st,
                match r.kind {
                    ReliefKind::Aucun => "La fraise laisse un arrondi dans chaque coin : un tenon à angle vif n'y entrera pas.",
                    ReliefKind::Diagonal => "La fraise avance vers le coin en biais et entame un peu les deux parois.",
                    ReliefKind::Horizontal => "La fraise entre dans la paroi gauche ou droite. L'autre paroi reste intacte.",
                    ReliefKind::Vertical => "La fraise entre dans la paroi haute ou basse. L'autre paroi reste intacte.",
                },
            );
            if !r.corners.is_empty() {
                champs::ligne(ui, st, "Coins réglés à part", |ui| {
                    ui.label(format!("{}", r.corners.len()));
                    if champs::bouton(ui, st, "Tous pareils", false, true).clicked() {
                        r.corners.clear();
                    }
                });
            }
            champs::note(ui, st, "« Dégagements », dans le ruban, montre les coins concernés et permet de les régler un par un.");
        });
    }

    /// Gravure en V : milieu des formes larges.
    fn groupe_vcarve(&mut self, ui: &mut Ui, st: &Style) {
        let Some(tan) = self.tp.half_angle_tan() else { return };
        let portee = ((self.tp.depth - self.tp.start_depth).max(0.0) * tan).min(self.tp.tool.diameter / 2.0);
        champs::groupe(ui, st, "Gravure en V", |ui| {
            champs::note(ui, st, &format!("Avec cette fraise et cette profondeur, un trait de {} mm de large au plus est gravé jusqu'à son milieu. Au-delà, le fond est plat.", cote(portee * 2.0)));
            let mut vider = !self.tp.keep_middle;
            champs::ligne(ui, st, "Milieu des formes larges", |ui| {
                if champs::coche(ui, st, &mut vider, "Vidé à la pointe", "Laissé en relief").changed() {
                    self.tp.keep_middle = !vider;
                }
            });
            if vider {
                champs::note(ui, st, "Vider à la pointe est long et laisse de fines stries. L'écart entre passages doit rester petit, autour de 0,2 à 0,5 mm.");
            } else {
                champs::note(ui, st, &format!("Pour un fond net, ajoute avant ce parcours une poche de même profondeur avec une fraise droite, en laissant {} mm sur les flancs.", cote(portee)));
            }
        });
    }

    /// Chanfrein : largeur, pointe et côté.
    fn groupe_chanfrein(&mut self, ui: &mut Ui, st: &Style) {
        let tan = self.tp.half_angle_tan();
        let rayon = self.tp.tool.diameter / 2.0;
        let c = &mut self.tp.chamfer;
        champs::groupe(ui, st, "Chanfrein", |ui| {
            champs::ligne(ui, st, "Largeur, vue de dessus", |ui| champs::nombre(ui, &mut c.width, 0.05, 30.0, "mm"));
            champs::ligne(ui, st, "Pointe sous l'arête", |ui| champs::nombre(ui, &mut c.tip, 0.0, 20.0, "mm"));
            champs::ligne(ui, st, "Arête", |ui| {
                egui::ComboBox::from_id_salt("parcours-arete").width(220.0).selected_text(c.side.label()).show_ui(ui, |ui| {
                    for k in EdgeSide::ALL {
                        ui.selectable_value(&mut c.side, k, k.label());
                    }
                });
            });
            champs::note(ui, st, "La pointe d'une fraise en V coupe mal : la descendre un peu plus bas fait travailler le flanc.");
            if let Some(t) = tan
                && c.width + c.tip * t > rayon + 1e-6
            {
                champs::alerte(ui, st, &format!("Trop large pour cette fraise : {} mm au plus avec cette descente de pointe.", cote((rayon - c.tip * t).max(0.0))));
            }
        });
    }

    /// Texture : longueur, direction et hasard des coups.
    fn groupe_texture(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, "Texture", |ui| {
            let t = &mut self.tp.texture;
            champs::ligne(ui, st, "Longueur des coups, de", |ui| champs::nombre(ui, &mut t.min_length, 0.5, 200.0, "mm"));
            champs::ligne(ui, st, "à", |ui| champs::nombre(ui, &mut t.max_length, 0.5, 500.0, "mm"));
            let mut part = t.variation * 100.0;
            champs::ligne(ui, st, "Irrégularité de la profondeur", |ui| {
                if champs::nombre(ui, &mut part, 0.0, 100.0, "%").changed() {
                    t.variation = part / 100.0;
                }
            });
            champs::ligne(ui, st, "Tirage", |ui| {
                ui.label(format!("n° {}", t.seed));
                if champs::bouton(ui, st, "Un autre", false, true).clicked() {
                    t.seed = t.seed % 9999 + 1;
                }
            });
            let mut angle = self.tp.raster.unwrap_or(0.0);
            champs::ligne(ui, st, "Direction", |ui| {
                if champs::nombre(ui, &mut angle, -90.0, 90.0, "°").changed() {
                    self.tp.raster = Some(angle);
                }
            });
            champs::note(ui, st, "Chaque coup descend puis remonte, comme une gouge. Une fraise boule convient bien.");
        });
    }

    /// Reprise de ce qu'une fraise plus grosse a laissé dans la poche.
    fn groupe_reprise(&mut self, ui: &mut Ui, st: &Style) {
        let d = self.tp.tool.diameter;
        // fraise droite déjà au programme, plus grosse que celle-ci
        let avant = self.ctx.outils.iter().filter(|o| o.utilise && o.outil.kind == "flat" && o.outil.diameter > d + 1e-6).map(|o| o.outil.diameter).fold(None, |a: Option<f64>, x| Some(a.map_or(x, |a| a.max(x))));
        let r = &mut self.tp.rest;
        champs::groupe(ui, st, "Reprise de matière", |ui| {
            let mut on = r.is_some();
            champs::ligne(ui, st, "Vider", |ui| {
                if champs::coche(ui, st, &mut on, "Ce qu'une grosse fraise a laissé", "Toute la poche").changed() {
                    *r = on.then(|| avant.unwrap_or(d * 2.0));
                }
            });
            if let Some(x) = r {
                champs::ligne(ui, st, "Ø de la fraise précédente", |ui| champs::nombre(ui, x, 0.1, 100.0, "mm"));
                if *x <= d + 1e-6 {
                    champs::alerte(ui, st, "La fraise de ce parcours doit être plus petite que la précédente.");
                }
                champs::note(ui, st, "Ce parcours ne passe que dans les coins et les endroits étroits. La poche doit d'abord être vidée avec la grosse fraise, sur les mêmes contours.");
            }
        });
    }

    /// Surfaçage : débord et sens des lignes.
    fn groupe_surfacage(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, "Surfaçage", |ui| {
            let mut debord = self.tp.overhang.unwrap_or(OVERHANG);
            champs::ligne(ui, st, "Débord autour du brut", |ui| {
                if champs::nombre(ui, &mut debord, 0.0, 100.0, "mm").changed() {
                    self.tp.overhang = Some(debord);
                }
            });
            let mut angle = self.tp.raster.unwrap_or(0.0);
            champs::ligne(ui, st, "Angle des lignes", |ui| {
                if champs::nombre(ui, &mut angle, -90.0, 90.0, "°").changed() {
                    self.tp.raster = Some(angle);
                }
            });
            champs::note(ui, st, "0° : lignes selon X. 90° : lignes selon Y.");
            champs::alerte(ui, st, "La fraise passe sur tout le dessus et déborde : rien ne doit dépasser, ni bride ni vis. Serre la planche par les côtés, avec des cales.");
            champs::note(ui, st, &format!("Les autres parcours comptent leur profondeur depuis l'ancien dessus. Pour qu'ils partent du dessus dressé, refais le zéro Z après le surfaçage, ou ajoute {} mm à leurs profondeurs.", cote(self.tp.depth)));
        });
    }

    /// Hauteurs propres au parcours, sinon celles du projet.
    fn groupe_hauteurs(&mut self, ui: &mut Ui, st: &Style) {
        let haut = self.ctx.degagement.max(1.0);
        champs::groupe(ui, st, "Hauteurs au-dessus du brut", |ui| {
            for (libelle, v, defaut, min) in [("Entre deux zones", &mut self.tp.retract, haut, 0.5), ("Début de la plongée", &mut self.tp.approach, 1.0, 0.1)] {
                champs::ligne(ui, st, libelle, |ui| {
                    let mut propre = v.is_some();
                    if champs::coche(ui, st, &mut propre, "Choisie", &format!("{} mm", cote(defaut))).changed() {
                        *v = propre.then_some(defaut);
                    }
                    if let Some(x) = v {
                        champs::nombre(ui, x, min, haut, "mm");
                    }
                });
            }
            if self.tp.retract.is_some_and(|r| r < haut - 1e-6) {
                champs::note(ui, st, &format!("Le parcours commence et finit toujours à {} mm. Entre ses zones, l'outil passe plus bas : seules les brides déclarées dans le projet sont contrôlées.", cote(haut)));
            }
        });
    }

    fn page_outil(&mut self, ui: &mut Ui, st: &Style) {
        if let Some(c) = &self.conseil {
            champs::note(ui, st, &format!("{} est proposé : {c}.", self.tp.tool.name));
        } else if !self.outil_choisi {
            champs::alerte(ui, st, "Aucun outil de l'atelier ne convient d'office : choisis-en un dans la liste.");
        }
        ui.horizontal(|ui| {
            champs::texte(ui, &mut self.cherche, "nom, diamètre, T12...", 220.0);
            champs::coche(ui, st, &mut self.tout, "Toute la banque", "Outils de l'atelier seulement");
        });
        ui.add_space(4.0);
        let connu = self.ctx.outils.iter().any(|o| o.outil.same(&self.tp.tool));
        if !connu {
            champs::note(ui, st, &format!("Outil actuel, absent de la banque : {}, Ø {} mm.", self.tp.tool.name, cote(self.tp.tool.diameter)));
        }
        let atelier = self.ctx.outils.iter().any(|o| o.atelier || o.retenu);
        let mut pris = None;
        // outils retenus pour la pièce d'abord
        for retenus in [true, false] {
            for (i, o) in self.ctx.outils.iter().enumerate().filter(|(_, o)| o.retenu == retenus) {
                let choisi = o.outil.same(&self.tp.tool);
                let montre = choisi || retenus || self.tout || o.atelier || !atelier;
                if montre && correspond(&o.outil, &self.cherche) && ligne_outil(ui, st, o, choisi).clicked() {
                    pris = Some(i);
                }
            }
        }
        if let Some(i) = pris {
            self.outil_choisi = true;
            self.conseil = None;
            self.prendre(i);
        }
    }

    fn page_coupe(&mut self, ui: &mut Ui, st: &Style) {
        let epaisseur = self.ctx.epaisseur;
        let poche = matches!(self.tp.kind, PathKind::Poche | PathKind::Surfacage | PathKind::Texture) || (self.tp.kind == PathKind::GravureV && !self.tp.keep_middle);
        let origine = self.origine();
        let chanfrein = self.tp.kind == PathKind::Chanfrein;
        if chanfrein {
            self.groupe_chanfrein(ui, st);
            if let Some(d) = self.tp.chamfer_depth() {
                self.tp.depth = d;
            }
        }
        if self.tp.kind.needs_angle() && self.tp.half_angle_tan().is_none() {
            champs::alerte(ui, st, "Cet outil n'a pas d'angle de pointe : choisis une fraise en V ou une pointe à graver, avec son angle.");
        }
        let percage = self.tp.kind == PathKind::Percage;
        if percage && (self.rang.is_none() || self.tp.interpolated()) {
            self.groupe_trou(ui, st);
        }
        champs::groupe(ui, st, "Profondeurs", |ui| {
            if chanfrein {
                champs::note(ui, st, &format!("La pointe descend à {} mm, d'après la largeur du chanfrein et l'angle de la fraise.", cote(self.tp.depth)));
            } else {
                champs::ligne(ui, st, if self.tp.kind == PathKind::GravureV { "Profondeur totale, au plus" } else { "Profondeur totale" }, |ui| {
                    champs::nombre(ui, &mut self.tp.depth, 0.05, 200.0, "mm");
                    if champs::bouton(ui, st, "Tout le brut", false, (self.tp.depth - epaisseur).abs() > 1e-6).clicked() {
                        self.tp.depth = epaisseur;
                    }
                });
                self.ligne_surface(ui, st);
            }
            valeur(ui, st, "Profondeur de passe", &mut self.tp.stepdown, 0.05, 50.0, "mm", origine.as_ref().map(|o| o.stepdown));
            champs::ligne(ui, st, "Départ, sous le dessus", |ui| champs::nombre(ui, &mut self.tp.start_depth, 0.0, 200.0, "mm"));
            self.suivre_cone();
            let (n, h) = (passes(&self.tp), ebauche(&self.tp));
            if percage && self.tp.interpolated() {
                let n = niveaux_ebauche(&self.tp);
                let fin = if self.tp.drill.finish_stock > 0.0 { ", puis une hélice de finition" } else { ", sans finition" };
                champs::note(ui, st, &format!("Trous plus larges que la fraise : {n} niveau(x) d'ébauche{fin}."));
            } else if percage {
                champs::note(ui, st, &format!("{} plongée(s) par trou.", niveaux(&self.tp).len()));
            } else if n == 1 {
                champs::note(ui, st, &format!("1 passe de {} mm.", cote(h)));
            } else {
                champs::note(ui, st, &format!("{n} passes égales de {} mm, pour {} mm.", cote(h / f64::from(n)), cote(h)));
            }
            apercu(ui, st, &self.tp, epaisseur, self.cone.as_ref().filter(|c| c.outil).map(|c| &c.tp));
            if self.tp.start_depth > 0.0 {
                champs::note(ui, st, &format!("L'usinage commence {} mm sous le dessus du brut : un autre parcours doit avoir déjà creusé jusque-là.", cote(self.tp.start_depth)));
            }
            if chanfrein {
                return;
            }
            if self.tp.depth > epaisseur + 1e-6 {
                champs::alerte(ui, st, &format!("{} mm de plus que l'épaisseur du brut : l'outil entre dans le martyr.", cote(self.tp.depth - epaisseur)));
            } else if percage && self.tp.depth > epaisseur - 1e-6 && self.tp.tip() <= 0.0 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Le trou s'arrête au ras du dessous du brut.").size(12.5).color(st.texte));
                    if champs::bouton(ui, st, "Déboucher : 0,2 mm de plus", false, true).clicked() {
                        self.tp.depth = epaisseur + 0.2;
                    }
                });
            }
        });
        champs::groupe(ui, st, "Valeurs de coupe", |ui| {
            match &origine {
                Some(o) => champs::note(ui, st, &format!("Valeurs d'origine : {}.", o.source)),
                None if self.ctx.matiere.is_empty() => champs::alerte(ui, st, "Matière du brut pas choisie (étape Brut) : aucune valeur proposée, celles-ci sont à vérifier."),
                None => champs::alerte(ui, st, &format!("Pas de référence pour cet outil dans « {} » : ces valeurs sont à vérifier.", self.ctx.matiere)),
            }
            let o = origine.as_ref();
            if poche {
                valeur(ui, st, "Écart entre passages", &mut self.tp.stepover, 0.05, 50.0, "mm", o.and_then(|o| o.stepover));
            }
            if self.tp.kind != PathKind::Percage {
                valeur(ui, st, "Avance", &mut self.tp.feed, 10.0, 20_000.0, "mm/min", o.map(|o| o.feed));
            }
            valeur(ui, st, "Plongée", &mut self.tp.plunge, 10.0, 10_000.0, "mm/min", o.map(|o| o.plunge));
            valeur(ui, st, "Rotation", &mut self.tp.rpm, 0.0, 60_000.0, "tr/min", o.map(|o| o.rpm));
        });
        match self.tp.kind {
            PathKind::Surfacage => self.groupe_surfacage(ui, st),
            PathKind::GravureV => self.groupe_vcarve(ui, st),
            PathKind::Texture => self.groupe_texture(ui, st),
            _ => {}
        }
        if self.ctx.eleve {
            return;
        }
        if self.tp.kind == PathKind::Poche {
            self.groupe_reprise(ui, st);
        }
        if self.tp.can_finish() {
            self.groupe_strategie(ui, st);
        }
        if self.tp.can_finish() {
            self.groupe_entree(ui, st);
        }
        if self.tp.kind.has_corners() {
            self.groupe_coins(ui, st);
        }
        if self.tp.kind == PathKind::Percage {
            self.groupe_percage(ui, st);
        }
        self.groupe_hauteurs(ui, st);
    }

    /// Sens, balayage et finitions : réglages absents en mode élève.
    fn groupe_strategie(&mut self, ui: &mut Ui, st: &Style) {
        let poche = self.tp.kind == PathKind::Poche;
        let avance = self.tp.feed;
        champs::groupe(ui, st, "Sens et finitions", |ui| {
            champs::ligne(ui, st, "Sens d'usinage", |ui| champs::coche(ui, st, &mut self.tp.climb, "En avalant", "En opposition"));
            if self.tp.climb {
                champs::note(ui, st, "En avalant, la fraise tire la pièce vers elle : à garder pour une machine sans jeu. L'opposition va mieux à une petite machine peu rigide.");
            }
            if poche {
                let mut lignes = self.tp.raster.is_some();
                champs::ligne(ui, st, "Vider la poche", |ui| {
                    if champs::coche(ui, st, &mut lignes, "En lignes", "En anneaux").changed() {
                        self.tp.raster = lignes.then_some(0.0);
                    }
                    if let Some(a) = &mut self.tp.raster {
                        champs::nombre(ui, a, -90.0, 90.0, "°");
                    }
                });
            }
            let f = &mut self.tp.finish;
            champs::ligne(ui, st, "Ébauche", |ui| champs::coche(ui, st, &mut f.roughing, "Oui", "Déjà faite par un autre parcours"));
            champs::ligne(ui, st, "Laisser sur les flancs", |ui| champs::nombre(ui, &mut f.side_stock, 0.0, 10.0, "mm"));
            finition(ui, st, "Finir les flancs", &mut f.side, &mut f.side_feed, avance);
            champs::ligne(ui, st, "Laisser au fond", |ui| champs::nombre(ui, &mut f.floor_stock, 0.0, 10.0, "mm"));
            finition(ui, st, "Finir le fond", &mut f.floor, &mut f.floor_feed, avance);
            if f.side {
                champs::note(ui, st, "Les flancs sont repris en une seule hauteur, pour ne pas laisser de trace de passe.");
            }
            if !poche && f.floor_stock > 0.0 && !f.floor {
                champs::note(ui, st, &format!("Peau de {} mm au fond : elle retient la pièce sans pont, et se coupe au cutter.", cote(f.floor_stock)));
            } else if (f.side_stock > 0.0 && !f.side) || (f.floor_stock > 0.0 && !f.floor) {
                champs::note(ui, st, "La matière laissée sans finition reste sur la pièce : un autre parcours devra l'enlever.");
            }
            if !f.roughing && !f.side && !f.floor {
                champs::alerte(ui, st, "Ni ébauche ni finition : ce parcours n'usine rien.");
            }
        });
    }

    fn page_ponts(&mut self, ui: &mut Ui, st: &Style) {
        let traverse = self.tp.depth >= self.ctx.epaisseur - 1e-6;
        let t = &mut self.tp.tabs;
        champs::coche(ui, st, &mut t.enabled, "Laisser des ponts", "Sans pont");
        ui.add_space(4.0);
        if t.enabled {
            champs::ligne(ui, st, "Largeur", |ui| champs::nombre(ui, &mut t.width, 0.5, 50.0, "mm"));
            champs::ligne(ui, st, "Hauteur", |ui| champs::nombre(ui, &mut t.height, 0.1, 50.0, "mm"));
            if t.points.is_none() {
                let mut compte = t.count.is_some();
                champs::ligne(ui, st, "Répartition", |ui| {
                    if champs::coche(ui, st, &mut compte, "Nombre choisi, au milieu des côtés", "Selon un espacement").changed() {
                        t.count = compte.then_some(4);
                    }
                });
                if let Some(n) = &mut t.count {
                    champs::ligne(ui, st, "Ponts par contour", |ui| champs::entier(ui, n, 1, 50, ""));
                    champs::note(ui, st, "4 pour commencer. Davantage si la matière est dure ou la passe profonde ; moins si un double face retient aussi la pièce.");
                } else {
                    champs::ligne(ui, st, "Espacement", |ui| champs::nombre(ui, &mut t.spacing, 5.0, 2000.0, "mm"));
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Ponts placés à la main dans la vue 2D.").color(st.texte));
                    if champs::bouton(ui, st, "Replacer tout seuls", false, true).clicked() {
                        t.points = None;
                    }
                });
            }
            champs::note(ui, st, "Dans la vue 2D, parcours choisi : clic sur un contour pour ajouter un pont, glisser pour le déplacer, clic puis Suppr pour l'enlever.");
            if !traverse {
                champs::note(ui, st, "La découpe ne traverse pas le brut : les ponts s'ajoutent au fond qui reste.");
            }
            if t.height < 0.3 {
                champs::alerte(ui, st, &format!("{} mm de haut : un pont aussi mince ne retient presque rien.", cote(t.height)));
            }
        } else if traverse && self.tp.kind == PathKind::ContourExterieur {
            champs::alerte(ui, st, "La pièce sera libre à la dernière passe : elle peut bouger et casser la fraise.");
        }
        // en réglages, la coupe est déjà montrée sous les profondeurs
        if self.rang.is_none() {
            ui.add_space(6.0);
            apercu(ui, st, &self.tp, self.ctx.epaisseur, None);
        }
    }
}

/// Niveaux d'ébauche d'un perçage par interpolation.
fn niveaux_ebauche(tp: &Toolpath) -> usize {
    let span = tp.depth - tp.start_depth;
    if span <= 1e-6 { 0 } else { (span / tp.stepdown.max(0.05) - 1e-6).ceil().max(1.0) as usize }
}

/// Passe de finition : faite ou non, avec son avance.
fn finition(ui: &mut Ui, st: &Style, libelle: &str, faite: &mut bool, avance: &mut Option<f64>, normale: f64) {
    champs::ligne(ui, st, libelle, |ui| {
        champs::coche(ui, st, faite, "Oui", "Non");
        if *faite {
            let mut v = avance.unwrap_or(normale);
            if champs::nombre(ui, &mut v, 10.0, 20_000.0, "mm/min").changed() {
                *avance = Some(v);
            }
        }
    });
}

/// Hauteur enlevée par l'ébauche (mm).
pub(crate) fn ebauche(tp: &Toolpath) -> f64 {
    let fond = if tp.can_finish() { tp.finish.floor_stock.max(0.0) } else { 0.0 };
    (tp.depth - tp.start_depth - fond).max(0.0)
}

/// Nombre de passes en profondeur.
pub(crate) fn passes(tp: &Toolpath) -> u32 {
    let h = ebauche(tp);
    if tp.stepdown > 1e-6 { ((h / tp.stepdown - 1e-6).ceil() as u32).max(1) } else { 1 }
}

/// Réglage avec sa valeur d'origine, et de quoi y revenir quand il a été changé.
#[allow(clippy::too_many_arguments)]
fn valeur(ui: &mut Ui, st: &Style, libelle: &str, v: &mut f64, min: f64, max: f64, unite: &str, origine: Option<f64>) {
    champs::ligne(ui, st, libelle, |ui| {
        champs::nombre(ui, v, min, max, unite);
        let Some(o) = origine else { return };
        if (*v - o).abs() > 1e-6 {
            ui.label(RichText::new(format!("origine : {}", cote(o))).size(12.5).color(st.bleu));
            if ui.link(RichText::new("remettre").size(12.5)).clicked() {
                *v = o;
            }
        }
    });
}

impl Assistant for Parcours {
    fn titre(&self) -> String {
        if self.rang.is_some() {
            return format!("Réglages : {}", self.tp.name);
        }
        // première lettre seulement : « gravure en V » garde son V
        let mut l = self.tp.kind.label().chars();
        format!("Nouveau parcours : {}{}", l.next().map(|c| c.to_lowercase().to_string()).unwrap_or_default(), l.as_str())
    }

    fn icone(&self, p: &Painter, r: Rect, c: Color32) {
        // une fraise au-dessus de sa saignée
        let s = Stroke::new(1.8, c);
        let x = r.center().x;
        p.line_segment([pos2(x, r.top()), pos2(x, r.center().y + 2.0)], Stroke::new(4.0, c));
        p.line_segment([pos2(r.left(), r.center().y), pos2(x - 5.0, r.center().y)], s);
        p.line_segment([pos2(x - 5.0, r.center().y), pos2(x - 5.0, r.bottom() - 2.0)], s);
        p.line_segment([pos2(x - 5.0, r.bottom() - 2.0), pos2(x + 5.0, r.bottom() - 2.0)], s);
        p.line_segment([pos2(x + 5.0, r.bottom() - 2.0), pos2(x + 5.0, r.center().y)], s);
        p.line_segment([pos2(x + 5.0, r.center().y), pos2(r.right(), r.center().y)], s);
    }

    fn etapes(&self) -> Vec<Etape> {
        let creation = self.rang.is_none();
        vec![
            Etape::new("reglages", "Réglages du parcours", !creation),
            Etape::new("contours", "Contours", creation && self.tp.kind != PathKind::Surfacage),
            Etape::new("outil", "Outil", creation),
            Etape::new("coupe", "Coupe", creation),
            Etape::new("ponts", "Ponts d'attache", creation && self.decoupe()),
        ]
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "contours" => "Coche les calques à usiner : un calque = un contour.",
            "outil" => "L'outil proposé peut être remplacé par un autre de la liste.",
            "coupe" => "Les valeurs viennent de la banque d'outils ; tu peux les changer, l'origine reste affichée.",
            "ponts" => "Un peu de matière laissée au fond retient la pièce jusqu'à la fin.",
            _ => "Les changements sont pris en compte à l'enregistrement ; Annuler les abandonne.",
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        match etape {
            "contours" => {
                champs::ligne(ui, st, "Nom du parcours", |ui| champs::texte(ui, &mut self.tp.name, "nom", 260.0));
                ui.add_space(6.0);
                self.page_contours(ui, st);
            }
            "outil" => {
                if self.tp.kind == PathKind::Surfacage {
                    champs::ligne(ui, st, "Nom du parcours", |ui| champs::texte(ui, &mut self.tp.name, "nom", 260.0));
                    ui.add_space(6.0);
                }
                self.page_outil(ui, st);
            }
            "coupe" => self.page_coupe(ui, st),
            "ponts" => self.page_ponts(ui, st),
            _ => {
                champs::ligne(ui, st, "Nom du parcours", |ui| champs::texte(ui, &mut self.tp.name, "nom", 260.0));
                champs::ligne(ui, st, "Type", |ui| {
                    egui::ComboBox::from_id_salt("parcours-type").width(200.0).selected_text(self.tp.kind.label()).show_ui(ui, |ui| {
                        for k in PathKind::ALL {
                            ui.selectable_value(&mut self.tp.kind, k, k.label());
                        }
                    });
                });
                ui.add_space(4.0);
                if self.tp.kind != PathKind::Surfacage {
                    champs::groupe(ui, st, "Contours", |ui| self.page_contours(ui, st));
                }
                self.page_coupe(ui, st);
                if self.decoupe() {
                    champs::groupe(ui, st, "Ponts d'attache", |ui| self.page_ponts(ui, st));
                }
                champs::groupe(ui, st, "Outil", |ui| self.page_outil(ui, st));
            }
        }
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        let page = etape == "reglages";
        if (page || etape == "contours") && self.tp.layers.is_empty() && self.tp.kind != PathKind::Surfacage {
            return Some("Choisir au moins un calque".to_owned());
        }
        if (page || etape == "outil") && self.tp.tool.diameter <= 0.0 {
            return Some("Choisir un outil".to_owned());
        }
        if etape == "outil" && !self.outil_choisi && self.conseil.is_none() {
            return Some("Choisir un outil".to_owned());
        }
        if (page || etape == "coupe") && self.tp.start_depth >= self.tp.depth - 1e-6 {
            return Some("La profondeur totale doit dépasser celle de départ".to_owned());
        }
        if etape == "coupe" && self.tp.kind == PathKind::Percage && self.cone.as_ref().is_some_and(|c| !c.outil) {
            return Some("Pas de fraise conique pour cette fraisure".to_owned());
        }
        None
    }

    fn aide(&self, etape: &str) -> Aide {
        crate::aide(
            match etape {
                "contours" => "Contour extérieur : la pièce garde ses cotes, la fraise passe autour. Contour intérieur : elle passe dedans. Poche : tout l'intérieur est vidé. Gravure en V : la profondeur suit la largeur des formes.",
                "outil" => "Une grosse fraise casse moins et va plus vite ; une petite entre dans les coins. Garder le même outil évite un changement et une prise de zéro.",
                "coupe" => "La profondeur de départ sert à graver au fond d'une poche, ou à reprendre là où un autre parcours s'est arrêté.",
                "ponts" => "4 mm de large et 2 mm de haut conviennent à la plupart des bois. On coupe les ponts ensuite, à la scie ou au ciseau.",
                _ => "Outil, profondeurs, vitesses et ponts de ce parcours. Une valeur changée affiche son origine, avec de quoi y revenir.",
            },
            &self.ctx.aide,
        )
    }

    fn libelle_fin(&self) -> String {
        if self.rang.is_some() { "Enregistrer".to_owned() } else { "Créer le parcours".to_owned() }
    }

    fn terminer(&mut self) -> Result<(), String> {
        let nom = self.tp.name.trim();
        self.tp.name = if nom.is_empty() { self.tp.kind.label().to_owned() } else { nom.to_owned() };
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        match (self.rang, self.tp.kind) {
            (Some(_), _) => vec2(760.0, 640.0),
            // le type de trou, les profondeurs et la vue en coupe d'un seul coup d'œil
            (None, PathKind::Percage) => vec2(940.0, 800.0),
            (None, _) => vec2(940.0, 620.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outils::{Calque, OutilDispo};
    use makercraft_mkc::PathTool;

    fn contexte() -> Contexte {
        let outil = |d: f64, feed: f64| OutilDispo {
            outil: PathTool { name: format!("Ø{d}"), diameter: d, ..PathTool::default() },
            atelier: true,
            coupe: Some(Coupe { stepdown: d / 4.0, stepover: Some(d / 2.0), feed, plunge: feed / 3.0, rpm: 10_000.0, source: "essai".into() }),
            ..OutilDispo::default()
        };
        Contexte {
            epaisseur: 5.0,
            matiere: "bois tendre".into(),
            calques: vec![
                Calque { nom: "Grand".into(), fermes: 1, largeur_min: Some(50.0), ..Calque::default() },
                Calque { nom: "Petit".into(), fermes: 1, largeur_min: Some(4.0), ..Calque::default() },
            ],
            outils: vec![outil(6.0, 900.0), outil(3.0, 600.0)],
            eleve: false,
            degagement: 5.0,
            aide: None,
        }
    }

    #[test]
    fn the_wizard_proposes_a_tool_and_its_speeds() {
        let mut a = Parcours::nouveau(Toolpath { kind: PathKind::Poche, layers: vec!["Grand".into()], depth: 2.0, ..Toolpath::default() }, contexte());
        assert_eq!((a.tp.tool.diameter, a.tp.feed, a.tp.stepover), (6.0, 900.0, 3.0));
        // contour plus étroit : la proposition suit
        a.tp.layers = vec!["Petit".into()];
        a.proposer_outil();
        assert_eq!((a.tp.tool.diameter, a.tp.feed), (3.0, 600.0));
        // pas de ponts sur une poche
        assert!(!a.etapes().iter().any(|e| e.id == "ponts" && e.active));
        assert_eq!(a.bloque("coupe"), None);
        a.tp.start_depth = 2.0;
        assert!(a.bloque("coupe").is_some());
    }

    /// Un clic de souris ne compte qu'une fois : « Suivant » avance d'une seule étape, même quand
    /// le bouton suivant prend sa place sous le pointeur.
    #[test]
    fn one_click_moves_one_step() {
        use eframe::egui::{Context, Event, FontDefinitions, FontFamily, Modifiers, PointerButton, Pos2, RawInput, accesskit, pos2};
        use makercraft_assistant_ui::{Fenetre, Issue, ModeFond, Reglages};
        let ctx = Context::default();
        let mut polices = FontDefinitions::default();
        let normale = polices.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        polices.families.insert(FontFamily::Name("bold".into()), normale);
        ctx.set_fonts(polices);
        ctx.enable_accesskit();
        let reglages = Reglages { fond: ModeFond::Voile, ..Reglages::default() };
        let mut a = Parcours::nouveau(Toolpath { name: "Découpe".into(), ..Toolpath::default() }, contexte());
        let mut f = Fenetre::new("essai");
        let mut t = 0.0;
        // une image de l'assistant ; rend le centre des éléments nommés
        let mut image = |a: &mut Parcours, f: &mut Fenetre, events: Vec<Event>| {
            t += 0.02;
            let mut fini = false;
            let entree = RawInput { screen_rect: Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))), time: Some(t), events, ..RawInput::default() };
            let mut o = ctx.run_ui(entree, |ui| fini |= matches!(f.show(ui.ctx(), a, &Style::SOMBRE, &reglages), Issue::Termine));
            o.textures_delta.clear();
            let noms: Vec<(String, Pos2)> = o
                .platform_output
                .accesskit_update
                .iter()
                .flat_map(|u| &u.nodes)
                .filter(|(_, n)| matches!(n.role(), accesskit::Role::Button | accesskit::Role::CheckBox))
                .filter_map(|(_, n)| Some((n.label()?.to_owned(), n.bounds().map(|b| pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))?)))
                .collect();
            (fini, noms)
        };
        let mut cliquer = |a: &mut Parcours, f: &mut Fenetre, nom: &str| {
            let mut noms = Vec::new();
            for _ in 0..30 {
                noms = image(a, f, Vec::new()).1;
            }
            let p = noms.iter().find(|(n, _)| n == nom).unwrap_or_else(|| panic!("{nom} : {noms:?}")).1;
            let bouton = |pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
            let mut fini = image(a, f, vec![Event::PointerMoved(p)]).0;
            fini |= image(a, f, vec![bouton(true)]).0;
            fini |= image(a, f, vec![bouton(false)]).0;
            for _ in 0..5 {
                fini |= image(a, f, Vec::new()).0;
            }
            fini
        };
        cliquer(&mut a, &mut f, "Petit");
        assert_eq!(a.tp.layers, ["Petit"]);
        for etape in ["outil", "coupe", "ponts"] {
            assert!(!cliquer(&mut a, &mut f, "Suivant"));
            assert_eq!(f.etape(), etape);
        }
        assert!(cliquer(&mut a, &mut f, "Créer le parcours"));
    }

    /// Essai t325 : une seule fraise droite Ø2, le trou fraisé se choisit à l'étape Coupe et
    /// reste un seul parcours, sans fraise conique.
    #[test]
    fn a_flat_end_mill_offers_the_countersunk_hole() {
        use eframe::egui::{Context, Event, FontDefinitions, FontFamily, Modifiers, PointerButton, Pos2, RawInput, pos2};
        use makercraft_assistant_ui::{Fenetre, Issue, ModeFond, Reglages};
        let ctx = Context::default();
        let mut polices = FontDefinitions::default();
        let normale = polices.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        polices.families.insert(FontFamily::Name("bold".into()), normale);
        ctx.set_fonts(polices);
        ctx.enable_accesskit();
        let reglages = Reglages { fond: ModeFond::Voile, ..Reglages::default() };
        let mut c = contexte();
        c.outils = vec![OutilDispo { outil: PathTool { name: "Plate 2 dents".into(), kind: "flat".into(), diameter: 2.0, flutes: 2, ..PathTool::default() }, atelier: true, ..OutilDispo::default() }];
        c.calques[1].cercle = Some(3.4);
        c.calques[1].trous = vec![(3.4, 4)];
        let mut a = Parcours::nouveau(Toolpath { kind: PathKind::Percage, name: "Trous".into(), layers: vec!["Petit".into()], depth: 3.2, ..Toolpath::default() }, c);
        assert_eq!((a.tp.tool.diameter, a.tp.interpolated()), (2.0, true));
        let mut f = Fenetre::new("essai");
        let mut t = 0.0;
        let mut image = |a: &mut Parcours, f: &mut Fenetre, events: Vec<Event>| {
            t += 0.02;
            let mut fini = false;
            let entree = RawInput { screen_rect: Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))), time: Some(t), events, ..RawInput::default() };
            let mut o = ctx.run_ui(entree, |ui| fini |= matches!(f.show(ui.ctx(), a, &Style::SOMBRE, &reglages), Issue::Termine));
            o.textures_delta.clear();
            let noms: Vec<(String, Pos2)> = o
                .platform_output
                .accesskit_update
                .iter()
                .flat_map(|u| &u.nodes)
                .filter_map(|(_, n)| Some((n.label()?.to_owned(), n.bounds().map(|b| pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))?)))
                .collect();
            (fini, noms)
        };
        let mut cliquer = |a: &mut Parcours, f: &mut Fenetre, nom: &str| {
            let mut noms = Vec::new();
            for _ in 0..30 {
                noms = image(a, f, Vec::new()).1;
            }
            let p = noms.iter().find(|(n, _)| n == nom).unwrap_or_else(|| panic!("{nom} : {noms:?}")).1;
            let bouton = |pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
            let mut fini = image(a, f, vec![Event::PointerMoved(p)]).0;
            fini |= image(a, f, vec![bouton(true)]).0;
            fini |= image(a, f, vec![bouton(false)]).0;
            for _ in 0..5 {
                fini |= image(a, f, Vec::new()).0;
            }
            fini
        };
        while f.etape() != "coupe" {
            assert!(!cliquer(&mut a, &mut f, "Suivant"), "{}", f.etape());
        }
        cliquer(&mut a, &mut f, "Fraisé, pour une vis à tête conique");
        let cs = a.tp.drill.countersink.unwrap_or_else(|| panic!("pas de fraisure"));
        assert!((cs.diameter - 6.8).abs() < 1e-9 && (cs.angle - 90.0).abs() < 1e-9, "{cs:?}");
        assert_eq!(a.bloque("coupe"), None);
        assert!(a.fraisure().is_none(), "un seul parcours");
    }

    #[test]
    fn a_countersunk_hole_gives_two_paths() {
        let mut ctx = contexte();
        let cone = |d: f64, angle: f64| OutilDispo { outil: PathTool { name: format!("V{angle}"), kind: "vbit".into(), diameter: d, angle, ..PathTool::default() }, atelier: true, ..OutilDispo::default() };
        // la fraise de l'atelier, plus grosse que le conseil de la machine, reste permise
        let grosse = OutilDispo { souci: Some("trop gros pour la broche".into()), gros: true, ..cone(10.0, 90.0) };
        ctx.outils.extend([cone(3.175, 60.0), OutilDispo { atelier: false, souci: grosse.souci.clone(), gros: true, ..cone(12.7, 90.0) }, grosse]);
        ctx.calques[1].cercle = Some(3.2);
        let mut a = Parcours::nouveau(Toolpath { kind: PathKind::Percage, name: "FHC".into(), layers: vec!["Petit".into()], ..Toolpath::default() }, ctx);
        assert_eq!((a.tp.tool.diameter, a.fraisure()), (3.0, None));
        a.cone = Some(Cone { surface: 6.5, tp: Toolpath { kind: PathKind::Percage, ..Toolpath::default() }, outil: false });
        a.suivre_cone();
        let f = a.fraisure().unwrap_or_else(|| panic!("fraisure"));
        assert_eq!((f.tool.diameter, f.name.as_str(), &f.layers), (10.0, "FHC - fraisure", &a.tp.layers));
        assert!((f.depth - 3.25).abs() < 1e-9, "{}", f.depth);
        // trop large pour les fraises connues : l'assistant s'arrête là
        if let Some(c) = &mut a.cone {
            c.surface = 12.0;
        }
        a.suivre_cone();
        assert!(a.fraisure().is_none() && a.bloque("coupe").is_some());
    }

    #[test]
    fn existing_settings_are_kept_as_they_are() {
        let tp = Toolpath { layers: vec!["Grand".into()], feed: 123.0, ..Toolpath::default() };
        let a = Parcours::reglages(tp.clone(), 0, contexte());
        assert_eq!(a.tp, tp);
        assert_eq!(a.etapes().iter().filter(|e| e.active).count(), 1);
    }

    #[test]
    fn unknown_layers_are_dropped_and_passes_counted() {
        let a = Parcours::nouveau(Toolpath { layers: vec!["Effacé".into()], ..Toolpath::default() }, contexte());
        assert!(a.tp.layers.is_empty() && a.bloque("contours").is_some());
        assert_eq!(passes(&Toolpath { depth: 5.0, start_depth: 2.0, stepdown: 1.0, ..Toolpath::default() }), 3);
    }
}
