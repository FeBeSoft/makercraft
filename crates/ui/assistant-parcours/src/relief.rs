//! Vue en relief d'un trou (t330) : la plaque sciée par le milieu du trou et vue d'un peu
//! au-dessus. On voit le fond, les parois et l'ouverture, sans avoir à lire une coupe.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Pos2, Sense, Shape, Stroke, Ui, pos2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::Style;

use crate::outils::cote;

/// Part de la profondeur de champ qui remonte à l'écran.
const PENTE: f32 = 0.42;
const TRANCHES: usize = 72;
const PAS: usize = 28;

/// `rayon(z)` : rayon du trou à `z` mm sous le dessus, 0 sous son fond.
pub(crate) fn relief(ui: &mut Ui, st: &Style, rayon: impl Fn(f64) -> f64, fond: f64, epaisseur: f64, hauteur: f32) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), hauteur.max(120.0)), Sense::hover());
    let bas = fond.max(epaisseur);
    let zs: Vec<f64> = (0..=TRANCHES).map(|i| fond * i as f64 / TRANCHES as f64).collect();
    let large = zs.iter().map(|z| rayon(*z)).fold(0.1, f64::max);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Image, true, tf!("Vue en relief du trou, plaque sciée : {} mm de fond", cote(fond)))
    });
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, CornerRadius::same(6), st.carte);
    let demi = (large * 1.9) as f32;
    let martyr = (epaisseur * 0.3).clamp(0.8, 6.0) as f32;
    let k = ((r.width() - 24.0) / (2.0 * demi)).min((r.height() - 44.0) / (bas as f32 + martyr + demi * PENTE));
    let (x0, y0) = (r.center().x, r.top() + 14.0 + demi * PENTE * k);
    let at = |x: f32, z: f32, y: f32| pos2(x0 + x * k, y0 + (z - y * PENTE) * k);

    let brut = Style::melange(st.carte, st.texte, 0.24);
    let dessus = Style::melange(st.carte, st.texte, 0.13);
    let bord = Stroke::new(1.0, st.discret);
    let e = epaisseur as f32;
    // martyr, dessus de la plaque, puis sa tranche sciée
    p.add(Shape::convex_polygon(
        vec![at(-demi, e, 0.0), at(demi, e, 0.0), at(demi, e + martyr, 0.0), at(-demi, e + martyr, 0.0)],
        Style::melange(st.carte, st.accent, 0.30),
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(vec![at(-demi, 0.0, 0.0), at(-demi, 0.0, demi), at(demi, 0.0, demi), at(demi, 0.0, 0.0)], dessus, bord));
    p.add(Shape::convex_polygon(vec![at(-demi, 0.0, 0.0), at(demi, 0.0, 0.0), at(demi, e, 0.0), at(-demi, e, 0.0)], brut, bord));

    // la moitié arrière du trou, du fond vers le haut : ce qui est devant recouvre
    let arc = |rz: f64, z: f64| -> Vec<Pos2> {
        (0..=PAS)
            .map(|i| {
                let a = std::f32::consts::PI * i as f32 / PAS as f32;
                at(rz as f32 * a.cos(), z as f32, rz as f32 * a.sin())
            })
            .collect()
    };
    let teinte = |i: usize| {
        // la lumière vient de la gauche : la paroi de droite est la plus claire
        let a = std::f32::consts::PI * (i as f32 + 0.5) / PAS as f32;
        Style::melange(st.carte, st.accent, 0.42 - 0.26 * a.cos())
    };
    let plat = |v: Vec<Pos2>, c: Color32| Shape::convex_polygon(v, c, Stroke::NONE);
    let r_fond = rayon(fond);
    if r_fond > 0.02 {
        p.add(plat(arc(r_fond, fond), Style::melange(st.carte, st.accent, 0.55)));
    }
    for w in zs.windows(2).rev() {
        if rayon(w[1]) > rayon(w[0]) + 1e-3 {
            // gorge plus large que le col : son plafond est caché par la tranche sciée
            let z = w[0] as f32;
            p.add(plat(vec![at(-demi, 0.0, 0.0), at(demi, 0.0, 0.0), at(demi, z, 0.0), at(-demi, z, 0.0)], brut));
            continue;
        }
        let (h, b) = (arc(rayon(w[0]), w[0]), arc(rayon(w[1]), w[1]));
        for i in 0..PAS {
            p.add(plat(vec![h[i], h[i + 1], b[i + 1], b[i]], teinte(i)));
        }
    }
    // contour de la coupe et bord du trou
    let trait_trou = Stroke::new(1.6, st.accent);
    for s in [-1.0, 1.0] {
        p.add(Shape::line(zs.iter().map(|z| at(s * rayon(*z) as f32, *z as f32, 0.0)).collect(), trait_trou));
    }
    p.line_segment([at(-r_fond as f32, fond as f32, 0.0), at(r_fond as f32, fond as f32, 0.0)], trait_trou);
    p.add(Shape::line(arc(rayon(0.0), 0.0), trait_trou));
    p.text(
        r.left_bottom() + vec2(10.0, -6.0),
        egui::Align2::LEFT_BOTTOM,
        t!("La plaque, sciée au milieu du trou"),
        FontId::new(12.0, FontFamily::Proportional),
        st.faible,
    );
}
