//! Fenêtre « Relief » (t200, t118, t283) : une forme, une image, des couleurs ou une pièce 3D
//! deviennent un relief dans le brut, avec son ébauche et sa finition.

use makercraft_langue::unites;
use eframe::egui::{Color32, ColorImage, ComboBox, Sense, TextureHandle, TextureOptions, Ui, Vec2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_parcours::{Contexte, outil_relief};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_c2d::Contour;
use makercraft_cam::gcode::num;
use makercraft_cam::maillage::Maillage;
use makercraft_cam::sculpture::{self, Autour, Genre, Grille, Image, Melange};
use makercraft_cao::view3d::Mesh3;
use makercraft_geom::{Bounds2, Vec2 as P2};
use makercraft_mkc::{Carte, CarveSettings, Hauteurs, PathKind, Toolpath};

use super::fenetres::Ouverte;
use super::{Cnc, Request, Step, toolpaths};
use crate::aide;

/// Cases dans la longueur : pour le relief gardé, pour l'aperçu de la fenêtre.
const CASES: usize = 600;
const CASES_APERCU: usize = 180;
/// Plus grand côté d'une image lue (pixels) : au-delà, la fraise ne le rend pas.
const IMAGE_MAX: u32 = 1200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Formes,
    Image,
    Couleurs,
    Piece,
}

/// Tout ce qui change le relief : l'aperçu se refait quand un de ces réglages bouge.
#[derive(Debug, Clone, PartialEq)]
struct Reglages {
    source: Source,
    calques: Vec<bool>,
    genre: Genre,
    bord: f64,
    /// Creusé dans la matière au lieu de sortir du fond.
    creux: bool,
    profondeur: f64,
    hauteur: f64,
    lissage: f64,
    inverse: bool,
    /// Coin avant gauche et largeur de l'image.
    place: [f64; 3],
    hauteurs: Vec<f64>,
    autour: Autour,
    /// Façon de s'ajouter au relief déjà là ; `None` le remplace.
    melange: Option<Melange>,
    /// Numéro de l'image lue.
    image: u32,
}

pub(super) struct Relief {
    r: Reglages,
    contours: Vec<(String, Vec<Contour>)>,
    image: Option<Image>,
    couleurs: usize,
    palette: Vec<[u8; 3]>,
    rangs: Vec<u8>,
    piece: Option<Maillage>,
    avant: Option<Carte>,
    /// Brut, dans le repère du dessin, et son épaisseur.
    brut: [f64; 4],
    epaisseur: f64,
    parcours: bool,
    vue: Option<(Reglages, TextureHandle, [f64; 2])>,
}

/// Image lue et ramenée à une taille utile, posée sur du blanc.
fn lire_image(octets: &[u8]) -> Result<Image, String> {
    let i = image::load_from_memory(octets).map_err(|e| tf!("image illisible : {e}"))?;
    let i = if i.width().max(i.height()) > IMAGE_MAX { i.thumbnail(IMAGE_MAX, IMAGE_MAX) } else { i }.to_rgba8();
    let blanc = |c: u8, a: u8| (255 - (255 - u16::from(c)) * u16::from(a) / 255) as u8;
    Ok(Image {
        l: i.width() as usize,
        h: i.height() as usize,
        rgb: i.pixels().map(|p| [blanc(p[0], p[3]), blanc(p[1], p[3]), blanc(p[2], p[3])]).collect(),
    })
}

