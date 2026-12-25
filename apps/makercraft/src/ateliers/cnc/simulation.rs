//! Étape Simulation : matière enlevée (t062), rejeu bloc par bloc avec le code affiché (t061,
//! t313), vue en coupe de toute la pièce (t312) et passes qui ne coupent que du vide (t277).

use makercraft_langue::unites;
use makercraft_assistant_ui::champs::Unite as _;
use eframe::egui::{self, Color32, ColorImage, RichText, Sense, TextureHandle, TextureId, TextureOptions, Ui, vec2};
use makercraft_langue::{t, tc, tf};
use makercraft_cam::Job;
use makercraft_cam::sim::{self, Simulation};
use makercraft_cao::view3d::Mesh3;

use super::Cnc;
use crate::theme::{self, Palette};
use crate::widgets;

/// Blocs joués par image au plus : le reste vient aux images suivantes.
const BUDGET: usize = 1500;
/// Plus grand côté de la surface 3D (cases).
const SURFACE_MAX: usize = 1200;
/// Pendant la lecture ou un geste, une grille plus grossière reste fluide.
const SURFACE_LECTURE: usize = 400;
/// Couleur du bois neuf et du fond d'une passe profonde.
const BOIS: [f32; 3] = [214.0, 182.0, 132.0];
const BOIS_FONCE: [f32; 3] = [128.0, 90.0, 52.0];

/// Ligne de coupe (t312). Il y en a deux, le long de X puis le long de Y, à montrer ensemble ou non
/// (t360).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Coupe {
    pub montrer: bool,
    /// Position de la ligne (mm, repère du zéro pièce) ; NaN : au milieu du brut.
    pub position: f64,
    /// Montrer la matière du côté opposé.
    pub inverse: bool,
}

impl Default for Coupe {
    fn default() -> Self {
        Self { montrer: false, position: f64::NAN, inverse: false }
    }
}

/// Ce que le chronomètre mesure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Chrono {
    #[default]
    Programme,
    /// Un parcours : rang du groupe d'outil et de l'opération.
    Parcours(usize, usize),
    /// Du bloc au bloc, numérotés à partir de 1, compris.
    Blocs(usize, usize),
}

/// Allures proposées, en multiples du temps réel.
const ALLURES: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0];

/// État de la matière, réduction de la grille, rangées gardées par la coupe.
type CleSurface = (u64, usize, [usize; 4]);

#[derive(Default)]
pub(super) struct Rejeu {
    job: Option<Job>,
    pub sim: Option<Simulation>,
    /// Position du curseur : nombre de blocs à jouer ; la partie décimale est la part du suivant.
    pub cible: f64,
    pub lecture: bool,
    /// Allure de la lecture : 1 = le temps réel de l'usinage.
    pub allure: f64,
    pub chrono: Chrono,
    /// Instant de fin de chaque bloc (s).
    instants: Vec<f64>,
    tex: Option<TextureHandle>,
    tex_fait: Option<u64>,
    /// Surface en cache : état de la matière et rangées gardées par la coupe.
    surface: Option<(CleSurface, Mesh3)>,
    /// Le long de X (à Y donné), puis le long de Y (à X donné).
    pub coupes: [Coupe; 2],
    /// Zone de code sous la vue 2D cachée.
    pub sans_code: bool,
}

impl Rejeu {
    /// Suit le travail calculé et avance la lecture ; vrai s'il faut redessiner bientôt.
    pub fn suivre(&mut self, job: &Job, dt: f64) -> bool {
        if self.job.as_ref() != Some(job) {
            let s = Simulation::new(job);
            self.cible = s.blocs.len() as f64;
            self.instants = s.instants();
            self.chrono = Chrono::Programme;
            self.sim = Some(s);
            self.job = Some(job.clone());
            self.lecture = false;
            self.tex_fait = None;
            self.surface = None;
            if self.allure <= 0.0 {
                self.allure = 10.0;
            }
        }
        let (_, fin) = self.mesure();
        if self.lecture {
            let t = self.temps(self.cible) + self.allure.max(0.1) * dt;
            self.cible = self.bloc_a(t).max(self.cible).min(fin as f64);
            if self.cible >= fin as f64 {
                self.lecture = false;
            }
        }
        let Some(s) = &mut self.sim else { return false };
        let (k, part) = (self.cible as usize, self.cible.fract());
        if k == s.fait && part < s.part() - 1e-9 {
            // la matière d'un bloc entamé ne se rend pas : on rejoue depuis le brut
            s.recommencer();
        }
        let reste = s.avancer(k, BUDGET);
        if !reste && part > 0.0 {
            s.entamer(part);
        }
        reste || self.lecture
    }

