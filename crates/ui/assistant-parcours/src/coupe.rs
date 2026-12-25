//! Prévisualisation en coupe : le brut, le martyr, ce que l'outil enlève, ses passes et les ponts.
//! Elle suit les valeurs saisies ; l'échelle est la même en largeur et en profondeur.

use makercraft_langue::unites;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::Style;
use makercraft_mkc::{HoleKind, METRIC_THREADS, PathKind, Toolpath};

use crate::outils::cote;

/// Hauteur minimale de la vue (pixels).
const HAUTEUR: f32 = 176.0;
/// Place au-dessus du brut pour le corps de l'outil (pixels).
const DESSUS: f32 = 30.0;

/// Profil laissé par l'outil dont la pointe est à `fond` : (écart à l'axe, profondeur), de la
/// pointe jusqu'à `haut`, pour un seul côté.
pub(crate) fn profil(tp: &Toolpath, haut: f64, fond: f64) -> Vec<(f64, f64)> {
    let r = tp.tool.diameter / 2.0;
    let pente = match tp.tool.kind.as_str() {
        "drill" => Some((if tp.tool.angle > 1.0 { tp.tool.angle.min(179.0) } else { 118.0 } / 2.0).to_radians().tan()),
        "vbit" | "engraver" => tp.half_angle_tan(),
        _ => None,
    };
    let mut v = Vec::new();
    match (pente, tp.tool.kind.as_str()) {
        (Some(t), _) => {
            v.push((0.0, fond));
            let coude = fond - r / t;
            if coude > haut {
                v.push((r, coude));
                v.push((r, haut));
            } else {
                v.push(((fond - haut) * t, haut));
            }
        }
        (None, "ballnose" | "tapered_ballnose") => {
            for i in 0..=8 {
                let a = f64::from(i) / 8.0 * std::f64::consts::FRAC_PI_2;
                let z = fond - r + r * a.cos();
                if z < haut {
                    break;
                }
                v.push((r * a.sin(), z));
            }
            let bord = v.last().map_or(r, |p| p.0);
            v.push((bord, haut));
        }
        (None, "form") if !tp.tool.profile.is_empty() => {
            for [x, h] in &tp.tool.profile {
                let z = fond - h;
                if z < haut {
                    // la partie qui dépasse du brut ne coupe pas
                    let (x0, z0) = v.last().copied().unwrap_or((0.0, fond));
                    v.push((if z0 - z > 1e-9 { x0 + (x - x0) * (z0 - haut) / (z0 - z) } else { x0 }, haut));
                    return v;
                }
                v.push((*x, z));
            }
            v.push((r, haut));
        }
        _ => v.extend([(r, fond), (r, haut)]),
    }
    v
}

fn tool_radius(tp: &Toolpath) -> f64 {
    tp.tool.diameter / 2.0
}

/// Demi-largeur d'un profil à la profondeur `z`.
fn largeur_a(v: &[(f64, f64)], z: f64) -> f64 {
    for s in v.windows(2) {
        if z <= s[0].1 + 1e-9 && z >= s[1].1 - 1e-9 && s[0].1 - s[1].1 > 1e-9 {
            return s[0].0 + (s[1].0 - s[0].0) * (s[0].1 - z) / (s[0].1 - s[1].1);
        }
    }
    v.last().map_or(0.0, |q| q.0)
}

/// Profondeur de la fin de chaque passe.
pub(crate) fn niveaux(tp: &Toolpath) -> Vec<f64> {
    if tp.kind == PathKind::Percage {
        return tp.drill.levels(tp.start_depth, tp.depth + tp.tip(), tp.stepdown);
    }
    let (n, h) = (crate::parcours::passes(tp), crate::parcours::ebauche(tp));
    (1..=n).map(|i| tp.start_depth + h * f64::from(i) / f64::from(n)).collect()
}

struct Plan {
    r: Rect,
    /// Axe de l'outil et dessus du brut, à l'écran.
    axe: f32,
    haut: f32,
    /// Pixels par mm.
    k: f32,
}

impl Plan {
    fn y(&self, z: f64) -> f32 {
        self.haut + z as f32 * self.k
    }

