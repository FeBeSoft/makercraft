//! Fenêtre « Usinages de la pièce 3D » (t302) : ce que MakerCraft reconnaît dans la pièce, usinage
//! par usinage, avec l'outil proposé, à valider avant de créer contours et parcours.

use eframe::egui::{ComboBox, RichText, ScrollArea, Ui, Vec2, vec2};
use makercraft_langue::{t, tf, unites};
use makercraft_assistant_parcours::{Calque, Contexte, OutilDispo, proposer};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_c2d::Contour;
use makercraft_cam::gcode::num;
use makercraft_cam::maillage::Maillage;
use makercraft_cam::ops;
use makercraft_cam::reconnaitre::{Genre, Lecture, Usinage, lire};
use makercraft_dao::text::Stroke;
use makercraft_geom::{Bounds2, Vec2 as P2};
use makercraft_mkc::{EdgeSide, PathKind, Toolpath};

use super::fenetres::Ouverte;
use super::texte::apercu;
use super::{Cnc, Request, Step};
use crate::aide;

/// Au-dessus, un trou se vide comme une poche au lieu de se percer (mm).
const PERCER_MAX: f64 = 16.0;

struct Ligne {
    usinage: Usinage,
    actif: bool,
    /// Rang de l'outil dans la liste ; `None` : aucun ne convient.
    outil: Option<usize>,
    note: String,
}

pub(super) struct Usinages {
    piece: Maillage,
    ctx: Contexte,
    rotation: u8,
    lu: Lecture,
    lignes: Vec<Ligne>,
    /// Le brut prend la taille de la pièce, avec cette marge autour (mm).
    ajuster: bool,
    marge: f64,
    epaisseur: f64,
}