impl Relief {
    fn nouveau(
        contours: Vec<(String, Vec<Contour>)>,
        choisis: &[String],
        image: Option<Image>,
        piece: Option<Maillage>,
        avant: Option<Carte>,
        brut: [f64; 4],
        epaisseur: f64,
    ) -> Self {
        let calques: Vec<bool> = contours.iter().map(|c| choisis.contains(&c.0)).collect();
        let source = match (&piece, &image) {
            _ if calques.contains(&true) => Source::Formes,
            (Some(_), _) => Source::Piece,
            (None, Some(_)) => Source::Image,
            _ => Source::Formes,
        };
        let creuse = piece.as_ref().map_or(epaisseur / 3.0, |p| p.taille()[2]);
        let profondeur = (creuse.min(epaisseur) * 100.0).round() / 100.0;
        let r = Reglages {
            source,
            calques,
            genre: Genre::Dome,
            bord: 3.0,
            creux: false,
            profondeur,
            hauteur: profondeur,
            lissage: 0.0,
            inverse: false,
            place: [brut[0], brut[1], brut[2] - brut[0]],
            hauteurs: Vec::new(),
            autour: Autour::Bande(8.0),
            melange: None,
            image: 0,
        };
        let mut f = Self {
            r,
            contours,
            image: None,
            couleurs: 4,
            palette: Vec::new(),
            rangs: Vec::new(),
            piece,
            avant,
            brut,
            epaisseur,
            parcours: true,
            vue: None,
        };
        if let Some(i) = image {
            f.prendre_image(i);
        }
        f
    }

    fn prendre_image(&mut self, i: Image) {
        // elle tient dans le brut, au milieu
        let (l, p) = (self.brut[2] - self.brut[0], self.brut[3] - self.brut[1]);
        let k = i.h as f64 / i.l.max(1) as f64;
        let w = l.min(p / k.max(1e-6));
        self.r.place = [self.brut[0] + (l - w) / 2.0, self.brut[1] + (p - w * k) / 2.0, w].map(|v| (v * 100.0).round() / 100.0);
        self.image = Some(i);
        self.r.image += 1;
        self.compter_couleurs();
    }

    /// Couleurs principales ; la plus sombre part au plus haut.
    fn compter_couleurs(&mut self) {
        let Some(i) = &self.image else { return };
        (self.palette, self.rangs) = i.couleurs(self.couleurs);
        let clair = |c: &[u8; 3]| 299 * u32::from(c[0]) + 587 * u32::from(c[1]) + 114 * u32::from(c[2]);
        let mut ordre: Vec<usize> = (0..self.palette.len()).collect();
        ordre.sort_by_key(|k| std::cmp::Reverse(clair(&self.palette[*k])));
        let n = ordre.len().saturating_sub(1).max(1) as f64;
        self.r.hauteurs = vec![0.0; ordre.len()];
        for (rang, k) in ordre.into_iter().enumerate() {
            self.r.hauteurs[k] = (self.r.profondeur * rang as f64 / n * 100.0).round() / 100.0;
        }
    }

    fn formes(&self) -> Vec<Contour> {
        self.contours.iter().zip(&self.r.calques).filter(|(_, c)| **c).flat_map(|((_, v), _)| v).filter(|c| c.closed).cloned().collect()
    }

    /// Rectangle de l'image dans le dessin.
    fn cadre_image(&self) -> Option<(P2, P2)> {
        let i = self.image.as_ref()?;
        let [x, y, l] = self.r.place;
        Some((P2::new(x, y), P2::new(x + l, y + l * i.h as f64 / i.l.max(1) as f64)))
    }

    /// Place prise par la forme seule.
    fn emprise(&self) -> Result<(P2, P2), String> {
        match self.r.source {
            Source::Formes => {
                let mut b = Bounds2::default();
                let v = self.formes();
                if v.is_empty() {
                    return Err(t!("Cocher un contour qui contient des formes fermées").into());
                }
                v.iter().flat_map(|c| &c.points).for_each(|p| b.include(*p));
                Ok((b.min, b.max))
            }
            Source::Image | Source::Couleurs => self.cadre_image().ok_or_else(|| t!("Choisir une image").into()),
            Source::Piece => {
                let (a, b) = self.piece.as_ref().ok_or(t!("Ouvrir d'abord une pièce STEP ou STL : menu Pièce 3D de l'étape Dessin"))?.boite();
                Ok((P2::new(a.x, a.y), P2::new(b.x, b.y)))
            }
        }
    }

