//! Fenêtre d'options à l'import et à l'export (t300), la même pour tous les formats, avec un
//! aperçu : unité et échelle, calques à prendre, position sur le brut, remplacer ou ajouter,
//! petits trous à fermer. Pour une pièce STL (t283) : sens de pose, et contour tiré à une hauteur.
//! Les derniers choix sont gardés par format dans `echanges.json` (dossier des préférences).

use makercraft_langue::unites;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, ComboBox, Sense, Shape, Stroke, Ui, vec2};
use makercraft_langue::{n, pl, t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_cam::gcode::num;
use makercraft_cam::maillage::Maillage;
use makercraft_dao::Sketch;
use makercraft_dao::text::Stroke as Trace;
use makercraft_geom::{Bounds2, Vec2};
use serde::{Deserialize, Serialize};

use super::fenetres::Ouverte;
use super::{Cnc, Request, Step, toolpaths, verif};
use crate::aide;
use crate::fichiers_charly::{ABSENTE, Lecteur};
use crate::prefs::Prefs;

/// Unités proposées : libellé, millimètres par unité.
const UNITES: &[(&str, f64)] = &[(n!("Millimètres"), 1.0), (n!("Centimètres"), 10.0), (n!("Mètres"), 1000.0), (n!("Pouces"), 25.4), (n!("Pieds"), 304.8)];
const SENS: &[&str] = &[n!("Telle quelle"), n!("Couchée vers l'avant"), n!("Couchée sur le côté"), n!("Retournée")];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Place {
    /// Les coordonnées du fichier, depuis le coin avant gauche du brut.
    Fichier,
    #[default]
    Coin,
    Centre,
}

/// Derniers choix pour un format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Choix {
    place: Place,
    remplacer: bool,
    /// Trous fermés jusqu'à cette largeur (mm), 0 : aucun.
    fermer: f64,
    /// Export : page du PDF (« A4 »...), échelle, contour du brut, construction et cotes.
    page: Option<String>,
    echelle: Option<f64>,
    brut: bool,
    reperes: bool,
}

impl Default for Choix {
    fn default() -> Self {
        Self { place: Place::Coin, remplacer: false, fermer: 0.05, page: None, echelle: None, brut: false, reperes: false }
    }
}

