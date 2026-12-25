//! Écran d'ouverture : menu à gauche (Début, Nouveau, Ouvrir, Récupérer), départs possibles
//! en haut, fichiers récents en dessous avec leur vignette, leur dossier et leur date.
//!
//! Les fichiers récents sont lus dans un fil à part : un dossier réseau absent ne retarde pas
//! l'ouverture du logiciel.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Align2, CornerRadius, FontId, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use makercraft_langue::{t, tf};
use makercraft_dao::sketch::Sketch;

use crate::icons::{self, Icon};
use crate::theme::{self, Palette};

/// Largeur du menu de gauche.
const MENU: f32 = 210.0;
/// Hauteur d'une ligne de fichier récent.
const LIGNE: f32 = 62.0;

/// Ce que demande un clic.
#[derive(Debug, Clone, PartialEq)]
pub enum Choix {
    /// Fermer l'écran et reprendre l'atelier.
    Atelier,
    Nouveau,
    Modele,
    Ouvrir,
    Recuperer,
    Fichier(PathBuf),
    /// Retirer le fichier de la liste.
    Oublier(PathBuf),
    Machines,
    Outils,
    /// Code de la langue à afficher.
    Langue(String),
}

/// Ce que l'on sait d'un fichier récent.
#[derive(Debug, Clone, Default)]
struct Fiche {
    chemin: PathBuf,
    present: bool,
    date: String,
    /// Traits du dessin, ramenés entre 0 et 1 (le plus grand côté fait 1).
    traits: Vec<Vec<[f32; 2]>>,
    /// Largeur et hauteur du dessin après cette mise à l'échelle.
    boite: [f32; 2],
}

#[derive(Default)]
pub struct Accueil {
    pub ouvert: bool,
    /// Liste pour laquelle les fiches ont été demandées.
    demandes: Vec<PathBuf>,
    fiches: Vec<Fiche>,
    arrivee: Option<Receiver<Fiche>>,
    /// Langues proposées, lues à la première image.
    langues: Option<Vec<makercraft_langue::Langue>>,
}

/// Genre du fichier, en clair.
fn genre(p: &Path) -> &'static str {
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("mkc") => t!("Projet MakerCraft"),
        Some("c2d") => t!("Projet Carbide Create"),
        Some("dxf" | "dwg") => t!("Dessin CadCraft"),
        Some("svg") => t!("Dessin SVG"),
        Some("step" | "stp" | "sc") => t!("Pièce 3D"),
        Some("nc" | "gcode" | "ngc" | "tap") => t!("Programme G-code"),
        _ => t!("Fichier"),
    }
}

