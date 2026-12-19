//! Échanges avec les autres logiciels : pièce 3D en STEP (affichée dans la vue 3D, gardée dans le
//! projet), export du dessin en DXF, DWG, SVG ou PDF.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use makercraft_cao::piece::Piece;
use makercraft_cao::view3d::Mesh3;

use super::{Cnc, Request, toolpaths};

/// Pile du fil de lecture : le noyau 3D descend profond dans les gros assemblages.
const STACK: usize = 64 * 1024 * 1024;

/// La pièce 3D du projet.
#[derive(Default)]
pub(super) struct Piece3d {
    /// Fichier STEP, gardé tel quel dans le projet.
    pub step: Option<Vec<u8>>,
    piece: Option<Piece>,
    /// Lecture en cours : résultat à venir, brut à ajuster à la pièce.
    reading: Option<(Receiver<Result<Piece, String>>, bool)>,
    /// Pièce ajoutée ou retirée depuis l'enregistrement.
    pub changed: bool,
}

impl Piece3d {
    pub fn present(&self) -> bool {
        self.step.is_some()
    }

    /// Lit le STEP en arrière-plan : un gros fichier prend plusieurs secondes.
    pub fn read(&mut self, bytes: Vec<u8>, fit_stock: bool) -> Result<(), String> {
        let (tx, rx) = channel();
        let copy = bytes.clone();
        std::thread::Builder::new()
            .name("lecture-step".into())
            .stack_size(STACK)
            .spawn(move || {
                let _ = tx.send(Piece::from_step(&copy));
            })
            .map_err(|e| e.to_string())?;
        self.step = Some(bytes);
        self.piece = None;
        self.reading = Some((rx, fit_stock));
        Ok(())
    }

    /// Corps à dessiner, au milieu du brut `[x0, y0, x1, y1]`.
    pub fn meshes(&self, stock: [f64; 4]) -> Vec<Mesh3> {
        let at = [(stock[0] + stock[2]) / 2.0, (stock[1] + stock[3]) / 2.0, 0.0];
        self.piece.iter().flat_map(|p| &p.bodies).map(|b| Mesh3 { mesh: b.mesh.clone(), at, rgb: b.rgb, opacity: 1.0 }).collect()
    }
}

impl Cnc {
    /// Ouvre un STEP dans un nouveau projet : le brut prend la taille de la pièce.
    pub(super) fn open_step(&mut self, path: &Path) -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        self.new_project();
        self.piece.read(bytes, true)?;
        self.piece.changed = true;
        Ok(format!("Lecture de la pièce 3D {}...", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
    }

    /// Ruban, Importer > SVG : ajoute les tracés d'un SVG au dessin, un contour par calque (t157).
    pub(super) fn import_svg(&mut self, req: &mut Vec<Request>) {
        let Some(p) = rfd::FileDialog::new().set_title("Importer un dessin SVG").add_filter("Dessin SVG", &["svg"]).pick_file() else { return };
        let msg = self.poser_svg(&p).unwrap_or_else(|e| format!("Import impossible : {e}"));
        req.push(Request::Status(msg));
    }

    /// Pose les tracés d'un SVG, le coin bas gauche de la page sur le coin du brut.
    pub(super) fn poser_svg(&mut self, path: &Path) -> Result<String, String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        let d = makercraft_dao::svg::lire(&data)?;
        if d.calques.is_empty() {
            return Err("aucun tracé dans ce SVG (les textes sont à passer en chemins dans le logiciel de dessin)".into());
        }
        let s = self.stock_rect();
        let o = makercraft_geom::Vec2::new(s[0], s[1]);
        let mut n = 0;
        for (nom, traces) in &d.calques {
            let libre = self.sketch.free_layer_name(nom);
            let v: Vec<makercraft_dao::text::Stroke> = traces.iter().map(|t| makercraft_dao::text::Stroke { points: t.points.iter().map(|p| *p + o).collect(), closed: t.closed }).collect();
            n += v.len();
            self.sketch.add_strokes("Import SVG", &libre, &v)?;
        }
        let nom = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut msg = format!("{nom} importé : {n} tracés sur {} contours, page de {} x {} mm", d.calques.len(), makercraft_cam::gcode::num(d.page.0), makercraft_cam::gcode::num(d.page.1));
        if d.ignores > 0 {
            msg.push_str(&format!(" - {} élément(s) non lu(s) (images ou textes)", d.ignores));
        }
        Ok(msg)
    }