    /// Blocs mesurés par le chronomètre : du premier au dernier, exclu.
    pub fn mesure(&self) -> (usize, usize) {
        let n = self.total();
        match self.chrono {
            Chrono::Programme => (0, n),
            Chrono::Parcours(g, o) => self.plage(g, o).unwrap_or((0, n)),
            Chrono::Blocs(a, b) => {
                let (a, b) = (a.min(b), a.max(b));
                (a.saturating_sub(1).min(n), b.min(n))
            }
        }
    }

    /// Temps d'usinage (s) écoulé quand le curseur est à `cible` blocs.
    pub fn temps(&self, cible: f64) -> f64 {
        let k = cible.max(0.0) as usize;
        let avant = |k: usize| k.checked_sub(1).and_then(|i| self.instants.get(i).or(self.instants.last())).copied().unwrap_or(0.0);
        avant(k) + (avant(k + 1) - avant(k)) * cible.max(0.0).fract()
    }

    /// Position du curseur au temps `t` (s).
    fn bloc_a(&self, t: f64) -> f64 {
        let k = self.instants.partition_point(|x| *x <= t);
        let (Some(fin), debut) = (self.instants.get(k), k.checked_sub(1).and_then(|i| self.instants.get(i)).copied().unwrap_or(0.0)) else {
            return self.instants.len() as f64;
        };
        k as f64 + ((t - debut) / (fin - debut).max(1e-9)).clamp(0.0, 0.999_999)
    }

    pub fn total(&self) -> usize {
        self.sim.as_ref().map_or(0, |s| s.blocs.len())
    }

