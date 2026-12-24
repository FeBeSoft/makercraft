//! Caméra USB branchée sur le poste (t071), par Media Foundation (crate nokhwa, Apache-2.0).
//! L'adresse `usb:Nom de la caméra` la distingue d'une caméra du réseau. Rien n'est enregistré :
//! l'image ne sort pas de la fenêtre, et la caméra s'arrête dès que plus personne ne la regarde.

use makercraft_langue::t;
use eframe::egui::ColorImage;

/// Début de l'adresse d'une caméra USB, suivi de son nom.
pub(super) const PREFIXE: &str = "usb:";

/// Mode de la caméra : largeur, hauteur, images par seconde, image déjà compressée en JPEG.
#[cfg_attr(not(windows), allow(dead_code))]
type Mode = (u32, u32, u32, bool);

/// Modes à essayer dans l'ordre : le meilleur, puis l'autre genre d'image, puis de plus petits, qui
/// demandent moins au port USB.
#[cfg_attr(not(windows), allow(dead_code))]
fn essais(modes: &[Mode]) -> Vec<usize> {
    let mut v = Vec::new();
    for petit in [false, true] {
        for comprime in [None, Some(true), Some(false)] {
            let garde: Vec<usize> = (0..modes.len()).filter(|&i| (!petit || modes[i].0 <= 640) && comprime.is_none_or(|c| modes[i].3 == c)).collect();
            let m: Vec<Mode> = garde.iter().map(|&i| modes[i]).collect();
            if let Some(i) = choisir(&m).map(|k| garde[k])
                && !v.contains(&i)
            {
                v.push(i);
            }
        }
    }
    v
}

/// Ce que l'utilisateur peut faire d'une erreur de Windows au démarrage des images.
#[cfg_attr(not(windows), allow(dead_code))]
fn clair(e: &str) -> String {
    let e = e.to_uppercase();
    if ["C00D3704", "C00D3EA3", "80070020", "800700AA"].iter().any(|c| e.contains(c)) {
        t!("elle est prise par une autre application. Fermez l'appli Caméra de Windows, Teams ou l'onglet du navigateur qui s'en sert : l'image vient ensuite toute seule").to_owned()
    } else if e.contains("80070005") {
        t!("Windows en refuse l'accès (Paramètres, Confidentialité, Caméra)").to_owned()
    } else {
        t!("elle n'envoie pas d'image. Débranchez-la, rebranchez-la sur un autre port USB, puis attendez quelques secondes").to_owned()
    }
}

/// Rang du mode qui convient à la surveillance : proche de 1280 x 720, au moins dix images par
/// seconde, et sans dépasser trente.
#[cfg_attr(not(windows), allow(dead_code))]
fn choisir(modes: &[Mode]) -> Option<usize> {
    let note = |m: &Mode| {
        let taille = m.0.abs_diff(1280) + m.1.abs_diff(720);
        let cadence = if m.2 < 10 { 4000 } else { m.2.abs_diff(30) };
        (taille + cadence, !m.3)
    };
    modes.iter().enumerate().min_by_key(|(_, m)| note(m)).map(|(i, _)| i)
}

/// Un point YUV (plage vidéo, BT.601) en RVB.
#[cfg_attr(not(windows), allow(dead_code))]
fn rvb(y: u8, u: u8, v: u8) -> [u8; 3] {
    let (y, u, v) = (298 * (i32::from(y) - 16), i32::from(u) - 128, i32::from(v) - 128);
    let c = |x: i32| u8::try_from(((x + 128) >> 8).clamp(0, 255)).unwrap_or(255);
    [c(y + 409 * v), c(y - 100 * u - 208 * v), c(y + 516 * u)]
}

/// Image YUYV (deux points sur quatre octets). Rien si elle est tronquée.
#[cfg_attr(not(windows), allow(dead_code))]
fn yuyv(l: usize, h: usize, v: &[u8]) -> Option<ColorImage> {
    let v = v.get(..l * h * 2)?;
    let mut s = Vec::with_capacity(l * h * 3);
    for q in v.as_chunks::<4>().0 {
        s.extend(rvb(q[0], q[1], q[3]));
        s.extend(rvb(q[2], q[1], q[3]));
    }
    (s.len() == l * h * 3).then(|| ColorImage::from_rgb([l, h], &s))
}

