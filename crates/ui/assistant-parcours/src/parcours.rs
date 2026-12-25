//! Création d'un parcours pas à pas (contours, outil, coupe, ponts), et réglages d'un parcours
//! existant sur une seule page.

use makercraft_langue::unites;
use eframe::egui::{self, Color32, Painter, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2};
use makercraft_langue::{t, tc, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_mkc::{EdgeSide, EntryKind, OVERHANG, PathKind, ReliefKind, TabSettings, Toolpath};

use crate::bibliotheque::correspond;

mod complements;
mod percage;
mod plan;
mod types;

use crate::outils::{Contexte, Coupe, cote, ligne_outil, proposer};
pub use complements::ProfilPercage;
use percage::TypeTrou;
pub use types::{cartes_types, profondeur_usuelle};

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
    /// Perçage : type de trou choisi à la première étape.
    trou: TypeTrou,
    /// Rang de la fraisure liée, quand on modifie un trou fait par deux outils.
    rang_cone: Option<usize>,
    /// Trou fraisé, chanfreiné ou lamé : méthode choisie, une seule fraise droite qui tourne
    /// dans le trou plutôt que les outils dédiés.
    une_fraise: bool,
    /// Angle de fraisure saisi à la main plutôt que pris dans la liste.
    angle_libre: bool,
    /// Pointage avant, ébavurage après, profils, perçage profond (t306 à t309, t331).
    plus: complements::Complements,
    /// Aperçu du perçage en relief plutôt qu'en coupe cotée.
    relief: bool,
    /// Un double face tient aussi la pièce : moins de ponts conseillés.
    double_face: bool,
    /// Les ponts prennent la taille conseillée tant que personne n'y a touché.
    ponts_suivis: bool,
}

/// Second outil d'un trou : la fraisure (ou le chanfrein) à la fraise conique, ou le lamage à la
/// fraise à lamer ; diamètre voulu en surface, et le parcours qui le fait.
struct Cone {
    surface: f64,
    tp: Toolpath,
    /// Un outil convenable a été trouvé.
    outil: bool,
    /// Lamage (outil droit du diamètre du lamage) plutôt que fraisure.
    lamage: bool,
    /// Profondeur du lamage sous le départ (mm).
    prof: f64,
}

impl Cone {
    fn nouveau(surface: f64, lamage: bool, prof: f64) -> Self {
        Self { surface, tp: Toolpath { kind: PathKind::Percage, ..Toolpath::default() }, outil: false, lamage, prof }
    }
}

impl Parcours {
    /// Nouveau parcours : `tp` porte le type, le nom, le calque courant et les ponts de la machine.
    pub fn nouveau(tp: Toolpath, ctx: Contexte) -> Self {
        let mut a = Self {
            tp,
            rang: None,
            ctx,
            conseil: None,
            outil_choisi: false,
            tout: false,
            cherche: String::new(),
            cone: None,
            trou: TypeTrou::Simple,
            rang_cone: None,
            une_fraise: false,
            angle_libre: false,
            plus: complements::Complements::default(),
            relief: false,
            double_face: false,
            ponts_suivis: false,
        };
        // un seul calque à usiner : il est choisi d'office
        a.tp.layers.retain(|l| a.ctx.calques.iter().any(|c| c.nom == *l));
        if a.tp.layers.is_empty()
            && let [seul] = a.ctx.calques.as_slice()
        {
            a.tp.layers.push(seul.nom.clone());
        }
        // un perçage part du seul contour qui porte des cercles, quel que soit le contour courant
        if a.tp.kind == PathKind::Percage {
            let rond = |c: &&crate::outils::Calque| !c.trous.is_empty() || c.cercle.is_some();
            let ronds: Vec<String> = a.ctx.calques.iter().filter(rond).map(|c| c.nom.clone()).collect();
            if let [seul] = ronds.as_slice()
                && !a.tp.layers.contains(seul)
            {
                a.tp.layers = vec![seul.clone()];
            }
        }
        a.proposer_outil();
        a.ponts_suivis = a.tp.tabs.enabled && a.tp.tabs.points.is_none();
        a.suivre_conseil();
        a
    }

    /// Parcours tiré d'un modèle : son outil et ses valeurs de coupe sont gardés.
    pub fn nouveau_modele(tp: Toolpath, ctx: Contexte) -> Self {
        let garde = tp.clone();
        let mut a = Self::nouveau(tp, ctx);
        a.tp = Toolpath { layers: std::mem::take(&mut a.tp.layers), ..garde };
        (a.outil_choisi, a.conseil, a.ponts_suivis) = (true, None, false);
        a
    }

    /// Un outil a été trouvé pour ce parcours.
    pub fn outil_propose(&self) -> bool {
        self.conseil.is_some()
    }

    /// Détourage en un clic (t281) : le parcours arrive réglé (contour traversant, finition à la
    /// cote), avec les ponts conseillés pour la plaque et l'outil proposé.
    pub fn detourage(tp: Toolpath, ctx: Contexte) -> Self {
        let mut a = Self::nouveau(tp, ctx);
        (a.tp.tabs.enabled, a.ponts_suivis) = (true, true);
        a.suivre_conseil();
        a
    }

    /// Réglages du parcours de rang `rang`.
    pub fn reglages(tp: Toolpath, rang: usize, ctx: Contexte) -> Self {
        let mut a = Self {
            tp,
            rang: Some(rang),
            ctx,
            conseil: None,
            outil_choisi: true,
            tout: false,
            cherche: String::new(),
            cone: None,
            trou: TypeTrou::Simple,
            rang_cone: None,
            une_fraise: false,
            angle_libre: false,
            plus: complements::Complements::default(),
            relief: false,
            double_face: false,
            ponts_suivis: false,
        };
        a.trou = TypeTrou::de(&a.tp, false);
        a.une_fraise = a.tp.interpolated();
        a
    }

    /// Réglages d'un perçage fait par deux outils : `cone` est la fraisure liée et son rang.
    /// L'assistant reprend alors les étapes de la création, pour les deux parcours ensemble.
    pub fn avec_fraisure(mut self, rang: usize, cone: Toolpath) -> Self {
        let lamage = matches!(cone.tool.kind.as_str(), "flat" | "counterbore");
        let surface =
            if lamage { cone.tool.diameter } else { cone.half_angle_tan().map_or(cone.tool.diameter, |t| 2.0 * (cone.depth - cone.start_depth) * t) };
        let prof = (cone.depth - cone.start_depth).max(0.0);
        self.cone = Some(Cone { surface: (surface * 100.0).round() / 100.0, tp: cone, outil: true, lamage, prof });
        self.rang_cone = Some(rang);
        self.trou = match self.tp.drill.hole {
            makercraft_mkc::HoleKind::Chanfrein => TypeTrou::Chanfrein,
            _ if lamage => TypeTrou::Lame,
            _ => TypeTrou::Fraise,
        };
        self
    }

    /// Rang de la fraisure liée, réglée avec ce perçage.
    pub fn rang_fraisure(&self) -> Option<usize> {
        self.rang_cone
    }