    /// Blocs d'une opération : du premier au dernier, exclu.
    pub fn plage(&self, groupe: usize, op: usize) -> Option<(usize, usize)> {
        let b = &self.sim.as_ref()?.blocs;
        let a = b.iter().position(|x| (x.groupe, x.op) == (groupe, op))?;
        Some((a, b.iter().rposition(|x| (x.groupe, x.op) == (groupe, op)).map_or(a, |k| k + 1)))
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
        if self.tex_fait != Some(s.revision) || self.tex.is_none() {
            let img = image_dessus(&s.matiere);
            match &mut self.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => self.tex = Some(ctx.load_texture("cnc-simulation", img, TextureOptions::LINEAR)),
            }
            self.tex_fait = Some(s.revision);
        }
        self.tex.as_ref().map(TextureHandle::id)
    }

    /// Surface 3D de la matière (refaite quand la simulation ou la coupe a bougé). La coupe montrée
    /// retire la matière d'un côté de la ligne : on voit dedans.
    pub fn surface(&mut self, geste: bool) -> Option<Mesh3> {
        let positions = [0, 1].map(|c| self.position_coupe(c).filter(|_| self.coupes[c].montrer));
        let s = self.sim.as_ref()?;
        let m = &s.matiere;
        let bouge = geste || self.lecture || s.fait != (self.cible as usize).min(s.blocs.len());
        // le temps du geste seulement : le contour exact revient à l'arrêt
        let k = m.nx.max(m.ny).div_ceil(if bouge { SURFACE_LECTURE } else { SURFACE_MAX }).max(1);
        let (nx, ny) = (m.nx.div_ceil(k), m.ny.div_ceil(k));
        // rangées gardées : i0, i1, j0, j1 (exclus), au moins deux pour garder une surface
        let mut garde = [0, nx, 0, ny];
        for (c, p) in positions.into_iter().enumerate() {
            let Some(p) = p.filter(|_| nx > 3 && ny > 3) else { continue };
            let en_x = c == 0;
            let (o, n, r) = if en_x { (m.origine.y, ny, 2) } else { (m.origine.x, nx, 0) };
            let k = (((p - o) / (m.pas * k as f64)).round().max(0.0) as usize).min(n);
            // par défaut on retire le côté tourné vers la caméra : devant, et à droite
            if en_x != self.coupes[c].inverse {
                garde[r] = k.min(n - 2);
            } else {
                garde[r + 1] = k.max(2);
            }
        }
        if self.surface.as_ref().map(|x| x.0) != Some((s.revision, k, garde)) {
            let [i0, i1, j0, j1] = garde;
            // une case sur `k` dans chaque sens, prise telle quelle : hauteur et flancs restent justes
            let cases = || (j0..j1).flat_map(|j| (i0..i1).map(move |i| (j * k) * m.nx + i * k));
            let z: Vec<f32> = cases().map(|c| m.z.get(c).copied().unwrap_or(0.0)).collect();
            let flancs: Vec<[f32; 2]> = cases().map(|c| m.flancs.get(c).map_or([0.0, f32::INFINITY], |f| [f.dedans, f.dehors])).collect();
            let pas = m.pas * k as f64;
            let demi = (pas - m.pas) / 2.0;
            let origine = [m.origine.x + i0 as f64 * pas - demi, m.origine.y + j0 as f64 * pas - demi];
            let grille = makercraft_cao::view3d::Grille { origine, pas, nx: i1 - i0, ny: j1 - j0, z: &z, flancs: &flancs, fond: -m.epaisseur };
            let mesh = makercraft_cao::view3d::surface_mesh(&grille);
            let m3 = Mesh3 { mesh: std::sync::Arc::new(mesh), at: [0.0, 0.0, 0.0], rgb: [196, 160, 112], opacity: 1.0 };
            self.surface = Some(((s.revision, k, garde), m3));
        }
        self.surface.as_ref().map(|x| x.1.clone())
    }

    /// Position de l'outil après le dernier bloc joué, et son rayon.
    pub fn outil(&self) -> Option<(makercraft_geom::Vec3, f64)> {
        let s = self.sim.as_ref()?;
        let rayon = |b: &sim::Bloc| Some(self.job.as_ref()?.groups.get(b.groupe)?.tool.diameter / 2.0);
        if let Some(b) = s.blocs.get(s.fait).filter(|_| s.part() > 0.0) {
            return Some((b.depart + (b.mouvement.target() - b.depart) * s.part(), rayon(b)?));
        }
        let b = s.blocs.get(s.fait.checked_sub(1)?)?;
        Some((b.mouvement.target(), rayon(b)?))
    }

    /// Lignes de coupe montrées, dans le repère du zéro pièce.
    pub fn lignes_coupe(&self) -> Vec<[f64; 4]> {
        let Some(e) = self.etendue() else { return Vec::new() };
        let ligne = |c: usize| {
            let p = self.position_coupe(c).filter(|_| self.coupes[c].montrer)?;
            Some(if c == 0 { [e[0], p, e[2], p] } else { [p, e[1], p, e[3]] })
        };
        [0, 1].into_iter().filter_map(ligne).collect()
    }

    /// Position d'une ligne : 0 le long de X, 1 le long de Y ; au milieu du brut tant qu'elle n'a pas
    /// été déplacée.
    fn position_coupe(&self, c: usize) -> Option<f64> {
        let e = self.etendue()?;
        let p = self.coupes[c].position;
        Some(if p.is_finite() {
            p
        } else if c == 0 {
            (e[1] + e[3]) / 2.0
        } else {
            (e[0] + e[2]) / 2.0
        })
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

/// Arbre des parcours (t140) : durée et part du temps total de chaque outil et de chaque parcours.
/// Un clic amène la simulation à la fin du parcours ; la case le retire du programme.
pub(super) fn arbre(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let job = c.apercu().job.clone();
    let mut activer = None;
    let mut aller = None;
    super::onglets::carte(ui, pal, t!("Durée"), t!("Durée des parcours"), |ui| {
        let mut pos = makercraft_geom::Vec3::new(0.0, 0.0, job.heights.safe_z);
        let mut durees: Vec<Vec<f64>> = Vec::new();
        for g in &job.groups {
            let mut v = Vec::new();
            for o in &g.ops {
                v.push(makercraft_cam::stats(o.moves(), pos).seconds);
                pos = o.moves().last().map_or(pos, makercraft_cam::Move::target);
            }
            durees.push(v);
        }
        let total = durees.iter().flatten().sum::<f64>().max(1e-9);
        ui.label(RichText::new(tf!("En tout : {}", super::panels::duration(total))).strong());
        let temps = |s: f64| format!("{}   {:.0} %", super::panels::duration(s), s / total * 100.0);
        for (gi, (g, d)) in job.groups.iter().zip(&durees).enumerate() {
            ui.horizontal(|ui| {
                widgets::pill(ui, &format!("T{}", g.tool.number), pal.orange_soft, pal.orange);
                ui.label(RichText::new(temps(d.iter().sum())).strong());
            });
            for (oi, (o, s)) in g.ops.iter().zip(d).enumerate() {
                ui.horizontal(|ui| {
                    let mut on = true;
                    if ui.checkbox(&mut on, "").on_hover_text(t!("Usiner ce parcours")).changed() {
                        activer = Some(o.path);
                    }
                    let choisi = c.selected_path == Some(o.path);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(temps(*s)).size(12.5).color(pal.weak));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::selectable(choisi, o.name.as_str()).truncate())
                                .on_hover_text(t!("Montrer la pièce à la fin de ce parcours"))
                                .clicked()
                            {
                                aller = Some((o.path, gi, oi));
                            }
                        });
                    });
                });
            }
        }
        for (i, t) in c.project.toolpaths.iter().enumerate().filter(|(_, t)| !t.enabled) {
            let mut on = false;
            if ui.checkbox(&mut on, RichText::new(&t.name).color(pal.weak)).on_hover_text(t!("Parcours décoché : il n'est pas usiné")).changed() {
                activer = Some(i);
            }
        }
    });
    if let Some((path, g, o)) = aller {
        c.selected_path = Some(path);
        if let Some((_, fin)) = c.rejeu.plage(g, o) {
            c.rejeu.cible = fin as f64;
            c.rejeu.lecture = false;
        }
    }
    if let Some(nom) = activer.and_then(|i| c.project.toolpaths.get(i)).map(|t| t.name.clone()) {
        c.retenir(&tf!("« {nom} » activé ou non"));
        if let Some(t) = activer.and_then(|i| c.project.toolpaths.get_mut(i)) {
            t.enabled = !t.enabled;
        }
    }
}

