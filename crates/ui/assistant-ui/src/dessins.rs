//! Icônes dessinées à trois encres, rangées côte à côte dans une seule image : le rouge porte
//! l'encre d'accent, le vert l'encre neutre, le bleu celle de l'outil. Chacune prend la couleur du thème et l'état du bouton
//! (survolé, enfoncé, désactivé) : une seule image suffit.

use eframe::egui::{Color32, ColorImage, Context, Id, Painter, Rect, Response, TextureHandle, TextureOptions, pos2, vec2};

/// Planche d'icônes carrées.
#[derive(Clone)]
pub struct Planche {
    encres: [TextureHandle; 3],
    n: usize,
}

impl Planche {
    /// Planche de l'image PNG `octets`, chargée au premier appel puis gardée sous `nom`.
    pub fn charger(ctx: &Context, nom: &'static str, octets: &[u8]) -> Option<Self> {
        let id = Id::unique(("planche", nom));
        if let Some(p) = ctx.data(|d| d.get_temp::<Self>(id)) {
            return Some(p);
        }
        let img = image::load_from_memory(octets).ok()?.to_rgb8();
        let taille = [img.width() as usize, img.height() as usize];
        let couche = |k: usize| {
            let px = img.pixels().map(|p| Color32::from_white_alpha(p.0.get(k).copied().unwrap_or(0))).collect();
            ctx.load_texture(format!("{nom}-{k}"), ColorImage::new(taille, px), TextureOptions::LINEAR.with_mipmap_mode(Some(eframe::egui::TextureFilter::Linear)))
        };
        let p = Self { encres: [couche(0), couche(1), couche(2)], n: taille[0] / taille[1].max(1) };
        ctx.data_mut(|d| d.insert_temp(id, p.clone()));
        Some(p)
    }

    /// Dessine l'icône de rang `k` dans `r` ; encres : accent, neutre, outil.
    pub fn peindre(&self, p: &Painter, r: Rect, k: usize, encres: [Color32; 3]) {
        let n = self.n.max(1) as f32;
        let uv = Rect::from_min_max(pos2(k as f32 / n, 0.0), pos2((k + 1) as f32 / n, 1.0));
        for (t, c) in self.encres.iter().zip(encres) {
            p.image(t.id(), r, uv, c);
        }
    }
}

/// État d'un bouton à icône.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etat {
    Normal,
    Survole,
    Enfonce,
    Inactif,
}

impl Etat {
    pub fn de(rep: &Response, actif: bool) -> Self {
        if !actif {
            Self::Inactif
        } else if rep.is_pointer_button_down_on() {
            Self::Enfonce
        } else if rep.hovered() {
            Self::Survole
        } else {
            Self::Normal
        }
    }

    /// Couleur d'une encre dans cet état ; `faible` : la couleur des boutons désactivés.
    pub fn teinte(self, c: Color32, faible: Color32) -> Color32 {
        match self {
            Self::Normal => c,
            Self::Survole => c.lerp_to_gamma(Color32::WHITE, 0.2),
            Self::Enfonce => c.lerp_to_gamma(Color32::BLACK, 0.25),
            Self::Inactif => faible.gamma_multiply(0.45),
        }
    }

    /// Le bouton tenu descend de deux points.
    pub fn place(self, r: Rect) -> Rect {
        if self == Self::Enfonce { r.translate(vec2(0.0, 2.0)) } else { r }
    }
}