    /// Le relief, sur une grille de `cases` au plus.
    fn calculer(&self, cases: usize) -> Result<Carte, String> {
        let r = &self.r;
        let (mut min, mut max) = self.emprise()?;
        if max.x - min.x < 0.5 || max.y - min.y < 0.5 {
            return Err(t!("La forme est trop petite").into());
        }
        // au moins deux cases de matière gardée tout autour
        let marge = |l: f64| P2::new(l, l);
        let bande = if let (false, Autour::Bande(l)) = (r.creux, r.autour) { l } else { 0.0 };
        let bord = bande + (max.x - min.x).max(max.y - min.y) * 2.5 / cases as f64;
        (min, max) = (min - marge(bord), max + marge(bord));
        let mut etendre = |a: P2, b: P2| {
            min = P2::new(min.x.min(a.x), min.y.min(a.y));
            max = P2::new(max.x.max(b.x), max.y.max(b.y));
        };
        let avant = r.melange.zip(self.avant.as_ref());
        if let Some((_, a)) = avant {
            let (o, t) = (a.origin, a.size());
            etendre(P2::new(o[0], o[1]), P2::new(o[0] + t[0], o[1] + t[1]));
        } else if !r.creux && r.autour == Autour::Tout {
            etendre(P2::new(self.brut[0], self.brut[1]), P2::new(self.brut[2], self.brut[3]));
        }
        let g = Grille::sur(min, max, cases);
        let haut = r.hauteur.min(r.profondeur);
        let mut h = match r.source {
            Source::Formes => sculpture::formes(&g, &self.formes(), r.genre, haut, r.bord),
            Source::Image | Source::Couleurs => {
                let (Some(i), Some((a, b))) = (&self.image, self.cadre_image()) else { return Err(t!("Choisir une image").into()) };
                if r.source == Source::Image {
                    sculpture::image(&g, i, a, b, haut, r.inverse)
                } else {
                    sculpture::paliers(&g, i, a, b, &self.rangs, &r.hauteurs)
                }
            }
            Source::Piece => self.piece.as_ref().map(|m| sculpture::piece(&g, m, r.profondeur)).unwrap_or_default(),
        };
        sculpture::lisser(&g, &mut h, r.lissage);
        let z = match avant {
            Some((m, a)) => sculpture::meler(&reprendre(a, &g), &h, m, r.profondeur.max(a.depth())),
            None if r.creux => sculpture::meler(&vec![0.0; g.nx * g.ny], &h, Melange::Creuser, r.profondeur),
            None => sculpture::creuser(&g, &h, r.profondeur, r.autour),
        };
        Ok(Carte { origin: [g.origine.x, g.origine.y], step: g.pas, nx: g.nx, ny: g.ny, z: Hauteurs(std::sync::Arc::new(z)) })
    }

    fn souci(&self) -> Option<String> {
        if self.r.profondeur > self.epaisseur {
            return Some(tf!("Le brut ne fait que {} mm d'épaisseur", num(self.epaisseur)));
        }
        self.emprise().err()
    }