/// Image NV12 (plan de luminance, puis couleurs à demi-définition). Rien si elle est tronquée.
#[cfg_attr(not(windows), allow(dead_code))]
fn nv12(l: usize, h: usize, v: &[u8]) -> Option<ColorImage> {
    if l == 0 || !l.is_multiple_of(2) || !h.is_multiple_of(2) || v.len() < l * h * 3 / 2 {
        return None;
    }
    let (lum, uv) = v.split_at(l * h);
    let mut s = Vec::with_capacity(l * h * 3);
    for (j, rang) in lum.chunks_exact(l).enumerate() {
        let c = &uv[j / 2 * l..][..l];
        for (i, y) in rang.iter().enumerate() {
            s.extend(rvb(*y, c[i & !1], c[i | 1]));
        }
    }
    Some(ColorImage::from_rgb([l, h], &s))
}

#[cfg(windows)]
mod liaison {
    use std::sync::mpsc::{SyncSender, TrySendError};
    use std::time::{Duration, Instant};

    use nokhwa::utils::{ApiBackend, CameraInfo, FrameFormat, RequestedFormat, RequestedFormatType};
    use nokhwa::{Camera, NokhwaError};

    use makercraft_langue::t;

    use super::super::camera::{Image, donner, image_jpeg};
    use super::{Mode, clair, essais, nv12, yuyv};

    const LUS: [FrameFormat; 3] = [FrameFormat::MJPEG, FrameFormat::YUYV, FrameFormat::NV12];
    /// Sans regard pendant ce temps, la caméra s'arrête et son voyant s'éteint.
    const OUBLI: Duration = Duration::from_secs(3);

    fn liste() -> Result<Vec<CameraInfo>, String> {
        nokhwa::query(ApiBackend::MediaFoundation).map_err(dire)
    }

    fn dire(e: NokhwaError) -> String {
        match e {
            NokhwaError::OpenDeviceError(..) | NokhwaError::OpenStreamError(_) => {
                t!("elle ne s'ouvre pas : une autre application l'utilise, ou Windows en refuse l'accès (Paramètres, Confidentialité, Caméra)").to_owned()
            }
            e => clair(&e.to_string()),
        }
    }

    /// Noms des caméras branchées. Dans un fil à part : Windows veut un réglage propre à chaque fil.
    pub fn noms() -> Result<Vec<String>, String> {
        std::thread::spawn(|| liste().map(|v| v.iter().map(CameraInfo::human_name).collect()))
            .join()
            .unwrap_or_else(|_| Err(t!("liste illisible").to_owned()))
    }

    /// Lit des images jusqu'à ce que plus personne ne les regarde (faux).
    pub fn lire(nom: &str, tx: &SyncSender<Image>) -> Result<bool, String> {
        let infos = liste()?;
        let i = infos.iter().find(|i| i.human_name() == nom).ok_or(t!("elle n'est pas branchée"))?;
        let mut cam = Camera::new(i.index().clone(), RequestedFormat::with_formats(RequestedFormatType::None, &LUS)).map_err(dire)?;
        let formats: Vec<_> = cam.compatible_camera_formats().map_err(dire)?.into_iter().filter(|f| LUS.contains(&f.format())).collect();
        let modes: Vec<Mode> = formats.iter().map(|f| (f.width(), f.height(), f.frame_rate(), f.format() == FrameFormat::MJPEG)).collect();
        // un mode annoncé n'est pas toujours tenu : on garde le premier qui donne vraiment une image
        let mut souci = None;
        for k in essais(&modes) {
            let essai = cam
                .set_camera_requset(RequestedFormat::with_formats(RequestedFormatType::Exact(formats[k]), &LUS))
                .and_then(|_| cam.open_stream())
                .and_then(|()| cam.frame().map(drop));
            match essai {
                Ok(()) => {
                    souci = None;
                    break;
                }
                Err(e) => {
                    souci = Some(e);
                    // relâchée puis rouverte : un flux raté ne se relance pas
                    drop(cam);
                    cam = Camera::new(i.index().clone(), RequestedFormat::with_formats(RequestedFormatType::None, &LUS)).map_err(dire)?;
                }
            }
        }
        if let Some(e) = souci {
            return Err(dire(e));
        }
        if modes.is_empty() {
            cam.open_stream().map_err(dire)?;
        }
        let (mut vue, mut ratees) = (Instant::now(), 0);
        loop {
            let b = cam.frame().map_err(dire)?;
            let (l, h) = (b.resolution().width() as usize, b.resolution().height() as usize);
            let img = match b.source_frame_format() {
                FrameFormat::MJPEG => image_jpeg(b.buffer()),
                FrameFormat::YUYV => yuyv(l, h, b.buffer()),
                FrameFormat::NV12 => nv12(l, h, b.buffer()),
                _ => None,
            };
            let Some(img) = img else {
                ratees += 1;
                if ratees > 60 {
                    return Err(t!("ses images sont illisibles").to_owned());
                }
                continue;
            };
            ratees = 0;
            match tx.try_send(Ok(img)) {
                Ok(()) => vue = Instant::now(),
                Err(TrySendError::Disconnected(_)) => return Ok(false),
                Err(TrySendError::Full(_)) if vue.elapsed() > OUBLI => return Ok(false),
                Err(TrySendError::Full(_)) => {}
            }
        }
    }