    /// Outil proposé d'après le type et les calques, tant que l'utilisateur n'a pas choisi.
    fn proposer_outil(&mut self) {
        if self.outil_choisi {
            return;
        }
        let choix = if self.tp.kind == PathKind::Percage {
            self.proposer_trou()
        } else {
            match self.tp.kind {
                PathKind::Relief3d => crate::outils::proposer_relief(self.tp.carve.finish, &self.ctx),
                k => proposer(k, &self.ctx, &self.tp.layers, self.tp.drill.only),
            }
        };
        match choix {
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
    /// diamètre en surface, et la page le dit. Celle que la broche fait tourner trop vite passe en
    /// dernier.
    fn fraises_coniques(&self, surface: f64) -> Vec<usize> {
        let convient = |o: &crate::outils::OutilDispo| {
            let t = &o.outil;
            matches!(t.kind.as_str(), "vbit" | "engraver")
                && (60.0..=120.0).contains(&t.angle)
                && t.diameter >= surface - 1e-6
                && (o.souci.is_none() || ((o.gros || o.lent) && (o.atelier || o.retenu)))
        };
        let mut v: Vec<usize> = (0..self.ctx.outils.len()).filter(|i| convient(&self.ctx.outils[*i])).collect();
        v.sort_by(|a, b| {
            let (a, b) = (&self.ctx.outils[*a], &self.ctx.outils[*b]);
            let ecart = |t: &makercraft_mkc::PathTool| (t.angle - 90.0).abs();
            (a.lent.cmp(&b.lent))
                .then(ecart(&a.outil).total_cmp(&ecart(&b.outil)))
                .then((!a.retenu, !a.atelier, !a.utilise).cmp(&(!b.retenu, !b.atelier, !b.utilise)))
                .then(a.outil.diameter.total_cmp(&b.outil.diameter))
        });
        v
    }

    /// Fraises à lamer (ou fraises droites) au diamètre du lamage, à 0,1 mm près.
    fn fraises_a_lamer(&self, surface: f64) -> Vec<usize> {
        let convient = |o: &crate::outils::OutilDispo| {
            matches!(o.outil.kind.as_str(), "counterbore" | "flat") && (o.outil.diameter - surface).abs() <= 0.1 + 1e-9 && o.souci.is_none()
        };
        let mut v: Vec<usize> = (0..self.ctx.outils.len()).filter(|i| convient(&self.ctx.outils[*i])).collect();
        v.sort_by(|a, b| {
            let (a, b) = (&self.ctx.outils[*a], &self.ctx.outils[*b]);
            let lamer = |o: &crate::outils::OutilDispo| o.outil.kind != "counterbore";
            lamer(a)
                .cmp(&lamer(b))
                .then((!a.retenu, !a.atelier, !a.utilise).cmp(&(!b.retenu, !b.atelier, !b.utilise)))
                .then((a.outil.diameter - surface).abs().total_cmp(&(b.outil.diameter - surface).abs()))
        });
        v
    }

    /// Outils possibles pour le second outil du trou.
    fn seconds_outils(&self, c: &Cone) -> Vec<usize> {
        if c.lamage { self.fraises_a_lamer(c.surface) } else { self.fraises_coniques(c.surface) }
    }

    /// Met la fraisure d'accord avec le trou : mêmes contours, profondeur tirée du diamètre.
    fn suivre_cone(&mut self) {
        let Some(mut c) = self.cone.take() else { return };
        if self.tp.kind != PathKind::Percage {
            return;
        }
        let possibles = self.seconds_outils(&c);
        let gardee = c.outil && possibles.iter().any(|i| self.ctx.outils[*i].outil.same(&c.tp.tool));
        if !gardee {
            c.outil = false;
            if let Some(i) = possibles.first() {
                self.monter_cone(&mut c, *i);
            }
        }
        c.tp.layers.clone_from(&self.tp.layers);
        c.tp.drill.only = self.tp.drill.only;
        c.tp.drill.hole = self.tp.drill.hole;
        c.tp.start_depth = self.tp.start_depth;
        if c.lamage {
            c.tp.name = tf!("{} - lamage", self.tp.name.trim());
            c.tp.depth = c.tp.start_depth + c.prof.max(0.05);
        } else {
            c.tp.name = tf!("{} - fraisure", self.tp.name.trim());
            if let Some(t) = c.tp.half_angle_tan() {
                c.tp.depth = c.tp.start_depth + c.surface / 2.0 / t;
            }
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

    fn decoupe(&self) -> bool {
        self.tp.kind.is_cutout()
    }

    fn page_contours(&mut self, ui: &mut Ui, st: &Style) {
        if self.ctx.calques.is_empty() {
            champs::alerte(ui, st, t!("Le dessin est vide : trace d'abord un contour à l'étape Dessin."));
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
                let mut d = tf!("{} fermé(s)", c.fermes);
                if c.ouverts > 0 {
                    d.push_str(&tf!(", {} ouvert(s)", c.ouverts));
                }
                match (c.cercle, c.largeur_min) {
                    (Some(x), _) => d.push_str(&tf!(", trous de Ø {} mm", cote(x))),
                    (None, Some(l)) => d.push_str(&tf!(", le plus étroit fait {l:.1} mm")),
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
            champs::note(ui, st, t!("Les tracés ouverts sont suivis à la profondeur choisie. Dans les formes fermées, la profondeur suit la largeur."));
        } else if ouverts > 0 && !matches!(self.tp.kind, PathKind::SurLeTrait | PathKind::Gravure) {
            champs::alerte(ui, st, t!("Les tracés ouverts seront ignorés : ce type de parcours demande des contours fermés."));
        } else if fermes == 0 && ouverts == 0 && !self.tp.layers.is_empty() {
            champs::alerte(ui, st, t!("Les calques choisis sont vides."));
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
            None => t!("tous").to_owned(),
            Some(d) => tf!("Ø {} mm ({})", cote(d), trous.iter().find(|t| (t.0 - d).abs() < 0.03).map_or(0, |t| t.1)),
        };
        let avant = self.tp.drill.only;
        ui.add_space(6.0);
        champs::ligne(ui, st, t!("Cercles à percer"), |ui| {
            egui::ComboBox::from_id_salt("parcours-trous").width(200.0).selected_text(nom(avant)).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.tp.drill.only, None, nom(None));
                for t in &trous {
                    ui.selectable_value(&mut self.tp.drill.only, Some(t.0), nom(Some(t.0)));
                }
            });
        });
        self.tp.drill.only != avant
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
        champs::groupe(ui, st, t!("Entrée et sortie"), |ui| {
            champs::ligne(ui, st, t!("Entrée"), |ui| {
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
                    EntryKind::Plongee => {
                        t!("La fraise descend tout droit. Une fraise plate bon marché coupe mal au centre : préfère l'hélice ou la rampe.")
                    }
                    EntryKind::Arc => t!("La fraise plonge dans la chute, à côté de la pièce, puis rejoint le contour en quart de cercle."),
                    EntryKind::Helice => t!("La fraise descend en tournant, dans la chute ou au milieu de la poche."),
                    EntryKind::Rampe => t!("La fraise descend en avançant le long du trajet. Aucune place n'est nécessaire à côté."),
                },
            );
            if matches!(l.entry, EntryKind::Helice | EntryKind::Rampe) {
                champs::ligne(ui, st, t!("Pente"), |ui| champs::nombre(ui, &mut l.angle, 0.5, 45.0, "°"));
            }
            if !matches!(kind, PathKind::SurLeTrait) {
                champs::ligne(ui, st, if kind == PathKind::Poche { t!("Sortie des flancs") } else { t!("Sortie") }, |ui| {
                    champs::coche(ui, st, &mut l.exit, t!("En arc tangent"), t!("Sur place"))
                });
            }
            if l.exit || matches!(l.entry, EntryKind::Arc | EntryKind::Helice) {
                let mut r = l.radius.unwrap_or(outil);
                champs::ligne(ui, st, t!("Rayon de l'arc"), |ui| {
                    if champs::nombre(ui, &mut r, 0.2, 50.0, "mm").changed() {
                        l.radius = Some(r);
                    }
                });
                champs::note(ui, st, t!("L'arc est réduit ou déplacé s'il touchait une pièce voisine. Sans place du tout, la fraise descend en rampe."));
            }
            champs::ligne(ui, st, t!("Recouvrement"), |ui| champs::nombre(ui, &mut l.overlap, 0.0, 50.0, "mm"));
            if kind != PathKind::Poche {
                champs::note(ui, st, t!("« Points de départ », dans le ruban, montre où la fraise entre et permet de déplacer ces points."));
            }
        });
    }

    /// Dégagements d'angle, les mêmes partout ; le dessin permet de les régler coin par coin.
    fn groupe_coins(&mut self, ui: &mut Ui, st: &Style) {
        let r = &mut self.tp.relief;
        champs::groupe(ui, st, t!("Coins rentrants"), |ui| {
            champs::ligne(ui, st, t!("Dégagement"), |ui| {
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
                    ReliefKind::Aucun => t!("La fraise laisse un arrondi dans chaque coin : un tenon à angle vif n'y entrera pas."),
                    ReliefKind::Diagonal => t!("La fraise avance vers le coin en biais et entame un peu les deux parois."),
                    ReliefKind::Horizontal => t!("La fraise entre dans la paroi gauche ou droite. L'autre paroi reste intacte."),
                    ReliefKind::Vertical => t!("La fraise entre dans la paroi haute ou basse. L'autre paroi reste intacte."),
                },
            );
            if !r.corners.is_empty() {
                champs::ligne(ui, st, t!("Coins réglés à part"), |ui| {
                    ui.label(format!("{}", r.corners.len()));
                    if champs::bouton(ui, st, t!("Tous pareils"), false, true).clicked() {
                        r.corners.clear();
                    }
                });
            }
            champs::note(ui, st, t!("« Dégagements », dans le ruban, montre les coins concernés et permet de les régler un par un."));
        });
    }

    /// Gravure en V : milieu des formes larges.
    fn groupe_vcarve(&mut self, ui: &mut Ui, st: &Style) {
        let Some(tan) = self.tp.half_angle_tan() else { return };
        let portee = ((self.tp.depth - self.tp.start_depth).max(0.0) * tan).min(self.tp.tool.diameter / 2.0);
        champs::groupe(ui, st, t!("Gravure en V"), |ui| {
            champs::note(
                ui,
                st,
                &tf!(
                    "Avec cette fraise et cette profondeur, un trait de {} mm de large au plus est gravé jusqu'à son milieu. Au-delà, le fond est plat.",
                    cote(portee * 2.0)
                ),
            );
            let mut vider = !self.tp.keep_middle;
            champs::ligne(ui, st, t!("Milieu des formes larges"), |ui| {
                if champs::coche(ui, st, &mut vider, t!("Vidé à la pointe"), t!("Laissé en relief")).changed() {
                    self.tp.keep_middle = !vider;
                }
            });
            if vider {
                champs::note(
                    ui,
                    st,
                    t!("Vider à la pointe est long et laisse de fines stries. L'écart entre passages doit rester petit, autour de 0,2 à 0,5 mm."),
                );
            } else {
                champs::note(
                    ui,
                    st,
                    &tf!(
                        "Pour un fond net, ajoute avant ce parcours une poche de même profondeur avec une fraise droite, en laissant {} mm sur les flancs.",
                        cote(portee)
                    ),
                );
            }
        });
    }

    /// Chanfrein : largeur, pointe et côté.
    fn groupe_chanfrein(&mut self, ui: &mut Ui, st: &Style) {
        let tan = self.tp.half_angle_tan();
        let rayon = self.tp.tool.diameter / 2.0;
        let c = &mut self.tp.chamfer;
        champs::groupe(ui, st, t!("Chanfrein"), |ui| {
            champs::ligne(ui, st, t!("Largeur, vue de dessus"), |ui| champs::nombre(ui, &mut c.width, 0.05, 30.0, "mm"));
            champs::ligne(ui, st, t!("Pointe sous l'arête"), |ui| champs::nombre(ui, &mut c.tip, 0.0, 20.0, "mm"));
            champs::ligne(ui, st, t!("Arête"), |ui| {
                egui::ComboBox::from_id_salt("parcours-arete").width(220.0).selected_text(c.side.label()).show_ui(ui, |ui| {
                    for k in EdgeSide::ALL {
                        ui.selectable_value(&mut c.side, k, k.label());
                    }
                });
            });
            champs::note(ui, st, t!("La pointe d'une fraise en V coupe mal : la descendre un peu plus bas fait travailler le flanc."));
            if let Some(t) = tan
                && c.width + c.tip * t > rayon + 1e-6
            {
                champs::alerte(
                    ui,
                    st,
                    &tf!("Trop large pour cette fraise : {} mm au plus avec cette descente de pointe.", cote((rayon - c.tip * t).max(0.0))),
                );
            }
        });
    }

    /// Relief 3D : ébauche ou finition, et ce qu'elles laissent.
    fn groupe_relief(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, t!("Relief"), |ui| {
            champs::ligne(ui, st, t!("Passe"), |ui| champs::coche(ui, st, &mut self.tp.carve.finish, t!("Finition en balayage"), t!("Ébauche par niveaux")));
            if !self.tp.carve.finish {
                champs::ligne(ui, st, t!("Matière laissée"), |ui| champs::nombre(ui, &mut self.tp.carve.stock, 0.0, 5.0, "mm"));
            }
            let mut angle = self.tp.raster.unwrap_or(0.0);
            champs::ligne(ui, st, t!("Direction des lignes"), |ui| {
                if champs::nombre(ui, &mut angle, -90.0, 90.0, "°").changed() {
                    self.tp.raster = Some(angle);
                }
            });
            if let (true, Some(h)) = (self.tp.carve.finish, crete(&self.tp)) {
                champs::note(ui, st, &tf!("Crêtes laissées entre les lignes : {h:.3} mm. L'écart se règle à l'étape Valeurs de coupe."));
            }
            if self.tp.tool.kind == "flat" && self.tp.carve.finish {
                champs::note(ui, st, t!("Une fraise droite laisse des marches sur les pentes : une boule finit mieux."));
            }
        });
    }

    /// Texture : longueur, direction et hasard des coups.
    fn groupe_texture(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, t!("Texture"), |ui| {
            let t = &mut self.tp.texture;
            champs::ligne(ui, st, t!("Longueur des coups, de"), |ui| champs::nombre(ui, &mut t.min_length, 0.5, 200.0, "mm"));
            champs::ligne(ui, st, t!("à"), |ui| champs::nombre(ui, &mut t.max_length, 0.5, 500.0, "mm"));
            let mut part = t.variation * 100.0;
            champs::ligne(ui, st, t!("Irrégularité de la profondeur"), |ui| {
                if champs::nombre(ui, &mut part, 0.0, 100.0, "%").changed() {
                    t.variation = part / 100.0;
                }
            });
            champs::ligne(ui, st, t!("Tirage"), |ui| {
                ui.label(format!("n° {}", t.seed));
                if champs::bouton(ui, st, t!("Un autre"), false, true).clicked() {
                    t.seed = t.seed % 9999 + 1;
                }
            });
            let mut angle = self.tp.raster.unwrap_or(0.0);
            champs::ligne(ui, st, t!("Direction"), |ui| {
                if champs::nombre(ui, &mut angle, -90.0, 90.0, "°").changed() {
                    self.tp.raster = Some(angle);
                }
            });
            champs::note(ui, st, t!("Chaque coup descend puis remonte, comme une gouge. Une fraise boule convient bien."));
        });
    }