fn memoire() -> BTreeMap<String, Choix> {
    std::fs::read_to_string(Prefs::dir().join("echanges.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn retenir(format: &str, c: &Choix) {
    let mut m = memoire();
    m.insert(format.to_owned(), c.clone());
    if let Ok(t) = serde_json::to_string_pretty(&m) {
        let _ = std::fs::create_dir_all(Prefs::dir());
        let _ = std::fs::write(Prefs::dir().join("echanges.json"), t);
    }
}

/// Un calque du fichier : nom, tracés pour l'aperçu, pris ou non.
struct Calque {
    nom: String,
    traces: Vec<Trace>,
    pris: bool,
}

fn calques(s: &Sketch, tous: bool) -> Vec<Calque> {
    s.layers()
        .into_iter()
        .filter(|l| l.objects > 0 && l.name != "Defpoints")
        .map(|l| Calque {
            traces: s.contours(&l.name, 0.1).into_iter().map(|p| Trace { points: p.points, closed: p.closed }).collect(),
            pris: tous || !makercraft_dao::sketch::is_reference_layer(&l.name),
            nom: l.name,
        })
        .collect()
}

fn boite<'a>(c: impl Iterator<Item = &'a Trace>) -> Bounds2 {
    let mut b = Bounds2::EMPTY;
    c.flat_map(|t| &t.points).for_each(|p| b.include(*p));
    b
}

/// Dessin rendu par l'Interface Charly.
fn esquisse(titre: &str, calques: &[(String, Vec<Trace>)]) -> Result<Sketch, String> {
    let mut s = Sketch::new();
    for (nom, v) in calques {
        let libre = s.free_layer_name(nom);
        s.add_strokes(titre, &libre, v)?;
    }
    if s.objects() == 0 { Err(t!("aucun tracé dans la matière dans ce fichier").into()) } else { Ok(s) }
}

/// Aperçu : les tracés à l'échelle, le brut derrière.
fn apercu(ui: &mut Ui, st: &Style, traces: &[(&Trace, bool)], brut: Option<[f64; 4]>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect(r, 6.0, st.carte, Stroke::new(1.0, st.filet), egui::StrokeKind::Inside);
    let mut b = boite(traces.iter().map(|(t, _)| *t));
    if let Some(s) = brut {
        b.include(Vec2::new(s[0], s[1]));
        b.include(Vec2::new(s[2], s[3]));
    }
    if b.is_empty() {
        p.text(r.center(), egui::Align2::CENTER_CENTER, t!("Rien à montrer"), egui::FontId::proportional(13.0), st.faible);
        return;
    }
    let (t, c) = (b.size(), (b.min + b.max) * 0.5);
    let k = (f64::from(r.width() - 24.0) / t.x.max(1e-6)).min(f64::from(r.height() - 24.0) / t.y.max(1e-6));
    let ecran = |q: Vec2| r.center() + vec2(((q.x - c.x) * k) as f32, (-(q.y - c.y) * k) as f32);
    if let Some(s) = brut {
        let q = egui::Rect::from_two_pos(ecran(Vec2::new(s[0], s[1])), ecran(Vec2::new(s[2], s[3])));
        p.rect(q, 0.0, st.panneau, Stroke::new(1.0, st.faible), egui::StrokeKind::Middle);
    }
    for (t, pris) in traces {
        let mut pts: Vec<egui::Pos2> = t.points.iter().map(|q| ecran(*q)).collect();
        if t.closed {
            pts.extend(pts.first().copied());
        }
        p.add(Shape::line(pts, if *pris { Stroke::new(1.5, st.accent) } else { Stroke::new(1.0, st.discret) }));
    }
}

fn dimensions(b: Bounds2) -> String {
    if b.is_empty() { t!("vide").to_owned() } else { unites::texte(format!("{} x {} mm", num(b.size().x), num(b.size().y))) }
}

fn liste_calques(ui: &mut Ui, st: &Style, cs: &mut [Calque]) {
    champs::groupe(ui, st, t!("Calques"), |ui| {
        egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
            for c in cs {
                ui.checkbox(&mut c.pris, format!("{}  ({})", c.nom, pl!(c.traces.len(), "{n} tracé", "{n} tracés")));
            }
        });
    });
}

enum Source {
    Dessin(Box<Sketch>),
    Piece(Maillage),
}

pub(super) struct Importer {
    fichier: String,
    format: String,
    source: Source,
    calques: Vec<Calque>,
    unite: usize,
    /// Le fichier dit son unité.
    unite_dite: bool,
    echelle: f64,
    choix: Choix,
    brut: [f64; 4],
    dessin_vide: bool,
    /// Dimensions du brut données par le fichier, et si on les prend.
    brut_lu: Option<[f64; 3]>,
    prendre_brut: bool,
    // STL
    sens: usize,
    montrer: bool,
    contour: bool,
    z: f64,
    pose: Maillage,
    pose_pour: (usize, f64),
}