fn date(t: SystemTime) -> String {
    makercraft_classe::date_fr(t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

/// Dessin 2D du fichier, pour la vignette ; rien pour une pièce 3D ou un programme.
fn dessin(p: &Path) -> Option<Sketch> {
    match p.extension()?.to_string_lossy().to_lowercase().as_str() {
        "mkc" => {
            let f = makercraft_mkc::MkcFile::read(p).ok()?;
            let (nom, octets) = f.drawing?;
            Sketch::from_bytes(&octets, &nom).ok()
        }
        "dxf" | "dwg" => Sketch::open(p).ok(),
        _ => None,
    }
}

fn fiche(chemin: PathBuf) -> Fiche {
    let mut f = Fiche { chemin, ..Default::default() };
    let Ok(m) = std::fs::metadata(&f.chemin) else { return f };
    f.present = true;
    f.date = m.modified().map(date).unwrap_or_default();
    let Some(d) = dessin(&f.chemin) else { return f };
    let chemins = d.all_contours(0.2);
    let (mut a, mut b) = ([f64::MAX; 2], [f64::MIN; 2]);
    for q in chemins.iter().flat_map(|c| &c.points) {
        a = [a[0].min(q.x), a[1].min(q.y)];
        b = [b[0].max(q.x), b[1].max(q.y)];
    }
    let cote = (b[0] - a[0]).max(b[1] - a[1]);
    if !cote.is_finite() || cote < 1e-6 {
        return f;
    }
    f.boite = [((b[0] - a[0]) / cote) as f32, ((b[1] - a[1]) / cote) as f32];
    f.traits = chemins
        .iter()
        .map(|c| {
            let mut v: Vec<[f32; 2]> = c.points.iter().map(|q| [((q.x - a[0]) / cote) as f32, ((b[1] - q.y) / cote) as f32]).collect();
            if c.closed && let Some(p) = v.first().copied() {
                v.push(p);
            }
            v
        })
        .collect();
    f
}

impl Accueil {
    /// Demande les fiches des fichiers récents si la liste a changé, et range celles arrivées.
    fn lire(&mut self, ctx: &egui::Context, recents: &[PathBuf]) {
        // un fichier retiré de la liste ne fait pas relire les autres
        let reste = self.demandes.iter().filter(|p| recents.contains(p)).eq(recents);
        if !reste {
            self.demandes = recents.to_vec();
            self.fiches.clear();
            let (tx, rx) = channel();
            self.arrivee = Some(rx);
            let (liste, ctx) = (self.demandes.clone(), ctx.clone());
            std::thread::spawn(move || {
                for p in liste {
                    if tx.send(fiche(p)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        if let Some(rx) = &self.arrivee {
            self.fiches.extend(rx.try_iter());
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette, recents: &[PathBuf], recuperable: bool) -> Option<Choix> {
        self.lire(ui.ctx(), recents);
        let mut choix = None;
        let tout = ui.max_rect();
        let menu = Rect::from_min_size(tout.min, vec2(MENU, tout.height()));
        ui.painter().rect_filled(menu, CornerRadius::ZERO, pal.panel);
        ui.painter().vline(menu.right() - 0.5, menu.y_range(), Stroke::new(1.0, pal.card_line));
        let mut m = ui.new_child(UiBuilder::new().max_rect(menu.shrink2(vec2(12.0, 18.0))).id_salt("accueil-menu"));
        m.spacing_mut().item_spacing.y = 4.0;
        m.label(RichText::new("MakerCraft").font(theme::bold(20.0)).color(pal.orange));
        m.label(RichText::new(crate::about::version_label()).size(12.0).color(pal.weak));
        m.add_space(14.0);
        for (icone, nom, actif, c) in [
            (Icon::Home, t!("Début"), true, None),
            (Icon::New, t!("Nouveau"), true, Some(Choix::Nouveau)),
            (Icon::Open, t!("Ouvrir..."), true, Some(Choix::Ouvrir)),
            (Icon::Undo, t!("Récupérer"), recuperable, Some(Choix::Recuperer)),
        ] {
            if entree(&mut m, pal, icone, nom, actif, c.is_none()) {
                choix = c.or(choix);
            }
        }
        m.add_space(14.0);
        if entree(&mut m, pal, Icon::Right, t!("Aller à l'atelier"), true, false) {
            choix = Some(Choix::Atelier);
        }
        if let Some(l) = self.langue(ui, pal, menu) {
            choix = Some(l);
        }

        let zone = Rect::from_min_max(pos2(menu.right(), tout.top()), tout.max).shrink2(vec2(32.0, 22.0));
        let mut z = ui.new_child(UiBuilder::new().max_rect(zone).id_salt("accueil-corps"));
        z.label(RichText::new(t!("Nouveau")).font(theme::bold(17.0)).color(pal.text));
        z.add_space(8.0);
        z.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
            for (icone, nom, aide, c) in [
                (Icon::Cnc, t!("Projet vide"), t!("Machine, brut, dessin, parcours"), Choix::Nouveau),
                (Icon::Layers, t!("Depuis un modèle"), t!("Un projet type déjà réglé"), Choix::Modele),
                (Icon::Gantry, t!("Machines"), t!("Piloter, calibrer, régler"), Choix::Machines),
                (Icon::Library, t!("Outils"), t!("Fraises, magasin, achats"), Choix::Outils),
            ] {
                if carte(ui, pal, icone, nom, aide) {
                    choix = Some(c);
                }
            }
        });
        z.add_space(20.0);
        z.label(RichText::new(t!("Récents")).font(theme::bold(17.0)).color(pal.text));
        z.add_space(6.0);
        if recents.is_empty() {
            z.label(RichText::new(t!("Les fichiers ouverts ou enregistrés apparaîtront ici.")).color(pal.weak));
        }
        ScrollArea::vertical().id_salt("accueil-recents").auto_shrink([false, false]).show(&mut z, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for p in recents {
                let f = self.fiches.iter().find(|f| f.chemin == *p);
                match ligne(ui, pal, p, f) {
                    Some(true) => choix = Some(Choix::Fichier(p.clone())),
                    Some(false) => choix = Some(Choix::Oublier(p.clone())),
                    None => {}
                }
            }
        });
        choix
    }

    /// Langue de l'interface, en bas du menu. Le titre reste dans les deux langues : il sert à qui
    /// ne lit pas celle qui est affichée.
    fn langue(&mut self, ui: &mut Ui, pal: &Palette, menu: Rect) -> Option<Choix> {
        const TITRE: &str = "Langue / Language";
        let langues = self.langues.get_or_insert_with(|| makercraft_langue::langues(&makercraft_langue::dossiers(&crate::prefs::Prefs::dir())));
        let code = makercraft_langue::code();
        let r = Rect::from_min_max(pos2(menu.left() + 12.0, menu.bottom() - 78.0), menu.max - vec2(12.0, 14.0));
        let mut b = ui.new_child(UiBuilder::new().max_rect(r).id_salt("accueil-langue"));
        b.horizontal(|ui| {
            let (g, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            icons::paint(ui.painter(), g, Icon::Globe, pal.weak);
            ui.label(RichText::new(TITRE).size(13.0).color(pal.weak));
        });
        let mut choisie = code;
        let nom = langues.iter().find(|l| l.code == code).map_or(code, |l| l.nom.as_str());
        let liste = egui::ComboBox::from_id_salt("accueil-langue-choix").width(r.width() - 8.0).selected_text(nom).show_ui(&mut b, |ui| {
            for l in langues.iter() {
                ui.selectable_value(&mut choisie, l.code.as_str(), &l.nom);
            }
        });
        liste.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, TITRE));
        (choisie != code).then(|| Choix::Langue(choisie.to_owned()))
    }
}

fn entree(ui: &mut Ui, pal: &Palette, icone: Icon, nom: &str, actif: bool, ici: bool) -> bool {
    let (r, rep) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), if actif { Sense::click() } else { Sense::hover() });
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, actif, nom));
    let p = ui.painter();
    if ici || (actif && rep.hovered()) {
        p.rect_filled(r, CornerRadius::same(8), pal.card);
    }
    let c = if ici { pal.orange } else if actif { pal.text } else { pal.dim };
    icons::paint(p, Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(18.0, 18.0)), icone, c);
    p.text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, nom, FontId::proportional(14.0), c);
    let rep = if actif { rep } else { rep.on_hover_text(t!("Aucun travail non enregistré à reprendre")) };
    rep.clicked()
}