    /// Reprise de ce qu'une fraise plus grosse a laissé dans la poche.
    fn groupe_reprise(&mut self, ui: &mut Ui, st: &Style) {
        let d = self.tp.tool.diameter;
        // fraise droite déjà au programme, plus grosse que celle-ci
        let avant = self
            .ctx
            .outils
            .iter()
            .filter(|o| o.utilise && o.outil.kind == "flat" && o.outil.diameter > d + 1e-6)
            .map(|o| o.outil.diameter)
            .fold(None, |a: Option<f64>, x| Some(a.map_or(x, |a| a.max(x))));
        let r = &mut self.tp.rest;
        champs::groupe(ui, st, t!("Reprise de matière"), |ui| {
            let mut on = r.is_some();
            champs::ligne(ui, st, t!("Vider"), |ui| {
                if champs::coche(ui, st, &mut on, t!("Ce qu'une grosse fraise a laissé"), t!("Toute la poche")).changed() {
                    *r = on.then(|| avant.unwrap_or(d * 2.0));
                }
            });
            if let Some(x) = r {
                champs::ligne(ui, st, t!("Ø de la fraise précédente"), |ui| champs::nombre(ui, x, 0.1, 100.0, "mm"));
                if *x <= d + 1e-6 {
                    champs::alerte(ui, st, t!("La fraise de ce parcours doit être plus petite que la précédente."));
                }
                champs::note(
                    ui,
                    st,
                    t!("Ce parcours ne passe que dans les coins et les endroits étroits. La poche doit d'abord être vidée avec la grosse fraise, sur les mêmes contours."),
                );
            }
        });
    }