    fn at(&self, x: f64, z: f64) -> Pos2 {
        pos2(self.axe + x as f32 * self.k, self.y(z))
    }

    /// Les deux côtés d'un profil.
    fn forme(&self, v: &[(f64, f64)]) -> Vec<Pos2> {
        // la pointe, sur l'axe, ne compte qu'une fois
        v.iter().map(|p| self.at(p.0, p.1)).chain(v.iter().rev().filter(|p| p.0 > 1e-9).map(|p| self.at(-p.0, p.1))).collect()
    }

    fn bande(&self, p: &Painter, z0: f64, z1: f64, c: Color32) {
        p.rect_filled(Rect::from_min_max(pos2(self.r.left(), self.y(z0)), pos2(self.r.right(), self.y(z1))), CornerRadius::ZERO, c);
    }
}

/// Dessine la coupe. `fraisure` : le parcours qui évase le haut du trou.
pub(crate) fn apercu(ui: &mut Ui, st: &Style, tp: &Toolpath, epaisseur: f64, fraisure: Option<&Toolpath>, hauteur: f32) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), hauteur.max(HAUTEUR)), Sense::hover());
    let fond = (tp.depth + tp.tip()).max(0.0);
    let etages = niveaux(tp);
    let resume = tf!("Vue en coupe : profondeur totale {} mm, {} passe(s)", cote(tp.depth), etages.len());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &resume));
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, CornerRadius::ZERO, st.carte);

    let large = matches!(tp.kind, PathKind::Poche | PathKind::Surfacage | PathKind::Texture | PathKind::Relief3d);
    let rayon = tp.tool.diameter / 2.0;
    let demi = [if large { rayon * 2.5 } else { rayon }, fraisure.map_or(0.0, |f| f.tool.diameter / 2.0)].into_iter().fold(0.1, f64::max);
    let plus_bas = fraisure.map_or(fond, |f| f.depth.max(fond)).max(epaisseur);
    let martyr = (epaisseur * 0.3).clamp(0.8, 6.0);
    let k = ((r.height() - DESSUS - 6.0) / (plus_bas + martyr) as f32).min(r.width() * 0.24 / demi as f32);
    let plan = Plan { r, axe: r.left() + r.width() * 0.44, haut: r.top() + DESSUS, k };

    let brut = Style::melange(st.carte, st.texte, 0.22);
    plan.bande(&p, 0.0, epaisseur, brut);
    zero(&p, pos2(r.left() + 14.0, plan.y(0.0)), st);
    p.rect_filled(Rect::from_min_max(pos2(r.left(), plan.y(epaisseur)), r.max), CornerRadius::ZERO, Style::melange(st.carte, st.accent, 0.30));

    let trait_outil = Stroke::new(1.4, st.accent);
    let petit = FontId::new(12.0, FontFamily::Proportional);
    let vide = |v: Vec<Pos2>| Shape::convex_polygon(v, st.carte, trait_outil);
    let mut bord = demi;
    if tp.kind == PathKind::Surfacage {
        plan.bande(&p, 0.0, fond, st.carte);
    } else if tp.kind == PathKind::Chanfrein {
        // la pièce est à droite ; le flanc de la fraise abat son arête
        let t = tp.half_angle_tan().unwrap_or(1.0);
        let arete = (fond - tp.start_depth) * t - tp.chamfer.width;
        p.rect_filled(Rect::from_min_max(pos2(r.left(), plan.haut), plan.at(arete, epaisseur)), CornerRadius::ZERO, st.carte);
        p.add(vide(plan.forme(&profil(tp, tp.start_depth, fond))));
        bord = (fond - tp.start_depth) * t;
    } else {
        let v = if large { vec![(demi, fond), (demi, tp.start_depth)] } else { profil(tp, tp.start_depth, fond) };
        bord = v.last().map_or(rayon, |q| q.0);
        if tp.start_depth > 0.0 {
            // déjà creusé par un autre parcours
            p.rect_filled(
                Rect::from_min_max(plan.at(-bord, 0.0), plan.at(bord, tp.start_depth)),
                CornerRadius::ZERO,
                Style::melange(st.carte, brut, 0.4),
            );
        }
        p.add(vide(plan.forme(&v)));
        if let Some(f) = fraisure {
            let c = profil(f, f.start_depth, f.depth);
            bord = c.last().map_or(bord, |q| q.0);
            p.add(vide(plan.forme(&c)));
        }
        if tp.kind.is_cutout() && tp.tabs.enabled {
            let bas = fond.min(epaisseur);
            p.rect_filled(Rect::from_min_max(plan.at(-rayon, (bas - tp.tabs.height).max(0.0)), plan.at(rayon, bas)), CornerRadius::ZERO, st.accent);
            p.text(plan.at(rayon, bas) + vec2(8.0, -17.0), Align2::LEFT_BOTTOM, tf!("pont, {} mm", cote(tp.tabs.height)), petit.clone(), st.texte);
        }
        if etages.len() <= 40 {
            for z in etages.iter().take(etages.len().saturating_sub(1)) {
                let w = largeur_a(&v, *z);
                p.add(Shape::dashed_line(&[plan.at(-w, *z), plan.at(w, *z)], Stroke::new(1.2, st.texte), 4.0, 3.0));
            }
        }
        let (gauche, droite) = match tp.kind {
            PathKind::ContourExterieur => (t!("chute"), t!("pièce")),
            PathKind::ContourInterieur => (t!("pièce"), t!("chute")),
            _ => ("", ""),
        };
        let y = plan.haut + 4.0;
        p.text(pos2(r.left() + 28.0, y), Align2::CENTER_TOP, gauche, petit.clone(), st.texte);
        p.text(pos2(r.right() - 28.0, y), Align2::CENTER_TOP, droite, petit.clone(), st.texte);
    }
    // corps de l'outil au-dessus du brut
    if !large {
        for s in [-1.0, 1.0] {
            let x = plan.axe + s * rayon as f32 * k;
            p.line_segment([pos2(x, r.top()), pos2(x, plan.haut)], Stroke::new(1.0, st.discret));
        }
    }

    // cote de la profondeur, à gauche de l'outil
    let x = (plan.axe - demi as f32 * k - 16.0).max(r.left() + 70.0);
    let (a, b) = (pos2(x, plan.haut), pos2(x, plan.y(fond)));
    let cotes = Stroke::new(1.2, st.bleu);
    p.line_segment([a, b], cotes);
    for q in [a, b] {
        p.line_segment([q - vec2(4.0, 0.0), q + vec2(4.0, 0.0)], cotes);
    }
    p.text(pos2(x - 7.0, (a.y + b.y) / 2.0), Align2::RIGHT_CENTER, unites::texte(format!("{} mm", cote(fond))), petit.clone(), st.bleu);
    if let Some(f) = fraisure {
        p.text(
            plan.at(f.tool.diameter / 2.0, 0.0) + vec2(8.0, -4.0),
            Align2::LEFT_BOTTOM,
            tf!("Ø {} mm en surface", cote(bord * 2.0)),
            petit.clone(),
            st.bleu,
        );
    }
    let droite = r.right() - 8.0;
    p.text(pos2(droite, plan.y(epaisseur) - 3.0), Align2::RIGHT_BOTTOM, tf!("brut, {} mm", cote(epaisseur)), petit.clone(), st.texte);
    p.text(pos2(droite, plan.y(epaisseur) + 3.0), Align2::RIGHT_TOP, t!("martyr"), petit, st.texte);
}