impl Importer {
    pub(super) fn lire(path: &Path, lecteur: Option<&Lecteur>, brut: [f64; 4], dessin_vide: bool) -> Result<Self, String> {
        let format = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let mut unite = Some(1.0);
        let mut brut_lu = None;
        let source = match format.as_str() {
            "stl" => {
                let m = Maillage::lire_stl(&bytes)?;
                unite = m.unite_probable().map(|(_, k)| k);
                Source::Piece(m)
            }
            "svg" => {
                let d = makercraft_dao::svg::lire(&bytes)?;
                if d.calques.is_empty() {
                    return Err(t!("aucun tracé dans ce SVG (les textes sont à passer en chemins dans le logiciel de dessin)").into());
                }
                let mut s = Sketch::new();
                for (nom, t) in &d.calques {
                    let libre = s.free_layer_name(nom);
                    s.add_strokes(t!("Import SVG"), &libre, t)?;
                }
                Source::Dessin(Box::new(s))
            }
            "dxf" | "dwg" => {
                let mut s = Sketch::from_bytes(&bytes, &format!("dessin.{format}"))?;
                unite = s.mm_par_unite();
                if s.objects() == 0 {
                    return Err(t!("ce dessin ne contient aucun objet dans l'espace objet").into());
                }
                s.eclater_blocs();
                Source::Dessin(Box::new(s))
            }
            "cao" | "fao" | "pcb" => {
                let lu = lecteur.ok_or(t!(ABSENTE))?.lire(path)?;
                brut_lu = lu.brut;
                Source::Dessin(Box::new(esquisse(t!("Import Charly"), &lu.calques())?))
            }
            _ => return Err(tf!("format non pris en charge ici : .{format}")),
        };
        let calques = if let Source::Dessin(s) = &source { calques(s, false) } else { Vec::new() };
        let choix = memoire()
            .remove(&format)
            .unwrap_or_else(|| Choix { place: if brut_lu.is_some() { Place::Fichier } else { Place::Coin }, ..Choix::default() });
        let brut_lu = brut_lu.filter(|b| b.iter().all(|v| *v > 0.0));
        let k = unite.unwrap_or(1.0);
        let mut i = Self {
            fichier: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            unite: UNITES.iter().position(|(_, u)| (u - k).abs() < 1e-9).unwrap_or(0),
            unite_dite: unite.is_some() && format != "stl",
            format,
            source,
            calques,
            echelle: 100.0,
            choix,
            brut,
            dessin_vide,
            brut_lu,
            prendre_brut: dessin_vide && brut_lu.is_some(),
            sens: 0,
            montrer: true,
            contour: true,
            z: 0.0,
            pose: Maillage::default(),
            pose_pour: (usize::MAX, 0.0),
        };
        i.reposer();
        Ok(i)
    }

    fn facteur(&self) -> f64 {
        UNITES[self.unite].1 * self.echelle / 100.0
    }

    /// Pièce STL reposée quand le sens ou l'échelle change ; la coupe se place à mi-hauteur.
    fn reposer(&mut self) {
        let voulu = (self.sens, self.facteur());
        if let Source::Piece(m) = &self.source
            && self.pose_pour != voulu
        {
            self.pose = m.poser(voulu.1, voulu.0 as u8);
            self.pose_pour = voulu;
            self.z = (-self.pose.taille()[2] * 50.0).round() / 100.0;
        }
    }

    /// Tracés pris, à l'échelle et à leur place sur le brut.
    fn traces(&self) -> Vec<Trace> {
        let k = self.facteur();
        let (v, k): (Vec<Trace>, f64) = match &self.source {
            Source::Dessin(_) => (self.calques.iter().filter(|c| c.pris).flat_map(|c| c.traces.iter().cloned()).collect(), k),
            Source::Piece(_) => (self.pose.coupe(self.z).into_iter().map(|c| Trace { points: c.points, closed: c.closed }).collect(), 1.0),
        };
        let mis: Vec<Trace> = v.into_iter().map(|t| Trace { points: t.points.into_iter().map(|p| p * k).collect(), closed: t.closed }).collect();
        let d = self.decalage(boite(mis.iter()));
        mis.into_iter().map(|t| Trace { points: t.points.into_iter().map(|p| p + d).collect(), closed: t.closed }).collect()
    }

