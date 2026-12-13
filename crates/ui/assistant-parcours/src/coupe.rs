//! Prévisualisation en coupe : le brut, le martyr, ce que l'outil enlève, ses passes et les ponts.
//! Elle suit les valeurs saisies ; l'échelle est la même en largeur et en profondeur.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use makercraft_assistant_ui::Style;
use makercraft_mkc::{PathKind, Toolpath};

use crate::outils::cote;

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
        _ => v.extend([(r, fond), (r, haut)]),
    }
    v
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
pub(crate) fn apercu(ui: &mut Ui, st: &Style, tp: &Toolpath, epaisseur: f64, fraisure: Option<&Toolpath>) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), HAUTEUR), Sense::hover());
    let fond = (tp.depth + tp.tip()).max(0.0);
    let etages = niveaux(tp);
    let resume = format!("Vue en coupe : profondeur totale {} mm, {} passe(s)", cote(tp.depth), etages.len());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &resume));
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, CornerRadius::ZERO, st.carte);

    let large = matches!(tp.kind, PathKind::Poche | PathKind::Surfacage | PathKind::Texture);
    let rayon = tp.tool.diameter / 2.0;
    let demi = [if large { rayon * 2.5 } else { rayon }, fraisure.map_or(0.0, |f| f.tool.diameter / 2.0)].into_iter().fold(0.1, f64::max);
    let plus_bas = fraisure.map_or(fond, |f| f.depth.max(fond)).max(epaisseur);
    let martyr = (epaisseur * 0.3).clamp(0.8, 6.0);
    let k = ((HAUTEUR - DESSUS - 6.0) / (plus_bas + martyr) as f32).min(r.width() * 0.24 / demi as f32);
    let plan = Plan { r, axe: r.left() + r.width() * 0.44, haut: r.top() + DESSUS, k };

    let brut = Style::melange(st.carte, st.texte, 0.22);
    plan.bande(&p, 0.0, epaisseur, brut);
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
            p.rect_filled(Rect::from_min_max(plan.at(-bord, 0.0), plan.at(bord, tp.start_depth)), CornerRadius::ZERO, Style::melange(st.carte, brut, 0.4));
        }
        p.add(vide(plan.forme(&v)));
        if let Some(f) = fraisure {
            let c = profil(f, f.start_depth, f.depth);
            bord = c.last().map_or(bord, |q| q.0);
            p.add(vide(plan.forme(&c)));
        }
        if etages.len() <= 40 {
            for z in etages.iter().take(etages.len().saturating_sub(1)) {
                let w = largeur_a(&v, *z);
                p.add(Shape::dashed_line(&[plan.at(-w, *z), plan.at(w, *z)], Stroke::new(1.0, st.faible), 4.0, 3.0));
            }
        }
        if tp.kind.is_cutout() && tp.tabs.enabled {
            let bas = fond.min(epaisseur);
            p.rect_filled(Rect::from_min_max(plan.at(-rayon, (bas - tp.tabs.height).max(0.0)), plan.at(rayon, bas)), CornerRadius::ZERO, st.accent);
            p.text(plan.at(rayon, bas) + vec2(8.0, -3.0), Align2::LEFT_BOTTOM, format!("pont, {} mm", cote(tp.tabs.height)), petit.clone(), st.texte);
        }
        let (gauche, droite) = match tp.kind {
            PathKind::ContourExterieur => ("chute", "pièce"),
            PathKind::ContourInterieur => ("pièce", "chute"),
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
    p.text(pos2(x - 7.0, (a.y + b.y) / 2.0), Align2::RIGHT_CENTER, format!("{} mm", cote(fond)), petit.clone(), st.bleu);
    if let Some(f) = fraisure {
        p.text(plan.at(f.tool.diameter / 2.0, 0.0) + vec2(8.0, -4.0), Align2::LEFT_BOTTOM, format!("Ø {} mm en surface", cote(bord * 2.0)), petit.clone(), st.bleu);
    }
    let droite = r.right() - 8.0;
    p.text(pos2(droite, plan.y(epaisseur) - 3.0), Align2::RIGHT_BOTTOM, format!("brut, {} mm", cote(epaisseur)), petit.clone(), st.texte);
    p.text(pos2(droite, plan.y(epaisseur) + 3.0), Align2::RIGHT_TOP, "martyr", petit, st.texte);
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_mkc::PathTool;

    #[test]
    fn the_section_follows_the_tool() {
        let v = |kind: &str, d: f64, angle: f64| Toolpath { tool: PathTool { kind: kind.into(), diameter: d, angle, ..PathTool::default() }, ..Toolpath::default() };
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