    /// Surfaçage : débord et sens des lignes.
    fn groupe_surfacage(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, t!("Surfaçage"), |ui| {
            let mut debord = self.tp.overhang.unwrap_or(OVERHANG);
            champs::ligne(ui, st, t!("Débord autour du brut"), |ui| {
                if champs::nombre(ui, &mut debord, 0.0, 100.0, "mm").changed() {
                    self.tp.overhang = Some(debord);
                }
            });
            let mut angle = self.tp.raster.unwrap_or(0.0);
            champs::ligne(ui, st, t!("Angle des lignes"), |ui| {
                if champs::nombre(ui, &mut angle, -90.0, 90.0, "°").changed() {
                    self.tp.raster = Some(angle);
                }
            });
            champs::note(ui, st, t!("0° : lignes selon X. 90° : lignes selon Y."));
            champs::alerte(
                ui,
                st,
                t!("La fraise passe sur tout le dessus et déborde : rien ne doit dépasser, ni bride ni vis. Serre la planche par les côtés, avec des cales."),
            );
            champs::note(
                ui,
                st,
                &tf!(
                    "Les autres parcours comptent leur profondeur depuis l'ancien dessus. Pour qu'ils partent du dessus dressé, refais le zéro Z après le surfaçage, ou ajoute {} mm à leurs profondeurs.",
                    cote(self.tp.depth)
                ),
            );
        });
    }

    /// Hauteurs propres au parcours, sinon celles du projet.
    fn groupe_hauteurs(&mut self, ui: &mut Ui, st: &Style) {
        let haut = self.ctx.degagement.max(1.0);
        champs::groupe(ui, st, t!("Hauteurs au-dessus du brut"), |ui| {
            for (libelle, v, defaut, min) in
                [(t!("Entre deux zones"), &mut self.tp.retract, haut, 0.5), (t!("Début de la plongée"), &mut self.tp.approach, 1.0, 0.1)]
            {
                champs::ligne(ui, st, libelle, |ui| {
                    let mut propre = v.is_some();
                    if champs::coche(ui, st, &mut propre, t!("Choisie"), &unites::texte(format!("{} mm", cote(defaut)))).changed() {
                        *v = propre.then_some(defaut);
                    }
                    if let Some(x) = v {
                        champs::nombre(ui, x, min, haut, "mm");
                    }
                });
            }
            if self.tp.retract.is_some_and(|r| r < haut - 1e-6) {
                champs::note(
                    ui,
                    st,
                    &tf!(
                        "Le parcours commence et finit toujours à {} mm. Entre ses zones, l'outil passe plus bas : seules les brides déclarées dans le projet sont contrôlées.",
                        cote(haut)
                    ),
                );
            }
        });
    }

    fn page_outil(&mut self, ui: &mut Ui, st: &Style) {
        if let Some(c) = &self.conseil {
            champs::note(ui, st, &tf!("{} est proposé : {c}.", makercraft_langue::banque(&self.tp.tool.name)));
        } else if !self.outil_choisi {
            champs::alerte(ui, st, t!("Aucun outil de l'atelier ne convient d'office : choisis-en un dans la liste."));
        }
        ui.horizontal(|ui| {
            champs::texte(ui, &mut self.cherche, t!("nom, diamètre, T12..."), 220.0);
            champs::coche(ui, st, &mut self.tout, t!("Toute la banque"), t!("Outils de l'atelier seulement"));
        });
        ui.add_space(4.0);
        let connu = self.ctx.outils.iter().any(|o| o.outil.same(&self.tp.tool));
        if !connu {
            champs::note(ui, st, &tf!("Outil actuel, absent de la banque : {}, Ø {} mm.", makercraft_langue::banque(&self.tp.tool.name), cote(self.tp.tool.diameter)));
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

    /// Une poche (ou ce qui se vide comme elle) : l'écart entre passages compte.
    fn poche(&self) -> bool {
        matches!(self.tp.kind, PathKind::Poche | PathKind::Surfacage | PathKind::Texture | PathKind::Relief3d)
            || (self.tp.kind == PathKind::GravureV && !self.tp.keep_middle)
    }

    /// Étape de finition : seulement hors mode élève (t295), et pour ce qui a des flancs.
    fn a_finition(&self) -> bool {
        !self.ctx.eleve && self.tp.can_finish()
    }

    /// Nom du parcours.
    fn ligne_nom(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Nom du parcours"), |ui| champs::texte(ui, &mut self.tp.name, t!("nom"), 260.0));
    }

    fn page_profondeurs(&mut self, ui: &mut Ui, st: &Style) {
        let epaisseur = self.ctx.epaisseur;
        let chanfrein = self.tp.kind == PathKind::Chanfrein;
        if chanfrein {
            self.groupe_chanfrein(ui, st);
            if let Some(d) = self.tp.chamfer_depth() {
                self.tp.depth = d;
            }
        }
        if self.tp.kind.needs_angle() && self.tp.half_angle_tan().is_none() {
            champs::alerte(ui, st, t!("Cet outil n'a pas d'angle de pointe : choisis une fraise en V ou une pointe à graver, avec son angle."));
        }
        champs::groupe(ui, st, t!("Profondeurs"), |ui| {
            if chanfrein {
                champs::note(
                    ui,
                    st,
                    &tf!("La pointe descend à {} mm, d'après la largeur du chanfrein et l'angle de la fraise.", cote(self.tp.depth)),
                );
            } else {
                champs::ligne(ui, st, if self.tp.kind == PathKind::GravureV { t!("Profondeur totale, au plus") } else { t!("Profondeur totale") }, |ui| {
                    champs::nombre(ui, &mut self.tp.depth, 0.05, 200.0, "mm");
                    if champs::bouton(ui, st, t!("Tout le brut"), false, (self.tp.depth - epaisseur).abs() > 1e-6).clicked() {
                        self.tp.depth = epaisseur;
                    }
                });
            }
            champs::ligne(ui, st, t!("Départ, sous le dessus"), |ui| champs::nombre(ui, &mut self.tp.start_depth, 0.0, 200.0, "mm"));
            if self.tp.start_depth > 0.0 {
                champs::note(
                    ui,
                    st,
                    &tf!(
                        "L'usinage commence {} mm sous le dessus du brut : un autre parcours doit avoir déjà creusé jusque-là.",
                        cote(self.tp.start_depth)
                    ),
                );
            }
            if chanfrein {
                return;
            }
            if self.tp.depth > epaisseur + 1e-6 {
                champs::alerte(
                    ui,
                    st,
                    &tf!("{} mm de plus que l'épaisseur du brut : l'outil entre dans le martyr.", cote(self.tp.depth - epaisseur)),
                );
            }
        });
        match self.tp.kind {
            PathKind::Surfacage => self.groupe_surfacage(ui, st),
            PathKind::GravureV => self.groupe_vcarve(ui, st),
            PathKind::Texture => self.groupe_texture(ui, st),
            PathKind::Relief3d => self.groupe_relief(ui, st),
            _ => {}
        }
    }

    fn page_vitesses(&mut self, ui: &mut Ui, st: &Style) {
        let poche = self.poche();
        let origine = self.origine();
        let eleve = self.ctx.eleve;
        champs::groupe(ui, st, t!("Valeurs de coupe"), |ui| {
            if eleve {
                champs::note(ui, st, t!("Ces valeurs sont verrouillées : le professeur peut les changer."));
                ui.disable();
            }
            match &origine {
                Some(o) => champs::note(ui, st, &tf!("Valeurs d'origine : {}.", o.source)),
                None if self.ctx.matiere.is_empty() => {
                    champs::alerte(ui, st, t!("Matière du brut pas choisie (étape Brut) : aucune valeur proposée, celles-ci sont à vérifier."))
                }
                None => {
                    champs::alerte(ui, st, &tf!("Pas de référence pour cet outil dans « {} » : ces valeurs sont à vérifier.", self.ctx.matiere))
                }
            }
            let o = origine.as_ref();
            valeur(ui, st, t!("Profondeur de passe"), &mut self.tp.stepdown, 0.05, 50.0, "mm", o.map(|o| o.stepdown));
            let (n, h) = (passes(&self.tp), ebauche(&self.tp));
            if n == 1 {
                champs::note(ui, st, &tf!("1 passe de {} mm.", cote(h)));
            } else {
                champs::note(ui, st, &tf!("{n} passes égales de {} mm, pour {} mm.", cote(h / f64::from(n)), cote(h)));
            }
            if poche {
                valeur(ui, st, t!("Écart entre passages"), &mut self.tp.stepover, 0.05, 50.0, "mm", o.and_then(|o| o.stepover));
            }
            valeur(ui, st, t!("Avance"), &mut self.tp.feed, 10.0, 20_000.0, "mm/min", o.map(|o| o.feed));
            valeur(ui, st, t!("Plongée"), &mut self.tp.plunge, 10.0, 10_000.0, "mm/min", o.map(|o| o.plunge));
            valeur(ui, st, tc!("broche", "Rotation"), &mut self.tp.rpm, 0.0, 60_000.0, t!("tr/min"), o.map(|o| o.rpm));
        });
    }

    /// Valeurs de coupe, puis la façon d'ébaucher hors mode élève.
    fn page_ebauche(&mut self, ui: &mut Ui, st: &Style) {
        self.page_vitesses(ui, st);
        if self.ctx.eleve {
            return;
        }
        if self.tp.kind == PathKind::Poche {
            self.groupe_reprise(ui, st);
        }
        if self.tp.can_finish() {
            self.groupe_sens(ui, st);
            self.groupe_entree(ui, st);
        }
        if self.tp.kind != PathKind::Relief3d {
            self.groupe_hauteurs(ui, st);
        }
    }

    fn page_finition(&mut self, ui: &mut Ui, st: &Style) {
        self.groupe_finitions(ui, st);
        if self.tp.kind.has_corners() {
            self.groupe_coins(ui, st);
        }
    }

    /// Sens, balayage, et ébauche faite ici ou non.
    fn groupe_sens(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, t!("Sens d'usinage"), |ui| {
            champs::ligne(ui, st, t!("Sens d'usinage"), |ui| champs::coche(ui, st, &mut self.tp.climb, t!("En avalant"), t!("En opposition")));
            if self.tp.climb {
                champs::note(
                    ui,
                    st,
                    t!("En avalant, la fraise tire la pièce vers elle : à garder pour une machine sans jeu. L'opposition va mieux à une petite machine peu rigide."),
                );
            }
            if self.tp.kind == PathKind::Poche {
                let mut lignes = self.tp.raster.is_some();
                champs::ligne(ui, st, t!("Vider la poche"), |ui| {
                    if champs::coche(ui, st, &mut lignes, t!("En lignes"), t!("En anneaux")).changed() {
                        self.tp.raster = lignes.then_some(0.0);
                    }
                    if let Some(a) = &mut self.tp.raster {
                        champs::nombre(ui, a, -90.0, 90.0, "°");
                    }
                });
            }
            champs::ligne(ui, st, t!("Ébauche"), |ui| champs::coche(ui, st, &mut self.tp.finish.roughing, t!("Oui"), t!("Déjà faite par un autre parcours")));
        });
    }

    /// Matière laissée par l'ébauche, et passes de finition.
    fn groupe_finitions(&mut self, ui: &mut Ui, st: &Style) {
        let poche = self.tp.kind == PathKind::Poche;
        let avance = self.tp.feed;
        champs::groupe(ui, st, t!("Finitions"), |ui| {
            let diametre = self.tp.tool.diameter;
            let f = &mut self.tp.finish;
            champs::ligne(ui, st, t!("Laisser sur les flancs"), |ui| champs::nombre(ui, &mut f.side_stock, 0.0, 10.0, "mm"));
            finition(ui, st, t!("Finir les flancs"), &mut f.side, &mut f.side_feed, avance);
            champs::ligne(ui, st, t!("Laisser au fond"), |ui| champs::nombre(ui, &mut f.floor_stock, 0.0, 10.0, "mm"));
            finition(ui, st, t!("Finir le fond"), &mut f.floor, &mut f.floor_feed, avance);
            if f.side
                && let k = makercraft_mkc::chip_thinning(diametre, f.side_stock)
                && k > 1.05
            {
                champs::note(
                    ui,
                    st,
                    &tf!(
                        "La fraise ne prend que {} mm : le copeau s'amincit, l'avance de cette finition peut monter jusqu'à {:.0} mm/min.",
                        cote(f.side_stock),
                        (avance * k / 10.0).floor() * 10.0
                    ),
                );
            }
            if f.side {
                champs::note(ui, st, t!("Les flancs sont repris en une seule hauteur, pour ne pas laisser de trace de passe."));
            }
            if !poche && f.floor_stock > 0.0 && !f.floor {
                champs::note(
                    ui,
                    st,
                    &tf!("Peau de {} mm au fond : elle retient la pièce sans pont, et se coupe au cutter.", cote(f.floor_stock)),
                );
            } else if (f.side_stock > 0.0 && !f.side) || (f.floor_stock > 0.0 && !f.floor) {
                champs::note(ui, st, t!("La matière laissée sans finition reste sur la pièce : un autre parcours devra l'enlever."));
            }
            if !f.roughing && !f.side && !f.floor {
                champs::alerte(ui, st, t!("Ni ébauche ni finition : ce parcours n'usine rien."));
            }
        });
    }

    fn conseil_de_ponts(&self) -> ConseilPonts {
        let piece = self.ctx.calques.iter().filter(|c| self.tp.layers.contains(&c.nom)).filter_map(|c| c.longueur_max).max_by(f64::total_cmp);
        conseil_ponts(&self.ctx.matiere, self.ctx.epaisseur, self.tp.tool.diameter, &Tenue { passe: self.tp.stepdown, piece, double_face: self.double_face })
    }

    /// Donne aux ponts la taille conseillée pour l'outil et la passe du moment, tant que
    /// personne ne les a réglés.
    fn suivre_conseil(&mut self) {
        if self.ponts_suivis && self.tp.tabs.enabled && self.decoupe() {
            self.conseil_de_ponts().poser(&mut self.tp.tabs);
        }
    }

    fn page_ponts(&mut self, ui: &mut Ui, st: &Style) {
        let traverse = self.tp.depth >= self.ctx.epaisseur - 1e-6;
        let conseil = self.conseil_de_ponts();
        let nouveau = self.rang.is_none();
        let t = &mut self.tp.tabs;
        let avant = t.enabled;
        champs::coche(ui, st, &mut t.enabled, t!("Laisser des ponts"), t!("Sans pont"));
        // un parcours neuf prend d'office les valeurs conseillées
        if t.enabled && !avant && nouveau && t.points.is_none() {
            conseil.poser(t);
            self.ponts_suivis = true;
        }
        ui.add_space(4.0);
        if t.enabled {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tf!("Conseil : {} ponts de {} x {} mm.", conseil.nombre, cote(conseil.largeur), cote(conseil.hauteur)))
                        .size(12.5)
                        .color(st.texte),
                );
                if champs::bouton(ui, st, t!("Prendre ces valeurs"), false, !conseil.pose(t)).clicked() {
                    conseil.poser(t);
                    self.ponts_suivis = nouveau;
                }
            });
            champs::note(ui, st, &conseil.raison);
            champs::ligne(ui, st, t!("Double face sous la pièce"), |ui| champs::coche(ui, st, &mut self.double_face, t!("Oui"), t!("Non")));
            champs::ligne(ui, st, t!("Largeur"), |ui| champs::nombre(ui, &mut t.width, 0.5, 50.0, "mm"));
            champs::ligne(ui, st, t!("Hauteur"), |ui| champs::nombre(ui, &mut t.height, 0.1, 50.0, "mm"));
            if t.points.is_none() {
                let mut compte = t.count.is_some();
                champs::ligne(ui, st, t!("Répartition"), |ui| {
                    if champs::coche(ui, st, &mut compte, t!("Nombre choisi, au milieu des côtés"), t!("Selon un espacement")).changed() {
                        t.count = compte.then_some(4);
                    }
                });
                if let Some(n) = &mut t.count {
                    champs::ligne(ui, st, t!("Ponts par contour"), |ui| champs::entier(ui, n, 1, 50, ""));
                    champs::note(
                        ui,
                        st,
                        t!("4 pour commencer. Davantage si la matière est dure ou la passe profonde ; moins si un double face retient aussi la pièce."),
                    );
                } else {
                    champs::ligne(ui, st, t!("Espacement"), |ui| champs::nombre(ui, &mut t.spacing, 5.0, 2000.0, "mm"));
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t!("Ponts placés à la main dans la vue 2D.")).color(st.texte));
                    if champs::bouton(ui, st, t!("Replacer tout seuls"), false, true).clicked() {
                        t.points = None;
                    }
                });
            }
            champs::note(
                ui,
                st,
                t!("Au-delà de quatre, les ponts en plus vont d'abord sur les grands côtés. Dans la vue 2D, parcours choisi : clic sur un contour pour ajouter un pont, glisser pour le déplacer, clic puis Suppr pour l'enlever."),
            );
            if !traverse {
                champs::note(ui, st, t!("La découpe ne traverse pas le brut : les ponts s'ajoutent au fond qui reste."));
            }
            if t.height < 0.3 {
                champs::alerte(ui, st, &tf!("{} mm de haut : un pont aussi mince ne retient presque rien.", cote(t.height)));
            }
            // une valeur changée à la main reste comme elle est
            self.ponts_suivis &= conseil.pose(t);
        } else if traverse && self.tp.kind == PathKind::ContourExterieur {
            champs::alerte(ui, st, t!("La pièce sera libre à la dernière passe : elle peut bouger et casser la fraise."));
        }
    }
}

