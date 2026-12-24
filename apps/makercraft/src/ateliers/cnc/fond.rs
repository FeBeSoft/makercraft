//! Image de fond à décalquer (t282) et sa vectorisation (t108). L'image se pose sous le dessin,
//! à l'échelle (largeur réelle en mm), plus ou moins transparente ; elle n'est jamais usinée ni
//! exportée. La vectorisation en tire les contours des zones sombres (dessins d'élèves, logos),
//! posés sur un contour ordinaire du dessin.

use std::collections::HashMap;

use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions};
use makercraft_langue::tf;
use makercraft_dao::text::Stroke;
use makercraft_geom::Vec2;
use makercraft_mkc::Fond;

/// Plus grand côté de la texture affichée (pixels).
const TEXTURE_MAX: u32 = 2048;
/// Plus grand côté de l'image vectorisée (pixels) : au-delà, le calcul traîne pour rien.
const VECTEUR_MAX: u32 = 700;

#[derive(Default)]
pub(super) struct ImageFond {
    /// Type (`image/png`, `image/jpeg`) et octets du fichier d'origine, rangés dans le projet.
    pub fichier: Option<(String, Vec<u8>)>,
    image: Option<image::RgbaImage>,
    tex: Option<TextureHandle>,
}

impl ImageFond {
    /// Lit une image PNG ou JPEG ; renvoie sa taille en pixels.
    pub fn charger(&mut self, mime: &str, bytes: Vec<u8>) -> Result<(u32, u32), String> {
        let img = image::load_from_memory(&bytes).map_err(|e| tf!("image illisible : {e}"))?.to_rgba8();
        let taille = img.dimensions();
        self.image = Some(img);
        self.fichier = Some((mime.to_owned(), bytes));
        self.tex = None;
        Ok(taille)
    }

    /// Image rangée dans un projet que l'on ouvre.
    pub fn depuis_projet(fichier: Option<(String, Vec<u8>)>) -> Self {
        let mut f = Self::default();
        if let Some((mime, bytes)) = fichier {
            // une image abîmée est ignorée : le reste du projet s'ouvre
            let _ = f.charger(&mime, bytes);
        }
        f
    }

    pub fn retirer(&mut self) {
        *self = Self::default();
    }

    pub fn presente(&self) -> bool {
        self.image.is_some()
    }

    /// Taille en pixels.
    pub fn taille(&self) -> Option<(u32, u32)> {
        self.image.as_ref().map(image::RgbaImage::dimensions)
    }

    /// Hauteur réelle pour une largeur donnée (mm).
    pub fn hauteur(&self, largeur: f64) -> f64 {
        self.taille().map_or(0.0, |(w, h)| largeur * f64::from(h) / f64::from(w.max(1)))
    }

    /// Texture à afficher (créée au premier appel).
    pub fn texture(&mut self, ctx: &egui::Context) -> Option<TextureId> {
        if self.tex.is_none() {
            let img = self.image.as_ref()?;
            let (w, h) = img.dimensions();
            let k = (f64::from(TEXTURE_MAX) / f64::from(w.max(h))).min(1.0);
            let petite = if k < 1.0 { image::imageops::resize(img, ((f64::from(w) * k) as u32).max(1), ((f64::from(h) * k) as u32).max(1), image::imageops::FilterType::Triangle) } else { img.clone() };
            let (pw, ph) = petite.dimensions();
            let c = ColorImage::from_rgba_unmultiplied([pw as usize, ph as usize], petite.as_raw());
            self.tex = Some(ctx.load_texture("cnc-image-fond", c, TextureOptions::LINEAR));
        }
        self.tex.as_ref().map(TextureHandle::id)
    }

