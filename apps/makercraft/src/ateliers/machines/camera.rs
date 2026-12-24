//! Caméra de surveillance (t071) : images JPEG d'une caméra du réseau (flux MJPEG ou image unique
//! redemandée), lues dans un fil à part. Une simple requête HTTP, sans rien envoyer d'autre.
//! Une adresse `usb:...` désigne une caméra branchée sur le poste, voir `camera_usb`.

use makercraft_langue::{t, tf};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::time::Duration;

use eframe::egui::{self, Align2, Color32, ColorImage, CornerRadius, Rect, TextureHandle, TextureOptions, Ui, pos2};

use crate::theme::{self, Palette};

const ATTENTE: Duration = Duration::from_secs(4);
/// Taille au-delà de laquelle ce n'est pas une image de caméra (octets).
const MAX: usize = 8 << 20;

pub(super) type Image = Result<ColorImage, String>;

#[derive(Default)]
pub(super) struct Camera {
    url: String,
    rx: Option<Receiver<Image>>,
    tex: Option<TextureHandle>,
    souci: Option<String>,
}

impl Camera {
    /// Dessine la dernière image dans `r`. La liaison s'ouvre à la première demande et se ferme
    /// quand l'adresse change ou que l'atelier s'en va.
    pub fn montrer(&mut self, ui: &mut Ui, pal: &Palette, r: Rect, url: &str) {
        let p = ui.painter_at(r);
        p.rect_filled(r, CornerRadius::same(10), pal.canvas);
        let ecrire = |t: &str, c: Color32| {
            let g = p.layout(t.to_owned(), theme::regular(14.0), c, r.width() - 24.0);
            p.galley(r.center() - g.size() / 2.0, g, c);
        };
        let url = url.trim();
        if url.is_empty() {
            *self = Self::default();
            ecrire(t!("Choisir la caméra dans la fiche de la machine"), pal.weak);
            return;
        }
        if self.url != url {
            *self = Self { url: url.to_owned(), ..Self::default() };
        }
        let rx = self.rx.get_or_insert_with(|| {
            let (tx, rx) = sync_channel(1);
            let u = url.to_owned();
            let _ = std::thread::Builder::new().name("camera".into()).spawn(move || match u.strip_prefix(super::camera_usb::PREFIXE) {
                Some(nom) => super::camera_usb::boucle(nom, &tx),
                None => boucle(&u, &tx),
            });
            rx
        });
        match rx.try_recv() {
            Ok(Ok(img)) => {
                self.souci = None;
                match &mut self.tex {
                    Some(t) => t.set(img, TextureOptions::LINEAR),
                    None => self.tex = Some(ui.ctx().load_texture("camera", img, TextureOptions::LINEAR)),
                }
            }
            Ok(Err(e)) => (self.souci, self.tex) = (Some(e), None),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.rx = None,
        }
        ui.ctx().request_repaint_after(Duration::from_millis(80));
        match (&self.tex, &self.souci) {
            (Some(t), _) => {
                let s = t.size_vec2();
                let k = (r.width() / s.x).min(r.height() / s.y);
                p.image(t.id(), Rect::from_center_size(r.center(), s * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            (None, Some(e)) => ecrire(&tf!("Caméra : {e}"), pal.warn),
            (None, None) => {
                p.text(r.center(), Align2::CENTER_CENTER, t!("Connexion à la caméra..."), theme::regular(14.0), pal.weak);
            }
        }
    }
}

/// Aucune caméra déclarée pour cette machine : celles du poste, à choisir d'un clic. Aucune ne
/// s'allume avant ce clic. Rend l'adresse choisie.
pub fn choix(ui: &mut Ui, pal: &Palette, r: Rect) -> Option<String> {
    ui.painter().rect_filled(r, CornerRadius::same(10), pal.canvas);
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(20.0)).id_salt("camera-choix"));
    // la liste se lit une fois, pas à chaque image
    let id = c.scope_id().with("usb");
    let v = c.data_mut(|d| d.get_temp::<Result<Vec<String>, String>>(id)).unwrap_or_else(super::camera_usb::noms);
    let mut choisie = None;
    c.label(egui::RichText::new(t!("Quelle caméra regarde cette machine ?")).font(theme::bold(15.0)));
    c.add_space(6.0);
    match &v {
        Ok(l) if l.is_empty() => drop(c.label(t!("Aucune caméra branchée sur ce poste."))),
        Ok(l) => {
            for n in l {
                if c.button(n).clicked() {
                    choisie = Some(format!("{}{n}", super::camera_usb::PREFIXE));
                }
            }
        }
        Err(e) => drop(c.label(e)),
    }
    c.add_space(6.0);
    let relire = c.button(t!("Relire la liste")).on_hover_text(t!("Après avoir branché une caméra")).clicked();
    c.add(egui::Label::new(egui::RichText::new(t!("Une caméra du réseau se déclare dans la fiche de la machine, par son adresse.")).color(pal.weak)).wrap());
    let v = if relire { super::camera_usb::noms() } else { v };
    c.data_mut(|d| {
        d.insert_temp(id, v);
    });
    choisie
}

/// Lit des images jusqu'à ce que plus personne ne les regarde.
fn boucle(url: &str, tx: &SyncSender<Image>) {
    loop {
        let pause = match lire(url, tx) {
            Ok(true) => Duration::from_millis(250),
            Ok(false) => return,
            Err(e) => {
                if !donner(tx, Err(e)) {
                    return;
                }
                Duration::from_secs(3)
            }
        };
        std::thread::sleep(pause);
    }
}

/// Une image en attente est gardée, la nouvelle est perdue ; faux si l'affichage est parti.
pub(super) fn donner(tx: &SyncSender<Image>, i: Image) -> bool {
    !matches!(tx.try_send(i), Err(TrySendError::Disconnected(_)))
}

/// `http://hôte[:port]/chemin` en (hôte:port, hôte, chemin).
fn adresse(url: &str) -> Result<(String, String, String), String> {
    let u = url.strip_prefix("http://").ok_or(t!("l'adresse doit commencer par http://"))?;
    let (hote, chemin) = u.split_once('/').map_or((u, String::new()), |(h, c)| (h, c.to_owned()));
    if hote.is_empty() || hote.contains(char::is_whitespace) || chemin.contains(char::is_whitespace) || hote.contains('@') {
        return Err(t!("adresse illisible").to_owned());
    }
    let cible = if hote.contains(':') { hote.to_owned() } else { format!("{hote}:80") };
    Ok((cible, hote.to_owned(), format!("/{chemin}")))
}

/// Une connexion : toutes les images d'un flux, ou une seule. Faux si l'affichage est parti.
fn lire(url: &str, tx: &SyncSender<Image>) -> Result<bool, String> {
    let (cible, hote, chemin) = adresse(url)?;
    let ip = cible.to_socket_addrs().ok().and_then(|mut a| a.next()).ok_or(t!("appareil introuvable"))?;
    let mut s = TcpStream::connect_timeout(&ip, ATTENTE).map_err(|_| t!("pas de réponse").to_owned())?;
    let _ = s.set_read_timeout(Some(ATTENTE));
    s.write_all(format!("GET {chemin} HTTP/1.0\r\nHost: {hote}\r\nAccept: image/jpeg, multipart/x-mixed-replace\r\n\r\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let mut tampon = Vec::new();
    let mut bloc = [0u8; 16 * 1024];
    let mut entete = true;
    let mut vues = 0;
    loop {
        let n = match s.read(&mut bloc) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) if vues > 0 => break,
            Err(_) => return Err(t!("la caméra ne répond plus").to_owned()),
        };
        tampon.extend_from_slice(&bloc[..n]);
        if entete {
            let Some(f) = trouver(&tampon, b"\r\n\r\n", 0) else {
                if tampon.len() > 64 * 1024 {
                    return Err(t!("ce n'est pas une caméra").to_owned());
                }
                continue;
            };
            let premiere = String::from_utf8_lossy(&tampon[..f]).lines().next().unwrap_or("").to_owned();
            let code = premiere.split_whitespace().nth(1).unwrap_or("").to_owned();
            if code != "200" {
                return Err(if code == "401" {
                    t!("elle demande un mot de passe, ce qui n'est pas pris en charge").to_owned()
                } else {
                    tf!("réponse {code}")
                });
            }
            tampon.drain(..f + 4);
            entete = false;
        }
        while let Some(img) = image(&mut tampon) {
            vues += 1;
            if !donner(tx, Ok(img)) {
                return Ok(false);
            }
        }
        if tampon.len() > MAX {
            return Err(t!("image trop grosse, ou ce n'est pas une caméra").to_owned());
        }
    }
    if vues == 0 { Err(t!("aucune image JPEG à cette adresse").to_owned()) } else { Ok(true) }
}

/// Une image JPEG entière.
pub(super) fn image_jpeg(v: &[u8]) -> Option<ColorImage> {
    let i = image::load_from_memory_with_format(v, image::ImageFormat::Jpeg).ok()?.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()))
}