/// Ce que montre l'aperçu d'un perçage, à droite de l'assistant.
pub(crate) struct Trou<'a> {
    pub tp: &'a Toolpath,
    /// Second outil : la fraise conique qui fait la fraisure avant le perçage.
    pub fraisure: Option<&'a Toolpath>,
    /// Diamètre des cercles dessinés (mm), quand il est connu.
    pub diametre: Option<f64>,
    pub epaisseur: f64,
}

impl Trou<'_> {
    /// Rayon du trou obtenu : celui des cercles quand la fraise tourne dedans, sinon celui de
    /// l'outil.
    fn rayon(&self) -> f64 {
        let r = self.tp.tool.diameter / 2.0;
        if self.tp.interpolated() { self.diametre.map_or(r, |d| (d / 2.0).max(r)) } else { r }
    }

    /// Profil du trou obtenu, d'un seul côté, de la pointe vers le haut (même forme que
    /// [`profil`]). Fraise droite qui tourne : fond plat, paroi droite, cône éventuel en haut.
    fn forme(&self) -> Vec<(f64, f64)> {
        let tp = self.tp;
        let fond = (tp.depth + tp.tip()).max(tp.start_depth);
        if tp.drill.hole == HoleKind::Serrure {
            // schéma : le col au tiers du diamètre de la fraise en T, sa tête au quart
            let r = tp.tool.diameter / 2.0;
            let gorge = (fond - r * 0.5).max(tp.start_depth + (fond - tp.start_depth) * 0.4);
            return vec![(0.0, fond), (r, fond), (r, gorge), (r * 0.4, gorge), (r * 0.4, tp.start_depth)];
        }
        if !tp.interpolated() {
            // un outil par étage : la forme finale, étages compris
            let mut v = profil(tp, tp.start_depth, fond);
            self.monter(&mut v, tool_radius(tp), fond);
            return v;
        }
        let rh = self.rayon();
        let mut v = vec![(0.0, fond), (rh, fond)];
        if !tp.drill.steps.is_empty() {
            v.push((rh, tp.start_depth));
            self.monter(&mut v, rh, fond);
            return v;
        }
        if let Some(c) = tp.drill.counterbore.filter(|c| c.diameter / 2.0 > rh + 1e-6) {
            let bas = (tp.start_depth + c.depth).min(fond);
            v.push((rh, bas));
            v.push((c.diameter / 2.0, bas));
            v.push((c.diameter / 2.0, tp.start_depth));
            return v;
        }
        match tp.drill.countersink {
            Some(c) if c.diameter / 2.0 > rh + 1e-6 => {
                let bas = (tp.start_depth + c.depth(rh * 2.0)).min(fond);
                v.push((rh, bas));
                // le cône coupé au fond du trou s'il est plus profond que lui
                let t = (c.angle.clamp(10.0, 170.0) / 2.0).to_radians().tan();
                v.push((rh + (bas - tp.start_depth) * t, tp.start_depth));
            }
            _ => v.push((rh, tp.start_depth)),
        }
        v
    }

    /// Ajoute les étages au-dessus du trou de rayon `r`, dont le profil s'arrête en surface.
    fn monter(&self, v: &mut Vec<(f64, f64)>, r: f64, fond: f64) {
        let tp = self.tp;
        if tp.drill.hole != HoleKind::Etage {
            return;
        }
        let mut etages: Vec<(f64, f64)> =
            tp.drill.steps.iter().map(|e| (e.diameter / 2.0, (tp.start_depth + e.depth).min(fond))).filter(|e| e.0 > r + 1e-6).collect();
        etages.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut rayon = r;
        for (re, z) in etages.into_iter().filter(|e| e.1 > tp.start_depth + 1e-6) {
            if re > rayon + 1e-6
                && let Some(haut) = v.last_mut()
            {
                haut.1 = z;
                v.push((re, z));
                v.push((re, tp.start_depth));
                rayon = re;
            }
        }
    }

    /// Vue en relief du trou obtenu, second outil compris (t330).
    pub(crate) fn relief(&self, ui: &mut Ui, st: &Style, hauteur: f32) {
        let forme = self.forme();
        let fond = forme.first().map_or(self.tp.depth, |p| p.1);
        let second = self.fraisure.map(|f| (profil(f, f.start_depth, f.depth), f.depth));
        let bas = second.as_ref().map_or(fond, |s| s.1.max(fond));
        let rayon = |z: f64| {
            let a = if z <= fond + 1e-9 { largeur_a(&forme, z) } else { 0.0 };
            second.as_ref().filter(|s| z <= s.1 + 1e-9).map_or(a, |s| a.max(largeur_a(&s.0, z)))
        };
        crate::relief::relief(ui, st, rayon, bas, self.epaisseur, hauteur);
    }

    /// Morceaux convexes du profil, pour le remplir : un tronçon par changement de pente (un
    /// lamage fait une marche, une fraisure s'évase au-dessus du trou droit).
    fn morceaux(&self, forme: &[(f64, f64)]) -> Vec<Vec<(f64, f64)>> {
        forme.windows(2).filter(|w| (w[0].1 - w[1].1).abs() > 1e-9).map(<[_]>::to_vec).collect()
    }

    /// Fin de chaque passe d'ébauche.
    fn passes(&self) -> Vec<f64> {
        let tp = self.tp;
        if !tp.interpolated() {
            return niveaux(tp);
        }
        let span = tp.depth - tp.start_depth;
        if span <= 1e-6 {
            return Vec::new();
        }
        let n = (span / tp.stepdown.max(0.05) - 1e-6).ceil().max(1.0) as usize;
        (1..=n).map(|i| tp.start_depth + span * i as f64 / n as f64).collect()
    }
}