fn carte(ui: &mut Ui, pal: &Palette, icone: Icon, nom: &str, aide: &str) -> bool {
    let (r, rep) = ui.allocate_exact_size(vec2(206.0, 116.0), Sense::click());
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nom));
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(12), pal.card);
    p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0, if rep.hovered() { pal.orange } else { pal.card_line }), StrokeKind::Inside);
    icons::paint(p, Rect::from_center_size(pos2(r.center().x, r.top() + 36.0), vec2(34.0, 34.0)), icone, pal.orange);
    p.text(pos2(r.center().x, r.top() + 72.0), Align2::CENTER_CENTER, nom, theme::bold(14.0), pal.text);
    p.text(pos2(r.center().x, r.top() + 93.0), Align2::CENTER_CENTER, aide, FontId::proportional(12.0), pal.weak);
    rep.clicked()
}

/// Une ligne de la liste : `true` pour ouvrir le fichier, `false` pour le retirer.
fn ligne(ui: &mut Ui, pal: &Palette, chemin: &Path, f: Option<&Fiche>) -> Option<bool> {
    let present = f.is_none_or(|f| f.present);
    let nom = chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (tout, _) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, LIGNE), Sense::hover());
    let r = Rect::from_min_max(tout.min, pos2(tout.right() - 40.0, tout.bottom()));
    let rep = ui.interact(r, ui.scope_id().with(chemin), if present { Sense::click() } else { Sense::hover() });
    rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, present, &nom));
    let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(pos2(tout.right() - 18.0, tout.center().y), vec2(28.0, 28.0))).id_salt(chemin));
    let retirer = crate::widgets::corbeille(&mut c, pal, t!("Retirer de la liste (le fichier reste sur le disque)")).clicked();
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    if present && rep.hovered() {
        p.rect_filled(r, CornerRadius::same(8), pal.card);
    }
    let v = Rect::from_min_size(r.min + vec2(6.0, 5.0), vec2(72.0, LIGNE - 10.0));
    p.rect_filled(v, CornerRadius::same(6), pal.panel);
    p.rect_stroke(v, CornerRadius::same(6), Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
    match f.filter(|f| !f.traits.is_empty()) {
        Some(f) => {
            let i = v.shrink(6.0);
            let k = (i.width() / f.boite[0].max(1e-3)).min(i.height() / f.boite[1].max(1e-3));
            let o = i.center() - vec2(f.boite[0], f.boite[1]) * k / 2.0;
            for t in &f.traits {
                p.line(t.iter().map(|q| o + vec2(q[0], q[1]) * k).collect(), Stroke::new(1.0, pal.blue));
            }
        }
        None => icons::paint(&p, Rect::from_center_size(v.center(), vec2(24.0, 24.0)), Icon::File, pal.dim),
    }
    let x = v.right() + 14.0;
    p.text(pos2(x, r.center().y - 10.0), Align2::LEFT_CENTER, nom, theme::bold(14.0), if present { pal.text } else { pal.dim });
    let dossier = chemin.parent().map(|d| d.display().to_string()).unwrap_or_default();
    let dessous = if present { dossier } else { tf!("Fichier absent : {dossier}") };
    p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 270.0, r.bottom())).intersect(ui.clip_rect())).text(
        pos2(x, r.center().y + 11.0),
        Align2::LEFT_CENTER,
        dessous,
        FontId::proportional(12.0),
        pal.weak,
    );
    p.text(pos2(r.right() - 110.0, r.center().y), Align2::RIGHT_CENTER, genre(chemin), FontId::proportional(12.5), pal.weak);
    if let Some(f) = f {
        p.text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, &f.date, FontId::proportional(12.5), pal.weak);
    }
    if retirer {
        return Some(false);
    }
    rep.on_hover_text(chemin.display().to_string()).clicked().then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_told_and_a_drawing_gets_its_outline() {
        assert!(!fiche(PathBuf::from("C:/nulle/part.mkc")).present);
        let d = std::env::temp_dir().join(format!("makercraft-accueil-{}.dxf", std::process::id()));
        let mut s = Sketch::new();
        let points = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)].map(|(x, y)| makercraft_geom::Vec2::new(x, y)).to_vec();
        if let Err(e) = s.add_strokes("essai", "Plaque", &[makercraft_dao::text::Stroke { points, closed: true }]) {
            panic!("{e}");
        }
        let octets = s.to_bytes("dessin.dxf").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(&d, octets).unwrap_or_else(|e| panic!("{e}"));
        let f = fiche(d.clone());
        let _ = std::fs::remove_file(&d);
        assert!(f.present && f.traits.len() == 1, "{f:?}");
        assert!((f.boite[0] - 1.0).abs() < 1e-3 && (f.boite[1] - 0.5).abs() < 1e-3, "{:?}", f.boite);
        assert_eq!(genre(&d), "Dessin CadCraft");
    }

    /// Deux clics suffisent : ouvrir la liste en bas à gauche, puis prendre l'anglais.
    #[test]
    fn english_is_two_clicks_away() {
        let langue = |code: &str, nom: &str| makercraft_langue::Langue { code: code.into(), nom: nom.into(), auteur: String::new(), fichier: PathBuf::new(), traduits: 0, refus: Vec::new() };
        let mut a = Accueil { langues: Some(vec![langue("fr", "Français"), langue("en", "English")]), ..Accueil::default() };
        let ctx = egui::Context::default();
        theme::setup_fonts(&ctx);
        let mut image = |clic: Option<egui::Pos2>| {
            let mut choix = None;
            let mut textes = Vec::new();
            for presse in [None, Some(true), Some(false), None, None] {
                let events = match (clic, presse) {
                    (Some(p), None) => vec![egui::Event::PointerMoved(p)],
                    (Some(pos), Some(pressed)) => vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }],
                    _ => Vec::new(),
                };
                let entree = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1360.0, 800.0))), events, ..Default::default() };
                let mut sortie = ctx.run_ui(entree, |ui| choix = choix.take().or(a.ui(ui, &theme::DARK, &[], false)));
                sortie.textures_delta.clear();
                textes = sortie
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.visual_bounding_rect().center())),
                        _ => None,
                    })
                    .collect();
            }
            (choix, textes)
        };
        let ou = |textes: &[(String, egui::Pos2)], nom: &str| textes.iter().find(|(t, _)| t == nom).map(|(_, p)| *p);
        let (_, textes) = image(None);
        let (_, textes) = image(ou(&textes, "Français"));
        let anglais = ou(&textes, "English");
        assert!(anglais.is_some(), "{textes:?}");
        assert!(matches!(image(anglais).0, Some(Choix::Langue(l)) if l == "en"));
    }
}