/// Ponts proposés pour une pièce découpée.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConseilPonts {
    pub nombre: u32,
    pub largeur: f64,
    pub hauteur: f64,
    pub raison: String,
}

impl ConseilPonts {
    fn poser(&self, t: &mut TabSettings) {
        (t.width, t.height, t.count) = (self.largeur, self.hauteur, Some(self.nombre));
    }

    /// Les ponts ont déjà ces valeurs.
    fn pose(&self, t: &TabSettings) -> bool {
        t.count == Some(self.nombre) && (t.width - self.largeur).abs() < 1e-6 && (t.height - self.hauteur).abs() < 1e-6
    }
}

/// Ponts conseillés posés sur un parcours créé sans l'assistant. `piece` : plus grande dimension
/// de la pièce (mm). Sans effet sur un parcours sans pont.
pub fn poser_ponts_conseilles(tp: &mut Toolpath, matiere: &str, epaisseur: f64, piece: Option<f64>) {
    if tp.tabs.enabled {
        conseil_ponts(matiere, epaisseur, tp.tool.diameter, &Tenue { passe: tp.stepdown, piece, double_face: false }).poser(&mut tp.tabs);
    }
}

/// Ce qui tire sur la pièce ou la retient, en plus de la matière.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Tenue {
    /// Profondeur de passe (mm).
    pub passe: f64,
    /// Plus grande dimension de la pièce (mm).
    pub piece: Option<f64>,
    pub double_face: bool,
}