    /// Déplacement qui met la boîte `b` (déjà à l'échelle) à la place choisie.
    fn decalage(&self, b: Bounds2) -> Vec2 {
        let s = self.brut;
        if b.is_empty() {
            return Vec2::ZERO;
        }
        // la vue 3D pose la pièce au milieu du brut : son contour doit tomber dessous
        if matches!(self.source, Source::Piece(_)) {
            return Vec2::new((s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0);
        }
        match self.choix.place {
            Place::Fichier => Vec2::new(s[0], s[1]),
            Place::Coin => Vec2::new(s[0], s[1]) - b.min,
            Place::Centre => Vec2::new((s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0) - (b.min + b.max) * 0.5,
        }
    }
}

impl Assistant for Importer {
    fn titre(&self) -> String {
        tf!("Importer {}", self.fichier)
    }

    fn etapes(&self) -> Vec<Etape> {
        let piece = matches!(self.source, Source::Piece(_));
        vec![Etape::new("contenu", if piece { t!("Pièce") } else { t!("Contenu et taille") }, true), Etape::new("place", if piece { t!("Contour") } else { t!("Place") }, true)]
    }

    fn consigne(&self, etape: &str) -> String {
        match (etape, &self.source) {
            ("contenu", Source::Piece(_)) => t!("Un STL ne dit pas son unité : comparer la taille affichée à celle de la vraie pièce.").to_owned(),
            ("contenu", _) => t!("Vérifier la taille obtenue : une erreur d'unité se voit tout de suite ici.").to_owned(),
            (_, Source::Piece(_)) => t!("La pièce est coupée à la hauteur choisie ; la coupe devient un contour du dessin.").to_owned(),
            _ => t!("Où poser le dessin, et ce que devient celui du projet.").to_owned(),
        }
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        let piece = matches!(self.source, Source::Piece(_));
        self.reposer();
        let t = self.traces();
        let vus: Vec<(&Trace, bool)> = t.iter().map(|t| (t, true)).collect();
        apercu(ui, st, &vus, (etape == "place" || piece).then_some(self.brut));
        let b = boite(t.iter());
        let ouverts = t.iter().filter(|t| !t.closed).count();
        if piece {
            let [x, y, z] = self.pose.taille();
            champs::note(ui, st, &tf!("Pièce de {} x {} x {} mm, {} triangles.", num(x), num(y), num(z), self.pose.triangles.len()));
        } else {
            champs::note(ui, st, &tf!("{} tracés, dont {ouverts} ouverts. Dimensions : {}.", t.len(), dimensions(b)));
        }
        if etape == "contenu" {
            champs::groupe(ui, st, t!("Taille"), |ui| {
                champs::ligne(ui, st, t!("Unité du fichier"), |ui| {
                    ComboBox::from_id_salt("import-unite").selected_text(t!(UNITES[self.unite].0)).show_ui(ui, |ui| {
                        for (i, (n, _)) in UNITES.iter().enumerate() {
                            ui.selectable_value(&mut self.unite, i, t!(*n));
                        }
                    });
                    ui.label(if self.unite_dite { t!("indiquée par le fichier") } else { t!("le fichier ne la dit pas") });
                });
                champs::ligne(ui, st, t!("Échelle"), |ui| champs::nombre(ui, &mut self.echelle, 0.1, 10000.0, "%"));
                if piece {
                    champs::ligne(ui, st, t!("Sens"), |ui| {
                        ComboBox::from_id_salt("import-sens").selected_text(t!(SENS[self.sens])).show_ui(ui, |ui| {
                            for (i, n) in SENS.iter().enumerate() {
                                ui.selectable_value(&mut self.sens, i, t!(*n));
                            }
                        });
                    });
                }
            });
            if !piece {
                liste_calques(ui, st, &mut self.calques);
            }
            return;
        }
        if piece {
            champs::groupe(ui, st, t!("Que faire de la pièce"), |ui| {
                ui.checkbox(&mut self.montrer, t!("La montrer dans la vue 3D, au milieu du brut"));
                ui.checkbox(&mut self.contour, t!("Ajouter son contour au dessin"));
                if self.contour {
                    let h = self.pose.taille()[2];
                    champs::ligne(ui, st, t!("Hauteur de coupe"), |ui| champs::nombre(ui, &mut self.z, -h, 0.0, "mm"));
                    champs::note(ui, st, t!("0 est le dessus de la pièce, les valeurs descendent."));
                    if ouverts > 0 {
                        champs::alerte(ui, st, t!("La coupe n'est pas fermée : le fichier a des trous. Essayer une autre hauteur, ou réparer la pièce dans son logiciel."));
                    }
                }
            });
            return;
        }
        champs::groupe(ui, st, t!("Position"), |ui| {
            ui.radio_value(&mut self.choix.place, Place::Coin, t!("Au coin avant gauche du brut"));
            ui.radio_value(&mut self.choix.place, Place::Centre, t!("Au centre du brut"));
            ui.radio_value(&mut self.choix.place, Place::Fichier, t!("Coordonnées du fichier, depuis le coin du brut"));
        });
        if let Some([x, y, z]) = self.brut_lu {
            champs::groupe(ui, st, t!("Brut"), |ui| {
                let dit = tf!("Prendre celui du fichier : {} x {} x {} mm", num(x), num(y), num(z));
                champs::coche(ui, st, &mut self.prendre_brut, &dit, t!("Garder celui du projet"));
            });
        }
        champs::groupe(ui, st, t!("Dessin du projet"), |ui| {
            ui.add_enabled_ui(!self.dessin_vide, |ui| {
                champs::coche(ui, st, &mut self.choix.remplacer, t!("Remplacer le dessin actuel"), t!("Ajouter au dessin actuel"));
            });
            champs::ligne(ui, st, t!("Fermer les trous jusqu'à"), |ui| champs::nombre(ui, &mut self.choix.fermer, 0.0, 2.0, "mm"));
        });
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        let piece = matches!(self.source, Source::Piece(_));
        if !piece && !self.calques.iter().any(|c| c.pris) {
            return Some(t!("Aucun calque coché").into());
        }
        (etape == "place" && piece && !self.montrer && !self.contour).then(|| t!("Rien à importer").into())
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: t!("Les tracés sont vérifiés après l'import : les défauts trouvés s'affichent à l'étape Dessin.").into(), page: Some(aide::url("cnc.dessin")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Importer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        retenir(&self.format, &self.choix);
        Ok(())
    }
}

pub(super) struct Exporter {
    pdf: bool,
    calques: Vec<Calque>,
    choix: Choix,
    brut: [f64; 4],
}

impl Exporter {
    fn new(s: &Sketch, brut: [f64; 4], pdf: bool) -> Self {
        let choix = memoire().remove(if pdf { "pdf" } else { "export" }).unwrap_or_default();
        Self { pdf, calques: calques(s, choix.reperes), choix, brut }
    }

    /// Le dessin à écrire : calques cochés, contour du brut si demandé, à l'échelle (hors PDF, où
    /// c'est la page qui est à l'échelle).
    fn dessin(&self, s: &Sketch) -> Result<Sketch, String> {
        let mut d = Sketch::from_bytes(&s.to_bytes("dessin.dxf")?, "dessin.dxf")?;
        let noms: Vec<String> = self.calques.iter().filter(|c| c.pris).map(|c| c.nom.clone()).collect();
        d.garder(&noms)?;
        if self.choix.brut {
            let b = self.brut;
            let points = vec![Vec2::new(b[0], b[1]), Vec2::new(b[2], b[1]), Vec2::new(b[2], b[3]), Vec2::new(b[0], b[3])];
            let nom = d.free_layer_name(t!("Brut"));
            d.add_strokes(t!("Brut"), &nom, &[Trace { points, closed: true }])?;
        }
        if !self.pdf
            && let Some(k) = self.choix.echelle
        {
            d.poser(k, Vec2::ZERO)?;
        }
        Ok(d)
    }
}

impl Assistant for Exporter {
    fn titre(&self) -> String {
        if self.pdf { t!("Exporter en PDF") } else { t!("Exporter le dessin") }.to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("export", t!("Contenu"), true)]
    }

    fn consigne(&self, _etape: &str) -> String {
        t!("Ce qui est en orange sera exporté.").to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, _etape: &str, st: &Style) {
        let t: Vec<(&Trace, bool)> = self.calques.iter().flat_map(|c| c.traces.iter().map(|t| (t, c.pris))).collect();
        apercu(ui, st, &t, self.choix.brut.then_some(self.brut));
        let mut b = boite(t.iter().filter(|(_, p)| *p).map(|(t, _)| *t));
        if self.choix.brut {
            b.include(Vec2::new(self.brut[0], self.brut[1]));
            b.include(Vec2::new(self.brut[2], self.brut[3]));
        }
        champs::note(ui, st, &tf!("Dimensions : {}.", dimensions(b)));
        liste_calques(ui, st, &mut self.calques);
        champs::groupe(ui, st, if self.pdf { t!("Page") } else { t!("Taille") }, |ui| {
            if self.pdf {
                champs::ligne(ui, st, t!("Format"), |ui| {
                    ComboBox::from_id_salt("export-page").selected_text(self.choix.page.as_deref().unwrap_or(t!("Le plus petit qui convient"))).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.choix.page, None, t!("Le plus petit qui convient"));
                        for (n, ..) in makercraft_dao::sketch::PAGES {
                            ui.selectable_value(&mut self.choix.page, Some((*n).to_owned()), *n);
                        }
                    });
                });
            }
            let mut imposee = self.choix.echelle.is_some();
            ui.checkbox(&mut imposee, if self.pdf { t!("Imposer l'échelle (sinon 1 si ça tient)") } else { t!("Changer l'échelle") });
            if imposee {
                let k = self.choix.echelle.get_or_insert(1.0);
                champs::ligne(ui, st, t!("Échelle"), |ui| champs::nombre(ui, k, 0.01, 100.0, ""));
            } else {
                self.choix.echelle = None;
            }
            ui.checkbox(&mut self.choix.brut, t!("Ajouter le contour du brut"));
        });
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        (!self.calques.iter().any(|c| c.pris)).then(|| t!("Aucun calque coché").into())
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide { texte: t!("Imprimer le PDF à 100 %, sans « ajuster à la page », pour garder l'échelle.").into(), page: Some(aide::url("cnc.dessin")) }
    }

    fn libelle_fin(&self) -> String {
        t!("Choisir le fichier...").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.choix.reperes = self.calques.iter().any(|c| c.pris && makercraft_dao::sketch::is_reference_layer(&c.nom));
        retenir(if self.pdf { "pdf" } else { "export" }, &self.choix);
        Ok(())
    }
}

