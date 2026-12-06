//! Images de l'atelier Outils : photos des outils, images des accessoires et aperçus des
//! modèles SolidCraft (.sc : zip dont `cache/thumbnail.png` est l'aperçu). Les textures sont
//! gardées en cache par chemin ; un fichier absent ou illisible n'est essayé qu'une fois.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

#[derive(Default)]
pub(super) struct Images {
    cache: HashMap<PathBuf, Option<TextureHandle>>,
}

/// Octets de l'aperçu d'un modèle SolidCraft.
fn apercu_sc(p: &Path) -> Option<Vec<u8>> {
    let f = std::fs::File::open(p).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let mut e = z.by_name("cache/thumbnail.png").ok()?;
    let mut o = Vec::new();
    e.read_to_end(&mut o).ok()?;
    Some(o)
}

/// Le fichier est-il un modèle SolidCraft ?
pub(super) fn est_sc(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sc"))
}

impl Images {
    /// Texture du fichier (image ou aperçu .sc), ou rien.
    pub(super) fn get(&mut self, ctx: &egui::Context, p: &Path) -> Option<TextureHandle> {
        if p.as_os_str().is_empty() {
            return None;
        }
        if let Some(t) = self.cache.get(p) {
            return t.clone();
        }
        let octets = if est_sc(p) { apercu_sc(p) } else { std::fs::read(p).ok() };
        let tex = octets.and_then(|o| image::load_from_memory(&o).ok()).map(|img| {
            let img = img.thumbnail(720, 720).to_rgba8();
            let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            ctx.load_texture(p.to_string_lossy(), ci, TextureOptions::LINEAR)
        });
        self.cache.insert(p.to_path_buf(), tex.clone());
        tex
    }

    /// Oublie un fichier (remplacé ou modifié).
    pub(super) fn oublier(&mut self, p: &Path) {
        self.cache.remove(p);
    }
}

/// Peint une texture dans `r` en gardant ses proportions, centrée.
pub(super) fn peindre(p: &egui::Painter, r: egui::Rect, t: &TextureHandle) {
    let s = t.size_vec2();
    let k = (r.width() / s.x).min(r.height() / s.y);
    let dest = egui::Rect::from_center_size(r.center(), s * k);
    p.image(t.id(), dest, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
}