/// Zone de code sous la vue 2D (t070) : tous les blocs, celui en cours surligné ; un clic y amène
/// la simulation.
pub(super) fn zone_code(r: &mut Rejeu, ui: &mut Ui, pal: &Palette) {
    let Some(s) = &r.sim else { return };
    let fait = s.fait;
    let courant = fait.checked_sub(1);
    let h = 17.0;
    let mut aller = None;
    let mut zone = egui::ScrollArea::vertical().id_salt("cnc-code").auto_shrink([false, false]);
    // la ligne en cours reste au milieu quand la simulation avance
    let suivi = ui.scope_id().with("code-suivi");
    if ui.data(|d| d.get_temp::<usize>(suivi)) != Some(fait) {
        zone = zone.vertical_scroll_offset((fait as f32 * (h + ui.spacing().item_spacing.y) - ui.available_height() / 2.0).max(0.0));
        ui.data_mut(|d| d.insert_temp(suivi, fait));
    }
    zone.show_rows(ui, h, s.blocs.len(), |ui, lignes| {
        for k in lignes {
            let Some(b) = s.blocs.get(k) else { continue };
            let ici = Some(k) == courant;
            let coul = if ici {
                pal.orange
            } else if matches!(b.mouvement, makercraft_cam::Move::Rapid(_)) {
                pal.bad
            } else {
                pal.text
            };
            let t = RichText::new(format!("N{:<6} {}", k + 1, sim::texte(b))).font(theme::mono(12.5)).color(coul);
            let t = if ici { t.strong() } else { t };
            let choisi = matches!(r.chrono, Chrono::Blocs(..)) && (r.mesure().0..r.mesure().1).contains(&k);
            if ui.add(egui::Label::new(if choisi { t.background_color(pal.blue_soft) } else { t }).sense(Sense::click())).clicked() {
                aller = Some((k + 1, ui.input(|i| i.modifiers.shift)));
            }
        }
    });
    if let Some((k, plage)) = aller {
        r.lecture = false;
        if plage {
            let premier = match r.chrono {
                Chrono::Blocs(a, _) => a,
                _ => (r.cible as usize).max(1),
            };
            r.chrono = Chrono::Blocs(premier, k);
            r.cible = r.mesure().0 as f64;
        } else {
            r.cible = k as f64;
            if let Chrono::Blocs(a, b) = &mut r.chrono {
                (*a, *b) = (k, k);
            }
        }
    }
}

