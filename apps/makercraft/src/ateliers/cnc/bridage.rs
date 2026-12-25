//! Ce qui tient la pièce et ce que la fraise ne doit pas toucher : martyr et zones fixes de la
//! table (t032, t275), brides, vis, étau et double face (t034, t035, t038, t269), arrêts entre deux
//! parcours (t250), montages successifs (t192), contrôle de planéité (t267) et nid (t268).

use makercraft_assistant_ui::champs::Unite as _;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{self, DragValue, RichText, Ui};
use makercraft_langue::{n, t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_cam::gcode::num;
use makercraft_cao::view3d::{self, Box3, Line3, Mesh, Mesh3, Scene3, Trou};
use makercraft_mkc::{Clamp, ClampKind, Flip, Martyr, Project, ScrewHead, Stop, XyOrigin};
use serde::{Deserialize, Serialize};

use super::toolpaths::{self, Montage};
use super::{Cnc, Request};
use crate::aide;
use crate::icons::Icon;
use crate::prefs::Prefs;
use crate::theme::Palette;
use crate::widgets::{self, Kind};

fn champ(ui: &mut Ui, pal: &Palette, nom: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.horizontal(|ui| {
        ui.add_sized([120.0, 18.0], egui::Label::new(RichText::new(nom).size(13.0).color(pal.weak)).halign(egui::Align::LEFT));
        ui.add(DragValue::new(v).custom_parser(champs::lire_nombre).range(range).speed(0.2).max_decimals(2).unite(" mm"));
    });
}

fn petit(ui: &mut Ui, pal: &Palette, t: &str) {
    ui.add(egui::Label::new(RichText::new(t).size(12.5).color(pal.weak)).wrap());
}

// ---------------------------------------------------------------------- table de la machine

/// Ce qui est monté sur la table d'une machine : gardé d'un projet à l'autre dans `tables.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Table {
    martyr: Option<Martyr>,
    zones: Vec<Clamp>,
    sabot: Option<f64>,
}

type Tables = BTreeMap<String, Table>;

fn fichier() -> std::path::PathBuf {
    Prefs::dir().join("tables.json")
}

