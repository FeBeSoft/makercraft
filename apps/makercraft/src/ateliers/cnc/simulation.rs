//! Étape Simulation : matière enlevée (t062), rejeu bloc par bloc avec le code affiché (t061,
//! t313), vue en coupe de toute la pièce (t312) et passes qui ne coupent que du vide (t277).

use eframe::egui::{self, Color32, ColorImage, RichText, Sense, TextureHandle, TextureId, TextureOptions, Ui, vec2};
use makercraft_cam::Job;
use makercraft_cam::sim::{self, Simulation};
use makercraft_cao::view3d::Mesh3;

use super::Cnc;
use crate::theme::{self, Palette};
use crate::widgets;

/// Blocs joués par image au plus : le reste vient aux images suivantes.
const BUDGET: usize = 1500;
/// Plus grand côté de la surface 3D (cases).
const SURFACE_MAX: usize = 160;
/// Couleur du bois neuf et du fond d'une passe profonde.
const BOIS: [f32; 3] = [214.0, 182.0, 132.0];
const BOIS_FONCE: [f32; 3] = [128.0, 90.0, 52.0];

/// Ligne de coupe (t312).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Coupe {
    pub montrer: bool,
    /// Coupe le long de X (à Y donné), sinon le long de Y.
    pub en_x: bool,
    /// Position de la ligne (mm, repère du zéro pièce) ; NaN : au milieu du brut.
    pub position: f64,
    /// Exagération des hauteurs, pour les plaques minces.
    pub echelle: f64,
}

impl Default for Coupe {
    fn default() -> Self {
        Self { montrer: false, en_x: true, position: f64::NAN, echelle: 1.0 }
    }
}

#[derive(Default)]
pub(super) struct Rejeu {
    job: Option<Job>,
    pub sim: Option<Simulation>,
    /// Position du curseur : nombre de blocs à jouer.
    pub cible: f64,
    pub lecture: bool,
    /// Blocs par seconde en lecture.
    pub vitesse: f64,
    tex: Option<TextureHandle>,
    tex_fait: Option<usize>,
    surface: Option<(usize, Mesh3)>,
    pub coupe: Coupe,
}

impl Rejeu {
    /// Suit le travail calculé et avance la lecture ; vrai s'il faut redessiner bientôt.
    pub fn suivre(&mut self, job: &Job, dt: f64) -> bool {
        if self.job.as_ref() != Some(job) {
            let s = Simulation::new(job);
            self.cible = s.blocs.len() as f64;
            self.sim = Some(s);
            self.job = Some(job.clone());
            self.lecture = false;
            self.tex_fait = None;
            self.surface = None;
            if self.vitesse <= 0.0 {
                self.vitesse = 40.0;
            }
        }
        let Some(s) = &mut self.sim else { return false };
        let n = s.blocs.len() as f64;
        if self.lecture {
            self.cible = (self.cible + self.vitesse.max(1.0) * dt).min(n);
            if self.cible >= n {
                self.lecture = false;
            }
        }
        let reste = s.avancer(self.cible as usize, BUDGET);
        reste || self.lecture
    }

    pub fn total(&self) -> usize {
        self.sim.as_ref().map_or(0, |s| s.blocs.len())
    }

    pub fn fait(&self) -> usize {
        self.sim.as_ref().map_or(0, |s| s.fait)
    }

    /// Rectangle couvert par la grille (x0, y0, x1, y1).
    pub fn etendue(&self) -> Option<[f64; 4]> {
        let m = &self.sim.as_ref()?.matiere;
        Some([m.origine.x, m.origine.y, m.origine.x + m.nx as f64 * m.pas, m.origine.y + m.ny as f64 * m.pas])
    }