/// Carte « Matière » de l'étape Simulation.
pub(super) fn cartes(c: &mut Cnc, ui: &mut Ui, pal: &Palette) {
    let n = c.rejeu.total();
    super::onglets::carte(ui, pal, t!("Matière"), t!("Matière enlevée"), |ui| {
        if n == 0 {
            ui.label(RichText::new(t!("Aucun parcours à simuler.")).color(pal.weak));
            return;
        }
        let r = &mut c.rejeu;
        ui.horizontal_wrapped(|ui| {
            if ui.button(tc!("simulation", "Début")).clicked() {
                r.cible = 0.0;
                r.lecture = false;
            }
            if ui.button("-1").on_hover_text(t!("Bloc précédent")).clicked() {
                r.cible = (r.cible.floor() - 1.0).max(0.0);
                r.lecture = false;
            }
            let lire = if r.lecture { t!("Pause") } else { t!("Lire") };
            if ui.button(lire).clicked() {
                let (a, b) = r.mesure();
                if !r.lecture && (r.cible >= b as f64 || r.cible < a as f64) {
                    r.cible = a as f64;
                }
                r.lecture = !r.lecture;
            }
            if ui.button("+1").on_hover_text(t!("Bloc suivant")).clicked() {
                r.cible = (r.cible.floor() + 1.0).min(n as f64);
                r.lecture = false;
            }
            if ui.button(t!("Fin")).clicked() {
                r.cible = n as f64;
                r.lecture = false;
            }
        });
        let mut k = r.cible as usize;
        if ui.add(egui::Slider::new(&mut k, 0..=n).text(t!("blocs"))).changed() {
            r.cible = k as f64;
            r.lecture = false;
        }
        chronometre(r, ui, pal);
        let fait = r.fait();
        if fait < k {
            ui.label(RichText::new(tf!("Calcul : {fait} / {k} blocs...")).size(12.0).color(pal.weak));
        }
        code_autour(r, ui, pal, fait);
        ui.checkbox(&mut r.sans_code, t!("Cacher le code sous la vue 2D"));
        if fait >= n {
            bilan(r, ui, pal);
        }
    });
    super::onglets::carte(ui, pal, t!("Coupe"), t!("Vue en coupe"), |ui| {
        let r = &mut c.rejeu;
        ui.horizontal(|ui| {
            ui.checkbox(&mut r.coupes[0].montrer, t!("Le long de X"));
            ui.checkbox(&mut r.coupes[1].montrer, t!("Le long de Y"));
        });
        if r.coupes.iter().all(|c| !c.montrer) {
            ui.label(
                RichText::new(t!("Une ligne sur le dessin, et la matière restante le long de cette ligne : brut, Z0, fond de chaque passe. Les deux coupes peuvent se montrer ensemble."))
                    .size(12.5)
                    .color(pal.weak),
            );
            return;
        }
        for c in 0..2 {
            if !r.coupes[c].montrer {
                continue;
            }
            ui.add_space(4.0);
            ui.label(RichText::new(if c == 0 { t!("Le long de X") } else { t!("Le long de Y") }).strong());
            dessin_coupe(r, c, ui, pal);
            if let (Some(e), Some(mut p)) = (r.etendue(), r.position_coupe(c)) {
                let (a, b) = if c == 0 { (e[1], e[3]) } else { (e[0], e[2]) };
                let nom = if c == 0 { t!("Y de la ligne") } else { t!("X de la ligne") };
                ui.label(RichText::new(nom).color(pal.weak));
                ui.push_id(("cnc-coupe", c), |ui| {
                    if ui.add(egui::Slider::new(&mut p, a..=b).unite(" mm")).changed() {
                        r.coupes[c].position = p;
                    }
                    ui.checkbox(&mut r.coupes[c].inverse, t!("Garder l'autre côté en 3D"));
                });
            }
        }
    });
}

/// Heures, minutes et secondes d'un chronomètre.
fn horloge(s: f64) -> String {
    let d = (s.max(0.0) * 10.0).round() as u64;
    let (h, m, s, d) = (d / 36_000, d / 600 % 60, d / 10 % 60, d % 10);
    makercraft_langue::decimale(&if h > 0 { format!("{h}:{m:02}:{s:02}.{d}") } else { format!("{m:02}:{s:02}.{d}") })
}