impl Cnc {
    /// Ruban, Importer : choix du fichier puis fenêtre d'options.
    pub(super) fn ouvrir_import(&mut self, titre: &str, filtre: &str, ext: &[&str], req: &mut Vec<Request>) {
        let Some(p) = rfd::FileDialog::new().set_title(titre).add_filter(filtre, ext).pick_file() else { return };
        match Importer::lire(&p, self.lecteur.as_ref(), self.stock_rect(), self.sketch.objects() == 0) {
            Ok(i) => self.ouvrir(Ouverte::Importer(Box::new(i)), "cnc-importer"),
            Err(e) => req.push(Request::Status(tf!("Import impossible : {e}"))),
        }
    }

    pub(super) fn poser_import(&mut self, i: Importer, req: &mut Vec<Request>) {
        let msg = self.importer(i).unwrap_or_else(|e| tf!("Import impossible : {e}"));
        req.push(Request::Status(msg));
    }

    fn importer(&mut self, mut i: Importer) -> Result<String, String> {
        if let Some(b) = i.brut_lu.filter(|_| i.prendre_brut) {
            // le coin du brut peut bouger avec sa taille : le dessin se pose sur le nouveau
            self.project.stock.size = b;
            i.brut = self.stock_rect();
        }
        let traces = i.traces();
        let k = i.facteur();
        let brute = boite(i.calques.iter().filter(|c| c.pris).flat_map(|c| &c.traces));
        let d = i.decalage(Bounds2 { min: brute.min * k, max: brute.max * k });
        let fichier = i.fichier.clone();
        match i.source {
            Source::Piece(_) => {
                let [x, y, z] = i.pose.taille();
                if i.montrer {
                    self.piece.read(i.pose.ecrire_stl(), false)?;
                    self.piece.changed = true;
                }
                if i.contour {
                    if traces.is_empty() {
                        return Err(t!("la coupe à cette hauteur est vide").into());
                    }
                    let nom = self.sketch.free_layer_name(&format!("{} Z{}", fichier.trim_end_matches(".stl"), num(i.z)));
                    self.sketch.add_strokes(t!("Contour de la pièce"), &nom, &traces)?;
                }
                self.verifier_traces();
                Ok(tf!("{fichier} importé : pièce de {} x {} x {} mm", num(x), num(y), num(z)))
            }
            Source::Dessin(mut s) => {
                let noms: Vec<String> = i.calques.iter().filter(|c| c.pris).map(|c| c.nom.clone()).collect();
                s.garder(&noms)?;
                s.poser(k, d)?;
                if i.choix.remplacer {
                    let vieux: Vec<_> = self.sketch.layers().iter().flat_map(|l| self.sketch.objects_on(&l.name)).collect();
                    self.sketch.retirer(t!("Remplacer le dessin"), &vieux)?;
                }
                let hs = self.sketch.absorber(&s, t!("Import"))?;
                if i.choix.fermer > 0.0 {
                    self.sketch.repair(&hs, i.choix.fermer)?;
                }
                self.step = Step::Dessin;
                self.view2d.reset();
                self.verifier_traces();
                let defauts = self.verif.as_ref().map_or(0, Vec::len);
                let mut m = tf!("{fichier} importé : {} tracés sur {} contours, {}", traces.len(), noms.len(), dimensions(boite(traces.iter())));
                if defauts > 0 {
                    m.push_str(&tf!(" - {defauts} défaut(s) à voir dans « Vérifier les tracés »"));
                }
                Ok(m)
            }
        }
    }