fn arrondi(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn genre(u: &Usinage) -> PathKind {
    match u.genre {
        Genre::Tour => PathKind::ContourExterieur,
        Genre::Trou if u.diametre <= PERCER_MAX => PathKind::Percage,
        Genre::Trou if u.traverse => PathKind::ContourInterieur,
        Genre::Trou | Genre::Poche => PathKind::Poche,
        Genre::Ajour => PathKind::ContourInterieur,
        Genre::Chanfrein => PathKind::Chanfrein,
    }
}

fn nom(u: &Usinage) -> String {
    let n = u.contours.len();
    let plusieurs = n > 1;
    match u.genre {
        Genre::Tour => t!("Tour de la pièce").into(),
        Genre::Trou if plusieurs => tf!("Trous Ø {}", unites::nombre(u.diametre)),
        Genre::Trou => tf!("Trou Ø {}", unites::nombre(u.diametre)),
        Genre::Poche if u.ouvert => t!("Poche ouverte").into(),
        Genre::Poche => t!("Poche").into(),
        Genre::Ajour => t!("Ajour").into(),
        Genre::Chanfrein if u.interieur && plusieurs => tf!("Fraisures de {} mm", num(arrondi(u.largeur))),
        Genre::Chanfrein if u.interieur => tf!("Fraisure de {} mm", num(arrondi(u.largeur))),
        Genre::Chanfrein => tf!("Chanfrein de {} mm", num(arrondi(u.largeur))),
    }
}

/// Mesures d'un usinage, comme celles d'un calque du dessin.
fn calque(u: &Usinage) -> Calque {
    let cotes = |c: &Contour| {
        let mut b = Bounds2::default();
        c.points.iter().for_each(|p| b.include(*p));
        let t = b.max - b.min;
        (t.x.min(t.y), t.x.max(t.y))
    };
    let cercle = (u.genre == Genre::Trou).then_some(u.diametre);
    Calque {
        nom: "piece".into(),
        fermes: u.contours.len(),
        // le tour ou une poche ouverte n'enferme pas la fraise
        largeur_min: u.contours.iter().map(|c| cotes(c).0).min_by(f64::total_cmp).filter(|_| u.genre != Genre::Tour && !u.ouvert),
        longueur_max: u.contours.iter().map(|c| cotes(c).1).max_by(f64::total_cmp),
        cercle,
        trous: cercle.iter().map(|d| (*d, u.contours.len())).collect(),
        ..Calque::default()
    }
}

fn permis(kind: PathKind, o: &OutilDispo) -> bool {
    let k = o.outil.kind.as_str();
    match kind {
        PathKind::Percage => matches!(k, "drill" | "flat"),
        PathKind::Chanfrein => matches!(k, "vbit" | "engraver"),
        _ => k == "flat",
    }
}

impl Usinages {
    fn nouveaux(piece: Maillage, ctx: Contexte, ajuster: bool, epaisseur: f64) -> Self {
        let mut f = Self { piece, ctx, rotation: 0, lu: Lecture::default(), lignes: Vec::new(), ajuster, marge: 10.0, epaisseur };
        f.relire();
        f
    }

    fn posee(&self) -> Maillage {
        self.piece.poser(1.0, self.rotation)
    }

    fn relire(&mut self) {
        self.lu = lire(&self.posee());
        self.lignes = self.lu.usinages.clone().into_iter().map(|u| self.ligne(u)).collect();
    }

    fn ligne(&self, u: Usinage) -> Ligne {
        let kind = genre(&u);
        let outil = if kind == PathKind::Chanfrein {
            // la pente de la fraise fait celle du chanfrein
            let bons =
                self.ctx.outils.iter().enumerate().filter(|(_, o)| permis(kind, o) && o.souci.is_none() && (o.outil.angle - u.angle).abs() < 1.5);
            bons.min_by_key(|(_, o)| (!o.retenu, !o.atelier)).map(|(i, _)| i)
        } else {
            let mut ctx = Contexte { calques: vec![calque(&u)], ..Contexte::default() };
            ctx.outils.clone_from(&self.ctx.outils);
            let premier = proposer(kind, &ctx, &["piece".into()], None).map(|p| p.0);
            // une fraise plus petite si la première laisse des recoins, parmi celles de l'atelier
            match premier {
                Some(i) if kind == PathKind::Poche && !self.passe(&u, i) => {
                    let d = |i: usize| self.ctx.outils[i].outil.diameter;
                    let mieux = (0..self.ctx.outils.len()).filter(|k| {
                        let o = &self.ctx.outils[*k];
                        permis(kind, o) && o.souci.is_none() && (o.atelier || o.retenu) && d(*k) < d(i) && self.passe(&u, *k)
                    });
                    mieux.max_by(|a, b| d(*a).total_cmp(&d(*b))).or(premier)
                }
                p => p,
            }
        };
        let mut l = Ligne { usinage: u, actif: outil.is_some(), outil, note: String::new() };
        self.annoter(&mut l);
        l
    }

    fn rayon(&self, i: usize) -> f64 {
        self.ctx.outils.get(i).map_or(0.0, |o| o.outil.diameter / 2.0)
    }

    /// La fraise `i` va-t-elle partout dans cet usinage ?
    fn passe(&self, u: &Usinage, i: usize) -> bool {
        let r = self.rayon(i);
        let v = self.lu.contours(u, r);
        ops::regions(&v.iter().collect::<Vec<_>>()).iter().all(|g| ops::too_narrow(g, r).is_empty())
    }

    fn annoter(&self, l: &mut Ligne) {
        let kind = genre(&l.usinage);
        l.note = match l.outil {
            None if kind == PathKind::Chanfrein => tf!("aucune fraise à {}° dans la banque", num(l.usinage.angle)),
            None => t!("aucun outil assez petit").into(),
            Some(i) if matches!(kind, PathKind::Poche | PathKind::ContourInterieur) && !self.passe(&l.usinage, i) => {
                t!("des passages plus étroits que la fraise garderont de la matière").into()
            }
            Some(i) if self.ctx.outils.get(i).and_then(|o| o.longueur).is_some_and(|x| x < l.usinage.a - 0.01) => {
                t!("partie coupante plus courte que la profondeur").into()
            }
            _ => String::new(),
        };
    }

    fn page_face(&mut self, ui: &mut Ui, st: &Style) {
        let mut r = self.rotation;
        champs::ligne(ui, st, t!("Dessus de la pièce"), |ui| {
            for (k, nom) in [(0, t!("Tel quel")), (3, t!("Retournée")), (1, t!("Couchée sur X")), (2, t!("Couchée sur Y"))] {
                ui.selectable_value(&mut r, k, nom);
            }
        });
        if r != self.rotation {
            self.rotation = r;
            self.relire();
        }
        let t = self.posee().taille();
        champs::note(ui, st, &tf!("Vue de dessus : {} x {} mm, {} mm d'épaisseur.", num(arrondi(t[0])), num(arrondi(t[1])), num(arrondi(t[2]))));
        champs::ligne(ui, st, t!("Brut"), |ui| champs::coche(ui, st, &mut self.ajuster, t!("À la taille de la pièce"), t!("Garder celui du projet")));
        if self.ajuster {
            champs::ligne(ui, st, t!("Marge autour"), |ui| champs::nombre(ui, &mut self.marge, 0.0, 200.0, "mm"));
        } else if self.epaisseur + 0.01 < t[2] {
            champs::alerte(ui, st, &tf!("Le brut du projet ne fait que {} mm d'épaisseur.", num(self.epaisseur)));
        }
        ui.add_space(4.0);
        let v: Vec<Stroke> = self.lu.usinages.iter().flat_map(|u| &u.contours).map(|c| Stroke { points: c.points.clone(), closed: true }).collect();
        apercu(ui, st, 260.0, &v, None);
        for r in &self.lu.refus {
            champs::alerte(ui, st, r);
        }
    }

    fn page_liste(&mut self, ui: &mut Ui, st: &Style) {
        let mut change = None;
        ScrollArea::vertical().max_height(430.0).auto_shrink([false, true]).show(ui, |ui| {
            for (i, l) in self.lignes.iter_mut().enumerate() {
                let u = &l.usinage;
                let kind = genre(u);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(l.outil.is_some(), |ui| ui.checkbox(&mut l.actif, RichText::new(nom(u)).strong()));
                    let fond = if u.traverse { "traverse".to_owned() } else { tf!("jusqu'à {} mm", num(arrondi(u.a))) };
                    ui.label(if u.de > 0.01 { tf!("de {} mm, {fond}", num(arrondi(u.de))) } else { fond });
                    if u.contours.len() > 1 && u.genre == Genre::Trou {
                        ui.label(format!("x {}", u.contours.len()));
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label(kind.label());
                    let titre = |k: Option<usize>| {
                        k.and_then(|k| self.ctx.outils.get(k))
                            .map_or(t!("aucun outil").into(), |o| format!("{} (Ø {})", makercraft_langue::banque(&o.outil.name), unites::nombre(o.outil.diameter)))
                    };
                    ComboBox::from_id_salt(("piece-outil", i)).width(300.0).selected_text(titre(l.outil)).show_ui(ui, |ui| {
                        for (k, o) in self.ctx.outils.iter().enumerate().filter(|(_, o)| permis(kind, o) && o.souci.is_none()) {
                            let entre = u.genre != Genre::Trou || o.outil.diameter <= u.diametre + 0.06;
                            let angle = kind != PathKind::Chanfrein || (o.outil.angle - u.angle).abs() < 1.5;
                            if entre && angle && ui.selectable_label(l.outil == Some(k), titre(Some(k))).clicked() {
                                l.outil = Some(k);
                                change = Some(i);
                            }
                        }
                    });
                });
                if !l.note.is_empty() {
                    champs::note(ui, st, &l.note);
                }
                ui.add_space(4.0);
            }
        });
        if let Some(i) = change {
            let mut l = self.lignes.remove(i);
            self.annoter(&mut l);
            self.lignes.insert(i, l);
        }
    }

    fn souci(&self) -> Option<String> {
        (!self.lignes.iter().any(|l| l.actif && l.outil.is_some())).then(|| t!("Cocher au moins un usinage").into())
    }

    /// Règle le parcours d'une ligne, sur le calque `calque`.
    fn parcours(&self, l: &Ligne, mut tp: Toolpath, calque: &str) -> Toolpath {
        let u = &l.usinage;
        tp.name = calque.to_owned();
        tp.layers = vec![calque.to_owned()];
        (tp.start_depth, tp.depth) = (arrondi(u.de), arrondi(u.a));
        if let Some(o) = l.outil.and_then(|i| self.ctx.outils.get(i)) {
            tp.tool = o.outil.clone();
            if let Some(c) = &o.coupe {
                (tp.stepdown, tp.feed, tp.plunge, tp.rpm) = (c.stepdown, c.feed, c.plunge, c.rpm);
                tp.stepover = c.stepover.unwrap_or(tp.stepover);
            }
            if o.outil.kind == "flat" {
                tp.stepover = tp.stepover.min(o.outil.diameter * 0.5);
            }
        }
        // ce qui se détache reste tenu
        tp.tabs.enabled = matches!(tp.kind, PathKind::ContourExterieur | PathKind::ContourInterieur);
        if tp.kind == PathKind::Chanfrein {
            tp.chamfer.width = u.largeur;
            tp.chamfer.side = if u.interieur { EdgeSide::Trou } else { EdgeSide::Piece };
        }
        tp
    }
}