/// Chronomètre : temps réel d'usinage du programme, d'un parcours ou de quelques blocs, et allure
/// de la lecture.
fn chronometre(r: &mut Rejeu, ui: &mut Ui, pal: &Palette) {
    let noms: Vec<(Chrono, String)> = r
        .job
        .iter()
        .flat_map(|j| j.groups.iter().enumerate())
        .flat_map(|(g, x)| x.ops.iter().enumerate().map(move |(o, op)| (Chrono::Parcours(g, o), op.name.clone())))
        .collect();
    let avant = r.chrono;
    let nom = |c: Chrono| match c {
        Chrono::Programme => t!("Tout le programme").to_owned(),
        Chrono::Blocs(..) => t!("Des blocs choisis").to_owned(),
        Chrono::Parcours(..) => noms.iter().find(|x| x.0 == c).map(|x| x.1.clone()).unwrap_or_default(),
    };
    let n = r.total();
    ui.horizontal(|ui| {
        ui.label(t!("Chronométrer"));
        egui::ComboBox::from_id_salt("cnc-chrono").selected_text(nom(r.chrono)).width((ui.available_width() - 8.0).clamp(90.0, 170.0)).truncate().show_ui(ui, |ui| {
            ui.selectable_value(&mut r.chrono, Chrono::Programme, nom(Chrono::Programme));
            for (c, x) in &noms {
                ui.selectable_value(&mut r.chrono, *c, x.as_str());
            }
            if ui.selectable_label(matches!(r.chrono, Chrono::Blocs(..)), nom(Chrono::Blocs(1, 1))).clicked() && !matches!(r.chrono, Chrono::Blocs(..)) {
                let k = (r.cible as usize).clamp(1, n.max(1));
                r.chrono = Chrono::Blocs(k, k);
            }
        });
    });
    if let Chrono::Blocs(a, b) = &mut r.chrono {
        ui.horizontal(|ui| {
            ui.label(t!("Du bloc"));
            ui.add(egui::DragValue::new(a).range(1..=n).prefix("N"));
            ui.label(tc!("chronomètre", "au bloc"));
            ui.add(egui::DragValue::new(b).range(1..=n).prefix("N"));
        });
        ui.label(RichText::new(t!("Ou, dans le code sous la vue 2D : un clic sur le premier bloc, Maj + clic sur le dernier.")).size(12.0).color(pal.weak));
    }
    let (a, b) = r.mesure();
    if r.chrono != avant {
        r.cible = a as f64;
        r.lecture = false;
    }
    let (debut, fin) = (r.temps(a as f64), r.temps(b as f64));
    let ecoule = (r.temps(r.cible) - debut).clamp(0.0, (fin - debut).max(0.0));
    ui.horizontal(|ui| {
        ui.label(RichText::new(horloge(ecoule)).font(theme::mono(24.0)).color(pal.orange));
        ui.label(RichText::new(format!("/ {}", horloge(fin - debut))).font(theme::mono(14.0)).color(pal.weak));
        egui::ComboBox::from_id_salt("cnc-allure").selected_text(format!("x {:.0}", r.allure)).width(64.0).show_ui(ui, |ui| {
            for v in ALLURES {
                ui.selectable_value(&mut r.allure, v, if v == 1.0 { t!("x 1 (temps réel)").to_owned() } else { format!("x {v:.0}") });
            }
        }).response.on_hover_text(t!("Allure de la lecture. À x 1, l'outil avance à la vitesse de la machine."));
    });
    ui.label(RichText::new(t!("Aux vitesses du programme, sans les accélérations ni les changements d'outil.")).size(12.0).color(pal.weak));
}

/// Les blocs autour du bloc courant, façon G-code (Z0 = dessus du brut).
fn code_autour(r: &Rejeu, ui: &mut Ui, pal: &Palette, fait: usize) {
    let Some(s) = &r.sim else { return };
    let Some(job) = &r.job else { return };
    let courant = fait.checked_sub(1);
    if let Some(b) = courant.and_then(|k| s.blocs.get(k)) {
        let op = job.groups.get(b.groupe).and_then(|g| g.ops.get(b.op)).map_or("", |o| o.name.as_str());
        let outil = job.groups.get(b.groupe).map(|g| makercraft_langue::decimale(&makercraft_cam::job::tool_label(&g.tool))).unwrap_or_default();
        ui.label(RichText::new(format!("{op}  -  {outil}")).strong());
    }
    let debut = fait.saturating_sub(4);
    for k in debut..(debut + 7).min(s.blocs.len()) {
        let Some(b) = s.blocs.get(k) else { continue };
        let ici = Some(k) == courant;
        let rapide = matches!(b.mouvement, makercraft_cam::Move::Rapid(_));
        let couleur = if ici {
            pal.orange
        } else if rapide {
            pal.bad
        } else {
            pal.weak
        };
        let t = RichText::new(format!("N{:<5} {}", k + 1, sim::texte(b))).monospace().size(12.0).color(couleur);
        ui.label(if ici { t.strong() } else { t });
    }
}

fn bilan(r: &Rejeu, ui: &mut Ui, pal: &Palette) {
    let Some(s) = &r.sim else { return };
    let Some(job) = &r.job else { return };
    ui.separator();
    ui.label(tf!("Matière enlevée : {} cm3", makercraft_cam::gcode::num(s.matiere.enleve() / 1000.0)));
    for k in s.bilan.rapides_dans_la_matiere.iter().take(5) {
        let op = s.blocs.get(*k).and_then(|b| job.groups.get(b.groupe)?.ops.get(b.op)).map_or("", |o| o.name.as_str());
        widgets::status_line(ui, pal, crate::icons::Icon::Error, pal.bad, &tf!("Bloc N{} ({op}) : déplacement rapide dans la matière", k + 1));
    }
    for ((g, o), total, vide) in s.passes_a_vide() {
        if vide > 5.0 && vide > 0.05 * total {
            let op = job.groups.get(g).and_then(|x| x.ops.get(o)).map_or("", |o| o.name.as_str());
            widgets::status_line(
                ui,
                pal,
                crate::icons::Icon::Info,
                pal.blue,
                &tf!("{op} : {:.0} mm sur {} usinés dans le vide (matière déjà enlevée)", vide, unites::pres(total, 0)),
            );
        }
    }
    if s.bilan.rapides_dans_la_matiere.is_empty() {
        widgets::status_line(ui, pal, crate::icons::Icon::Ok, pal.ok, t!("Aucun déplacement rapide dans la matière"));
    }
}