    /// Contours des zones plus sombres que `seuil` (0-255), ou plus claires si `inverse`.
    pub fn vectoriser(&self, f: &Fond, seuil: u8, inverse: bool) -> Vec<Stroke> {
        let Some(img) = &self.image else { return Vec::new() };
        let (w, h) = img.dimensions();
        let k = (f64::from(VECTEUR_MAX) / f64::from(w.max(h))).min(1.0);
        let petite = if k < 1.0 { image::imageops::resize(img, ((f64::from(w) * k) as u32).max(1), ((f64::from(h) * k) as u32).max(1), image::imageops::FilterType::Triangle) } else { img.clone() };
        let (pw, ph) = petite.dimensions();
        let encre: Vec<bool> = petite
            .pixels()
            .map(|p| {
                // un pixel transparent compte comme du papier blanc
                let a = f64::from(p[3]) / 255.0;
                let l = (0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2])) * a + 255.0 * (1.0 - a);
                (l < f64::from(seuil)) != inverse
            })
            .collect();
        let mm = f.width / f64::from(pw.max(1));
        let haut = f64::from(ph);
        contours(&encre, pw as usize, ph as usize)
            .into_iter()
            .map(|boucle| Stroke { points: boucle.into_iter().map(|(x, y)| Vec2::new(f.x + x * mm, f.y + (haut - y) * mm)).collect(), closed: true })
            .collect()
    }
}

/// Contours fermés (en pixels, Y vers le bas) des zones `vrai` d'une image `w` x `h`, par la
/// méthode des carrés : chaque bord entre une zone et son voisinage donne un segment, orienté
/// la zone à gauche, puis les segments s'enchaînent en boucles. Les boucles sont simplifiées
/// (points alignés retirés, écart d'un demi-pixel) et les plus petites oubliées.
pub(super) fn contours(encre: &[bool], w: usize, h: usize) -> Vec<Vec<(f64, f64)>> {
    let at = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && encre.get(y as usize * w + x as usize).copied().unwrap_or(false);
    // segment d'un point milieu d'arête (coordonnées doublées) vers le suivant
    let mut suivant: HashMap<(i64, i64), (i64, i64)> = HashMap::new();
    for cy in -1..h as i64 {
        for cx in -1..w as i64 {
            // coins tl, tr, br, bl
            let c = [(cx, cy), (cx + 1, cy), (cx + 1, cy + 1), (cx, cy + 1)];
            let v = c.map(|(x, y)| at(x, y));
            let n = v.iter().filter(|b| **b).count();
            if n == 0 || n == 4 {
                continue;
            }
            let milieu = |a: usize, b: usize| (c[a].0 + c[b].0, c[a].1 + c[b].1);
            let mut ajoute = |a: (i64, i64), b: (i64, i64), reference: (i64, i64)| {
                // la zone à gauche : en Y vers le bas, produit vectoriel négatif
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let (rx, ry) = (2 * reference.0 - a.0, 2 * reference.1 - a.1);
                if dx * ry - dy * rx < 0 {
                    suivant.insert(a, b);
                } else {
                    suivant.insert(b, a);
                }
            };
            let diagonale = n == 2 && v[0] == v[2];
            for k in 0..4 {
                let (p, s) = ((k + 3) % 4, (k + 1) % 4);
                let isole = v[k] != v[p] && v[k] != v[s];
                // coin seul de son côté ; dans une diagonale, seuls les coins pleins comptent
                if isole && (!diagonale || v[k]) && (n != 2 || diagonale) {
                    let reference = if v[k] { c[k] } else { c[(k + 2) % 4] };
                    ajoute(milieu(p, k), milieu(k, s), reference);
                }
            }
            if n == 2 && !diagonale {
                // deux coins pleins voisins : k et k+1
                if let Some(k) = (0..4).find(|k| v[*k] && v[(k + 1) % 4]) {
                    let (p, s) = ((k + 3) % 4, (k + 2) % 4);
                    ajoute(milieu(p, k), milieu((k + 1) % 4, s), c[k]);
                }
            }
        }
    }
    let mut boucles = Vec::new();
    let mut vus: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    let mut debuts: Vec<(i64, i64)> = suivant.keys().copied().collect();
    debuts.sort_unstable();
    for d in debuts {
        if vus.contains(&d) {
            continue;
        }
        let mut b = Vec::new();
        let mut p = d;
        while vus.insert(p) {
            b.push((p.0 as f64 / 2.0 + 0.5, p.1 as f64 / 2.0 + 0.5));
            match suivant.get(&p) {
                Some(q) => p = *q,
                None => break,
            }
        }
        // moins d'un demi-pixel : les coins, coupés à 45° par la méthode, restent en place
        let b = simplifier(&b, 0.3);
        if b.len() >= 3 && aire(&b).abs() >= 2.0 {
            boucles.push(b);
        }
    }
    boucles
}