    /// Image de fond (t282) : charge un PNG ou un JPEG, posé sur le coin du brut à la largeur
    /// du brut (à régler ensuite dans le panneau).
    pub(super) fn charger_fond(&mut self, req: &mut Vec<Request>) {
        let Some(p) = rfd::FileDialog::new().set_title("Image de fond").add_filter("Image (PNG, JPEG)", &["png", "jpg", "jpeg"]).pick_file() else { return };
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mime = if ext == "png" { "image/png" } else { "image/jpeg" };
        let r = std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| self.fond.charger(mime, b));
        match r {
            Ok((w, h)) => {
                let s = self.stock_rect();
                let f = self.project.fond.get_or_insert_with(makercraft_mkc::Fond::default);
                f.x = s[0];
                f.y = s[1];
                f.width = (s[2] - s[0]).max(1.0);
                f.visible = true;
                req.push(Request::Status(format!("Image de fond chargée ({w} x {h} pixels) : réglez sa largeur réelle dans le panneau")));
            }
            Err(e) => req.push(Request::Status(format!("Image non chargée : {e}"))),
        }
    }

    /// Calage de l'image de fond sur le brut (coin et largeur).
    pub(super) fn caler_fond(&mut self) {
        let s = self.stock_rect();
        if let Some(f) = &mut self.project.fond {
            f.x = s[0];
            f.y = s[1];
            f.width = (s[2] - s[0]).max(1.0);
        }
    }

    pub(super) fn retirer_fond(&mut self) {
        self.fond.retirer();
        self.project.fond = None;
    }

    /// Vectorisation de l'image de fond (t108) : ses zones sombres deviennent un contour.
    pub(super) fn vectoriser_fond(&mut self, seuil: u8, inverse: bool) -> Result<String, String> {
        let f = self.project.fond.clone().ok_or("pas d'image de fond")?;
        let v = self.fond.vectoriser(&f, seuil, inverse);
        if v.is_empty() {
            return Err("aucune zone trouvée : changez le seuil ou cochez Inverser".into());
        }
        let calque = self.sketch.free_layer_name("Vectorisation");
        self.sketch.add_strokes("Vectorisation", &calque, &v)?;
        Ok(format!("{} tracé(s) posé(s) sur le contour {calque}", v.len()))
    }

    /// Ajoute une pièce STEP au projet en cours (remplace la précédente).
    pub(super) fn import_step(&mut self, req: &mut Vec<Request>) {
        let Some(p) = rfd::FileDialog::new().set_title("Importer une pièce 3D").add_filter("Pièce 3D (STEP)", &["step", "stp"]).pick_file() else { return };
        let r = std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| self.piece.read(b, false));
        req.push(Request::Status(match r {
            Ok(()) => {
                self.piece.changed = true;
                "Lecture de la pièce 3D...".to_owned()
            }
            Err(e) => format!("Import impossible : {e}"),
        }));
    }

    pub(super) fn remove_piece(&mut self) {
        self.piece = Piece3d { changed: true, ..Piece3d::default() };
    }

    /// Reçoit la pièce lue en arrière-plan.
    pub(super) fn poll_piece(&mut self, ctx: &eframe::egui::Context, req: &mut Vec<Request>) {
        let Some((rx, fit)) = &self.piece.reading else { return };
        let fit = *fit;
        let r = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("la lecture s'est arrêtée (fichier non pris en charge)".to_owned()),
        };
        self.piece.reading = None;
        match r {
            Ok(p) => {
                let [x, y, z] = p.size;
                if fit {
                    self.project.stock.size = [(x + 20.0).ceil(), (y + 20.0).ceil(), (z * 100.0).ceil() / 100.0];
                    self.view2d.reset();
                }
                let mut msg = format!("Pièce 3D : {} corps, {x:.2} x {y:.2} x {z:.2} mm", p.bodies.len());
                if !p.warnings.is_empty() {
                    msg.push_str(&format!(" ({} remarque(s) de lecture : {})", p.warnings.len(), p.warnings[0]));
                }
                self.piece.piece = Some(p);
                req.push(Request::Status(msg));
            }
            Err(e) => {
                // un projet enregistré garde son fichier, même illisible par cette version
                if self.piece.changed {
                    self.piece = Piece3d::default();
                }
                req.push(Request::Status(format!("Pièce 3D illisible : {e}")));
            }
        }
    }

    /// Demande un fichier et y écrit le dessin, au format de l'extension choisie.
    pub(super) fn export_drawing(&mut self, pdf: bool, req: &mut Vec<Request>) {
        if self.sketch.objects() == 0 {
            req.push(Request::Status("Rien à exporter : le dessin est vide".into()));
            return;
        }
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "dessin".to_owned(), |s| s.to_string_lossy().into_owned());
        let d = rfd::FileDialog::new().set_title("Exporter le dessin");
        let d = if pdf {
            d.add_filter("PDF", &["pdf"]).set_file_name(format!("{stem}.pdf"))
        } else {
            d.add_filter("DXF", &["dxf"]).add_filter("DWG", &["dwg"]).add_filter("SVG", &["svg"]).set_file_name(format!("{stem}.dxf"))
        };
        let Some(mut p) = d.save_file() else { return };
        if p.extension().is_none() {
            p.set_extension(if pdf { "pdf" } else { "dxf" });
        }
        req.push(Request::Status(match self.write_drawing(&p) {
            Ok(note) => format!("Dessin exporté : {}{note}", p.display()),
            Err(e) => format!("Export impossible : {e}"),
        }));
    }

    fn write_drawing(&self, path: &PathBuf) -> Result<String, String> {
        let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let (bytes, note) = if name.ends_with(".pdf") {
            let title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let (b, how) = self.sketch.to_pdf(&title)?;
            (b, format!(" ({how})"))
        } else {
            (self.sketch.to_bytes(&name)?, String::new())
        };
        std::fs::write(path, bytes).map_err(|e| e.to_string())?;
        Ok(note)
    }

    pub(super) fn piece_meshes(&self) -> Vec<Mesh3> {
        let (ox, oy) = toolpaths::stock_offset(&self.project);
        let s = self.project.stock.size;
        self.piece.meshes([ox, oy, ox + s[0], oy + s[1]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("makercraft-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap_or_else(|e| panic!("{e}"));
        d
    }

    /// Parcours de l'essai de Manu : DXF ouvert, trait ajouté, exporté, rouvert.
    #[test]
    fn a_drawing_goes_out_and_comes_back() {
        makercraft_dao::sketch::dwg_worker::allow_in_process();
        let d = dir("export");
        let mut c = Cnc::default();
        for t in ["line", "0,0", "100,0", "100,50", ""] {
            c.sketch.session.cmdline(t).unwrap_or_else(|e| panic!("{t} : {e}"));
        }
        c.sketch.session.cancel();
        let n = c.sketch.objects();
        assert!(n >= 2);
        for ext in ["dxf", "dwg", "svg", "pdf"] {
            let p = d.join(format!("essai.{ext}"));
            let note = c.write_drawing(&p).unwrap_or_else(|e| panic!("{ext} : {e}"));
            let b = std::fs::read(&p).unwrap_or_else(|e| panic!("{e}"));
            assert!(b.len() > 100, "{ext}");
            if ext == "pdf" {
                assert!(b.starts_with(b"%PDF") && note.contains("échelle 1 sur A4"), "{note}");
            }
        }
        for ext in ["dxf", "dwg"] {
            let mut back = Cnc::default();
            back.open(&d.join(format!("essai.{ext}"))).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(back.sketch.objects(), n, "{ext}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_step_piece_sizes_the_stock_and_is_kept_in_the_project() {
        let d = dir("step");
        let p = d.join("pave.step");
        std::fs::write(&p, include_bytes!("../../../../../crates/ext/cao/tests/pave.step")).unwrap_or_else(|e| panic!("{e}"));
        let mut c = Cnc::default();
        c.open(&p).unwrap_or_else(|e| panic!("{e}"));
        assert!(c.dirty());
        let ctx = eframe::egui::Context::default();
        let mut req = Vec::new();
        for _ in 0..600 {
            c.poll_piece(&ctx, &mut req);
            if !req.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(c.project.stock.size, [60.0, 40.0, 8.0]);
        assert_eq!(c.piece_meshes().len(), 1);
        let f = c.project_file().unwrap_or_else(|e| panic!("{e}"));
        assert!(f.piece.is_some());
        c.remove_piece();
        assert!(c.piece_meshes().is_empty() && !c.piece.present());
        let _ = std::fs::remove_dir_all(d);
    }
}