impl Assistant for Usinages {
    fn titre(&self) -> String {
        t!("Usinages de la pièce 3D").to_owned()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("face", t!("Face et brut"), true), Etape::new("liste", t!("Usinages"), true)]
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "face" => t!("La face du dessus est celle que voit la fraise."),
            _ => t!("Dans l'ordre proposé, du haut vers le bas. Décochez ce que vous ferez autrement."),
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        if etape == "face" { self.page_face(ui, st) } else { self.page_liste(ui, st) }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        self.souci()
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: t!("MakerCraft reconnaît les formes à fond plat, les trous et les chanfreins réguliers. Vérifiez chaque ligne, puis la simulation.")
                .to_owned(),
            page: Some(aide::url("cnc.piece")),
        }
    }

    fn libelle_fin(&self) -> String {
        t!("Créer").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        self.souci().map_or(Ok(()), Err)
    }

    fn taille(&self) -> Vec2 {
        vec2(780.0, 680.0)
    }
}

impl Cnc {
    pub(super) fn ouvrir_usinages(&mut self, req: &mut Vec<Request>) {
        let Some(m) = self.piece.maillage([0.0; 4]) else {
            let suite =
                if self.piece.present() { t!("la pièce 3D est encore en lecture") } else { t!("importez d'abord une pièce 3D (STEP, STL ou SolidCraft)") };
            req.push(Request::Status(tf!("Usinages de la pièce : {suite}")));
            return;
        };
        // un projet déjà commencé garde son brut
        let neuf = self.project.toolpaths.is_empty() && self.sketch.objects() == 0;
        let f = Usinages::nouveaux(m, self.contexte(), neuf, self.project.stock.size[2]);
        self.ouvrir(Ouverte::Usinages(Box::new(f)), "cnc-usinages");
    }