/// Nombre et taille des ponts d'après la matière, l'épaisseur de la plaque et la fraise (t291).
/// Règle maison, partie de l'exemple validé par Manu (plaque de 3 mm : 4 ponts de 3 x 0,5 mm,
/// un au milieu de chaque côté) : hauteur d'environ un sixième de l'épaisseur (un cinquième dans
/// les métaux, qui tirent davantage sur la pièce), largeur d'au moins 3 mm et une fois et demie
/// la fraise, 4 ponts, 6 au-delà de 12 mm d'épaisseur ou dans le métal. Une passe plus profonde
/// que la fraise tire davantage : ponts plus hauts d'un quart. Une grande pièce demande un pont
/// tous les 150 mm de sa longueur environ. Le PVC expansé (« mousse » dans la banque) suit la règle
/// commune : la plaquette d'essai de 3 mm est tenue par des ponts de 0,5 mm. Un double face divise le nombre par deux. À éprouver
/// sur chute.
pub(crate) fn conseil_ponts(matiere: &str, epaisseur: f64, fraise: f64, t: &Tenue) -> ConseilPonts {
    let m = matiere.to_lowercase();
    let metal = ["alu", "laiton", "cuivre", "acier", "métal", "metal"].iter().any(|k| m.contains(k));
    let tendre = ["balsa", "liège", "liege"].iter().any(|k| m.contains(k));
    let e = if epaisseur > 0.0 { epaisseur } else { 3.0 };
    let arrondi = |v: f64| (v * 10.0).round() / 10.0;
    let profonde = fraise > 0.0 && t.passe > fraise + 1e-6;
    let hauteur = arrondi((if metal { e / 5.0 } else { e / 6.0 }) * if profonde { 1.25 } else { 1.0 }).clamp(if tendre { 1.0 } else { 0.4 }, 3.0);
    // sur une petite pièce, le pont ne prend pas plus du quart d'un côté
    let largeur = arrondi((1.5 * fraise).max(3.0)).min(12.0).min(t.piece.map_or(12.0, |p| (p / 4.0).max(1.5)));
    let base: u32 = if metal || e > 12.0 { 6 } else { 4 };
    let grande = t.piece.map_or(0, |p| (p / 150.0).ceil() as u32 * 2).min(16);
    let plein = base.max(grande);
    let nombre = if t.double_face { (plein / 2).max(2) } else { plein };
    let mut raison = tf!(
        "Un pont au milieu de chaque côté, environ un {} de l'épaisseur de {} mm en hauteur, et au moins une fois et demie la fraise en largeur.",
        if metal { t!("cinquième") } else { t!("sixième") },
        cote(e)
    );
    if metal {
        raison.push_str(t!(" Le métal tire fort sur la pièce : 6 ponts."));
    } else if e > 12.0 {
        raison.push_str(t!(" Plaque épaisse, la pièce pèse : 6 ponts."));
    }
    if tendre {
        raison.push_str(t!(" Matière tendre : ponts d'au moins 1 mm, sinon ils cassent."));
    }
    if grande > base {
        raison.push_str(&tf!(" Grande pièce : {grande} ponts, un tous les 150 mm environ."));
    }
    if profonde {
        raison.push_str(t!(" La passe est plus profonde que la fraise n'est large, elle tire davantage : ponts plus hauts."));
    }
    raison.push_str(if t.double_face { t!(" Le double face retient aussi la pièce : moitié moins de ponts.") } else { t!(" Avec un double face sous la pièce, la moitié suffit souvent.") });
    ConseilPonts { nombre, largeur, hauteur, raison }
}

/// Passe de finition : faite ou non, avec son avance.
fn finition(ui: &mut Ui, st: &Style, libelle: &str, faite: &mut bool, avance: &mut Option<f64>, normale: f64) {
    champs::ligne(ui, st, libelle, |ui| {
        champs::coche(ui, st, faite, t!("Oui"), t!("Non"));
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
            ui.label(RichText::new(tf!("origine : {}", unites::texte(format!("{} {unite}", cote(o))))).size(12.5).color(st.bleu));
            if ui.link(RichText::new("remettre").size(12.5)).clicked() {
                *v = o;
            }
        }
    });
}

impl Assistant for Parcours {
    fn titre(&self) -> String {
        if self.rang.is_some() {
            return tf!("Réglages : {}", self.tp.name);
        }
        // première lettre seulement : « gravure en V » garde son V
        let mut l = self.tp.kind.label().chars();
        tf!("Nouveau parcours : {}{}", l.next().map(|c| c.to_lowercase().to_string()).unwrap_or_default(), l.as_str())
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
        if self.tp.kind == PathKind::Percage {
            return self.etapes_percage();
        }
        // mêmes étapes à la création et en réglages ; en réglages, toutes s'ouvrent d'un clic (t295)
        vec![
            Etape::new("contours", t!("Contours à usiner"), self.tp.kind != PathKind::Surfacage),
            Etape::new("type", t!("Type de parcours"), self.a_types()),
            Etape::new("outil", t!("Outil"), true),
            Etape::new("profondeurs", t!("Profondeurs"), true),
            Etape::new("ebauche", if self.a_finition() { t!("Coupe : ébauche") } else { t!("Valeurs de coupe") }, true),
            Etape::new("finition", t!("Coupe : finition"), self.a_finition()),
            Etape::new("ponts", t!("Ponts d'attache"), self.decoupe()),
        ]
    }

    fn etapes_libres(&self) -> bool {
        self.rang.is_some()
    }