    fn page_forme(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("À partir de"), |ui| {
            for (s, nom) in [(Source::Formes, t!("Formes")), (Source::Image, t!("Image")), (Source::Couleurs, t!("Couleurs")), (Source::Piece, t!("Pièce 3D"))] {
                ui.selectable_value(&mut self.r.source, s, nom);
            }
        });
        match self.r.source {
            Source::Formes => {
                if self.contours.is_empty() {
                    champs::alerte(ui, st, t!("Le dessin n'a pas de forme fermée."));
                }
                champs::ligne(ui, st, t!("Contours"), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for ((nom, _), c) in self.contours.iter().zip(&mut self.r.calques) {
                            ui.checkbox(c, nom.as_str());
                        }
                    });
                });
                champs::ligne(ui, st, t!("Profil"), |ui| {
                    for (g, nom) in [(Genre::Dome, t!("Dôme")), (Genre::Arrondi, t!("Bord arrondi")), (Genre::Biseau, t!("Biseau")), (Genre::Plat, t!("Plat"))] {
                        ui.selectable_value(&mut self.r.genre, g, nom);
                    }
                });
                if matches!(self.r.genre, Genre::Arrondi | Genre::Biseau) {
                    champs::ligne(ui, st, t!("Largeur du bord"), |ui| champs::nombre(ui, &mut self.r.bord, 0.1, 200.0, "mm"));
                }
            }
            Source::Image | Source::Couleurs => self.page_image(ui, st),
            Source::Piece => match &self.piece {
                Some(p) => {
                    let t = p.taille();
                    champs::note(
                        ui,
                        st,
                        &tf!("Pièce du projet : {} x {} x {} mm, posée au milieu du brut, vue du dessus.", num(t[0]), num(t[1]), num(t[2])),
                    );
                    if t[2] > self.r.profondeur + 0.01 {
                        champs::note(ui, st, &tf!("Ce qui est plus bas que {} mm sera coupé à plat.", num(self.r.profondeur)));
                    }
                }
                None => champs::alerte(ui, st, t!("Aucune pièce 3D dans ce projet.")),
            },
        }
        champs::ligne(ui, st, t!("Lissage"), |ui| champs::nombre(ui, &mut self.r.lissage, 0.0, 20.0, "mm"));
    }

    fn page_image(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Image"), |ui| {
            if champs::bouton(ui, st, t!("Choisir une image..."), false, true).clicked()
                && let Some(p) =
                    rfd::FileDialog::new().set_title(t!("Image du relief")).add_filter(t!("Image (PNG, JPEG)"), &["png", "jpg", "jpeg"]).pick_file()
                && let Ok(i) = std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| lire_image(&b))
            {
                self.prendre_image(i);
            }
            ui.label(self.image.as_ref().map_or(t!("PNG ou JPEG").to_owned(), |i| format!("{} x {} pixels", i.l, i.h)));
        });
        if self.image.is_none() {
            return;
        }
        champs::ligne(ui, st, t!("Largeur"), |ui| champs::nombre(ui, &mut self.r.place[2], 1.0, 3000.0, "mm"));
        champs::ligne(ui, st, t!("Coin avant gauche"), |ui| {
            champs::nombre(ui, &mut self.r.place[0], -3000.0, 3000.0, "X");
            champs::nombre(ui, &mut self.r.place[1], -3000.0, 3000.0, "Y");
        });
        if self.r.source == Source::Image {
            champs::ligne(ui, st, t!("Le plus haut"), |ui| champs::coche(ui, st, &mut self.r.inverse, t!("Le sombre"), t!("Le clair")));
            champs::note(
                ui,
                st,
                t!("Une photo donne la lumière, pas le volume : une carte de profondeur, claire devant et sombre derrière, rend bien mieux."),
            );
            return;
        }
        let mut n = self.couleurs as u32;
        champs::ligne(ui, st, t!("Couleurs"), |ui| champs::entier(ui, &mut n, 2, 12, ""));
        if n as usize != self.couleurs {
            self.couleurs = n as usize;
            self.compter_couleurs();
        }
        ui.horizontal_wrapped(|ui| {
            for (c, h) in self.palette.iter().zip(&mut self.r.hauteurs) {
                let (carre, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                ui.painter().rect_filled(carre, 3.0, Color32::from_rgb(c[0], c[1], c[2]));
                champs::nombre(ui, h, 0.0, 200.0, "mm");
                ui.add_space(8.0);
            }
        });
        champs::note(ui, st, t!("Hauteurs comptées depuis le fond du relief."));
    }

    fn page_matiere(&mut self, ui: &mut Ui, st: &Style) {
        champs::ligne(ui, st, t!("Sens"), |ui| champs::coche(ui, st, &mut self.r.creux, t!("En creux"), t!("En relief")));
        let egal = (self.r.hauteur - self.r.profondeur).abs() < 1e-9;
        champs::ligne(ui, st, t!("Profondeur"), |ui| champs::nombre(ui, &mut self.r.profondeur, 0.2, 150.0, "mm"));
        if egal {
            self.r.hauteur = self.r.profondeur;
        }
        if matches!(self.r.source, Source::Formes | Source::Image) {
            let nom = if self.r.creux { t!("Creux de la forme") } else { t!("Hauteur de la forme") };
            champs::ligne(ui, st, nom, |ui| champs::nombre(ui, &mut self.r.hauteur, 0.1, self.r.profondeur, "mm"));
        }
        if self.avant.is_some() {
            champs::ligne(ui, st, t!("Relief déjà là"), |ui| {
                for (m, nom) in [
                    (None, t!("Remplacer")),
                    (Some(Melange::Fondre), t!("Garder le plus haut")),
                    (Some(Melange::Ajouter), t!("Poser dessus")),
                    (Some(Melange::Creuser), t!("Creuser dedans")),
                ] {
                    ui.selectable_value(&mut self.r.melange, m, nom);
                }
            });
        }
        if self.r.melange.is_none() && !self.r.creux {
            champs::ligne(ui, st, t!("Autour"), |ui| {
                let large = if let Autour::Bande(l) = self.r.autour { l } else { 8.0 };
                ComboBox::from_id_salt("relief-autour")
                    .width(220.0)
                    .selected_text(match self.r.autour {
                        Autour::Garder => t!("Matière gardée"),
                        Autour::Bande(_) => t!("Dégagé sur une bande"),
                        Autour::Tout => t!("Tout le brut dégagé"),
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.r.autour, Autour::Garder, t!("Matière gardée"));
                        ui.selectable_value(&mut self.r.autour, Autour::Bande(large), t!("Dégagé sur une bande"));
                        ui.selectable_value(&mut self.r.autour, Autour::Tout, t!("Tout le brut dégagé"));
                    });
                if let Autour::Bande(l) = &mut self.r.autour {
                    champs::nombre(ui, l, 0.5, 200.0, "mm");
                }
            });
            if self.r.autour == Autour::Garder {
                champs::note(
                    ui,
                    st,
                    t!("Le bord du relief reste contre une paroi : la fraise n'atteint pas son pied. Une bande aussi large que la fraise l'évite."),
                );
            }
        }
        champs::ligne(ui, st, t!("Parcours"), |ui| champs::coche(ui, st, &mut self.parcours, t!("Créer l'ébauche et la finition"), t!("Aucun")));
    }

    /// Relief vu de dessus, éclairé d'en haut à gauche.
    fn apercu(&mut self, ui: &mut Ui, st: &Style) {
        if self.vue.as_ref().is_none_or(|v| v.0 != self.r) {
            match self.calculer(CASES_APERCU) {
                Ok(c) => {
                    let t = ui.ctx().load_texture("cnc-relief", ombrage(&c), TextureOptions::LINEAR);
                    self.vue = Some((self.r.clone(), t, c.size()));
                }
                Err(e) => {
                    self.vue = None;
                    champs::note(ui, st, &e);
                }
            }
        }
        if let Some((_, t, [l, p])) = &self.vue {
            let place = vec2(ui.available_width(), 230.0);
            let k = (place.x / *l as f32).min(place.y / *p as f32);
            ui.vertical_centered(|ui| ui.image((t.id(), vec2(*l as f32 * k, *p as f32 * k))));
            champs::note(ui, st, &unites::texte(format!("{} x {} mm", num(*l), num(*p))));
        }
    }
}

