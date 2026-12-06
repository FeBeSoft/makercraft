//! Images de l'atelier Outils : photos des outils, images des accessoires et modèles
//! SolidCraft (.sc) : vue 3D = aperçu calculé par SolidCraft, 2D = image de la mise en plan si
//! le fichier en contient une. MakerCraft ne calcule aucun rendu. Les textures sont gardées en
//! cache par chemin ; un fichier absent ou illisible n'est essayé qu'une fois.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use makercraft_tooldb::bibliotheque;

#[derive(Default)]
pub(super) struct Images {
    cache: HashMap<(PathBuf, bool), Option<TextureHandle>>,
}

/// Le fichier est-il un modèle SolidCraft ?
pub(super) fn est_sc(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sc"))
}

impl Images {
    /// Texture du fichier (image, ou vue 3D d'un .sc), ou rien.
    pub(super) fn get(&mut self, ctx: &egui::Context, p: &Path) -> Option<TextureHandle> {
        self.charger(ctx, p, false)
    }

    /// Image de la mise en plan d'un .sc, si SolidCraft l'a rangée dans le fichier.
    pub(super) fn plan(&mut self, ctx: &egui::Context, p: &Path) -> Option<TextureHandle> {
        if !est_sc(p) {
            return None;
        }
        self.charger(ctx, p, true)
    }

    fn charger(&mut self, ctx: &egui::Context, p: &Path, plan: bool) -> Option<TextureHandle> {
        if p.as_os_str().is_empty() {
            return None;
        }
        let cle = (p.to_path_buf(), plan);
        if let Some(t) = self.cache.get(&cle) {
            return t.clone();
        }
        let octets = if plan {
            bibliotheque::mise_en_plan(p)
        } else if est_sc(p) {
            bibliotheque::apercu_3d(p)
        } else {
            std::fs::read(p).ok()
        };
        let tex = octets.and_then(|o| image::load_from_memory(&o).ok()).map(|img| {
            let img = img.thumbnail(720, 720).to_rgba8();
            let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            ctx.load_texture(format!("{}{}", p.to_string_lossy(), if plan { "#plan" } else { "" }), ci, TextureOptions::LINEAR)
        });
        self.cache.insert(cle, tex.clone());
        tex
    }

    /// Oublie un fichier (remplacé ou modifié).
    pub(super) fn oublier(&mut self, p: &Path) {
        self.cache.retain(|(q, _), _| q != p);
    }
}

/// Peint une texture dans `r` en gardant ses proportions, centrée.
pub(super) fn peindre(p: &egui::Painter, r: egui::Rect, t: &TextureHandle) {
    let s = t.size_vec2();
    let k = (r.width() / s.x).min(r.height() / s.y);
    let dest = egui::Rect::from_center_size(r.center(), s * k);
    p.image(t.id(), dest, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
}