    pub(super) fn poser_usinages(&mut self, f: &Usinages, req: &mut Vec<Request>) {
        self.retenir(t!("usinages de la pièce"));
        let posee = f.posee();
        if f.ajuster {
            let t = posee.taille();
            self.project.stock.size = [(t[0] + 2.0 * f.marge).ceil(), (t[1] + 2.0 * f.marge).ceil(), arrondi(t[2])];
            self.view2d.reset();
        }
        if f.rotation != 0 {
            // la pièce tournée remplace l'ancienne, pour que la vue 3D montre ce qui s'usine
            if let Err(e) = self.piece.read(posee.ecrire_stl(), false) {
                req.push(Request::Status(tf!("Pièce non tournée : {e}")));
                return;
            }
            self.piece.changed = true;
        }
        let r = self.stock_rect();
        let d = P2::new((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
        let mut n = 0;
        for l in f.lignes.iter().filter(|l| l.actif) {
            let Some(i) = l.outil else { continue };
            let v: Vec<Stroke> =
                f.lu.contours(&l.usinage, f.rayon(i))
                    .into_iter()
                    .map(|c| Stroke { points: c.points.into_iter().map(|p| p + d).collect(), closed: true })
                    .collect();
            let calque = self.sketch.free_layer_name(&nom(&l.usinage));
            if let Err(e) = self.sketch.add_strokes(t!("Usinages de la pièce"), &calque, &v) {
                req.push(Request::Status(e));
                return;
            }
            let mut tp = f.parcours(l, self.modele_parcours(genre(&l.usinage)), &calque);
            self.conseiller_ponts(&mut tp);
            self.retenir_outil(&tp.tool);
            self.project.toolpaths.push(tp);
            n += 1;
        }
        self.selected_path = Some(0);
        self.step = Step::Parcours;
        let reste = if f.lu.refus.is_empty() { String::new() } else { tf!(". Reste à prévoir : {}", f.lu.refus.join(" ; ")) };
        req.push(Request::Status(tf!("{n} usinage(s) créés d'après la pièce 3D{reste}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pavé de 40 x 20 x 8 (STEP) : son tour, prêt à découper.
    #[test]
    fn a_step_block_gives_its_outline() {
        let mut c = Cnc::default();
        let mut req = Vec::new();
        c.command("cnc.piece_usinages", &mut req);
        assert!(c.fenetre.is_none() && req.len() == 1);
        assert!(c.piece.read(include_bytes!("../../../../../crates/ext/cao/tests/pave.step").to_vec(), true).is_ok());
        let ctx = eframe::egui::Context::default();
        for _ in 0..600 {
            c.poll_piece(&ctx, &mut req);
            if c.piece.maillage([0.0; 4]).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        c.command("cnc.piece_usinages", &mut req);
        let Some((Ouverte::Usinages(mut f), _)) = c.fenetre.take() else { panic!("fenêtre") };
        // couchée : 8 mm de large, 40 ou 20 d'épaisseur
        f.rotation = 1;
        f.relire();
        assert!((f.posee().taille()[2] - 20.0).abs() < 1e-6 && f.lignes.len() == 1);
        f.rotation = 0;
        f.relire();
        assert_eq!(f.terminer(), Ok(()));
        c.poser_usinages(&f, &mut req);
        assert_eq!(c.project.stock.size, [60.0, 40.0, 8.0]);
        let t = &c.project.toolpaths[0];
        assert_eq!((t.kind, t.depth, t.tabs.enabled), (PathKind::ContourExterieur, 8.0, true));
        let b = c.built();
        assert!(b.paths.iter().all(|p| p.warnings.is_empty()), "{:?}", b.paths);
    }

    #[test]
    fn each_shape_gets_its_kind_of_path() {
        let u = |genre, diametre, traverse| Usinage {
            genre,
            contours: Vec::new(),
            de: 0.0,
            a: 3.0,
            traverse,
            diametre,
            largeur: 0.0,
            angle: 0.0,
            interieur: true,
            ouvert: false,
        };
        let k = |g, d, t| genre(&u(g, d, t));
        assert_eq!(
            [k(Genre::Trou, 5.0, true), k(Genre::Trou, 30.0, true), k(Genre::Trou, 30.0, false)],
            [PathKind::Percage, PathKind::ContourInterieur, PathKind::Poche]
        );
        assert_eq!([k(Genre::Ajour, 0.0, true), k(Genre::Chanfrein, 0.0, false)], [PathKind::ContourInterieur, PathKind::Chanfrein]);
    }
}
