//! Dessin de l'outil et de la pince, d'après les cotes saisies : vue 2D cotée (codes D1, L2...
//! identiques aux champs) ou vue 3D ombrée, en visualisation seule. Les vrais modèles
//! SolidCraft / CadCraft viendront ensuite ; le profil est calculé ici depuis la table des formes.

use std::collections::BTreeMap;

use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use makercraft_assistant_ui::Style;

use crate::formes::Profil;

/// Nombre en français, sans zéros inutiles.
pub fn mm(v: f64) -> String {
    let t = format!("{v:.3}");
    makercraft_langue::decimale(t.trim_end_matches('0').trim_end_matches('.'))
}

/// Cotes utiles au dessin, en mm et degrés.
struct Cotes {
    d1: f64,
    d2: f64,
    d3: f64,
    l1: f64,
    l2: f64,
    r1: f64,
    a: f64,
}

impl Cotes {
    fn de(v: &BTreeMap<String, f64>, profil: Profil) -> Self {
        let g = |k: &str, d: f64| v.get(k).copied().filter(|x| x.is_finite() && *x >= 0.0).unwrap_or(d);
        let d2 = g("D2", 3.175).max(0.5);
        let mut c = Self { d1: g("D1", d2), d2, d3: g("D3", 0.0), l1: g("L1", 38.0).max(5.0), l2: g("L2", 12.0), r1: g("R1", 0.0), a: g("A", 60.0).clamp(1.0, 179.0) };
        if profil == Profil::Graveur {
            c.d1 = c.d2;
            c.l2 = (c.d2 - c.d3).max(0.0) / 2.0 / (c.a.to_radians() / 2.0).tan();
        }
        if profil == Profil::Foret && !v.contains_key("A") {
            c.a = 118.0;
        }
        c.l2 = c.l2.clamp(0.2, c.l1 - 1.0);
        c
    }

    /// Demi-largeur de l'outil à la distance `s` de la pointe (mm).
    fn rayon(&self, profil: Profil, s: f64) -> f64 {
        let (r1, r2) = (self.d1 / 2.0, self.d2 / 2.0);
        let tan = (self.a.to_radians() / 2.0).tan().max(1e-3);
        let coupe = match profil {
            Profil::Plate => r1,
            Profil::Boule => {
                if s < r1 {
                    (r1 * r1 - (r1 - s) * (r1 - s)).max(0.0).sqrt()
                } else {
                    r1
                }
            }
            Profil::Torique => {
                let rc = self.r1.min(r1);
                if s < rc { (r1 - rc) + (rc * rc - (rc - s) * (rc - s)).max(0.0).sqrt() } else { r1 }
            }
            Profil::V | Profil::Graveur => (self.d3 / 2.0 + s * tan).min(r1),
            Profil::Foret => (s * tan).min(r1),
        };
        // raccord queue / partie coupante sur 1,5 mm
        let haut = self.l2;
        if s <= haut {
            coupe
        } else if s < haut + 1.5 {
            let t = (s - haut) / 1.5;
            coupe + (r2 - coupe) * t
        } else {
            r2
        }
    }
}

/// Échelle et origine : pointe en bas, outil vertical centré.
struct Repere {
    k: f32,
    pointe: Pos2,
}

impl Repere {
    fn de(r: Rect, c: &Cotes) -> Self {
        let larg = c.d1.max(c.d2) as f32;
        let k = ((r.height() - 70.0) / c.l1 as f32).min((r.width() * 0.42) / larg.max(0.1));
        Self { k, pointe: pos2(r.center().x - 10.0, r.bottom() - 40.0) }
    }

    fn p(&self, x: f64, s: f64) -> Pos2 {
        pos2(self.pointe.x + x as f32 * self.k, self.pointe.y - s as f32 * self.k)
    }
}

fn contour(c: &Cotes, profil: Profil, rp: &Repere) -> Vec<Pos2> {
    let n = 160;
    let pts: Vec<(f64, f64)> = (0..=n).map(|i| c.l1 * f64::from(i) / f64::from(n)).map(|s| (s, c.rayon(profil, s))).collect();
    let mut out: Vec<Pos2> = pts.iter().map(|(s, r)| rp.p(*r, *s)).collect();
    out.extend(pts.iter().rev().map(|(s, r)| rp.p(-r, *s)));
    out
}

/// Dessine l'outil de profil dans `r`, coté ; `actif` met en valeur la cote en cours de saisie.
/// Pas de rendu 3D calculé (décision du 06/12/2026) : la 3D viendra d'images ou de modèles prêts.
pub fn outil(p: &Painter, r: Rect, profil: Profil, v: &BTreeMap<String, f64>, codes: &[String], actif: Option<&str>, st: &Style) {
    let c = Cotes::de(v, profil);
    let rp = Repere::de(r, &c);
    {
        let pts = contour(&c, profil, &rp);
        p.add(Shape::closed_line(pts, Stroke::new(1.6, st.texte)));
        // hélice de la partie coupante, en traits fins
        let pas = (c.d1 * 0.9).max(0.6);
        let mut s = pas * 0.5;
        while s < c.l2 - 0.2 && profil != Profil::Graveur {
            let (ra, rb) = (c.rayon(profil, s), c.rayon(profil, s + pas * 0.6));
            if ra > 0.2 {
                p.line_segment([rp.p(-ra, s), rp.p(rb, s + pas * 0.6)], Stroke::new(0.8, st.faible));
            }
            s += pas;
        }
        // limite queue / coupe
        let y = c.l2;
        p.line_segment([rp.p(-c.rayon(profil, y + 1.5), y + 1.5), rp.p(c.rayon(profil, y + 1.5), y + 1.5)], Stroke::new(0.8, st.discret));
        cotes(p, r, &c, profil, &rp, codes, actif, st);
    }
}