    fn consigne(&self, etape: &str) -> String {
        if self.tp.kind == PathKind::Percage {
            return self.consigne_percage(etape);
        }
        match etape {
            "contours" if self.tp.kind == PathKind::Relief3d => t!("Aucun calque coché : tout le relief est usiné. Un contour fermé limite la zone."),
            "contours" => t!("Coche les contours à usiner, ou clique dessus dans l'aperçu."),
            "outil" => t!("L'outil proposé peut être remplacé par un autre de la liste."),
            "profondeurs" => t!("Jusqu'où descendre dans la matière."),
            "type" => t!("Ce que la fraise fait du contour choisi."),
            "ebauche" => t!("Les valeurs viennent de la banque d'outils ; tu peux les changer, l'origine reste affichée."),
            "finition" => t!("Ce que l'ébauche laisse, et la passe qui le reprend."),
            "ponts" => t!("Un peu de matière laissée au fond retient la pièce jusqu'à la fin."),
            _ => t!("Les changements sont pris en compte à l'enregistrement ; Annuler les abandonne."),
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        self.suivre_conseil();
        if self.tp.kind == PathKind::Percage {
            self.contenu_percage(ui, etape, st);
            return;
        }
        match etape {
            "contours" => {
                self.ligne_nom(ui, st);
                ui.add_space(6.0);
                self.page_contours(ui, st);
            }
            "outil" => {
                if self.tp.kind == PathKind::Surfacage {
                    self.ligne_nom(ui, st);
                    ui.add_space(6.0);
                }
                self.page_outil(ui, st);
            }
            "type" => self.page_type(ui, st),
            "profondeurs" => self.page_profondeurs(ui, st),
            "ebauche" => self.page_ebauche(ui, st),
            "finition" => self.page_finition(ui, st),
            "ponts" => self.page_ponts(ui, st),
            _ => {}
        }
    }

    // l'aperçu reste à droite à chaque étape, sauf quand il n'y a rien à montrer (t296, t417)
    fn a_illustration(&self, etape: &str) -> bool {
        !(self.tp.kind == PathKind::Surfacage && etape == "outil")
    }

    fn largeur_illustration(&self, _etape: &str) -> f32 {
        380.0
    }

    fn illustration(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        match etape {
            "contour" | "contours" => self.apercu_contour(ui, st),
            _ if self.tp.kind == PathKind::Percage => self.apercu_percage(ui, st),
            _ => self.apercu_parcours(ui, etape, st),
        }
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        if self.tp.kind == PathKind::Percage {
            return self.bloque_percage(etape);
        }
        if etape == "contours" && self.tp.layers.is_empty() && !matches!(self.tp.kind, PathKind::Surfacage | PathKind::Relief3d) {
            return Some(t!("Choisir au moins un calque").to_owned());
        }
        if etape == "outil" && self.tp.tool.diameter <= 0.0 {
            return Some(t!("Choisir un outil").to_owned());
        }
        if etape == "outil" && !self.outil_choisi && self.conseil.is_none() {
            return Some(t!("Choisir un outil").to_owned());
        }
        if etape == "profondeurs" && self.tp.start_depth >= self.tp.depth - 1e-6 {
            return Some(t!("La profondeur totale doit dépasser celle de départ").to_owned());
        }
        None
    }

    fn aide(&self, etape: &str) -> Aide {
        if self.tp.kind == PathKind::Percage {
            return crate::aide(percage::aide(etape), &self.ctx.aide);
        }
        crate::aide(
            match etape {
                "contours" => {
                    t!("Contour extérieur : la pièce garde ses cotes, la fraise passe autour. Contour intérieur : elle passe dedans. Poche : tout l'intérieur est vidé. Gravure en V : la profondeur suit la largeur des formes.")
                }
                "outil" => {
                    t!("Une grosse fraise casse moins et va plus vite ; une petite entre dans les coins. Garder le même outil évite un changement et une prise de zéro.")
                }
                "profondeurs" => t!("La profondeur de départ sert à graver au fond d'une poche, ou à reprendre là où un autre parcours s'est arrêté."),
                "type" => t!("Le type décide de quel côté du trait passe la fraise, et des étapes qui suivent. Il reste modifiable dans les réglages du parcours."),
                "ebauche" => {
                    t!("Avance et rotation vont ensemble : trop lent, la fraise frotte et chauffe ; trop vite, elle casse. Partir des valeurs proposées et écouter la coupe.")
                }
                "finition" => t!("Une passe de finition légère, 0,2 mm par exemple, donne des flancs propres et des cotes justes."),
                "ponts" => t!("Un parcours neuf prend la taille conseillée ; une valeur que vous changez reste comme elle est. On coupe les ponts ensuite, à la scie ou au ciseau."),
                _ => t!("Une valeur changée affiche son origine, avec de quoi y revenir."),
            },
            &self.ctx.aide,
        )
    }

    fn libelle_fin(&self) -> String {
        if self.rang.is_some() { t!("Enregistrer").to_owned() } else { t!("Créer le parcours").to_owned() }
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.accorder();
        self.suivre_conseil();
        let nom = self.tp.name.trim();
        self.tp.name = if nom.is_empty() { self.tp.kind.label().to_owned() } else { nom.to_owned() };
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        // l'aperçu occupe toute la hauteur à droite
        vec2(1200.0, 820.0)
    }
}

/// Hauteur des crêtes qu'une boule laisse entre deux lignes (mm).
fn crete(tp: &Toolpath) -> Option<f64> {
    let (r, e) = (tp.tool.diameter / 2.0, tp.stepover / 2.0);
    (tp.tool.kind == "ballnose" && r > e).then(|| r - (r * r - e * e).sqrt())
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
            profils: Vec::new(),
            aide: None,
        }
    }

    #[test]
    fn the_wizard_proposes_a_tool_and_its_speeds() {
        let mut a =
            Parcours::nouveau(Toolpath { kind: PathKind::Poche, layers: vec!["Grand".into()], depth: 2.0, ..Toolpath::default() }, contexte());
        assert_eq!((a.tp.tool.diameter, a.tp.feed, a.tp.stepover), (6.0, 900.0, 3.0));
        // contour plus étroit : la proposition suit
        a.tp.layers = vec!["Petit".into()];
        a.proposer_outil();
        assert_eq!((a.tp.tool.diameter, a.tp.feed), (3.0, 600.0));
        // pas de ponts sur une poche
        assert!(!a.etapes().iter().any(|e| e.id == "ponts" && e.active));
        assert_eq!(a.bloque("profondeurs"), None);
        a.tp.start_depth = 2.0;
        assert!(a.bloque("profondeurs").is_some());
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
            let entree = RawInput {
                screen_rect: Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))),
                time: Some(t),
                events,
                ..RawInput::default()
            };
            let mut o = ctx.run_ui(entree, |ui| fini |= matches!(f.show(ui.ctx(), a, &Style::SOMBRE, &reglages), Issue::Termine));
            o.textures_delta.clear();
            let noms: Vec<(String, Pos2)> = o
                .platform_output
                .accesskit_update
                .iter()
                .flat_map(|u| &u.nodes)
                .filter(|(_, n)| matches!(n.role(), accesskit::Role::Button | accesskit::Role::CheckBox))
                .filter_map(|(_, n)| {
                    Some((n.label()?.to_owned(), n.bounds().map(|b| pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))?))
                })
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
        for etape in ["type", "outil", "profondeurs", "ebauche", "finition", "ponts"] {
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
        c.outils = vec![OutilDispo {
            outil: PathTool { name: "Plate 2 dents".into(), kind: "flat".into(), diameter: 2.0, flutes: 2, ..PathTool::default() },
            atelier: true,
            ..OutilDispo::default()
        }];
        c.calques[1].cercle = Some(3.4);
        c.calques[1].trous = vec![(3.4, 4)];
        let mut a = Parcours::nouveau(
            Toolpath { kind: PathKind::Percage, name: "Trous".into(), layers: vec!["Petit".into()], depth: 3.2, ..Toolpath::default() },
            c,
        );
        assert_eq!((a.tp.tool.diameter, a.tp.interpolated()), (2.0, true));
        let mut f = Fenetre::new("essai");
        let mut t = 0.0;
        let mut image = |a: &mut Parcours, f: &mut Fenetre, events: Vec<Event>| {
            t += 0.02;
            let mut fini = false;
            let entree = RawInput {
                screen_rect: Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))),
                time: Some(t),
                events,
                ..RawInput::default()
            };
            let mut o = ctx.run_ui(entree, |ui| fini |= matches!(f.show(ui.ctx(), a, &Style::SOMBRE, &reglages), Issue::Termine));
            o.textures_delta.clear();
            let noms: Vec<(String, Pos2)> = o
                .platform_output
                .accesskit_update
                .iter()
                .flat_map(|u| &u.nodes)
                .filter_map(|(_, n)| {
                    Some((n.label()?.to_owned(), n.bounds().map(|b| pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))?))
                })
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
        assert_eq!(f.etape(), "");
        cliquer(&mut a, &mut f, "Suivant");
        assert_eq!(f.etape(), "trou");
        cliquer(&mut a, &mut f, "Trou fraisé");
        while f.etape() != "finition" {
            assert!(!cliquer(&mut a, &mut f, "Suivant"), "{}", f.etape());
            assert_ne!(f.etape(), "fraisure", "une seule fraise : pas d'étape Fraisure");
        }
        let cs = a.tp.drill.countersink.unwrap_or_else(|| panic!("pas de fraisure"));
        // trou de 3,4 : vis M3, tête conique ISO 10642 de 6,7 mm
        assert!((cs.diameter - 6.7).abs() < 1e-9 && (cs.angle - 90.0).abs() < 1e-9, "{cs:?}");
        assert_eq!(a.bloque("finition"), None);
        assert!(a.fraisure().is_none(), "un seul parcours");
    }

    #[test]
    fn a_countersunk_hole_gives_two_paths() {
        let mut ctx = contexte();
        let cone = |d: f64, angle: f64| OutilDispo {
            outil: PathTool { name: format!("V{angle}"), kind: "vbit".into(), diameter: d, angle, ..PathTool::default() },
            atelier: true,
            ..OutilDispo::default()
        };
        // la fraise de l'atelier, plus grosse que le conseil de la machine, reste permise
        let grosse = OutilDispo { souci: Some("trop gros pour la broche".into()), gros: true, ..cone(10.0, 90.0) };
        ctx.outils.extend([cone(3.175, 60.0), OutilDispo { atelier: false, souci: grosse.souci.clone(), gros: true, ..cone(12.7, 90.0) }, grosse]);
        ctx.calques[1].cercle = Some(3.2);
        let mut a =
            Parcours::nouveau(Toolpath { kind: PathKind::Percage, name: "FHC".into(), layers: vec!["Petit".into()], ..Toolpath::default() }, ctx);
        assert_eq!((a.tp.tool.diameter, a.fraisure()), (3.0, None));
        a.cone = Some(Cone::nouveau(6.5, false, 0.0));
        a.suivre_cone();
        let f = a.fraisure().unwrap_or_else(|| panic!("fraisure"));
        assert_eq!((f.tool.diameter, f.name.as_str(), &f.layers), (10.0, "FHC - fraisure", &a.tp.layers));
        assert!((f.depth - 3.25).abs() < 1e-9, "{}", f.depth);
        // trop large pour les fraises connues : l'assistant s'arrête là
        if let Some(c) = &mut a.cone {
            c.surface = 12.0;
        }
        a.suivre_cone();
        assert!(a.fraisure().is_none() && a.cone.as_ref().is_some_and(|c| !c.outil));
    }

    /// Foret et fraise conique : deux outils, donc une étape Fraisure et deux parcours liés, que
    /// l'assistant reprend ensemble en réglages.
    #[test]
    fn a_drill_and_a_countersink_make_two_linked_paths() {
        let mut ctx = contexte();
        let outil = |kind: &str, d: f64, angle: f64| OutilDispo {
            outil: PathTool { name: format!("{kind} {d}"), kind: kind.into(), diameter: d, angle, ..PathTool::default() },
            atelier: true,
            ..OutilDispo::default()
        };
        ctx.outils = vec![outil("drill", 3.4, 118.0), outil("vbit", 10.0, 90.0), outil("engraver", 3.175, 60.0)];
        ctx.calques[1].cercle = Some(3.4);
        ctx.calques[1].trous = vec![(3.4, 4)];
        let mut a = Parcours::nouveau(
            Toolpath { kind: PathKind::Percage, name: "Trous".into(), layers: vec!["Petit".into()], depth: 5.0, ..Toolpath::default() },
            ctx.clone(),
        );
        assert_eq!(a.tp.tool.kind, "drill");
        a.choisir_type(TypeTrou::Fraise);
        let actives: Vec<&str> = a.etapes().into_iter().filter(|e| e.active).map(|e| e.id).collect();
        assert_eq!(actives, ["contour", "trou", "outil", "percage", "fraisure", "ebauche"]);
        let f = a.fraisure().unwrap_or_else(|| panic!("fraisure"));
        assert_eq!((f.tool.kind.as_str(), a.bloque("fraisure")), ("vbit", None));
        // le pointage prend la pointe à graver, à 0,5 mm
        a.choisir_type(TypeTrou::Pointage);
        assert_eq!((a.tp.tool.kind.as_str(), a.tp.depth, a.fraisure().is_none()), ("engraver", 0.5, true));
        // réglages des deux parcours ensemble
        let b = Parcours::reglages(
            Toolpath { kind: PathKind::Percage, layers: vec!["Petit".into()], tool: ctx.outils[0].outil.clone(), ..Toolpath::default() },
            3,
            ctx,
        )
        .avec_fraisure(2, f);
        assert_eq!((b.trou, b.rang_fraisure(), b.fraisure().is_some()), (TypeTrou::Fraise, Some(2), true));
        assert!(b.etapes().iter().any(|e| e.id == "fraisure" && e.active));
    }

    #[test]
    fn each_hole_kind_sets_its_own_settings() {
        use makercraft_mkc::{Counterbore, HoleKind};
        let mut ctx = contexte();
        let outil = |kind: &str, d: f64| OutilDispo {
            outil: PathTool { name: format!("{kind} {d}"), kind: kind.into(), diameter: d, flutes: 2, ..PathTool::default() },
            atelier: true,
            ..OutilDispo::default()
        };
        ctx.outils = vec![outil("drill", 3.4), outil("drill", 2.5), outil("flat", 2.0), outil("counterbore", 6.5), outil("thread", 2.0)];
        ctx.calques[1].cercle = Some(3.4);
        ctx.calques[1].trous = vec![(3.4, 4)];
        let tp = Toolpath { kind: PathKind::Percage, name: "Trous".into(), layers: vec!["Petit".into()], depth: 5.0, ..Toolpath::default() };
        let mut a = Parcours::nouveau(tp.clone(), ctx.clone());
        // lamé, outils dédiés : le foret, puis la fraise à lamer en second parcours
        a.choisir_type(TypeTrou::Lame);
        assert_eq!(a.tp.tool.kind, "drill");
        let l = a.fraisure().unwrap_or_else(|| panic!("lamage"));
        assert_eq!((l.tool.kind.as_str(), l.name.as_str()), ("counterbore", "Trous - lamage"));
        assert!((l.depth - 3.4).abs() < 1e-9, "{}", l.depth);
        // une seule fraise : la Ø 2 fait tout, lamage conseillé pour une vis M3
        a.choisir_methode(true);
        assert_eq!((a.tp.tool.kind.as_str(), a.fraisure().is_none()), ("flat", true));
        assert_eq!(a.tp.drill.counterbore, Some(Counterbore { diameter: 6.5, depth: 3.4 }));
        assert_eq!(a.tp.drill.hole, HoleKind::Lame);
        // rouvert, le parcours garde son genre de trou
        let b = Parcours::reglages(a.tp.clone(), 0, ctx.clone());
        assert_eq!(b.trou, TypeTrou::Lame);
        // taraudé : cercles de Ø 3, avant-trou de 2,5 au foret
        ctx.calques[1].cercle = Some(3.0);
        ctx.calques[1].trous = vec![(3.0, 4)];
        let mut t = Parcours::nouveau(tp, ctx);
        t.choisir_type(TypeTrou::Taraude);
        assert_eq!((t.tp.drill.diameter, t.tp.tool.diameter), (Some(2.5), 2.5));
        // filet à la fraise à fileter : M3 au pas de 0,5
        t.choisir_filet(true);
        assert!(t.tp.threaded());
        let th = t.tp.drill.thread.unwrap_or_else(|| panic!("filet"));
        assert_eq!((th.major, th.pitch), (3.0, 0.5));
        assert_eq!(t.tp.drill.diameter, None);
    }

    /// t399 : le diamètre se règle dans l'assistant, le dessin reste tel quel.
    #[test]
    fn the_hole_diameter_can_differ_from_the_drawing() {
        let mut ctx = contexte();
        let outil = |kind: &str, d: f64| OutilDispo {
            outil: PathTool { name: format!("{kind} {d}"), kind: kind.into(), diameter: d, flutes: 2, ..PathTool::default() },
            atelier: true,
            ..OutilDispo::default()
        };
        ctx.outils = vec![outil("drill", 4.0), outil("drill", 3.0), outil("flat", 2.0)];
        ctx.calques[1].cercle = Some(3.0);
        ctx.calques[1].trous = vec![(3.0, 4)];
        let tp = Toolpath { kind: PathKind::Percage, name: "Trous".into(), layers: vec!["Petit".into()], depth: 5.0, ..Toolpath::default() };
        let mut a = Parcours::nouveau(tp, ctx);
        assert_eq!(a.tp.tool.diameter, 3.0);
        a.tp.drill.diameter = Some(4.0);
        a.accorder();
        a.proposer_outil();
        assert_eq!((a.tp.drill.diameter, a.tp.tool.diameter), (Some(4.0), 4.0));
        // un pointage ne dépend pas du diamètre
        a.choisir_type(TypeTrou::Pointage);
        assert_eq!(a.tp.drill.diameter, None);
    }

    #[test]
    fn tabs_follow_the_plate_and_the_material() {
        // l'exemple de Manu : plaque de 3 mm, fraise de 2 : 4 ponts de 3 x 0,5
        let c = conseil_ponts("Contreplaqué", 3.0, 2.0, &Tenue::default());
        assert_eq!((c.nombre, c.largeur, c.hauteur), (4, 3.0, 0.5));
        let alu = conseil_ponts("Aluminium", 5.0, 3.175, &Tenue::default());
        assert_eq!((alu.nombre, alu.largeur, alu.hauteur), (6, 4.8, 1.0));
        assert_eq!(conseil_ponts("MDF", 18.0, 6.0, &Tenue::default()).nombre, 6);
        // grande pièce, passe profonde, puis le même avec un double face
        let t = Tenue { passe: 4.0, piece: Some(600.0), double_face: false };
        let g = conseil_ponts("MDF", 12.0, 3.0, &t);
        assert_eq!((g.nombre, g.hauteur), (8, 2.5));
        assert_eq!(conseil_ponts("MDF", 12.0, 3.0, &Tenue { double_face: true, ..t }).nombre, 4);
        assert!(conseil_ponts("Balsa", 3.0, 3.0, &Tenue::default()).hauteur >= 1.0);
        // la plaquette 5 : PVC expansé de 3 mm, fraise de 2
        let pvc = conseil_ponts("mousse", 3.0, 2.0, &Tenue::default());
        assert_eq!((pvc.nombre, pvc.largeur, pvc.hauteur), (4, 3.0, 0.5));
    }

    #[test]
    fn a_cutout_comes_with_the_advised_tabs() {
        let tp = Toolpath { layers: vec!["Grand".into()], depth: 5.0, ..Toolpath::default() };
        let a = Parcours::detourage(tp, contexte());
        let c = conseil_ponts("bois tendre", 5.0, a.tp.tool.diameter, &Tenue::default());
        assert!(a.tp.tabs.enabled);
        assert_eq!((a.tp.tabs.count, a.tp.tabs.width, a.tp.tabs.height), (Some(c.nombre), c.largeur, c.hauteur));
    }

    #[test]
    fn new_tabs_follow_the_advice_until_someone_sets_them() {
        let mut tp = Toolpath { layers: vec!["Grand".into()], depth: 5.0, ..Toolpath::default() };
        tp.tabs.enabled = true;
        let mut a = Parcours::nouveau(tp.clone(), contexte());
        assert!(a.conseil_de_ponts().pose(&a.tp.tabs), "{:?}", a.tp.tabs);
        // un autre outil change la largeur conseillée
        a.tp.tool.diameter = 6.0;
        assert_eq!(a.terminer(), Ok(()));
        assert_eq!(a.tp.tabs.width, a.conseil_de_ponts().largeur);
        // réglés à la main, ils ne bougent plus
        (a.ponts_suivis, a.tp.tabs.height) = (false, 1.3);
        assert_eq!(a.terminer(), Ok(()));
        assert_eq!(a.tp.tabs.height, 1.3);
        // un modèle garde les siens
        tp.tabs.height = 1.7;
        let mut m = Parcours::nouveau_modele(tp, contexte());
        assert_eq!(m.terminer(), Ok(()));
        assert_eq!(m.tp.tabs.height, 1.7);
    }

    #[test]
    fn existing_settings_are_kept_as_they_are() {
        let tp = Toolpath { layers: vec!["Grand".into()], feed: 123.0, ..Toolpath::default() };
        let a = Parcours::reglages(tp.clone(), 0, contexte());
        assert_eq!(a.tp, tp);
        // en réglages, mêmes étapes qu'à la création, toutes ouvertes d'un clic
        assert!(a.etapes_libres());
        let n = a.etapes().iter().filter(|e| e.active).count();
        assert_eq!(n, Parcours::nouveau(tp, contexte()).etapes().iter().filter(|e| e.active).count());
        assert!(n >= 4);
    }

    #[test]
    fn unknown_layers_are_dropped_and_passes_counted() {
        let a = Parcours::nouveau(Toolpath { layers: vec!["Effacé".into()], ..Toolpath::default() }, contexte());
        assert!(a.tp.layers.is_empty() && a.bloque("contours").is_some());
        assert_eq!(passes(&Toolpath { depth: 5.0, start_depth: 2.0, stepdown: 1.0, ..Toolpath::default() }), 3);
    }
}