    /// Image de la matière vue de dessus (ombrée, plus foncée en profondeur).
    pub fn texture(&mut self, ctx: &egui::Context) -> Option<TextureId> {
        let s = self.sim.as_ref()?;
        if self.tex_fait != Some(s.fait) || self.tex.is_none() {
            let img = image_dessus(&s.matiere);
            match &mut self.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => self.tex = Some(ctx.load_texture("cnc-simulation", img, TextureOptions::LINEAR)),
            }
            self.tex_fait = Some(s.fait);
        }
        self.tex.as_ref().map(TextureHandle::id)
    }

    /// Surface 3D de la matière (refaite quand la simulation a bougé).
    pub fn surface(&mut self) -> Option<Mesh3> {
        let s = self.sim.as_ref()?;
        if self.surface.as_ref().map(|x| x.0) != Some(s.fait) {
            let m = &s.matiere;
            let k = m.nx.max(m.ny).div_ceil(SURFACE_MAX).max(1);
            let (nx, ny) = (m.nx.div_ceil(k), m.ny.div_ceil(k));
            let mut z = vec![0.0f32; nx * ny];
            for j in 0..m.ny {
                for i in 0..m.nx {
                    if let (Some(v), Some(d)) = (m.z.get(j * m.nx + i), z.get_mut((j / k) * nx + i / k)) {
                        *d = d.min(*v);
                    }
                }
            }
            let mesh = makercraft_cao::view3d::surface_mesh([m.origine.x, m.origine.y], m.pas * k as f64, nx, ny, &z, -m.epaisseur);
            let m3 = Mesh3 { mesh: std::sync::Arc::new(mesh), at: [0.0, 0.0, 0.0], rgb: [196, 160, 112], opacity: 1.0 };
            self.surface = Some((s.fait, m3));
        }
        self.surface.as_ref().map(|x| x.1.clone())
    }

    /// Position de l'outil après le dernier bloc joué, et son rayon.
    pub fn outil(&self) -> Option<(makercraft_geom::Vec3, f64)> {
        let s = self.sim.as_ref()?;
        let b = s.blocs.get(s.fait.checked_sub(1)?)?;
        let r = self.job.as_ref()?.groups.get(b.groupe)?.tool.diameter / 2.0;
        Some((b.mouvement.target(), r))
    }

    /// Ligne de coupe dans le repère du dessin, quand elle est montrée.
    pub fn ligne_coupe(&self) -> Option<[f64; 4]> {
        if !self.coupe.montrer {
            return None;
        }
        let e = self.etendue()?;
        let p = self.position_coupe()?;
        Some(if self.coupe.en_x { [e[0], p, e[2], p] } else { [p, e[1], p, e[3]] })
    }

    fn position_coupe(&self) -> Option<f64> {
        let e = self.etendue()?;
        let p = self.coupe.position;
        Some(if p.is_finite() { p } else if self.coupe.en_x { (e[1] + e[3]) / 2.0 } else { (e[0] + e[2]) / 2.0 })
    }
}

fn image_dessus(m: &sim::Matiere) -> ColorImage {
    let (nx, ny) = (m.nx, m.ny);
    let e = m.epaisseur.max(0.01);
    let h = |i: usize, j: usize| m.z.get(j * nx + i).map_or(0.0, |v| f64::from(*v));
    let mut px = Vec::with_capacity(nx * ny);
    for jj in 0..ny {
        // la première ligne de l'image est le fond du brut (Y le plus grand)
        let j = ny - 1 - jj;
        for i in 0..nx {
            let z = h(i, j);
            if z <= -e + 1e-3 {
                px.push(Color32::from_rgb(70, 74, 82));
                continue;
            }
            let gx = (h((i + 1).min(nx - 1), j) - h(i.saturating_sub(1), j)) / (2.0 * m.pas);
            let gy = (h(i, (j + 1).min(ny - 1)) - h(i, j.saturating_sub(1))) / (2.0 * m.pas);
            let l = (gx * gx + gy * gy + 1.0).sqrt();
            // lumière venant du haut à gauche
            let ombre = ((gx * 0.5 - gy * 0.5 + 0.7) / l).clamp(0.2, 1.0) as f32;
            let t = (-z / e).clamp(0.0, 1.0) as f32;
            let c: [f32; 3] = std::array::from_fn(|k| (BOIS[k] + (BOIS_FONCE[k] - BOIS[k]) * t) * (0.45 + 0.55 * ombre));
            px.push(Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8));
        }
    }
    ColorImage::new([nx, ny], px)
}