fn lire_tables() -> Tables {
    std::fs::read_to_string(fichier()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Reprend le martyr, les zones fixes et le sabot gardés pour la machine du projet ; sinon, le martyr
/// prévu pour elle, avec ses vis.
pub(super) fn reprendre_table(p: &mut Project) {
    if let Some(t) = lire_tables().remove(&p.machine.name) {
        (p.machine.martyr, p.machine.zones, p.machine.sabot) = (t.martyr, t.zones, t.sabot);
        return;
    }
    // celui posé d'office pour la machine d'avant ne suit pas
    if p.machine.martyr.as_ref().is_some_and(super::plateau::connu) {
        p.machine.martyr = None;
        p.machine.zones.retain(|z| !vis_du_martyr(z));
    }
    if p.machine.martyr.is_none() && !super::plateau::de(&p.machine).martyrs.is_empty() {
        poser_martyr(p, 0);
    }
}

/// Vis posée avec le martyr, reconnue à son nom.
fn vis_du_martyr(z: &Clamp) -> bool {
    z.name.starts_with("Vis M6 du martyr") || z.name.starts_with(tf!("Vis M6 du martyr {}", "").trim_end())
}

/// Pose un des martyrs prévus pour la machine et ses vis, ou une plaque unie si elle n'en a pas.
fn poser_martyr(p: &mut Project, rang: usize) {
    p.machine.zones.retain(|z| !vis_du_martyr(z));
    p.machine.martyr = Some(match super::plateau::de(&p.machine).martyrs.get(rang) {
        Some(k) => {
            let m = k.martyr();
            p.machine.zones.extend(k.zones(&m));
            m
        }
        None => Martyr::full(p.machine.travel),
    });
}

/// Étape Brut : rappel quand le martyr de la machine n'est pas déclaré (projet d'avant la 0.4.1).
pub(super) fn carte_martyr_absent(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    if c.eleve || c.project.machine.martyr.is_some() || super::plateau::de(&c.project.machine).martyrs.is_empty() {
        return;
    }
    super::onglets::carte(ui, pal, t!("Martyr"), t!("Martyr"), |ui| {
        petit(ui, pal, t!("Ce projet n'a pas de martyr : la fraise toucherait la table."));
        if ui.button(t!("Poser le martyr de la machine")).clicked() {
            poser_martyr(&mut c.project, 0);
        }
    });
}

fn garder_table(p: &Project) -> Result<(), String> {
    let mut v = lire_tables();
    let m = &p.machine;
    v.insert(m.name.clone(), Table { martyr: m.martyr.clone(), zones: m.zones.clone(), sabot: m.sabot });
    let t = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(Prefs::dir()).map_err(|e| e.to_string())?;
    std::fs::write(fichier(), t).map_err(|e| e.to_string())
}

/// Étape Machine : martyr, zones fixes, sabot d'aspiration.
pub(super) fn carte_table(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let eleve = c.eleve;
    let p = &mut c.project;
    super::onglets::carte(ui, pal, t!("Martyr"), t!("Martyr"), |ui| {
        let mut pose = p.machine.martyr.is_some();
        if ui.checkbox(&mut pose, t!("Une plaque martyre est posée sur la table")).changed() {
            if pose {
                poser_martyr(p, 0);
            } else {
                p.machine.martyr = None;
                p.machine.zones.retain(|z| !vis_du_martyr(z));
            }
        }
        let modeles = super::plateau::de(&p.machine).martyrs;
        if let Some(m) = &p.machine.martyr
            && !modeles.is_empty()
        {
            let actuel = modeles.iter().position(|k| k.est(m));
            let mut choix = None;
            egui::ComboBox::from_id_salt("modele-martyr").width(ui.available_width().min(330.0)).selected_text(actuel.map_or(t!("Autre plaque"), |k| t!(modeles[k].nom))).show_ui(ui, |ui| {
                for (k, x) in modeles.iter().enumerate() {
                    if ui.selectable_label(actuel == Some(k), t!(x.nom)).clicked() {
                        choix = Some(k);
                    }
                }
            });
            if let Some(k) = choix {
                poser_martyr(p, k);
            }
        }
        if let Some(m) = &mut p.machine.martyr {
            champ(ui, pal, t!("Largeur (X)"), &mut m.size[0], 10.0..=5000.0);
            champ(ui, pal, t!("Profondeur (Y)"), &mut m.size[1], 10.0..=5000.0);
            champ(ui, pal, t!("Épaisseur"), &mut m.size[2], 0.5..=100.0);
            champ(ui, pal, t!("À gauche de"), &mut m.at[0], -500.0..=5000.0);
            champ(ui, pal, t!("En avant de"), &mut m.at[1], -500.0..=5000.0);
            ui.horizontal(|ui| {
                widgets::caption(ui, pal, t!("Matière"));
                ui.text_edit_singleline(&mut m.material);
            });
        }
        // un élève ne change pas ce qui protège la table
        ui.add_enabled_ui(!eleve, |ui| champ(ui, pal, t!("Entame permise"), &mut p.into_martyr, 0.0..=10.0));
        petit(
            ui,
            pal,
            t!("Une découpe traversante entre un peu dans le martyr pour être franche. Au-delà de l'entame permise, le programme n'est pas écrit."),
        );
    });
    let mut retirer = None;
    super::onglets::carte(ui, pal, t!("Zones"), t!("Zones fixes de la table"), |ui| {
        petit(
            ui,
            pal,
            t!("Ce que la fraise ne doit jamais toucher, quel que soit le brut. Position depuis le coin avant gauche de la table, hauteur au-dessus du martyr."),
        );
        for (i, z) in p.machine.zones.iter_mut().enumerate() {
            egui::CollapsingHeader::new(&z.name).id_salt(("zone-table", i)).show(ui, |ui| {
                ui.text_edit_singleline(&mut z.name);
                champ(ui, pal, "X", &mut z.x, -500.0..=5000.0);
                champ(ui, pal, "Y", &mut z.y, -500.0..=5000.0);
                champ(ui, pal, t!("Largeur"), &mut z.w, 0.5..=1000.0);
                champ(ui, pal, t!("Profondeur"), &mut z.h, 0.5..=1000.0);
                champ(ui, pal, t!("Hauteur"), &mut z.height, 0.0..=200.0);
                champ(ui, pal, t!("Jeu autour"), &mut z.margin, 0.0..=50.0);
                ui.checkbox(&mut z.round, t!("Ronde"));
                if ui.button(t!("Supprimer cette zone")).clicked() {
                    retirer = Some(i);
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(t!("Ajouter une zone")).clicked() {
                let n = p.machine.zones.len() + 1;
                p.machine.zones.push(Clamp { name: tf!("Zone {n}"), kind: ClampKind::Zone, ..Clamp::default() });
            }
            let deja = p.machine.zones.iter().any(vis_du_martyr);
            if let Some(m) = p.machine.martyr.clone()
                && !deja
                && ui.button(t!("Vis M6 du martyr")).on_hover_text(t!("Vis M6 à tête noyée, à leur place sur ce martyr : à ajuster ensuite")).clicked()
            {
                let modele = super::plateau::de(&p.machine).martyrs.iter().find(|k| k.est(&m));
                p.machine.zones.extend(modele.map_or_else(|| m.screws([15.0; 2]), |k| k.zones(&m)));
            }
        });
    });
    if let Some(i) = retirer {
        p.machine.zones.remove(i);
    }
    super::onglets::carte(ui, pal, t!("Aspiration"), t!("Aspiration"), |ui| {
        let mut monte = p.machine.sabot.is_some();
        if ui.checkbox(&mut monte, t!("Un sabot d'aspiration est monté")).changed() {
            p.machine.sabot = monte.then_some(8.0);
        }
        if let Some(h) = &mut p.machine.sabot {
            champ(ui, pal, t!("Libre sous la brosse"), h, 0.0..=100.0);
            petit(ui, pal, t!("Longueur de fraise qui dépasse sous la brosse : au-delà, le sabot appuie sur le brut."));
        }
    });
    if !eleve
        && widgets::button(ui, pal, Some(Icon::Save), t!("Garder pour cette machine"), Kind::Plain, true)
            .on_hover_text(t!("Le martyr, les zones fixes et le sabot reviendront au choix de cette machine"))
            .clicked()
    {
        req.push(Request::Status(match garder_table(&c.project) {
            Ok(()) => tf!("Table de « {} » gardée : les prochains projets la reprendront", makercraft_langue::banque(&c.project.machine.name)),
            Err(e) => tf!("Table non gardée : {e}"),
        }));
    }
}

// ---------------------------------------------------------------------- brides

/// Fenêtre « Ajouter une bride » (t034, t133) : le modèle, le nombre, la place.
pub(super) struct AjoutBride {
    pub kind: ClampKind,
    /// Une par côté ou coin du brut choisi.
    places: [bool; 9],
    w: f64,
    h: f64,
    haut: f64,
    /// Ce que la bride recouvre du brut (mm).
    prise: f64,
    /// Vis : tête, taille (M3 à M6), distances de son axe aux bords en X et en Y (mm).
    tete: ScrewHead,
    taille: u32,
    bords: [f64; 2],
    jeu: f64,
    brut: [f64; 3],
}

impl AjoutBride {
    pub fn new(brut: [f64; 3]) -> Self {
        let mut a = Self { kind: ClampKind::Bride, places: [false; 9], w: 0.0, h: 0.0, haut: 0.0, prise: 0.0, tete: ScrewHead::Fraisee, taille: 3, bords: [7.5; 2], jeu: 0.0, brut };
        a.modele(ClampKind::Bride);
        a
    }

    /// Cotes de départ d'un modèle : longueur vers le brut, largeur, hauteur, prise, jeu, places.
    fn modele(&mut self, k: ClampKind) {
        self.kind = k;
        let coins = [XyOrigin::AvantGauche, XyOrigin::AvantDroit, XyOrigin::ArriereDroit, XyOrigin::ArriereGauche];
        let cotes = [XyOrigin::MilieuGauche, XyOrigin::MilieuDroit];
        let places: &[XyOrigin] = match k {
            ClampKind::Vis => &coins,
            ClampKind::Bride | ClampKind::BrideT => &cotes,
            ClampKind::Mors => &[XyOrigin::AvantMilieu, XyOrigin::ArriereMilieu],
            ClampKind::Butee | ClampKind::Zone => &[XyOrigin::MilieuGauche],
        };
        self.places = std::array::from_fn(|i| places.contains(&XyOrigin::ALL[i]));
        (self.w, self.h, self.haut, self.prise, self.jeu) = match k {
            ClampKind::Bride => (40.0, 20.0, 15.0, 10.0, 2.0),
            ClampKind::BrideT => (60.0, 20.0, 20.0, 12.0, 2.0),
            ClampKind::Vis => (0.0, 0.0, 0.0, 0.0, 2.0),
            ClampKind::Mors => (20.0, self.brut[0].min(100.0), 5.0, 0.0, 2.0),
            ClampKind::Butee => (15.0, 40.0, 5.0, 0.0, 1.0),
            ClampKind::Zone => (15.0, 15.0, 15.0, 15.0, 0.0),
        };
        if k == ClampKind::Vis {
            self.vis();
        }
    }

    /// Diamètre et hauteur de la tête choisie : noyée, elle ne dépasse pas du brut.
    fn vis(&mut self) {
        self.w = self.tete.diameter(self.taille);
        self.h = self.w;
        self.haut = if self.tete == ScrewHead::Depasse { f64::from(self.taille) } else { 0.0 };
    }

    /// Brides posées, dans le repère du brut. `deja` : noms pris.
    pub fn brides(&self, deja: &[Clamp]) -> Vec<Clamp> {
        let nom = match self.kind {
            ClampKind::Zone => t!("Zone"),
            ClampKind::Vis => t!("Vis"),
            ClampKind::Mors => t!("Mors"),
            ClampKind::Butee => t!("Butée"),
            ClampKind::Bride | ClampKind::BrideT => t!("Bride"),
        };
        let mut n = 0;
        let mut libre = || {
            loop {
                n += 1;
                let x = format!("{nom} {n}");
                if !deja.iter().any(|c| c.name == x) {
                    return x;
                }
            }
        };
        XyOrigin::ALL
            .iter()
            .zip(self.places)
            .filter(|(_, on)| *on)
            .map(|(o, _)| {
                let (fx, fy) = o.fraction();
                let (px, py) = (fx * self.brut[0], fy * self.brut[1]);
                if self.kind == ClampKind::Vis {
                    // vers l'intérieur du brut depuis ses bords
                    let (cx, cy) = (px + (0.5 - fx) * 2.0 * self.bords[0], py + (0.5 - fy) * 2.0 * self.bords[1]);
                    return Clamp { margin: self.jeu, head: self.tete, ..Clamp::screw(&libre(), cx, cy, self.w, self.haut) };
                }
                // la longueur va vers le brut : en X sur les côtés, en Y devant et derrière
                let en_y = (fx - 0.5).abs() < 0.1 && (fy - 0.5).abs() > 0.1;
                let (w, h) = if en_y { (self.h, self.w) } else { (self.w, self.h) };
                let pose = |f: f64, bord: f64, l: f64| {
                    if f < 0.1 {
                        bord + self.prise - l
                    } else if f > 0.9 {
                        bord - self.prise
                    } else {
                        bord - l / 2.0
                    }
                };
                let x = pose(fx, px, w);
                // un coin se bride par le côté : la bride reste dans la profondeur du brut
                let y = if en_y {
                    pose(fy, py, h)
                } else if fy < 0.1 {
                    py
                } else if fy > 0.9 {
                    py - h
                } else {
                    py - h / 2.0
                };
                Clamp { name: libre(), kind: self.kind, head: ScrewHead::Depasse, round: false, margin: self.jeu, x, y, w, h, height: self.haut }
            })
            .collect()
    }
}

impl Assistant for AjoutBride {
    fn titre(&self) -> String {
        t!("Ajouter une bride").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("modele", t!("Modèle"), true), Etape::new("place", t!("Nombre et place"), true)]
    }

    fn consigne(&self, etape: &str) -> String {
        if etape == "modele" {
            t!("Mesurer ce qui est vraiment monté : la hauteur protège la fraise et l'écrou de la pince.")
        } else {
            t!("Cocher les endroits du brut, vus de dessus.")
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        if etape == "modele" {
            for k in ClampKind::ALL {
                if ui.radio(self.kind == k, k.label()).clicked() {
                    self.modele(k);
                }
            }
            champs::groupe(ui, st, t!("Cotes"), |ui| {
                if self.kind == ClampKind::Vis {
                    let avant = (self.tete, self.taille);
                    champs::ligne(ui, st, t!("Tête"), |ui| {
                        for t in ScrewHead::ALL {
                            ui.selectable_value(&mut self.tete, t, t.label());
                        }
                    });
                    champs::ligne(ui, st, t!("Taille"), |ui| {
                        for m in 3..=6 {
                            ui.selectable_value(&mut self.taille, m, format!("M{m}"));
                        }
                    });
                    if avant != (self.tete, self.taille) {
                        self.vis();
                    }
                    champs::ligne(ui, st, t!("Ø de la tête"), |ui| champs::nombre(ui, &mut self.w, 1.0, 50.0, "mm"));
                    champs::ligne(ui, st, t!("Du bord en X"), |ui| champs::nombre(ui, &mut self.bords[0], 0.0, 500.0, "mm"));
                    champs::ligne(ui, st, t!("Du bord en Y"), |ui| champs::nombre(ui, &mut self.bords[1], 0.0, 500.0, "mm"));
                } else {
                    champs::ligne(ui, st, t!("Longueur vers le brut"), |ui| champs::nombre(ui, &mut self.w, 1.0, 1000.0, "mm"));
                    champs::ligne(ui, st, t!("Largeur"), |ui| champs::nombre(ui, &mut self.h, 1.0, 1000.0, "mm"));
                    champs::ligne(ui, st, t!("Recouvre le brut de"), |ui| champs::nombre(ui, &mut self.prise, 0.0, 500.0, "mm"));
                }
                champs::ligne(ui, st, t!("Hauteur sur le brut"), |ui| champs::nombre(ui, &mut self.haut, 0.0, 200.0, "mm"));
                champs::ligne(ui, st, t!("Jeu autour"), |ui| champs::nombre(ui, &mut self.jeu, 0.0, 50.0, "mm"));
            });
            return;
        }
        egui::Grid::new("places-brides").spacing([18.0, 14.0]).show(ui, |ui| {
            for (i, (o, on)) in XyOrigin::ALL.iter().zip(&mut self.places).enumerate() {
                ui.checkbox(on, o.label());
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
        let n = self.places.iter().filter(|p| **p).count();
        champs::note(ui, st, &tf!("{n} pièce(s) de bridage. Chacune se règle ensuite dans le panneau de l'étape Brut."));
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        (etape == "place" && !self.places.contains(&true)).then(|| t!("Cocher au moins un endroit").to_owned())
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: t!("La zone interdite est la bride et son jeu. La fraise ne la traverse qu'au-dessus de sa hauteur.").to_owned(),
            page: Some(aide::url("cnc.brut")),
        }
    }

    fn libelle_fin(&self) -> String {
        t!("Ajouter").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }
}

/// Réglages d'une vis posée : tête, diamètre, distance de son axe au bord le plus proche.
fn vis_posee(ui: &mut Ui, pal: &Palette, cl: &mut Clamp, brut: [f64; 3]) {
    ui.horizontal_wrapped(|ui| {
        for t in ScrewHead::ALL {
            if ui.selectable_value(&mut cl.head, t, t.label()).changed() {
                cl.height = if t == ScrewHead::Depasse { 3.0 } else { 0.0 };
            }
        }
    });
    let [cx, cy] = cl.center();
    let bord = |ui: &mut Ui, nom: &str, c: f64, l: f64| {
        let loin = c > l / 2.0;
        let mut d = if loin { l - c } else { c };
        champ(ui, pal, nom, &mut d, -500.0..=5000.0);
        if loin { l - d } else { d }
    };
    let (nx, ny) = (bord(ui, t!("Du bord en X"), cx, brut[0]), bord(ui, t!("Du bord en Y"), cy, brut[1]));
    let mut d = cl.w;
    champ(ui, pal, t!("Ø de la tête"), &mut d, 1.0..=50.0);
    if (nx, ny, d) != (cx, cy, cl.w) {
        (cl.x, cl.y, cl.w, cl.h) = (nx - d / 2.0, ny - d / 2.0, d, d);
    }
}

/// Étape Brut : brides et zones de vissage, double face, cales.
pub(super) fn carte_brides(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let brut = c.project.stock.size;
    let mut retirer = None;
    let mut ajouter = false;
    super::onglets::carte(ui, pal, t!("Bridage"), t!("Bridage"), |ui| {
        if c.project.clamps.is_empty() {
            petit(ui, pal, t!("Aucune bride. La fraise contourne ou survole tout ce qui est déclaré ici."));
        }
        for (i, cl) in c.project.clamps.iter_mut().enumerate() {
            let sel = c.selected_clamp == Some(i);
            ui.horizontal(|ui| {
                if ui.selectable_label(sel, RichText::new(&cl.name).strong()).clicked() {
                    c.selected_clamp = if sel { None } else { Some(i) };
                }
                ui.label(RichText::new(cl.kind.label()).size(12.0).color(pal.weak));
                if ui.small_button("x").on_hover_text(t!("Supprimer")).clicked() {
                    retirer = Some(i);
                }
            });
            if sel {
                ui.text_edit_singleline(&mut cl.name);
                if cl.kind == ClampKind::Vis && cl.round {
                    vis_posee(ui, pal, cl, brut);
                } else {
                    champ(ui, pal, "X", &mut cl.x, -2000.0..=5000.0);
                    champ(ui, pal, "Y", &mut cl.y, -2000.0..=5000.0);
                    champ(ui, pal, t!("Largeur"), &mut cl.w, 1.0..=1000.0);
                    champ(ui, pal, t!("Profondeur"), &mut cl.h, 1.0..=1000.0);
                }
                champ(ui, pal, t!("Hauteur"), &mut cl.height, 0.0..=200.0);
                champ(ui, pal, t!("Jeu autour"), &mut cl.margin, 0.0..=50.0);
            }
        }
        ajouter = widgets::button(ui, pal, Some(Icon::Clamp), t!("Ajouter une bride..."), Kind::Component, true).clicked();
        ui.checkbox(&mut c.project.stock.tape, t!("Double face sous le brut"))
            .on_hover_text(t!("Se combine avec les vis et les brides. Aucune zone interdite, mais des ponts d'attache restent conseillés."));
        champ(ui, pal, t!("Cales dessous"), &mut c.project.stock.shims, 0.0..=200.0);
    });
    if let Some(i) = retirer {
        c.project.clamps.remove(i);
        c.selected_clamp = None;
    }
    if ajouter {
        c.ouvrir_bride();
    }
}

impl Cnc {
    pub(super) fn ouvrir_bride(&mut self) {
        let a = AjoutBride::new(self.project.stock.size);
        self.ouvrir(super::fenetres::Ouverte::Bride(Box::new(a)), "cnc-bride");
    }

    pub(super) fn poser_brides(&mut self, a: &AjoutBride, req: &mut Vec<Request>) {
        let v = a.brides(&self.project.clamps);
        req.push(Request::Status(tf!("{} : {} ajoutée(s)", a.kind.label(), v.len())));
        self.project.clamps.extend(v);
        self.selected_clamp = self.project.clamps.len().checked_sub(1);
        self.step = super::Step::Brut;
    }
}

// ---------------------------------------------------------------------- arrêts et montages

/// Étape Parcours : arrêt avant le parcours choisi (t250), et montage où il s'usine.
pub(super) fn carte_arret(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let Some(i) = c.selected_path.filter(|i| *i < c.project.toolpaths.len()) else { return };
    let brides: Vec<String> = c.project.clamps.iter().map(|b| b.name.clone()).collect();
    let montages: Vec<String> = c.project.setups.iter().map(|s| s.name.clone()).collect();
    let avant = c.project.toolpaths[i].clone();
    let mut t = avant.clone();
    super::onglets::carte(ui, pal, t!("Avant"), t!("Avant ce parcours"), |ui| {
        ui.label(RichText::new(&t.name).strong());
        if montages.len() > 1 {
            ui.horizontal(|ui| {
                widgets::caption(ui, pal, t!("Montage"));
                egui::ComboBox::from_id_salt("montage-parcours").selected_text(montages.get(t.setup).map_or("", String::as_str)).show_ui(ui, |ui| {
                    for (k, nom) in montages.iter().enumerate() {
                        ui.selectable_value(&mut t.setup, k, nom);
                    }
                });
            });
        }
        let mut arret = t.stop.is_some();
        if ui.checkbox(&mut arret, t!("Arrêter la machine et attendre")).changed() {
            t.stop = arret.then(Stop::default);
        }
        let Some(s) = &mut t.stop else {
            petit(ui, pal, t!("Pour contrôler, mesurer, ou changer une bride de place sans perdre le zéro."));
            return;
        };
        ui.add(egui::TextEdit::singleline(&mut s.note).hint_text(t!("Consigne : mesurer la poche...")));
        if !brides.is_empty() {
            egui::Grid::new("arret-brides").show(ui, |ui| {
                for h in [t!("Bride"), t!("Poser"), t!("Retirer")] {
                    ui.label(RichText::new(h).size(12.0).color(pal.weak));
                }
                ui.end_row();
                for b in &brides {
                    ui.label(b);
                    bascule(ui, &mut s.add, b, &mut s.remove);
                    bascule(ui, &mut s.remove, b, &mut s.add);
                    ui.end_row();
                }
            });
            petit(
                ui,
                pal,
                t!("Une bride à poser ici n'existe pas pour les parcours d'avant, une bride retirée ne gêne plus ceux d'après. Poser d'abord, retirer ensuite."),
            );
        }
    });
    if t != avant {
        c.retenir_suivi(&tf!("arrêt avant « {} »", t.name));
        c.project.toolpaths[i] = t;
    }
}

/// Case « ce nom est dans la liste » ; l'autre liste ne peut pas l'avoir aussi.
fn bascule(ui: &mut Ui, liste: &mut Vec<String>, nom: &str, autre: &mut Vec<String>) {
    let mut on = liste.iter().any(|x| x == nom);
    if ui.checkbox(&mut on, "").changed() {
        if on {
            liste.push(nom.to_owned());
            autre.retain(|x| x != nom);
        } else {
            liste.retain(|x| x != nom);
        }
    }
}

/// Étape Brut : montages successifs de la même pièce (t192).
pub(super) fn carte_montages(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let p = &mut c.project;
    let mut voir = None;
    let (mut ajouter, mut retirer) = (false, false);
    super::onglets::carte(ui, pal, t!("Montages"), t!("Montages"), |ui| {
        if p.setups.len() < 2 {
            petit(
                ui,
                pal,
                t!("Un seul montage. En ajouter un pour usiner le dessous, ou pour tenir la pièce autrement en cours de route : chacun a son brut, son zéro, ses brides et son programme."),
            );
        }
        for (i, s) in p.setups.iter().enumerate() {
            let n = p.toolpaths.iter().filter(|t| t.setup == i).count();
            if ui.radio(p.setup == i, tf!("{}  ({n} parcours)", s.name)).clicked() {
                voir = Some(i);
            }
        }
        if p.setups.len() > 1 {
            let k = p.setup;
            if let Some(s) = p.setups.get_mut(k) {
                ui.add(egui::TextEdit::singleline(&mut s.name).hint_text(t!("Nom")));
                ui.add(
                    egui::TextEdit::multiline(&mut s.note)
                        .desired_rows(2)
                        .hint_text(t!("Consigne : démonter les brides, visser par les trous 1 et 2, refaire le zéro...")),
                );
            }
            if k > 0 {
                egui::ComboBox::from_id_salt("montage-flip").selected_text(p.stock.flip.label()).show_ui(ui, |ui| {
                    for f in Flip::ALL {
                        ui.selectable_value(&mut p.stock.flip, f, f.label());
                    }
                });
                petit(
                    ui,
                    pal,
                    t!("Le dessin reste vu du dessus du premier montage ; la vue 3D et le programme sont retournés. Reprendre le même bord de référence, ou des trous de repérage percés au premier montage."),
                );
            }
        }
        ui.horizontal_wrapped(|ui| {
            ajouter = ui.button(t!("Ajouter un montage")).clicked();
            retirer =
                p.setups.len() > 1 && p.setup > 0 && ui.button(t!("Retirer celui-ci")).on_hover_text(t!("Ses parcours passent au premier montage")).clicked();
        });
    });
    if voir.is_some() || ajouter || retirer {
        c.selected_clamp = None;
        c.selected_path = None;
    }
    let p = &mut c.project;
    if let Some(i) = voir {
        p.show_setup(i);
    } else if ajouter {
        p.add_setup();
    } else if retirer {
        p.remove_setup();
    }
}

// ---------------------------------------------------------------------- planéité

/// Hauteurs relevées sur le brut posé (t267) : quatre coins et centre, par rapport au zéro.
#[derive(Debug, Clone, Default)]
pub(super) struct Planeite {
    z: [f64; 5],
    pub(super) ouvert: bool,
}

const POINTS: [&str; 5] = [n!("Avant gauche"), n!("Avant droit"), n!("Arrière droit"), n!("Arrière gauche"), n!("Centre")];
/// Écart au-delà duquel il faut agir (mm).
const SEUIL: f64 = 0.2;

impl Planeite {
    fn ecart(&self) -> f64 {
        let (a, b) = self.z.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), z| (a.min(*z), b.max(*z)));
        b - a
    }

    fn plus_haut(&self) -> usize {
        (0..self.z.len()).max_by(|a, b| self.z[*a].total_cmp(&self.z[*b])).unwrap_or(0)
    }

    /// Conseil d'après l'écart et la profondeur du parcours le moins profond.
    fn conseil(&self, mince: Option<f64>) -> String {
        let e = self.ecart();
        let haut = t!(POINTS[self.plus_haut()]).to_lowercase();
        if e < SEUIL / 2.0 {
            return t!("Brut bien à plat.").to_owned();
        }
        let gravure = mince
            .filter(|m| *m < 4.0 * e)
            .map(|m| tf!(" Le parcours le moins profond fait {} mm : sa profondeur variera à l'œil nu.", num(m)))
            .unwrap_or_default();
        if e <= SEUIL {
            return tf!("Écart faible : prendre le zéro Z au point le plus haut ({haut}).{gravure}");
        }
        // un coin bas isolé se cale, une bosse se surface
        let bosse = self.plus_haut() == 4;
        let remede = if bosse {
            t!("La plaque est bombée : la tenir au centre, ou la surfacer.")
        } else {
            t!("Caler les points bas, resserrer, puis mesurer de nouveau ; sinon surfacer le brut.")
        };
        tf!("{remede} Zéro Z au point le plus haut ({haut}).{gravure}")
    }
}

pub(super) fn carte_planeite(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let mince = c.project.toolpaths.iter().filter(|t| t.enabled).map(|t| t.depth).filter(|d| *d > 0.0).reduce(f64::min);
    let r = &mut c.planeite;
    super::onglets::carte(ui, pal, t!("Planéité"), t!("Planéité du brut posé"), |ui| {
        ui.checkbox(&mut r.ouvert, t!("Contrôler avant d'usiner"));
        if !r.ouvert {
            return;
        }
        petit(
            ui,
            pal,
            t!("Faire le zéro Z au premier point avec une feuille de papier, puis descendre au même frottement sur les autres et noter le Z affiché."),
        );
        for (nom, z) in POINTS.iter().zip(&mut r.z) {
            champ(ui, pal, t!(nom), z, -20.0..=20.0);
        }
        let e = r.ecart();
        let (i, coul) = if e > SEUIL { (Icon::Warn, pal.warn) } else { (Icon::Ok, pal.ok) };
        widgets::status_line(ui, pal, i, coul, &tf!("Écart de {} mm. {}", num((e * 100.0).round() / 100.0), r.conseil(mince)));
    });
}

// ---------------------------------------------------------------------- nid

/// Empreinte du brut dans le martyr (t268).
#[derive(Debug, Clone)]
pub(super) struct Nid {
    fond: f64,
    jeu: f64,
    pub(super) ouvert: bool,
}

impl Default for Nid {
    fn default() -> Self {
        Self { fond: 2.0, jeu: 0.15, ouvert: false }
    }
}

impl Nid {
    /// Programme du nid, avec la fraise et les vitesses de ce parcours. Z0 : dessus du martyr.
    fn programme(&self, p: &Project, t: &makercraft_mkc::Toolpath) -> String {
        use makercraft_cam::{Heights, Job, Operation, ToolGroup, gcode, job, ops};
        let r = t.tool.diameter / 2.0;
        let cut = ops::Cut {
            tool_radius: r,
            start_depth: 0.0,
            end_depth: self.fond,
            stepdown: t.stepdown.min(self.fond),
            feed: t.feed,
            plunge: t.plunge,
            climb: false,
            leave: 0.0,
        };
        let h = Heights::new(p.safe_z, 1.0);
        let mut warnings = Vec::new();
        let region = ops::nest([p.stock.size[0], p.stock.size[1]], self.jeu, r);
        let steps = ops::pocket(h, &[region], &cut, t.stepover.clamp(r * 0.2, r * 1.6), ops::Clearing::Rings, None, &mut warnings);
        let outil = makercraft_c2d::Tool {
            number: i64::from(t.tool.number.unwrap_or(1)),
            name: t.tool.name.clone(),
            kind: makercraft_c2d::ToolKind::Flat,
            diameter: t.tool.diameter,
            angle: 0.0,
        };
        let op = Operation { name: t!("Nid").into(), kind: t!("Poche").into(), rpm: t.rpm, steps, warnings, ..Operation::default() };
        let job = Job {
            title: t!("Nid dans le martyr - zero : coin avant gauche du nid, Z0 sur le martyr").into(),
            stock_size: (p.stock.size[0], p.stock.size[1], self.fond),
            stock_corner: (0.0, 0.0),
            machine: p.machine.name.clone(),
            heights: h,
            groups: vec![ToolGroup::new(outil, vec![op])],
            design: Vec::new(),
            warnings: Vec::new(),
            park: job::Park::Stock { margin: 0.0 },
            arcs: true,
            pouces: false,
            approach: 0.0,
            finesse: 0.0,
            z0_under: false,
            trial: job::Trial::None,
            material: String::new(),
        };
        gcode::write_all(&job)
    }
}

pub(super) fn carte_nid(c: &mut Cnc, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
    let fraise = c.project.toolpaths.iter().filter(|t| t.tool.kind == "flat").max_by(|a, b| a.tool.diameter.total_cmp(&b.tool.diameter)).cloned();
    let ep = c.project.machine.martyr.as_ref().map(|m| m.size[2]);
    let mut ecrire = false;
    super::onglets::carte(ui, pal, t!("Nid"), t!("Nid dans le martyr"), |ui| {
        ui.checkbox(&mut c.nid.ouvert, t!("Creuser une empreinte du brut"));
        if !c.nid.ouvert {
            petit(ui, pal, t!("Pour une série : chacun pose son brut dans l'empreinte, sans refaire le zéro X Y."));
            return;
        }
        champ(ui, pal, t!("Profondeur"), &mut c.nid.fond, 0.2..=20.0);
        champ(ui, pal, t!("Jeu autour"), &mut c.nid.jeu, 0.0..=2.0);
        let souci = match (&fraise, ep) {
            (None, _) => Some(t!("Créer d'abord un parcours avec une fraise droite : sa taille et ses vitesses serviront.")),
            (_, None) => Some(t!("Déclarer le martyr à l'étape Machine.")),
            (_, Some(e)) if c.nid.fond > e - 2.0 => Some(t!("Il faut garder au moins 2 mm de martyr sous l'empreinte.")),
            _ => None,
        };
        if let Some(s) = souci {
            widgets::status_line(ui, pal, Icon::Warn, pal.warn, s);
        }
        ecrire = widgets::button(ui, pal, Some(Icon::Export), t!("Programme du nid..."), Kind::Plain, souci.is_none()).clicked();
        petit(
            ui,
            pal,
            t!("Zéro au coin avant gauche de l'empreinte, Z0 sur le martyr. Attention aux vis du martyr : elles ne doivent pas se trouver dessous."),
        );
    });
    let (true, Some(t)) = (ecrire, fraise) else { return };
    let p = &c.project;
    let [x, y] = p.stock.on_table(p.machine.travel);
    let zone = [x - c.nid.jeu, y - c.nid.jeu, x + p.stock.size[0] + c.nid.jeu, y + p.stock.size[1] + c.nid.jeu];
    if let Some(z) = p
        .machine
        .zones
        .iter()
        .find(|z| z.x - z.margin < zone[2] && z.x + z.w + z.margin > zone[0] && z.y - z.margin < zone[3] && z.y + z.h + z.margin > zone[1])
    {
        req.push(Request::Status(tf!("Nid non écrit : « {} » se trouve dans l'empreinte, déplacer le brut sur la table", z.name)));
        return;
    }
    let texte = c.nid.programme(p, &t);
    let Some(f) = rfd::FileDialog::new().set_title(t!("Programme du nid")).add_filter(t!("G-code"), &["nc"]).set_file_name("nid.nc").save_file() else {
        return;
    };
    req.push(Request::Status(match std::fs::write(&f, texte) {
        Ok(()) => tf!("Nid écrit : {}", f.display()),
        Err(e) => format!("{} : {e}", f.display()),
    }));
}

// ---------------------------------------------------------------------- vue 3D

/// Table, martyr et fixations dans la vue 3D (t020, t031, t290) ; la table et le martyr sont deux
/// pièces, montrées chacune à part.
pub(super) fn scene(p: &Project, pal: &Palette, sc: &mut Scene3, [montrer_table, montrer_martyr, montrer_brut]: [bool; 3]) {
    let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
    let s = p.stock.size;
    let t = p.machine.travel;
    let (ox, oy) = toolpaths::stock_offset(p);
    let [tx, ty] = p.stock.on_table(t);
    // coin de la table vu du zéro pièce
    let (bx, by) = (ox - tx, oy - ty);
    let dessous = -s[2] - p.stock.shims;
    let mut table = dessous;
    if let Some(m) = &p.machine.martyr {
        let (x, y) = (bx + m.at[0], by + m.at[1]);
        table -= m.size[2];
        if montrer_martyr {
            let vis = p.machine.zones.iter().filter(|z| noyee(z)).map(|z| Trou {
                centre: [z.center()[0] - m.at[0], z.center()[1] - m.at[1]],
                tete: z.w,
                corps: PERCAGE,
                lamage: (z.head == ScrewHead::Lamee).then_some(LAMAGE),
            });
            let grille = m.grille.iter().flat_map(|g| g.centres().map(|centre| Trou { centre, tete: g.lamage[0], corps: g.percage, lamage: Some(g.lamage[1]) }));
            let trous: Vec<Trou> = vis.chain(grille).collect();
            sc.meshes.push(Mesh3 { mesh: garde(Piece::Martyr(m.size, trous)), at: [x, y, dessous], rgb: [176, 132, 86], opacity: 1.0 });
        }
    }
    // plateau de la machine du projet (`plateau.rs`), avec son vrai profil
    let plateau = super::plateau::de(&p.machine);
    let axes = plateau.axes();
    if montrer_table {
        sc.meshes.push(Mesh3 { mesh: garde(Piece::Table(plateau)), at: [bx, by, table], rgb: [186, 191, 198], opacity: 1.0 });
    }
    // vis et zones fixes, et l'écrou en T sous chacune des vis : elles vont avec le martyr
    for z in p.machine.zones.iter().filter(|_| montrer_martyr) {
        let [cx, cy] = z.center();
        let (x, y) = (bx + cx, by + cy);
        if z.round {
            if noyee(z) && p.machine.martyr.is_some() {
                // vis M6 au fond de sa fraisure : la tête, puis son six pans creux
                let lamee = z.head == ScrewHead::Lamee;
                let (r, haut) = if lamee { (z.w / 2.0 - 1.0, dessous - 1.0) } else { (z.w / 2.0 - 0.75, dessous - 0.75) };
                let tete = if lamee { Piece::Tete(r, r, LAMAGE - 1.0) } else { Piece::Tete(r, 3.0, r - 3.0) };
                sc.lines.push(Line3 { points: cercle(x, y, z.w / 2.0, dessous + 0.1), rgb: rgb(pal.bad), width: 1.6, on_top: false });
                sc.lines.push(Line3 { points: hexagone(x, y, 2.3, haut + 0.05), rgb: [40, 42, 46], width: 1.6, on_top: false });
                sc.meshes.push(Mesh3 { mesh: garde(tete), at: [x, y, haut], rgb: [150, 156, 164], opacity: 1.0 });
            } else {
                sc.lines.push(Line3 { points: cercle(x, y, z.w / 2.0, dessous + z.height + 0.1), rgb: rgb(pal.bad), width: 1.6, on_top: false });
            }
            // écrou en T, 30 mm le long de la rainure
            if !axes.is_empty() {
                sc.boxes.push(Box3 { min: [x - 15.0, y - 8.0, table - 10.0], max: [x + 15.0, y + 8.0, table - 4.1], rgb: [90, 94, 102], opacity: 1.0 });
            }
        } else {
            sc.boxes.push(Box3 {
                min: [bx + z.x, by + z.y, dessous],
                max: [bx + z.x + z.w, by + z.y + z.h, dessous + z.height.max(0.2)],
                rgb: rgb(pal.bad),
                opacity: 0.6,
            });
        }
    }
    if p.stock.tape && montrer_brut {
        // deux bandes de 50 mm sous le brut
        let l = 50.0_f64.min(s[1] / 3.0);
        for f in [0.25, 0.75] {
            let y = oy + s[1] * f - l / 2.0;
            sc.boxes.push(Box3 { min: [ox, y, dessous - 0.05], max: [ox + s[0], y + l, dessous + 0.15], rgb: [232, 214, 120], opacity: 0.9 });
        }
    }
}

/// Perçage du martyr pour une vis M6.
const PERCAGE: f64 = 6.6;
/// Profondeur du lamage de sa tête cylindrique.
const LAMAGE: f64 = 5.0;

/// Vis au ras du martyr : sa fraisure se voit dans le bois.
fn noyee(z: &Clamp) -> bool {
    z.round && z.height <= 0.0 && z.w > PERCAGE
}

/// Une pièce de la table, telle qu'elle est maillée.
#[derive(Clone, PartialEq)]
enum Piece {
    Table(super::plateau::Plateau),
    Martyr([f64; 3], Vec<Trou>),
    /// Rayon en haut, en bas, hauteur.
    Tete(f64, f64, f64),
}

/// Maillage d'une pièce, gardé tant qu'elle ne change pas : la vue 3D se redessine quand elle reçoit
/// un autre maillage.
fn garde(piece: Piece) -> Arc<Mesh> {
    thread_local! {
        static GARDE: RefCell<Vec<(Piece, Arc<Mesh>)>> = const { RefCell::new(Vec::new()) };
    }
    GARDE.with_borrow_mut(|g| {
        if let Some((_, m)) = g.iter().find(|(p, _)| *p == piece) {
            return m.clone();
        }
        let m = Arc::new(match &piece {
            Piece::Table(t) => view3d::profile_mesh(&t.coupe(), t.taille[0]),
            Piece::Martyr(taille, trous) => view3d::plaque_mesh(*taille, trous),
            Piece::Tete(r, bas, h) => view3d::tete_mesh(*r, *bas, *h),
        });
        if g.len() >= 8 {
            g.remove(0);
        }
        g.push((piece, m.clone()));
        m
    })
}

fn hexagone(x: f64, y: f64, r: f64, z: f64) -> Vec<[f64; 3]> {
    (0..=6)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / 6.0;
            [x + r * a.cos(), y + r * a.sin(), z]
        })
        .collect()
}

fn cercle(x: f64, y: f64, r: f64, z: f64) -> Vec<[f64; 3]> {
    (0..=32)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / 32.0;
            [x + r * a.cos(), y + r * a.sin(), z]
        })
        .collect()
}