    pub(super) fn verifier_traces(&mut self) {
        let d = toolpaths::Drawing::read(&self.sketch);
        self.verif = Some(verif::verifier(d.calques(), &self.project.toolpaths));
        self.verif_revision = self.sketch.revision();
    }

    /// Ruban, Exporter : fenêtre d'options.
    pub(super) fn ouvrir_export(&mut self, pdf: bool, req: &mut Vec<Request>) {
        if self.sketch.objects() == 0 {
            req.push(Request::Status(t!("Rien à exporter : le dessin est vide").into()));
            return;
        }
        let e = Exporter::new(&self.sketch, self.stock_rect(), pdf);
        self.ouvrir(Ouverte::Exporter(Box::new(e)), "cnc-exporter");
    }

    /// Demande un fichier et y écrit le dessin, au format de l'extension choisie.
    pub(super) fn ecrire_export(&mut self, a: &Exporter, req: &mut Vec<Request>) {
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "dessin".to_owned(), |s| s.to_string_lossy().into_owned());
        let d = rfd::FileDialog::new().set_title(t!("Exporter le dessin"));
        let d = if a.pdf {
            d.add_filter("PDF", &["pdf"]).set_file_name(format!("{stem}.pdf"))
        } else {
            d.add_filter("DXF", &["dxf"]).add_filter("DWG", &["dwg"]).add_filter("SVG", &["svg"]).set_file_name(format!("{stem}.dxf"))
        };
        let Some(mut p) = d.save_file() else { return };
        if p.extension().is_none() {
            p.set_extension(if a.pdf { "pdf" } else { "dxf" });
        }
        req.push(Request::Status(match self.exporter_vers(a, &p) {
            Ok(note) => tf!("Dessin exporté : {}{note}", p.display()),
            Err(e) => tf!("Export impossible : {e}"),
        }));
    }

    fn exporter_vers(&self, a: &Exporter, path: &PathBuf) -> Result<String, String> {
        let d = a.dessin(&self.sketch)?;
        let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let (bytes, note) = if name.ends_with(".pdf") {
            let title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let (b, how) = d.to_pdf_on(&title, a.choix.page.as_deref(), a.choix.echelle)?;
            (b, format!(" ({how})"))
        } else {
            (d.to_bytes(&name)?, String::new())
        };
        std::fs::write(path, bytes).map_err(|e| e.to_string())?;
        Ok(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok<T>(r: Result<T, String>) -> T {
        r.unwrap_or_else(|e| panic!("{e}"))
    }

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("makercraft-{nom}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap_or_else(|e| panic!("{e}"));
        d
    }

    fn carre(x: f64, c: f64) -> Trace {
        Trace { points: vec![Vec2::new(x, 0.0), Vec2::new(x + c, 0.0), Vec2::new(x + c, c), Vec2::new(x, c)], closed: true }
    }

    /// Dessin exporté puis réimporté : calque choisi, en pouces, au centre du brut, ajouté.
    #[test]
    fn un_dessin_part_et_revient_avec_ses_options() {
        makercraft_dao::sketch::dwg_worker::allow_in_process();
        let d = dossier("importer");
        let mut c = Cnc::default();
        ok(c.sketch.add_strokes("a", "Pièce", &[carre(5.0, 2.0)]));
        ok(c.sketch.add_strokes("b", "Autre", &[carre(50.0, 10.0)]));
        let mut e = Exporter::new(&c.sketch, c.stock_rect(), false);
        e.choix = Choix::default();
        e.calques.iter_mut().for_each(|x| x.pris = x.nom == "Pièce");
        let p = d.join("essai.dxf");
        ok(c.exporter_vers(&e, &p));
        let brut = c.stock_rect();
        let mut i = ok(Importer::lire(&p, None, brut, false));
        i.choix = Choix { place: Place::Centre, ..Choix::default() };
        assert_eq!(i.calques.iter().map(|x| x.nom.as_str()).collect::<Vec<_>>(), ["Pièce"]);
        i.unite = 3;
        let avant = c.sketch.objects();
        ok(c.importer(i));
        assert_eq!(c.sketch.objects(), avant + 1);
        let neuf = c.sketch.contours("Pièce 2", 0.1);
        let b = boite(neuf.iter().map(|p| Trace { points: p.points.clone(), closed: true }).collect::<Vec<_>>().iter());
        assert!((b.size().x - 50.8).abs() < 1e-6, "{b:?}");
        assert!(((b.min.x + b.max.x) - (brut[0] + brut[2])).abs() < 1e-6);
        // remplacer : il ne reste que l'import
        let mut i = ok(Importer::lire(&p, None, brut, false));
        i.choix = Choix { remplacer: true, ..Choix::default() };
        ok(c.importer(i));
        assert_eq!(c.sketch.objects(), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn un_pdf_a_l_echelle_imposee_ou_refuse() {
        let d = dossier("pdf-options");
        let mut c = Cnc::default();
        ok(c.sketch.add_strokes("a", "Pièce", &[carre(0.0, 150.0)]));
        let mut e = Exporter::new(&c.sketch, c.stock_rect(), true);
        e.choix = Choix { echelle: Some(2.0), ..Choix::default() };
        let note = ok(c.exporter_vers(&e, &d.join("x.pdf")));
        assert!(note.contains("échelle 2 sur A2"), "{note}");
        e.choix.page = Some("A4".into());
        assert!(c.exporter_vers(&e, &d.join("x.pdf")).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Le fichier passe par la vraie Interface Charly, si son chemin est donné.
    #[test]
    fn un_fichier_de_charly_demande_l_interface() {
        let mut c = Cnc::default();
        let p = dossier("charly").join("trait.pcb");
        ok(std::fs::write(&p, "essai").map_err(|e| e.to_string()));
        assert!(Importer::lire(&p, None, c.stock_rect(), true).is_err_and(|e| e.contains("Interface Charly")));
        let Some(exe) = std::env::var_os("CHARLY_INTERFACE_EXE") else { return };
        let l = Lecteur(exe.into());
        ok(l.ecrire(&p, &crate::fichiers_charly::tests::job(), true));
        let i = ok(Importer::lire(&p, Some(&l), c.stock_rect(), true));
        assert!(i.prendre_brut && i.choix.place == Place::Fichier);
        let m = ok(c.importer(i));
        assert!(m.contains("10.25 x 0 mm") || m.contains("10,25 x 0 mm"), "{m}");
        assert_eq!(c.project.stock.size, [90.0, 50.0, 9.0]);
        let s = c.stock_rect();
        let v = c.sketch.contours(&c.sketch.layers().iter().find(|l| l.objects > 0).map_or_else(String::new, |l| l.name.clone()), 0.1);
        assert!((v[0].points[0].x - s[0] - 5.0).abs() < 1e-9 && (v[0].points[0].y - s[1] - 5.0).abs() < 1e-9);
    }

    #[test]
    fn un_stl_donne_sa_coupe_et_sa_vue() {
        let d = dossier("stl");
        let p = d.join("coin.stl");
        // tétraèdre de 20 x 20 x 10
        let s = [[0.0, 0.0, 0.0], [20.0, 0.0, 0.0], [0.0, 20.0, 0.0], [0.0, 0.0, 10.0]].map(|q| makercraft_geom::Vec3::new(q[0], q[1], q[2]));
        let m = Maillage { triangles: vec![[s[0], s[2], s[1]], [s[0], s[1], s[3]], [s[1], s[2], s[3]], [s[2], s[0], s[3]]] };
        std::fs::write(&p, m.ecrire_stl()).unwrap_or_else(|e| panic!("{e}"));
        let mut c = Cnc::default();
        let mut i = ok(Importer::lire(&p, None, c.stock_rect(), true));
        assert_eq!((UNITES[i.unite].0, i.z), ("Millimètres", -5.0));
        i.montrer = false;
        ok(c.importer(i));
        let v = c.sketch.contours("coin Z-5", 0.1);
        assert!(v.len() == 1 && v[0].closed && v[0].points.len() == 3, "{v:?}");
        let _ = std::fs::remove_dir_all(d);
    }
}