/// Carte « Matière » de l'étape Simulation.
pub(super) fn cartes(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let n = c.rejeu.total();
    widgets::card(ui, pal, Some("Matière enlevée"), |ui| {
        if n == 0 {
            ui.label(RichText::new("Aucun parcours à simuler.").color(pal.weak));
            return;
        }
        let r = &mut c.rejeu;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Début").clicked() {
                r.cible = 0.0;
                r.lecture = false;
            }
            if ui.button("-1").on_hover_text("Bloc précédent").clicked() {
                r.cible = (r.cible.floor() - 1.0).max(0.0);
                r.lecture = false;
            }
            let lire = if r.lecture { "Pause" } else { "Lire" };
            if ui.button(lire).clicked() {
                if !r.lecture && r.cible as usize >= n {
                    r.cible = 0.0;
                }
                r.lecture = !r.lecture;
            }
            if ui.button("+1").on_hover_text("Bloc suivant").clicked() {
                r.cible = (r.cible.floor() + 1.0).min(n as f64);
                r.lecture = false;
            }
            if ui.button("Fin").clicked() {
                r.cible = n as f64;
                r.lecture = false;
            }
        });
        let mut k = r.cible as usize;
        if ui.add(egui::Slider::new(&mut k, 0..=n).text("blocs")).changed() {
            r.cible = k as f64;
            r.lecture = false;
        }
        ui.add(egui::Slider::new(&mut r.vitesse, 2.0..=5000.0).logarithmic(true).text("blocs / s"));
        let fait = r.fait();
        if fait < k {
            ui.label(RichText::new(format!("Calcul : {fait} / {k} blocs...")).size(12.0).color(pal.weak));
        }
        code_autour(r, ui, pal, fait);
        if fait >= n {
            bilan(r, ui, pal);
        }
    });
    widgets::card(ui, pal, Some("Vue en coupe"), |ui| {
        let r = &mut c.rejeu;
        ui.checkbox(&mut r.coupe.montrer, "Montrer la coupe");
        if !r.coupe.montrer {
            ui.label(RichText::new("Une ligne déplaçable sur le dessin, et la matière restante le long de cette ligne : brut, Z0, fond de chaque passe.").size(12.5).color(pal.weak));
            return;
        }
        ui.horizontal(|ui| {
            if ui.radio(r.coupe.en_x, "Le long de X").clicked() {
                r.coupe.en_x = true;
                r.coupe.position = f64::NAN;
            }
            if ui.radio(!r.coupe.en_x, "Le long de Y").clicked() {
                r.coupe.en_x = false;
                r.coupe.position = f64::NAN;
            }
        });
        if let (Some(e), Some(mut p)) = (r.etendue(), r.position_coupe()) {
            let (a, b) = if r.coupe.en_x { (e[1], e[3]) } else { (e[0], e[2]) };
            let nom = if r.coupe.en_x { "Y de la ligne" } else { "X de la ligne" };
            if ui.add(egui::Slider::new(&mut p, a..=b).text(nom).suffix(" mm")).changed() {
                r.coupe.position = p;
            }
        }
        ui.add(egui::Slider::new(&mut r.coupe.echelle, 1.0..=10.0).text("hauteurs x"));
        dessin_coupe(r, ui, pal);
    });
}

/// Les blocs autour du bloc courant, façon G-code (Z0 = dessus du brut).
fn code_autour(r: &Rejeu, ui: &mut Ui, pal: &Palette, fait: usize) {
    let Some(s) = &r.sim else { return };
    let Some(job) = &r.job else { return };
    let courant = fait.checked_sub(1);
    if let Some(b) = courant.and_then(|k| s.blocs.get(k)) {
        let op = job.groups.get(b.groupe).and_then(|g| g.ops.get(b.op)).map_or("", |o| o.name.as_str());
        let outil = job.groups.get(b.groupe).map(|g| makercraft_cam::job::tool_label(&g.tool)).unwrap_or_default();
        ui.label(RichText::new(format!("{op}  -  {outil}")).strong());
    }
    let debut = fait.saturating_sub(4);
    for k in debut..(debut + 7).min(s.blocs.len()) {
        let Some(b) = s.blocs.get(k) else { continue };
        let ici = Some(k) == courant;
        let rapide = matches!(b.mouvement, makercraft_cam::Move::Rapid(_));
        let couleur = if ici { pal.orange } else if rapide { pal.bad } else { pal.weak };
        let t = RichText::new(format!("N{:<5} {}", k + 1, sim::texte(b))).monospace().size(12.0).color(couleur);
        ui.label(if ici { t.strong() } else { t });
    }
}