/// Matière restante le long de la ligne `c` : 0 le long de X, 1 le long de Y.
fn dessin_coupe(r: &Rejeu, c: usize, ui: &mut Ui, pal: &Palette) {
    let (Some(s), Some(p)) = (&r.sim, r.position_coupe(c)) else { return };
    let m = &s.matiere;
    let profil = m.coupe(c == 0, p);
    let (Some(a), Some(b)) = (profil.first().map(|q| q.0), profil.last().map(|q| q.0)) else { return };
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 150.0), Sense::hover());
    let pt = ui.painter_at(rect);
    pt.rect_filled(rect, egui::CornerRadius::same(4), pal.canvas);
    let e = m.epaisseur.max(0.1);
    let sx = f64::from(rect.width() - 16.0) / (b - a + m.pas).max(1.0);
    // le brut remplit la hauteur : une plaque mince serait un simple trait à l'échelle
    let sz = f64::from(rect.height() - 40.0) / e;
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
    pt.add(egui::Shape::dashed_line(
        &[egui::pos2(rect.left(), y(0.0)), egui::pos2(rect.right(), y(0.0))],
        egui::Stroke::new(1.0, pal.blue),
        5.0,
        3.0,
    ));
    pt.text(egui::pos2(rect.left() + 4.0, y(0.0) - 2.0), egui::Align2::LEFT_BOTTOM, "Z0", theme::regular(11.0), pal.blue);
    pt.line_segment([egui::pos2(rect.left(), y(-e)), egui::pos2(rect.right(), y(-e))], egui::Stroke::new(1.0, pal.weak));
    pt.text(
        egui::pos2(rect.right() - 4.0, y(-e) + 2.0),
        egui::Align2::RIGHT_TOP,
        tf!("fond du brut, -{} mm", makercraft_cam::gcode::num(e)),
        theme::regular(11.0),
        pal.weak,
    );
    if sz > sx * 1.5 {
        let t = tf!("hauteurs grossies {:.0} fois", sz / sx);
        pt.text(rect.right_top() + vec2(-4.0, 3.0), egui::Align2::RIGHT_TOP, t, theme::regular(11.0), pal.weak);
    }
    // l'outil, s'il est sur la ligne
    if let Some((o, rayon)) = r.outil() {
        let (le_long, travers) = if c == 0 { (o.x, o.y) } else { (o.y, o.x) };
        if (travers - p).abs() <= rayon {
            let c =
                egui::Rect::from_min_max(egui::pos2(x(le_long - rayon) - demi, y(o.z + e.max(5.0))), egui::pos2(x(le_long + rayon) - demi, y(o.z)));
            pt.rect_filled(c, egui::CornerRadius::same(2), pal.bad.gamma_multiply(0.6));
        }
    }
}