fn aire(b: &[(f64, f64)]) -> f64 {
    let n = b.len();
    (0..n).map(|i| b[i].0 * b[(i + 1) % n].1 - b[(i + 1) % n].0 * b[i].1).sum::<f64>() / 2.0
}

/// Douglas-Peucker sur une boucle fermée.
fn simplifier(b: &[(f64, f64)], eps: f64) -> Vec<(f64, f64)> {
    if b.len() < 4 {
        return b.to_vec();
    }
    // coupe la boucle au point le plus loin du premier
    let loin = (1..b.len()).max_by(|i, j| dist2(b[0], b[*i]).total_cmp(&dist2(b[0], b[*j]))).unwrap_or(b.len() / 2);
    let mut a = dp(&b[..=loin], eps);
    let mut retour: Vec<(f64, f64)> = b[loin..].to_vec();
    retour.push(b[0]);
    let r = dp(&retour, eps);
    a.pop();
    a.extend(r);
    a.pop();
    a
}

fn dist2(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)
}

fn dp(p: &[(f64, f64)], eps: f64) -> Vec<(f64, f64)> {
    let (Some(&a), Some(&z)) = (p.first(), p.last()) else { return Vec::new() };
    if p.len() < 3 {
        return p.to_vec();
    }
    let l = dist2(a, z).sqrt();
    let ecart = |q: (f64, f64)| if l < 1e-12 { dist2(a, q).sqrt() } else { ((z.0 - a.0) * (a.1 - q.1) - (a.0 - q.0) * (z.1 - a.1)).abs() / l };
    let (i, d) = p.iter().enumerate().skip(1).take(p.len() - 2).map(|(i, q)| (i, ecart(*q))).fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m });
    if d <= eps {
        return vec![a, z];
    }
    let mut g = dp(&p[..=i], eps);
    g.pop();
    g.extend(dp(&p[i..], eps));
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filled_square_gives_one_square_loop() {
        let (w, h) = (10, 8);
        let encre: Vec<bool> = (0..w * h).map(|i| (2..6).contains(&(i % w)) && (3..7).contains(&(i / w))).collect();
        let b = contours(&encre, w, h);
        assert_eq!(b.len(), 1, "{b:?}");
        // 4 x 4 pixels, bords entre les pixels, coins coupés d'un demi-pixel : octogone d'aire 15,5
        assert_eq!(b[0].len(), 8, "{b:?}");
        assert!((aire(&b[0]).abs() - 15.5).abs() < 1e-9, "{b:?}");
        let xs: Vec<f64> = b[0].iter().map(|p| p.0).collect();
        assert!(xs.iter().all(|x| (2.0 - 1e-9..=6.0 + 1e-9).contains(x)), "{xs:?}");
    }

    #[test]
    fn a_ring_gives_its_outside_and_its_hole() {
        let (w, h) = (12, 12);
        let encre: Vec<bool> = (0..w * h).map(|i| (i % w, i / w)).map(|(x, y)| (2..10).contains(&x) && (2..10).contains(&y) && !((4..8).contains(&x) && (4..8).contains(&y))).collect();
        let b = contours(&encre, w, h);
        assert_eq!(b.len(), 2, "{b:?}");
        // le trou tourne dans l'autre sens
        assert!(aire(&b[0]).signum() != aire(&b[1]).signum());
    }

    #[test]
    fn traced_strokes_land_at_the_real_size() {
        let mut img = image::RgbaImage::from_pixel(20, 10, image::Rgba([255, 255, 255, 255]));
        for x in 5..15 {
            for y in 2..8 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        let f = ImageFond { image: Some(img), ..ImageFond::default() };
        let s = f.vectoriser(&Fond { x: 100.0, y: 50.0, width: 40.0, opacity: 0.5, visible: true }, 128, false);
        assert_eq!(s.len(), 1);
        // 2 mm par pixel : x de 110 à 130, y de 54 à 66 (image retournée)
        let (xmin, xmax) = s[0].points.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.x), m.1.max(p.x)));
        let (ymin, ymax) = s[0].points.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.y), m.1.max(p.y)));
        assert!((xmin - 110.0).abs() < 1e-9 && (xmax - 130.0).abs() < 1e-9 && (ymin - 54.0).abs() < 1e-9 && (ymax - 66.0).abs() < 1e-9, "{xmin} {xmax} {ymin} {ymax}");
    }
}