fn trouver(v: &[u8], quoi: &[u8], de: usize) -> Option<usize> {
    v.get(de..)?.windows(quoi.len()).position(|w| w == quoi).map(|i| i + de)
}

/// Première image JPEG entière du tampon, retirée avec ce qui la précède. Une vignette rangée dans
/// l'image a sa propre fin : on essaie donc la fin suivante quand le décodage échoue.
fn image(v: &mut Vec<u8>) -> Option<ColorImage> {
    let a = trouver(v, &[0xFF, 0xD8, 0xFF], 0)?;
    let mut de = a;
    while let Some(f) = trouver(v, &[0xFF, 0xD9], de) {
        if let Some(i) = image_jpeg(&v[a..f + 2]) {
            v.drain(..f + 2);
            return Some(i);
        }
        de = f + 2;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_addresses() {
        assert_eq!(adresse("http://cam:8080/video?x=1"), Ok(("cam:8080".into(), "cam:8080".into(), "/video?x=1".into())));
        assert_eq!(adresse("http://cam"), Ok(("cam:80".into(), "cam".into(), "/".into())));
        assert!(adresse("rtsp://cam/").is_err() && adresse("http://a b/").is_err());
    }

    #[test]
    fn a_stream_gives_its_images() {
        let mut jpg = std::io::Cursor::new(Vec::new());
        if let Err(e) = image::DynamicImage::new_rgb8(16, 8).write_to(&mut jpg, image::ImageFormat::Jpeg) {
            panic!("{e}");
        }
        let jpg = jpg.into_inner();
        let Ok(l) = std::net::TcpListener::bind("127.0.0.1:0") else { panic!("écoute") };
        let Ok(a) = l.local_addr() else { panic!("adresse") };
        let serveur = std::thread::spawn(move || {
            let Ok((mut s, _)) = l.accept() else { return };
            let mut b = [0u8; 512];
            let _ = s.read(&mut b);
            let _ = s.write_all(b"HTTP/1.0 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=b\r\n\r\n");
            for _ in 0..2 {
                let _ = s.write_all(b"--b\r\nContent-Type: image/jpeg\r\n\r\n");
                let _ = s.write_all(&jpg);
                let _ = s.write_all(b"\r\n");
            }
        });
        let (tx, rx) = sync_channel(4);
        assert_eq!(lire(&format!("http://{a}/video"), &tx), Ok(true));
        let v: Vec<Image> = rx.try_iter().collect();
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|i| i.as_ref().is_ok_and(|i| i.size == [16, 8])));
        let _ = serveur.join();
    }
}