fn bilan(r: &Rejeu, ui: &mut Ui, pal: &Palette) {
    let Some(s) = &r.sim else { return };
    let Some(job) = &r.job else { return };
    ui.separator();
    ui.label(format!("Matière enlevée : {} cm3", makercraft_cam::gcode::num(s.matiere.enleve() / 1000.0)));
    for k in s.bilan.rapides_dans_la_matiere.iter().take(5) {
        let op = s.blocs.get(*k).and_then(|b| job.groups.get(b.groupe)?.ops.get(b.op)).map_or("", |o| o.name.as_str());
        widgets::status_line(ui, pal, crate::icons::Icon::Error, pal.bad, &format!("Bloc N{} ({op}) : déplacement rapide dans la matière", k + 1));
    }
    for ((g, o), total, vide) in s.passes_a_vide() {
        if vide > 5.0 && vide > 0.05 * total {
            let op = job.groups.get(g).and_then(|x| x.ops.get(o)).map_or("", |o| o.name.as_str());
            widgets::status_line(ui, pal, crate::icons::Icon::Info, pal.blue, &format!("{op} : {:.0} mm sur {:.0} usinés dans le vide (matière déjà enlevée)", vide, total));
        }
    }
    if s.bilan.rapides_dans_la_matiere.is_empty() {
        widgets::status_line(ui, pal, crate::icons::Icon::Ok, pal.ok, "Aucun déplacement rapide dans la matière");
    }
}

fn dessin_coupe(r: &Rejeu, ui: &mut Ui, pal: &Palette) {
    let (Some(s), Some(p)) = (&r.sim, r.position_coupe()) else { return };
    let m = &s.matiere;
    let profil = m.coupe(r.coupe.en_x, p);
    let (Some(a), Some(b)) = (profil.first().map(|q| q.0), profil.last().map(|q| q.0)) else { return };
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 150.0), Sense::hover());
    let pt = ui.painter_at(rect);
    pt.rect_filled(rect, egui::CornerRadius::same(4), pal.canvas);
    let e = m.epaisseur.max(0.1);
    let sx = f64::from(rect.width() - 16.0) / (b - a + m.pas).max(1.0);
    let sz = (f64::from(rect.height() - 34.0) / (e * 1.2)).min(sx) * r.coupe.echelle;
    let x = |v: f64| rect.left() + 8.0 + ((v - a + m.pas / 2.0) * sx) as f32;
    let y = |z: f64| rect.top() + 18.0 + ((-z) * sz) as f32;
    let bois = Color32::from_rgb(196, 160, 112);
    let demi = (m.pas * sx / 2.0) as f32 + 0.5;
    for (v, z) in &profil {
        let haut = y(*z);
        let bas = y(-e);
        if bas > haut {
            pt.rect_filled(egui::Rect::from_min_max(egui::pos2(x(*v) - demi, haut), egui::pos2(x(*v) + demi, bas)), egui::CornerRadius::ZERO, bois);
        }
    }
    let ligne: Vec<egui::Pos2> = profil.iter().map(|(v, z)| egui::pos2(x(*v), y(*z))).collect();
    pt.add(egui::Shape::line(ligne, egui::Stroke::new(1.4, pal.orange)));
    // Z0 et fond du brut
    pt.add(egui::Shape::dashed_line(&[egui::pos2(rect.left(), y(0.0)), egui::pos2(rect.right(), y(0.0))], egui::Stroke::new(1.0, pal.blue), 5.0, 3.0));
    pt.text(egui::pos2(rect.left() + 4.0, y(0.0) - 2.0), egui::Align2::LEFT_BOTTOM, "Z0", theme::regular(11.0), pal.blue);
    pt.line_segment([egui::pos2(rect.left(), y(-e)), egui::pos2(rect.right(), y(-e))], egui::Stroke::new(1.0, pal.weak));
    pt.text(egui::pos2(rect.right() - 4.0, y(-e) + 2.0), egui::Align2::RIGHT_TOP, format!("fond du brut, -{} mm", makercraft_cam::gcode::num(e)), theme::regular(11.0), pal.weak);
    // l'outil, s'il est sur la ligne
    if let Some((o, rayon)) = r.outil() {
        let (le_long, travers) = if r.coupe.en_x { (o.x, o.y) } else { (o.y, o.x) };
        if (travers - p).abs() <= rayon {
            let c = egui::Rect::from_min_max(egui::pos2(x(le_long - rayon) - demi, y(o.z + e.max(5.0))), egui::pos2(x(le_long + rayon) - demi, y(o.z)));
            pt.rect_filled(c, egui::CornerRadius::same(2), pal.bad.gamma_multiply(0.6));
        }
    }
}