/// Relief `a` relu sur une autre grille ; la matière autour est entière.
fn reprendre(a: &Carte, g: &Grille) -> Vec<f32> {
    (0..g.nx * g.ny)
        .map(|k| {
            let p = g.centre(k % g.nx, k / g.nx);
            let (x, y) = ((p.x - a.origin[0]) / a.step, (p.y - a.origin[1]) / a.step);
            if x < 0.0 || y < 0.0 || x >= a.nx as f64 || y >= a.ny as f64 {
                return 0.0;
            }
            a.z.0.get(y as usize * a.nx + x as usize).copied().unwrap_or(0.0)
        })
        .collect()
}

fn ombrage(c: &Carte) -> ColorImage {
    let z = |i: usize, j: usize| f64::from(c.z.0.get(j * c.nx + i).copied().unwrap_or(0.0));
    let bas = c.depth().max(1e-6);
    let mut px = Vec::with_capacity(c.nx * c.ny);
    for j in (0..c.ny).rev() {
        for i in 0..c.nx {
            let dx = (z((i + 1).min(c.nx - 1), j) - z(i.saturating_sub(1), j)) / (2.0 * c.step);
            let dy = (z(i, (j + 1).min(c.ny - 1)) - z(i, j.saturating_sub(1))) / (2.0 * c.step);
            let jour = ((dx - dy) * 0.45 + 0.8) / (dx * dx + dy * dy + 1.0).sqrt();
            let k = jour.clamp(0.15, 1.15) * (0.75 + 0.25 * (1.0 + z(i, j) / bas));
            px.push(Color32::from_rgb((205.0 * k).min(255.0) as u8, (168.0 * k).min(255.0) as u8, (118.0 * k).min(255.0) as u8));
        }
    }
    ColorImage::new([c.nx, c.ny], px)
}