/// Coupe d'un trou sur toute la hauteur donnée : le brut, le martyr, le trou obtenu (fraisure
/// comprise), les niveaux de l'ébauche, l'outil et les cotes.
pub(crate) fn coupe_trou(ui: &mut Ui, st: &Style, t: &Trou, hauteur: f32) {
    let tp = t.tp;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), hauteur.max(120.0)), Sense::hover());
    let forme = t.forme();
    let fond = forme.first().map_or(tp.depth, |p| p.1);
    let cone = t.fraisure.map(|f| profil(f, f.start_depth, f.depth));
    let haut_trou = |v: &[(f64, f64)]| v.last().map_or(0.0, |q| q.0);
    let surface = haut_trou(&forme).max(cone.as_deref().map_or(0.0, haut_trou));
    let resume = tf!("Vue en coupe du trou : profondeur {} mm, Ø {} mm en surface", cote(fond), cote(surface * 2.0));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &resume));
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, CornerRadius::same(6), st.carte);

    let rayon = tp.tool.diameter / 2.0;
    let demi = [surface, t.rayon(), rayon, t.fraisure.map_or(0.0, |f| f.tool.diameter / 2.0)].into_iter().fold(0.1, f64::max);
    let plus_bas = t.fraisure.map_or(fond, |f| f.depth.max(fond)).max(t.epaisseur);
    let martyr = (t.epaisseur * 0.3).clamp(0.8, 6.0);
    let dessus = (r.height() * 0.16).clamp(30.0, 70.0);
    let k = ((r.height() - dessus - 34.0) / (plus_bas + martyr) as f32).min(r.width() * 0.30 / demi as f32);
    let plan = Plan { r, axe: r.center().x + 10.0, haut: r.top() + dessus, k };

    let brut = Style::melange(st.carte, st.texte, 0.22);
    plan.bande(&p, 0.0, t.epaisseur, brut);
    zero(&p, pos2(r.left() + 14.0, plan.y(0.0)), st);
    p.rect_filled(
        Rect::from_min_max(pos2(r.left(), plan.y(t.epaisseur)), pos2(r.right(), plan.y(t.epaisseur + martyr))),
        CornerRadius::ZERO,
        Style::melange(st.carte, st.accent, 0.30),
    );

    let trait_trou = Stroke::new(1.6, st.accent);
    let petit = FontId::new(12.0, FontFamily::Proportional);
    if tp.start_depth > 0.0 {
        let b = haut_trou(&forme);
        p.rect_filled(Rect::from_min_max(plan.at(-b, 0.0), plan.at(b, tp.start_depth)), CornerRadius::ZERO, Style::melange(st.carte, brut, 0.4));
    }
    for m in t.morceaux(&forme) {
        p.add(Shape::convex_polygon(plan.forme(&m), st.carte, Stroke::NONE));
    }
    p.add(Shape::closed_line(plan.forme(&forme), trait_trou));
    if let Some(c) = &cone {
        p.add(Shape::convex_polygon(plan.forme(c), st.carte, trait_trou));
        // le trou droit passe sous le cône : son tracé reste visible
        p.add(Shape::closed_line(plan.forme(&forme), trait_trou));
    }
    // filet : usiné par la fraise à fileter, ou à faire au taraud dans l'avant-trou
    if tp.drill.hole == HoleKind::Taraude {
        let (r0, major, pas, long) = match tp.drill.thread {
            Some(f) => ((f.major - f.pitch) / 2.0, f.major, f.pitch, f.length),
            None => {
                let d = tp.drill.diameter.unwrap_or(tp.tool.diameter);
                let f = METRIC_THREADS.iter().find(|f| (f.2 - d).abs() < 0.06);
                (d / 2.0, f.map_or(d, |f| f.0), f.map_or(1.0, |f| f.1), tp.depth - tp.start_depth)
            }
        };
        let couleur = if tp.drill.thread.is_some() { st.accent } else { st.faible };
        let (n, r1) = ((long / pas.max(0.2)).ceil().min(60.0) as usize, major / 2.0);
        for i in 0..n {
            let z = tp.start_depth + i as f64 * pas;
            for s in [-1.0, 1.0] {
                p.add(Shape::line(vec![plan.at(s * r0, z), plan.at(s * r1, z + pas / 2.0), plan.at(s * r0, z + pas)], Stroke::new(1.0, couleur)));
            }
        }
        let texte = if tp.drill.thread.is_some() { tf!("filet M{}", cote(major)) } else { tf!("taraud M{}", cote(major)) };
        p.text(plan.at(r1, t.epaisseur * 0.5) + vec2(8.0, 0.0), Align2::LEFT_CENTER, texte, petit.clone(), couleur);
    }
    // niveaux de l'ébauche
    let passes = t.passes();
    if passes.len() <= 40 {
        for z in passes.iter().take(passes.len().saturating_sub(1)) {
            let w = largeur_a(&forme, *z);
            p.add(Shape::dashed_line(&[plan.at(-w, *z), plan.at(w, *z)], Stroke::new(1.0, st.texte), 4.0, 3.0));
        }
    }
    // l'outil : contre la paroi quand il tourne dans le trou, dans l'axe sinon
    let outil = Stroke::new(1.3, st.bleu);
    let decal = if tp.interpolated() { t.rayon() - rayon } else { 0.0 };
    let bas = if tp.interpolated() { fond } else { plan_bas(&profil(tp, 0.0, fond)) };
    let (g, d) = ((decal - rayon) as f32 * k, (decal + rayon) as f32 * k);
    let yb = plan.y(bas);
    if tp.interpolated() {
        let corps = Rect::from_min_max(pos2(plan.axe + g, r.top() + 4.0), pos2(plan.axe + d, yb));
        p.rect_filled(corps, CornerRadius::ZERO, Style::alpha(st.bleu, 0.16));
        p.rect_stroke(corps, CornerRadius::ZERO, outil, StrokeKind::Inside);
        // le tour qu'elle fait autour de l'axe
        let y = plan.haut - 12.0;
        let rx = t.rayon() as f32 * k;
        p.add(Shape::dashed_line(&[pos2(plan.axe - rx, y), pos2(plan.axe + rx, y)], Stroke::new(1.0, st.bleu), 3.0, 3.0));
        p.text(pos2(plan.axe - rx - 6.0, y), Align2::RIGHT_CENTER, t!("tourne"), petit.clone(), st.bleu);
    } else {
        for x in [g, d] {
            p.line_segment([pos2(plan.axe + x, r.top() + 4.0), pos2(plan.axe + x, plan.haut)], outil);
        }
    }
    p.line_segment([pos2(plan.axe, r.top() + 2.0), pos2(plan.axe, plan.y(plus_bas + martyr * 0.5))], Stroke::new(0.8, st.discret));

    // cotes : profondeur à gauche, diamètres
    let cotes = Stroke::new(1.2, st.bleu);
    let x = (plan.axe - demi as f32 * k - 22.0).max(r.left() + 56.0);
    let (a, b) = (pos2(x, plan.haut), pos2(x, plan.y(fond)));
    p.line_segment([a, b], cotes);
    for q in [a, b] {
        p.line_segment([q - vec2(4.0, 0.0), q + vec2(4.0, 0.0)], cotes);
    }
    p.text(pos2(x - 6.0, (a.y + b.y) / 2.0), Align2::RIGHT_CENTER, unites::texte(format!("{} mm", cote(fond))), petit.clone(), st.bleu);
    let trou = haut_trou(&forme[..2.min(forme.len())]).max(t.rayon());
    let y = plan.y(fond) + 4.0;
    p.text(pos2(plan.axe, y), Align2::CENTER_TOP, tf!("Ø {} mm", cote(trou * 2.0)), petit.clone(), st.bleu);
    if surface > trou + 1e-6 {
        let y = plan.haut - 26.0;
        let (a, b) = (pos2(plan.axe - surface as f32 * k, y), pos2(plan.axe + surface as f32 * k, y));
        p.line_segment([a, b], cotes);
        for q in [a, b] {
            p.line_segment([q - vec2(0.0, 4.0), q + vec2(0.0, 4.0)], cotes);
        }
        p.text(pos2(plan.axe, y - 4.0), Align2::CENTER_BOTTOM, tf!("Ø {} mm en surface", cote(surface * 2.0)), petit.clone(), st.bleu);
    }
    let droite = r.right() - 8.0;
    p.text(pos2(droite, plan.y(t.epaisseur) - 3.0), Align2::RIGHT_BOTTOM, tf!("brut, {} mm", cote(t.epaisseur)), petit.clone(), st.texte);
    p.text(pos2(droite, plan.y(t.epaisseur) + 3.0), Align2::RIGHT_TOP, t!("martyr"), petit, st.texte);
}