/// Données de la fiche de gamme (t063), tirées du projet et du travail calculé.
pub(super) fn donnees_gamme(c: &mut Cnc, date: &str) -> makercraft_fiches::FicheGamme {
    let job = c.apercu().job.clone();
    let p = &c.project;
    let n = makercraft_cam::gcode::num;
    let s = p.stock.size;
    let projet = c.path.as_ref().and_then(|x| x.file_stem()).map_or_else(|| "Projet".to_owned(), |x| x.to_string_lossy().into_owned());
    let zero_xy = p.stock.xy_origin.label();
    let zero_z = match p.stock.z_origin {
        makercraft_mkc::ZOrigin::Dessus => "dessus du brut",
        makercraft_mkc::ZOrigin::Dessous => "dessus du martyr (sous le brut)",
    };
    let mut parcours = Vec::new();
    let mut total = 0.0;
    let mut pos = makercraft_geom::Vec3::new(0.0, 0.0, job.heights.safe_z);
    for g in &job.groups {
        for o in &g.ops {
            let st = makercraft_cam::stats(o.moves(), pos);
            total += st.seconds;
            if let Some(m) = o.moves().last() {
                pos = m.target();
            }
            let fond = o.moves().map(|m| m.target().z).fold(0.0, f64::min);
            parcours.push(makercraft_fiches::LigneGamme {
                ordre: parcours.len() as u32 + 1,
                nom: o.name.clone(),
                genre: o.kind.clone(),
                outil: format!("T{} {}", g.tool.number, g.tool.name),
                profondeur: format!("{} mm", n(-fond)),
                duree: super::panels::duration(st.seconds),
            });
        }
    }
    let mut vigilance: Vec<String> = super::gamme::alertes(p).into_iter().chain(job.warnings.iter().cloned()).collect();
    for g in &job.groups {
        for o in &g.ops {
            vigilance.extend(o.warnings.iter().map(|w| format!("{} : {w}", o.name)));
        }
    }
    if let Some(s) = &c.rejeu.sim {
        for k in s.bilan.rapides_dans_la_matiere.iter().take(3) {
            vigilance.push(format!("Bloc N{} : déplacement rapide dans la matière", k + 1));
        }
    }
    makercraft_fiches::FicheGamme {
        projet,
        machine: if p.machine.name.is_empty() { "machine non choisie".into() } else { p.machine.name.clone() },
        brut: format!("{} x {} x {} mm", n(s[0]), n(s[1]), n(s[2])),
        matiere: if p.stock.material.is_empty() { "non précisée".into() } else { p.stock.material.clone() },
        zero: format!("X0 Y0 au {zero_xy}, Z0 au {zero_z}"),
        brides: p.clamps.iter().map(|b| format!("{} : X {}, Y {}, {} x {} mm, haute de {} mm", b.name, n(b.x), n(b.y), n(b.w), n(b.h), n(b.height))).collect(),
        outils: job.groups.iter().map(|g| makercraft_cam::job::tool_label(&g.tool)).collect(),
        parcours,
        duree: super::panels::duration(total),
        vigilance,
        date: date.to_owned(),
    }
}