impl Assistant for Relief {
    fn titre(&self) -> String {
        t!("Relief").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("forme", t!("Forme"), true), Etape::new("matiere", t!("Matière et parcours"), true)]
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "forme" => t!("Ce qui donne le volume : des formes dessinées, une image, ses couleurs ou la pièce 3D."),
            _ => t!("Comment le relief se place dans l'épaisseur du brut."),
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        if etape == "forme" {
            self.page_forme(ui, st)
        } else {
            self.page_matiere(ui, st)
        }
        ui.add_space(6.0);
        self.apercu(ui, st);
        if let (Ok((a, b)), b0) = (self.emprise(), self.brut)
            && (a.x < b0[0] - 0.01 || a.y < b0[1] - 0.01 || b.x > b0[2] + 0.01 || b.y > b0[3] + 0.01)
        {
            champs::alerte(ui, st, t!("Le relief sort du brut."));
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.souci()
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: t!("Une finition fine prend du temps : la durée s'affiche à l'étape Coût. Sur une petite machine, commencer par un relief de quelques centimètres.")
                .to_owned(),
            page: Some(aide::url("cnc.relief")),
        }
    }

    fn libelle_fin(&self) -> String {
        t!("Créer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.souci().map_or(Ok(()), Err)
    }

    fn taille(&self) -> Vec2 {
        vec2(760.0, 720.0)
    }
}

/// Ébauche et finition du relief, avec les outils de l'atelier qui conviennent.
fn parcours(modele: &Toolpath, ctx: &Contexte, profondeur: f64) -> Result<Vec<Toolpath>, String> {
    let mut v = Vec::new();
    for finish in [false, true] {
        let nom = if finish { t!("Relief, finition") } else { t!("Relief, ébauche") };
        let o = outil_relief(finish, ctx).and_then(|i| ctx.outils.get(i)).ok_or(t!("aucune fraise droite ou boule dans la banque d'outils"))?;
        let mut tp = Toolpath {
            name: nom.into(),
            kind: PathKind::Relief3d,
            layers: Vec::new(),
            depth: profondeur,
            tool: o.outil.clone(),
            carve: CarveSettings { finish, ..CarveSettings::default() },
            ..modele.clone()
        };
        if let Some(c) = &o.coupe {
            (tp.stepdown, tp.feed, tp.plunge, tp.rpm) = (c.stepdown, c.feed, c.plunge, c.rpm);
        }
        // un dixième du diamètre laisse des crêtes à peine visibles avec une boule
        tp.stepover = ((o.outil.diameter * if finish { 0.1 } else { 0.4 }) * 100.0).round().max(5.0) / 100.0;
        v.push(tp);
    }
    Ok(v)
}

impl Cnc {
    pub(super) fn ouvrir_relief(&mut self) {
        self.step = Step::Dessin;
        let contours: Vec<(String, Vec<Contour>)> =
            toolpaths::Drawing::read(&self.sketch).calques().iter().filter(|c| c.1.iter().any(|c| c.closed)).cloned().collect();
        let choisis: Vec<String> = self.sketch.session.selection().iter().filter_map(|h| self.sketch.layer_of(*h)).collect();
        let image = self.fond.fichier.as_ref().and_then(|(_, b)| lire_image(b).ok());
        let r = self.stock_rect();
        let f = Relief::nouveau(contours, &choisis, image, self.piece.maillage(r), self.project.relief.clone(), r, self.project.stock.size[2]);
        self.ouvrir(Ouverte::Relief(Box::new(f)), "cnc-relief");
    }