/// Bas d'un profil (sa pointe).
/// Repère du Z0 (t311), sur le dessus du brut : rond à quartiers et son nom.
fn zero(p: &Painter, o: Pos2, st: &Style) {
    let r = 5.5;
    p.circle_filled(o, r + 1.2, st.carte);
    p.circle_filled(o, r, Color32::WHITE);
    for q in [0.0_f32, std::f32::consts::PI] {
        let mut pts = vec![o];
        for i in 0..=6 {
            let a = q + std::f32::consts::FRAC_PI_2 * i as f32 / 6.0;
            pts.push(o + vec2(a.cos(), -a.sin()) * r);
        }
        p.add(Shape::convex_polygon(pts, Color32::from_gray(20), Stroke::NONE));
    }
    p.circle_stroke(o, r, Stroke::new(1.0, Color32::from_gray(20)));
    p.text(o + vec2(r + 3.0, -2.0), Align2::LEFT_BOTTOM, "Z0", FontId::new(11.0, FontFamily::Proportional), st.bleu);
}

fn plan_bas(v: &[(f64, f64)]) -> f64 {
    v.iter().map(|q| q.1).fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_mkc::PathTool;

    #[test]
    fn the_section_follows_the_tool() {
        let v = |kind: &str, d: f64, angle: f64| Toolpath {
            tool: PathTool { kind: kind.into(), diameter: d, angle, ..PathTool::default() },
            ..Toolpath::default()
        };
        assert_eq!(profil(&v("flat", 3.0, 0.0), 0.0, 3.2), [(1.5, 3.2), (1.5, 0.0)]);
        // cône à 90° : 3,25 mm de profondeur ouvrent 6,5 mm en surface
        let c = profil(&v("vbit", 10.0, 90.0), 0.0, 3.25);
        assert!(c.len() == 2 && (c[1].0 - 3.25).abs() < 1e-9, "{c:?}");
        assert!((largeur_a(&c, 2.25) - 1.0).abs() < 1e-9);
        // pointe plus profonde que son cône : le corps de la fraise prend le relais
        let c = profil(&v("vbit", 4.0, 90.0), 0.0, 3.25);
        assert!(c.len() == 3 && (c[1].1 - 1.25).abs() < 1e-9, "{c:?}");
    }

    #[test]
    fn levels_match_the_passes() {
        let tp = Toolpath { depth: 3.0, stepdown: 1.5, ..Toolpath::default() };
        assert_eq!(niveaux(&tp), [1.5, 3.0]);
        assert_eq!(niveaux(&Toolpath { kind: PathKind::Percage, depth: 3.2, stepdown: 2.0, ..Toolpath::default() }), [2.0, 3.2]);
    }
}
