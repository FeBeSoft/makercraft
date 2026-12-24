//! Fond de l'application pendant un assistant : flouté, voilé ou laissé tel quel.
//!
//! egui n'a pas de flou d'arrière-plan. À l'ouverture, on demande une capture de la fenêtre
//! (`Context::request_screenshot`), on la réduit au quart puis on la floute sur le processeur
//! (trois passes de flou de boîte, proches d'un flou gaussien), et on la peint en texture sous
//! l'assistant avec un voile sombre. Le fond reste figé tant que l'assistant est ouvert, ce qui
//! ne gêne pas puisqu'il est modal. Si la capture n'arrive pas, on garde le voile seul.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, ColorImage, CornerRadius, Order, Pos2, Rect, Sense, TextureHandle, TextureOptions, pos2};
use makercraft_langue::t;
use serde::{Deserialize, Serialize};

use crate::Style;

/// Traitement du fond pendant un assistant (Options > Assistants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ModeFond {
    /// Capture floutée et voile (par défaut).
    #[default]
    Flou,
    /// Voile sombre seul.
    Voile,
    /// Rien : le fond reste net (l'assistant reste modal).
    Aucun,
}

impl ModeFond {
    pub const TOUS: [Self; 3] = [Self::Flou, Self::Voile, Self::Aucun];

    pub fn libelle(self) -> &'static str {
        match self {
            Self::Flou => t!("Flouté"),
            Self::Voile => t!("Voilé"),
            Self::Aucun => t!("Net"),
        }
    }
}

/// Nombre d'images à attendre la capture avant de passer au voile seul.
const ATTENTE_MAX: u32 = 12;

#[derive(Default)]
pub(crate) struct Fond {
    recue: Arc<Mutex<Option<Arc<ColorImage>>>>,
    texture: Option<TextureHandle>,
    demandee: bool,
    images: u32,
}

impl Fond {
    /// Peint le fond et capte les clics hors de l'assistant. Renvoie `true` quand l'assistant
    /// peut s'afficher (la capture ne doit pas le contenir).
    pub(crate) fn show(&mut self, ctx: &egui::Context, mode: ModeFond, st: &Style) -> bool {
        let pret = match mode {
            ModeFond::Flou => self.flou(ctx),
            ModeFond::Voile | ModeFond::Aucun => true,
        };
        let ecran = ctx.content_rect();
        let voile = match mode {
            ModeFond::Aucun => Color32::TRANSPARENT,
            _ if st.sombre => Color32::from_black_alpha(110),
            _ => Color32::from_black_alpha(70),
        };
        egui::Area::new(egui::Id::unique("assistant-fond")).order(Order::Middle).fixed_pos(ecran.min).interactable(true).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(ecran.size(), Sense::click_and_drag());
            if let Some(t) = &self.texture {
                ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
            }
            ui.painter().rect_filled(r, CornerRadius::ZERO, voile);
        });
        pret
    }

    fn flou(&mut self, ctx: &egui::Context) -> bool {
        if self.texture.is_some() {
            return true;
        }
        if !self.demandee {
            self.demandee = true;
            let slot = Arc::clone(&self.recue);
            ctx.request_screenshot(move |img| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(img);
                }
            });
            ctx.request_repaint();
            return false;
        }
        let img = self.recue.lock().ok().and_then(|mut s| s.take());
        match img {
            Some(img) => {
                self.texture = Some(ctx.load_texture("assistant-fond", flouter(&img), TextureOptions::LINEAR));
                true
            }
            None => {
                self.images += 1;
                ctx.request_repaint();
                self.images > ATTENTE_MAX
            }
        }
    }
}

/// Réduit l'image au quart puis la floute (trois passes de boîte horizontales et verticales).
pub(crate) fn flouter(img: &ColorImage) -> ColorImage {
    const F: usize = 4;
    const R: usize = 5;
    let [w, h] = img.size;
    let (w4, h4) = ((w / F).max(1), (h / F).max(1));
    let mut px = vec![[0.0f32; 3]; w4 * h4];
    for y in 0..h4 {
        for x in 0..w4 {
            let mut acc = [0.0f32; 3];
            let mut n = 0.0;
            for dy in 0..F {
                for dx in 0..F {
                    let (sx, sy) = (x * F + dx, y * F + dy);
                    if sx < w && sy < h {
                        let c = img.pixels[sy * w + sx];
                        acc[0] += f32::from(c.r());
                        acc[1] += f32::from(c.g());
                        acc[2] += f32::from(c.b());
                        n += 1.0;
                    }
                }
            }
            if n > 0.0 {
                px[y * w4 + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
    }
    for _ in 0..3 {
        boite(&mut px, w4, h4, R, true);
        boite(&mut px, w4, h4, R, false);
    }
    let pixels = px.iter().map(|c| Color32::from_rgb(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8)).collect();
    ColorImage::new([w4, h4], pixels)
}

/// Une passe de flou de boîte de rayon `r`, en ligne (`horiz`) ou en colonne, bords recopiés.
fn boite(px: &mut [[f32; 3]], w: usize, h: usize, r: usize, horiz: bool) {
    let (n, lignes) = if horiz { (w, h) } else { (h, w) };
    let idx = |ligne: usize, i: usize| if horiz { ligne * w + i } else { i * w + ligne };
    let mut tampon = vec![[0.0f32; 3]; n];
    let k = (2 * r + 1) as f32;
    for l in 0..lignes {
        for (i, t) in tampon.iter_mut().enumerate() {
            *t = px[idx(l, i)];
        }
        let at = |i: isize| tampon[i.clamp(0, n as isize - 1) as usize];
        let mut somme = [0.0f32; 3];
        for i in -(r as isize)..=(r as isize) {
            let c = at(i);
            for (s, v) in somme.iter_mut().zip(c) {
                *s += v;
            }
        }
        for i in 0..n {
            px[idx(l, i)] = [somme[0] / k, somme[1] / k, somme[2] / k];
            let (sort, entre) = (at(i as isize - r as isize), at(i as isize + r as isize + 1));
            for c in 0..3 {
                somme[c] += entre[c] - sort[c];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_flou_reduit_et_lisse() {
        // damier noir et blanc de 64 x 32 : réduit à 16 x 8, gris presque uni
        let pixels = (0..64 * 32).map(|i| if (i % 64 + i / 64) % 2 == 0 { Color32::WHITE } else { Color32::BLACK }).collect();
        let f = flouter(&ColorImage::new([64, 32], pixels));
        assert_eq!(f.size, [16, 8]);
        assert!(f.pixels.iter().all(|c| (i32::from(c.r()) - 128).abs() <= 2), "gris uniforme");
        // une image d'une seule couleur ne change pas
        let uni = flouter(&ColorImage::new([20, 20], vec![Color32::from_rgb(10, 200, 30); 400]));
        assert!(uni.pixels.iter().all(|c| *c == Color32::from_rgb(10, 200, 30)));
    }
}