/// Données de la fiche de gamme (t063), tirées du projet et du travail calculé.
pub(super) fn donnees_gamme(c: &mut Cnc, date: &str) -> makercraft_fiches::FicheGamme {
    let job = c.apercu().job.clone();
    let p = &c.project;
    let n = |v: f64| makercraft_langue::decimale(&makercraft_cam::gcode::num(v));
    let s = p.stock.size;
    let projet = c.path.as_ref().and_then(|x| x.file_stem()).map_or_else(|| t!("Projet").to_owned(), |x| x.to_string_lossy().into_owned());
    let zero_xy = p.stock.xy_origin.label();
    let zero_z = match p.stock.z_origin {
        makercraft_mkc::ZOrigin::Dessus => t!("dessus du brut"),
        makercraft_mkc::ZOrigin::Dessous => t!("dessus du martyr (sous le brut)"),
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
                outil: format!("T{} {}", g.tool.number, makercraft_langue::banque(&g.tool.name)),
                profondeur: unites::texte(format!("{} mm", n(-fond))),
                duree: super::panels::duration(st.seconds),
            });
        }
    }
    let mut vigilance: Vec<String> = super::gamme::alertes(p).into_iter().chain(job.warnings.iter().cloned()).collect();
    for g in &job.groups {
        for o in &g.ops {
            vigilance.extend(o.warnings.iter().map(|w| tf!("{} : {w}", o.name)));
        }
    }
    if let Some(s) = &c.rejeu.sim {
        for k in s.bilan.rapides_dans_la_matiere.iter().take(3) {
            vigilance.push(tf!("Bloc N{} : déplacement rapide dans la matière", k + 1));
        }
    }
    let cout = c.chiffrer(&job).resume();
    let nom_matiere = super::cout::nom_matiere(c);
    let p = &c.project;
    makercraft_fiches::FicheGamme {
        projet,
        machine: if p.machine.name.is_empty() { t!("machine non choisie").into() } else { makercraft_langue::banque(&p.machine.name).to_owned() },
        brut: unites::texte(format!("{} x {} x {} mm", n(s[0]), n(s[1]), n(s[2]))),
        matiere: if p.stock.material.is_empty() { t!("non précisée").into() } else { nom_matiere },
        zero: tf!("X0 Y0 au {zero_xy}, Z0 au {zero_z}"),
        brides: p
            .clamps
            .iter()
            .map(|b| tf!("{} : X {}, Y {}, {} x {} mm, haute de {} mm", b.name, unites::nombre(b.x), unites::nombre(b.y), n(b.w), n(b.h), n(b.height)))
            .collect(),
        outils: job.groups.iter().map(|g| makercraft_langue::decimale(&makercraft_cam::job::tool_label(&g.tool))).collect(),
        parcours,
        duree: super::panels::duration(total),
        cout,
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
        let logiciel = tf!("MakerCraft {}", crate::about::version_label());
        match makercraft_fiches::fiche_gamme(&g, image, &r, &logiciel) {
            Ok(doc) => {
                let nom = tf!("Gamme - {}", makercraft_fiches::nom_propre(&g.projet));
                self.apercu_doc = Some(makercraft_assistant_reception::apercu::Apercu::new(ctx, t!("Fiche de gamme"), &nom, doc, r.effacer_apercu));
            }
            Err(e) => req.push(super::Request::Status(tf!("Fiche de gamme non produite : {e}"))),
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
        let projet = self.path.as_ref().and_then(|x| x.file_stem()).map_or_else(|| t!("Projet").to_owned(), |x| x.to_string_lossy().into_owned());
        let g =
            makercraft_fiches::Gabarit { projet, brut: [s[0], s[1]], zero: [-ox, -oy], contours, date: crate::ateliers::machines::equip::today() };
        let r = self.fiches_reglages.clone();
        let logiciel = tf!("MakerCraft {}", crate::about::version_label());
        match makercraft_fiches::gabarit(&g, &r, &logiciel) {
            Ok(doc) => {
                let nom = tf!("Gabarit - {}", makercraft_fiches::nom_propre(&g.projet));
                self.apercu_doc =
                    Some(makercraft_assistant_reception::apercu::Apercu::new(ctx, t!("Gabarit papier à l'échelle 1"), &nom, doc, r.effacer_apercu));
            }
            Err(e) => req.push(super::Request::Status(tf!("Gabarit non produit : {e}"))),
        }
    }

    /// Programme de contrôle du brut (t060), écrit à côté du projet.
    pub(super) fn ecrire_controle_brut(&mut self, req: &mut Vec<super::Request>) {
        let job = self.job().clone();
        let p = &self.project;
        let (ox, oy) = super::toolpaths::stock_offset(p);
        let t = p.machine.travel;
        let [tx, ty] = p.stock.on_table(t);
        let brides: Vec<[f64; 4]> = p.clamps.iter().map(|c| [c.x + ox, c.y + oy, c.x + ox + c.w, c.y + oy + c.h]).collect();
        let code = sim::controle_brut(&job, &brides, [ox - tx, oy - ty, ox - tx + t[0], oy - ty + t[1]]);
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "projet".to_owned(), |s| s.to_string_lossy().into_owned());
        let mut d = rfd::FileDialog::new()
            .set_title(t!("Programme de contrôle du brut"))
            .add_filter(t!("G-code"), &["nc"])
            .set_file_name(tf!("{stem} - controle brut.nc", stem = super::ecriture::gcode_nom(&stem)));
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        req.push(super::Request::Status(match std::fs::write(&path, code) {
            Ok(()) => tf!("Contrôle du brut écrit : {} (broche arrêtée, pause à chaque coin)", path.display()),
            Err(e) => format!("{} : {e}", path.display()),
        }));
    }
}