    pub(super) fn poser_relief(&mut self, f: &Relief, req: &mut Vec<Request>) {
        let carte = match f.calculer(CASES) {
            Ok(c) => c,
            Err(e) => {
                req.push(Request::Status(tf!("Relief : {e}")));
                return;
            }
        };
        self.retenir("relief");
        let profondeur = (carte.depth() * 100.0).ceil() / 100.0;
        self.project.relief = Some(carte);
        let mut deja = false;
        for t in self.project.toolpaths.iter_mut().filter(|t| t.kind == PathKind::Relief3d) {
            // les parcours du relief précédent servent encore, à la nouvelle profondeur
            t.depth = profondeur;
            deja = true;
        }
        let mut suite = String::new();
        if f.parcours && !deja {
            match parcours(&self.modele_parcours(PathKind::Relief3d), &self.contexte(), profondeur) {
                Ok(v) => {
                    for tp in v {
                        self.retenir_outil(&tp.tool);
                        self.project.toolpaths.push(tp);
                    }
                    self.selected_path = Some(self.project.toolpaths.len() - 1);
                    self.step = Step::Parcours;
                    suite = t!(", avec son ébauche et sa finition").into();
                }
                Err(e) => suite = tf!(" sans parcours : {e}"),
            }
        }
        req.push(Request::Status(tf!("Relief de {} mm de profondeur créé{suite}", num(profondeur))));
    }

    pub(super) fn retirer_relief(&mut self, req: &mut Vec<Request>) {
        if self.project.relief.is_none() {
            req.push(Request::Status(t!("Ce projet n'a pas de relief").into()));
            return;
        }
        self.retenir(t!("relief retiré"));
        self.project.relief = None;
        self.project.toolpaths.retain(|t| t.kind != PathKind::Relief3d);
        self.selected_path = None;
        req.push(Request::Status(t!("Relief et ses parcours retirés").into()));
    }

    /// STL du relief, dans l'épaisseur du brut.
    fn relief_stl(&self) -> Option<Vec<u8>> {
        let c = self.project.relief.as_ref()?;
        let g = Grille { origine: P2::new(c.origin[0], c.origin[1]), pas: c.step, nx: c.nx, ny: c.ny };
        Some(sculpture::volume(&g, &c.z.0, -self.project.stock.size[2]).ecrire_stl())
    }

    pub(super) fn exporter_relief(&self, req: &mut Vec<Request>) {
        let Some(b) = self.relief_stl() else {
            req.push(Request::Status(t!("Ce projet n'a pas de relief").into()));
            return;
        };
        let Some(p) = rfd::FileDialog::new().set_title(t!("Relief en STL")).add_filter("STL", &["stl"]).set_file_name("relief.stl").save_file() else {
            return;
        };
        req.push(Request::Status(match std::fs::write(&p, b) {
            Ok(()) => tf!("Relief écrit dans {}", p.display()),
            Err(e) => tf!("Relief non écrit : {e}"),
        }));
    }

    /// Relief visé, dans la vue 3D.
    pub(super) fn relief_mesh(&mut self) -> Option<Mesh3> {
        let c = self.project.relief.as_ref()?;
        if self.relief_vu.as_ref().is_none_or(|(z, e, _)| !std::sync::Arc::ptr_eq(z, &c.z.0) || (e - self.project.stock.size[2]).abs() > 1e-9) {
            let k = c.nx.max(c.ny).div_ceil(300).max(1);
            let (nx, ny) = (c.nx / k, c.ny / k);
            let z: Vec<f32> = (0..nx * ny).map(|n| c.z.0.get((n / nx) * k * c.nx + (n % nx) * k).copied().unwrap_or(0.0)).collect();
            let fond = -self.project.stock.size[2];
            let mesh = makercraft_cao::view3d::surface_mesh(&makercraft_cao::view3d::Grille { origine: c.origin, pas: c.step * k as f64, nx, ny, z: &z, flancs: &[], fond });
            let m = Mesh3 { mesh: std::sync::Arc::new(mesh), at: [0.0; 3], rgb: [214, 178, 128], opacity: 1.0 };
            self.relief_vu = Some((c.z.0.clone(), -fond, m));
        }
        self.relief_vu.as_ref().map(|v| v.2.clone())
    }
}