/// Une bride en 3D : pavé, ou tête de vis, avec sa zone interdite (jeu compris) au ras du brut.
pub(super) fn bride3d(c: &Clamp, off: (f64, f64), rgb: [u8; 3], zone: [u8; 3], sc: &mut Scene3) {
    let [x, y] = [c.x + off.0, c.y + off.1];
    let j = c.margin.max(0.0);
    let tour = if c.round {
        cercle(x + c.w / 2.0, y + c.h / 2.0, c.w.min(c.h) / 2.0 + j, 0.1)
    } else {
        let (a, b, d, e) = (x - j, y - j, x + c.w + j, y + c.h + j);
        vec![[a, b, 0.1], [d, b, 0.1], [d, e, 0.1], [a, e, 0.1], [a, b, 0.1]]
    };
    sc.lines.push(Line3 { points: tour, rgb: zone, width: 2.6, on_top: true });
    if c.round && c.head != ScrewHead::Depasse {
        // tête noyée : son bord affleure ; lamage droit ou cône vers le corps de la vis
        let (r, cx, cy) = (c.w.min(c.h) / 2.0, x + c.w / 2.0, y + c.h / 2.0);
        let (fond, bas) = if c.head == ScrewHead::Lamee { (r, r * 1.1) } else { (r * 0.45, r * 0.55) };
        for (r, z) in [(r, 0.1), (fond, -bas)] {
            sc.lines.push(Line3 { points: cercle(cx, cy, r, z), rgb, width: 2.0, on_top: true });
        }
        return;
    }
    if c.round {
        let r = c.w.min(c.h) / 2.0;
        for z in [0.1, c.height] {
            sc.lines.push(Line3 { points: cercle(x + c.w / 2.0, y + c.h / 2.0, r, z), rgb, width: 2.0, on_top: false });
        }
        let k = r * std::f64::consts::FRAC_1_SQRT_2;
        let (cx, cy) = (x + c.w / 2.0, y + c.h / 2.0);
        sc.boxes.push(Box3 { min: [cx - k, cy - k, 0.0], max: [cx + k, cy + k, c.height], rgb, opacity: 1.0 });
        return;
    }
    let bas = if c.kind == ClampKind::Mors || c.kind == ClampKind::Butee { -8.0 } else { 0.0 };
    sc.boxes.push(Box3 { min: [x, y, bas], max: [x + c.w, y + c.h, c.height], rgb, opacity: if c.kind == ClampKind::Zone { 0.4 } else { 1.0 } });
}