/// Image PNG de la pièce usinée, vue de dessus (simulation complète), pour la fiche.
pub(super) fn png_dessus(r: &Rejeu) -> Option<Vec<u8>> {
    let s = r.sim.as_ref()?;
    let img = image_dessus(&s.matiere);
    let mut rgba = Vec::with_capacity(img.pixels.len() * 4);
    for p in &img.pixels {
        rgba.extend_from_slice(&p.to_array());
    }
    let buf = image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    buf.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

impl Cnc {
    /// Fiche de gamme (t063) : compilée puis montrée en aperçu (Enregistrer, Imprimer).
    pub(super) fn fiche_gamme(&mut self, ctx: &egui::Context, req: &mut Vec<super::Request>) {
        // la pièce finie en image : simulation jouée jusqu'au bout
        let job = self.apercu().job.clone();
        self.rejeu.suivre(&job, 0.0);
        if let Some(s) = &mut self.rejeu.sim {
            s.avancer(usize::MAX, usize::MAX);
            self.rejeu.cible = s.blocs.len() as f64;
        }
        let image = png_dessus(&self.rejeu).map(|octets| makercraft_fiches::Image { octets, ext: "png".into() });
        let g = donnees_gamme(self, &crate::ateliers::machines::equip::today());
        // une gamme se lit en A4 portrait, quel que soit le format des fiches outils
        let r = makercraft_fiches::Reglages { papier: makercraft_fiches::Papier::A4, paysage: false, ..self.fiches_reglages.clone() };
        let logiciel = format!("MakerCraft {}", crate::about::version_label());
        match makercraft_fiches::fiche_gamme(&g, image, &r, &logiciel) {
            Ok(doc) => {
                let nom = format!("Gamme - {}", makercraft_fiches::nom_propre(&g.projet));
                self.apercu_doc = Some(makercraft_assistant_reception::apercu::Apercu::new(ctx, "Fiche de gamme", &nom, doc, r.effacer_apercu));
            }
            Err(e) => req.push(super::Request::Status(format!("Fiche de gamme non produite : {e}"))),
        }
    }

    /// Gabarit papier à l'échelle 1 (t270) : contours du dessin et croix du zéro sur le brut.
    pub(super) fn gabarit_papier(&mut self, ctx: &egui::Context, req: &mut Vec<super::Request>) {
        let (ox, oy) = super::toolpaths::stock_offset(&self.project);
        let s = self.project.stock.size;
        let contours = self
            .sketch
            .all_contours(0.05)
            .into_iter()
            .map(|c| makercraft_fiches::ContourGabarit { points: c.points.iter().map(|p| [p.x - ox, p.y - oy]).collect(), ferme: c.closed })
            .collect();
        let projet = self.path.as_ref().and_then(|x| x.file_stem()).map_or_else(|| "Projet".to_owned(), |x| x.to_string_lossy().into_owned());
        let g = makercraft_fiches::Gabarit { projet, brut: [s[0], s[1]], zero: [-ox, -oy], contours, date: crate::ateliers::machines::equip::today() };
        let r = self.fiches_reglages.clone();
        let logiciel = format!("MakerCraft {}", crate::about::version_label());
        match makercraft_fiches::gabarit(&g, &r, &logiciel) {
            Ok(doc) => {
                let nom = format!("Gabarit - {}", makercraft_fiches::nom_propre(&g.projet));
                self.apercu_doc = Some(makercraft_assistant_reception::apercu::Apercu::new(ctx, "Gabarit papier à l'échelle 1", &nom, doc, r.effacer_apercu));
            }
            Err(e) => req.push(super::Request::Status(format!("Gabarit non produit : {e}"))),
        }
    }

    /// Programme de contrôle du brut (t060), écrit à côté du projet.
    pub(super) fn ecrire_controle_brut(&mut self, req: &mut Vec<super::Request>) {
        let job = self.job().clone();
        let code = sim::controle_brut(&job);
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "projet".to_owned(), |s| s.to_string_lossy().into_owned());
        let mut d = rfd::FileDialog::new().set_title("Programme de contrôle du brut").add_filter("G-code", &["nc"]).set_file_name(format!("{stem} - controle brut.nc"));
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        req.push(super::Request::Status(match std::fs::write(&path, code) {
            Ok(()) => format!("Contrôle du brut écrit : {} (broche arrêtée, pause à chaque coin)", path.display()),
            Err(e) => format!("{} : {e}", path.display()),
        }));
    }
}