#[cfg(test)]
mod tests {
    use makercraft_dao::text::Stroke;

    use super::*;

    fn atelier() -> Cnc {
        let mut c = Cnc::default();
        c.project.stock.size = [60.0, 60.0, 12.0];
        let r = c.stock_rect();
        let (x, y) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
        let points = (0..90).map(|i| f64::from(i) * std::f64::consts::TAU / 90.0).map(|a| P2::new(x + 15.0 * a.cos(), y + 15.0 * a.sin())).collect();
        assert!(c.sketch.add_strokes("essai", "rond", &[Stroke { points, closed: true }]).is_ok());
        c
    }

    fn fenetre(c: &mut Cnc) -> Relief {
        c.ouvrir_relief();
        let Some((Ouverte::Relief(mut f), _)) = c.fenetre.take() else { panic!("fenêtre") };
        f.r.calques.fill(true);
        *f
    }

    #[test]
    fn a_drawn_shape_becomes_a_carved_dome() {
        let mut c = atelier();
        let mut f = fenetre(&mut c);
        (f.r.profondeur, f.r.hauteur) = (4.0, 4.0);
        assert!(f.souci().is_none());
        let mut req = Vec::new();
        c.poser_relief(&f, &mut req);
        let noms: Vec<&str> = c.project.toolpaths.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(noms, ["Relief, ébauche", "Relief, finition"]);
        assert_eq!(c.project.toolpaths[1].tool.kind, "ballnose");
        let b = toolpaths::build(&c.project, &c.sketch, "essai");
        assert!(b.job.groups.iter().all(|g| g.ops.iter().all(|o| o.steps.len() > 50)) && b.job.groups.len() == 2, "{:?}", b.job.warnings);
        assert!((c.project.relief.as_ref().map_or(0.0, Carte::depth) - 4.0).abs() < 0.01);
        assert!(c.relief_mesh().is_some_and(|m| m.mesh.triangles.len() > 1000));
        assert!(c.relief_stl().is_some_and(|s| Maillage::lire_stl(&s).is_ok()));

        // un creux au milieu du dôme s'ajoute au relief et garde les parcours
        let mut f = fenetre(&mut c);
        (f.r.profondeur, f.r.hauteur, f.r.melange) = (6.0, 5.0, Some(Melange::Creuser));
        c.poser_relief(&f, &mut req);
        assert_eq!(c.project.toolpaths.len(), 2);
        c.retirer_relief(&mut req);
        assert!(c.project.relief.is_none() && c.project.toolpaths.is_empty());
    }

    #[test]
    fn a_picture_fits_in_the_stock() {
        let mut c = atelier();
        let mut f = fenetre(&mut c);
        assert!(f.emprise().is_ok());
        f.r.source = Source::Couleurs;
        assert!(f.souci().is_some());
        f.prendre_image(Image { l: 20, h: 40, rgb: (0..800).map(|k| if k < 400 { [255; 3] } else { [0; 3] }).collect() });
        f.r.autour = Autour::Garder;
        assert!(f.souci().is_none() && (f.r.place[2] - 30.0).abs() < 0.01);
        let r = f.calculer(100).unwrap_or_else(|e| panic!("{e}"));
        // moitié haute claire au fond, moitié basse sombre au dessus du brut
        let z = |part: f64| r.z.0[(r.ny as f64 * part) as usize * r.nx + r.nx / 2];
        assert!(z(0.25).abs() < 0.01 && (f64::from(z(0.75)) + f.r.profondeur).abs() < 0.01);
    }
}