    /// Boucle du fil : reprend toute seule quand la caméra revient.
    pub fn boucle(nom: &str, tx: &SyncSender<Image>) {
        while let Err(e) = lire(nom, tx) {
            if !donner(tx, Err(e)) {
                return;
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    }
}

#[cfg(not(windows))]
mod liaison {
    use std::sync::mpsc::SyncSender;

    use makercraft_langue::t;

    use super::super::camera::{Image, donner};

    pub fn noms() -> Result<Vec<String>, String> {
        Err(t!("les caméras USB ne se lisent que sous Windows").to_owned())
    }

    pub fn boucle(_: &str, tx: &SyncSender<Image>) {
        donner(tx, Err(t!("les caméras USB ne se lisent que sous Windows").to_owned()));
    }
}

pub(super) use liaison::{boucle, noms};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fluid_mode_near_720p_is_preferred() {
        let v = [(1920, 1080, 30, true), (1280, 720, 5, false), (1280, 720, 30, true), (640, 480, 30, false)];
        assert_eq!(choisir(&v), Some(2));
        assert_eq!(choisir(&[(1280, 720, 5, false), (640, 480, 30, false)]), Some(1));
        assert_eq!(choisir(&[]), None);
    }

    #[test]
    fn raw_pictures_become_colours() {
        assert_eq!(rvb(16, 128, 128), [0, 0, 0]);
        assert_eq!(rvb(235, 128, 128), [255, 255, 255]);
        let r = rvb(81, 90, 240);
        assert!(r[0] > 250 && r[1] < 5 && r[2] < 5, "{r:?}");
        let Some(i) = yuyv(2, 1, &[16, 128, 235, 128]) else { panic!("yuyv") };
        assert_eq!((i.pixels[0].r(), i.pixels[1].r()), (0, 255));
        let Some(i) = nv12(2, 2, &[16, 235, 235, 16, 128, 128]) else { panic!("nv12") };
        assert_eq!((i.pixels[0].g(), i.pixels[1].g(), i.pixels[3].g()), (0, 255, 0));
        assert!(yuyv(4, 4, &[0; 10]).is_none() && nv12(4, 4, &[0; 10]).is_none());
    }

    #[test]
    fn a_refused_mode_falls_back_to_a_smaller_one() {
        let m = [(1920, 1080, 30, true), (1280, 720, 30, true), (1280, 720, 10, false), (640, 480, 30, true), (640, 480, 30, false)];
        assert_eq!(essais(&m), [1, 2, 3, 4]);
        assert!(essais(&[]).is_empty());
        assert!(clair("Could not capture frame (0xC00D3704)").contains("autre application"));
        assert!(clair("?").contains("USB"));
    }

    /// Essai sur le poste : `MC_CAMERA=1` compte les images de la première caméra, sans les montrer
    /// ni les garder.
    #[cfg(windows)]
    #[test]
    fn a_plugged_camera_answers() {
        if std::env::var_os("MC_CAMERA").is_none() {
            return;
        }
        let v = noms().unwrap_or_else(|e| panic!("{e}"));
        println!("caméras : {v:?}");
        let Some(nom) = v.first().cloned() else { panic!("aucune caméra") };
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let fil = std::thread::spawn(move || boucle(&nom, &tx));
        let t = std::time::Instant::now();
        let mut n = 0;
        while n < 20 && t.elapsed().as_secs() < 20 {
            match rx.recv_timeout(std::time::Duration::from_secs(10)) {
                Ok(Ok(i)) => {
                    n += 1;
                    println!("image {n} : {:?} à {} ms", i.size, t.elapsed().as_millis());
                }
                Ok(Err(e)) => panic!("{e}"),
                Err(e) => panic!("{e}"),
            }
        }
        drop(rx);
        assert!(fil.join().is_ok() && n == 20);
    }
}