/// Rectangles de la table et du martyr dans la vue 2D (t033), dans le repère du dessin.
pub(super) fn cadres2d(p: &Project) -> (Vec<[f64; 2]>, Option<Vec<[f64; 2]>>) {
    let m = Montage::de(p);
    let (ox, oy) = toolpaths::stock_offset(p);
    let t = p.machine.travel;
    let [tx, ty] = p.stock.on_table(t);
    let (bx, by) = (ox - tx, oy - ty);
    let cadre = |x: f64, y: f64, w: f64, h: f64| {
        [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)]
            .map(|(a, b)| {
                let q = m.vers_dessin(makercraft_geom::Vec2::new(a, b));
                [q.x, q.y]
            })
            .to_vec()
    };
    let [pw, ph, _] = super::plateau::de(&p.machine).taille;
    (cadre(bx, by, pw, ph), p.machine.martyr.as_ref().map(|k| cadre(bx + k.at[0], by + k.at[1], k.size[0], k.size[1])))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cotes de « spoilboard MDF 300x180x8 M6.sc » : entraxes 270 x 135, chaque vis dans une rainure.
    #[test]
    fn the_spoilboard_screws_fall_in_the_slots() {
        let m = Martyr { size: [300.0, 180.0, 8.0], at: [0.0, 0.0], ..Martyr::default() };
        let c: Vec<_> = m.screws([15.0, 22.5]).iter().map(Clamp::center).collect();
        assert!((c[1][0] - c[0][0] - 270.0).abs() < 1e-9 && (c[3][1] - c[0][1] - 135.0).abs() < 1e-9, "{c:?}");
        // rainures de la table : 22,5 puis tous les 45 mm
        assert!(c.iter().all(|p| ((p[1] - 22.5) / 45.0).fract().abs() < 1e-9), "{c:?}");
    }

    #[test]
    fn les_brides_se_posent_au_bord_du_brut() {
        let mut a = AjoutBride::new([100.0, 80.0, 10.0]);
        let v = a.brides(&[]);
        assert_eq!(v.len(), 2);
        // à gauche : 40 mm de long, 10 mm sur le brut
        assert!(v.iter().any(|c| (c.x, c.y, c.w, c.h) == (-30.0, 30.0, 40.0, 20.0)), "{v:?}");
        assert!(v.iter().any(|c| (c.x, c.y) == (90.0, 30.0)), "{v:?}");
        a.modele(ClampKind::Vis);
        let v = a.brides(&[Clamp { name: "Vis 1".into(), ..Clamp::default() }]);
        assert_eq!(v.len(), 4);
        assert!(v.iter().all(|c| c.round && c.name != "Vis 1"));
        // à 7,5 mm des bords, tête fraisée M3 au ras du brut
        let en = |v: &[Clamp], x: f64, y: f64| v.iter().any(|c| (c.center()[0] - x).abs() < 1e-9 && (c.center()[1] - y).abs() < 1e-9);
        assert!(en(&v, 7.5, 7.5) && en(&v, 92.5, 72.5), "{v:?}");
        assert!(v.iter().all(|c| c.height == 0.0 && c.head == ScrewHead::Fraisee && c.w == 6.72));
        a.bords = [10.0, 5.0];
        assert!(en(&a.brides(&[]), 10.0, 75.0));
        // mors : devant et derrière, sans recouvrir le brut
        a.modele(ClampKind::Mors);
        let v = a.brides(&[]);
        assert!(v.iter().any(|c| (c.y, c.h, c.w) == (-20.0, 20.0, 100.0)) && v.iter().any(|c| c.y == 80.0), "{v:?}");
    }

    #[test]
    fn le_nid_laisse_entrer_les_coins() {
        let mut p = Project::default();
        p.stock.size = [60.0, 40.0, 10.0];
        let t = makercraft_mkc::Toolpath {
            tool: makercraft_mkc::PathTool { kind: "flat".into(), diameter: 4.0, ..Default::default() },
            feed: 500.0,
            plunge: 100.0,
            rpm: 8000.0,
            stepdown: 1.0,
            stepover: 1.6,
            ..Default::default()
        };
        let g = Nid::default().programme(&p, &t);
        let nombres = |axe: char| {
            g.lines()
                .filter(|l| l.starts_with('G'))
                .flat_map(|l| l.split_whitespace().filter_map(move |m| m.strip_prefix(axe)?.parse::<f64>().ok()).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        // centre de la fraise à moins d'un rayon du coin de la plaque
        let min = nombres('X').into_iter().fold(f64::MAX, f64::min);
        assert!((1.2..1.5).contains(&(min + 0.15)) || min == 0.0, "{min}");
        assert!(nombres('Z').into_iter().fold(f64::MAX, f64::min) == -2.0);
    }

    #[test]
    fn la_planeite_conseille() {
        let p = |z| Planeite { z, ouvert: true };
        assert!(p([0.0, 0.02, 0.0, -0.03, 0.0]).conseil(None).contains("à plat"));
        assert!(p([0.0, 0.5, 0.0, 0.0, 0.0]).conseil(None).contains("Caler"));
        assert!(p([0.0, 0.0, 0.0, 0.0, 0.6]).conseil(None).contains("bombée"));
        assert!(p([0.0, 0.15, 0.0, 0.0, 0.0]).conseil(Some(0.3)).contains("moins profond"));
    }
}