/// Lignes de cote et leurs codes.
#[allow(clippy::too_many_arguments)]
fn cotes(p: &Painter, r: Rect, c: &Cotes, profil: Profil, rp: &Repere, codes: &[String], actif: Option<&str>, st: &Style) {
    let has = |k: &str| codes.iter().any(|x| x == k);
    let coul = |k: &str| if actif == Some(k) { st.accent } else { st.bleu };
    let police = FontId::new(12.0, egui::FontFamily::Proportional);
    // repères seuls, sans valeurs (demande du 06/12/2026 : ne pas surcharger le dessin)
    let txt = |k: &str, _v: f64, _u: &str| k.to_owned();
    let fleche = |a: Pos2, b: Pos2, col: Color32| {
        p.line_segment([a, b], Stroke::new(1.0, col));
        let d = (b - a).normalized() * 5.0;
        let n = vec2(-d.y, d.x) * 0.6;
        p.add(Shape::convex_polygon(vec![b, b - d + n, b - d - n], col, Stroke::NONE));
        p.add(Shape::convex_polygon(vec![a, a + d + n, a + d - n], col, Stroke::NONE));
    };
    // D2 en haut de la queue
    if has("D2") {
        let s = c.l1 - 2.0;
        let (a, b) = (rp.p(-c.d2 / 2.0, s) - vec2(0.0, 14.0), rp.p(c.d2 / 2.0, s) - vec2(0.0, 14.0));
        fleche(a, b, coul("D2"));
        p.text(pos2((a.x + b.x) / 2.0, a.y - 4.0), Align2::CENTER_BOTTOM, txt("D2", c.d2, ""), police.clone(), coul("D2"));
    }
    // L1 à droite, L2 à gauche ; D1 haut dans la coupe, son repère à gauche de la ligne de L2,
    // et le repère de L2 bas : les textes ne se chevauchent pas
    let xg = rp.p(-c.d1.max(c.d2) / 2.0, 0.0).x - 22.0;
    if has("D1") {
        let s = (c.l2 * 0.8).max(0.5);
        let rr = c.d1 / 2.0;
        let y = rp.p(0.0, s).y;
        let (a, b) = (pos2(rp.p(-rr, s).x, y), pos2(rp.p(rr, s).x, y));
        let x0 = (xg - 12.0).max(r.left() + 22.0);
        p.line_segment([pos2(x0, y), a], Stroke::new(0.6, coul("D1")));
        fleche(a, b, coul("D1"));
        p.text(pos2(x0 - 3.0, y), Align2::RIGHT_CENTER, txt("D1", c.d1, ""), police.clone(), coul("D1"));
    }
    let xd = rp.p(c.d1.max(c.d2) / 2.0, 0.0).x + 26.0;
    if has("L1") {
        let (a, b) = (pos2(xd, rp.p(0.0, 0.0).y), pos2(xd, rp.p(0.0, c.l1).y));
        fleche(a, b, coul("L1"));
        p.text(pos2(xd + 5.0, (a.y + b.y) / 2.0), Align2::LEFT_CENTER, txt("L1", c.l1, ""), police.clone(), coul("L1"));
    }
    if has("L2") {
        let (a, b) = (pos2(xg, rp.p(0.0, 0.0).y), pos2(xg, rp.p(0.0, c.l2).y));
        fleche(a, b, coul("L2"));
        p.text(pos2(xg - 5.0, rp.p(0.0, c.l2 * 0.3).y), Align2::RIGHT_CENTER, txt("L2", c.l2, ""), police.clone(), coul("L2"));
    }
    // angle, Ø de pointe, rayon
    if has("A") {
        let t = rp.p(c.d3 / 2.0, 0.0);
        p.text(t + vec2(14.0, 6.0), Align2::LEFT_TOP, txt("A", c.a, " °"), police.clone(), coul("A"));
        let s = (c.d1 / 2.0 / (c.a.to_radians() / 2.0).tan()).min(c.l2) * 0.6;
        p.line_segment([rp.p(0.0, 0.0), rp.p(0.0, s * 1.4)], Stroke::new(0.6, coul("A")));
    }
    if has("D3") && c.d3 > 0.0 {
        let y = rp.p(0.0, 0.0).y + 14.0;
        p.text(pos2(rp.pointe.x, y), Align2::CENTER_TOP, txt("D3", c.d3, ""), police.clone(), coul("D3"));
    }
    if has("R1") && matches!(profil, Profil::Torique | Profil::Boule) {
        let rr = if profil == Profil::Boule { c.d1 / 2.0 } else { c.r1 };
        p.text(rp.p(c.d1 / 2.0, rr * 0.4) + vec2(8.0, 0.0), Align2::LEFT_CENTER, txt("R1", rr, ""), police, coul("R1"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profils() {
        let mut v = BTreeMap::new();
        v.insert("D1".to_owned(), 6.0);
        v.insert("D2".to_owned(), 6.0);
        v.insert("L2".to_owned(), 10.0);
        let c = Cotes::de(&v, Profil::Boule);
        assert!(c.rayon(Profil::Boule, 0.0).abs() < 1e-9, "pointe de la boule");
        assert!((c.rayon(Profil::Boule, 3.0) - 3.0).abs() < 1e-9);
        assert!((c.rayon(Profil::Plate, 0.0) - 3.0).abs() < 1e-9);
        v.insert("A".to_owned(), 90.0);
        let c = Cotes::de(&v, Profil::V);
        assert!((c.rayon(Profil::V, 1.0) - 1.0).abs() < 1e-9, "45° de chaque côté");
        assert_eq!(mm(3.175), "3,175");
    }
}
